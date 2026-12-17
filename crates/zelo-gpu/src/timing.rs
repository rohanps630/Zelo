//! Optional, non-blocking GPU pass timer (clean-room).
//!
//! [`GpuPassTimer`] records encoder-level start/end timestamps around a
//! frame's GPU work, then resolves the oldest slot a few frames later
//! and reads it back through `map_async`. The readback is driven by
//! [`wgpu::PollType::Poll`] (never a wait), so the helper can never stall
//! the live swapchain present path: when a result is not ready yet,
//! `poll_readback` simply returns `None` and life goes on. The timer is
//! opt-in, is not wired into the renderer's present path, and is a
//! zero-cost no-op when the device lacks timestamp-query support.

use std::sync::mpsc::{Receiver, TryRecvError};

/// Rotating timestamp slots; a slot is only reused after its result has
/// been consumed, so up to this many frames can be in flight at once.
pub const TIMESTAMP_SLOTS: usize = 4;
/// A pending slot becomes eligible for resolve/readback once it is more
/// than this many frame submissions old (2–3 frames late by design).
pub const READBACK_DELAY_FRAMES: u64 = 3;
/// Bytes per timestamp slot: two `u64` GPU timestamps (start, end).
const SLOT_BYTES: u64 = 16;

/// Features the encoder-level timestamp queries need. `TIMESTAMP_QUERY`
/// is the headline gate; `TIMESTAMP_QUERY_INSIDE_ENCODERS` is what makes
/// `CommandEncoder::write_timestamp` legal (and implies the former).
pub const REQUIRED_TIMESTAMP_FEATURES: wgpu::Features =
    wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

/// Pure support predicate, split out so tests (and adapter probes) can
/// decide without constructing a device.
#[must_use]
pub fn timestamp_queries_supported(features: wgpu::Features) -> bool {
    features.contains(REQUIRED_TIMESTAMP_FEATURES)
}

/// The timestamp features to request from an adapter: exactly the
/// required subset the adapter actually supports (requesting more
/// than the adapter has fails device creation). Devices created with
/// this keep [`GpuPassTimer`] a real timer instead of a permanent
/// no-op on capable adapters.
#[must_use]
pub fn timestamp_features_for(adapter_features: wgpu::Features) -> wgpu::Features {
    adapter_features.intersection(REQUIRED_TIMESTAMP_FEATURES)
}

/// Converts a start/end GPU timestamp pair into nanoseconds.
/// Timestamps may wrap around `u64`; the wrapping difference is the
/// elapsed hardware time. Returns `None` for a nonsensical period.
#[must_use]
pub fn timestamp_delta_ns(start: u64, end: u64, period_ns: f32) -> Option<u64> {
    if period_ns.is_finite() && period_ns > 0.0 {
        let ticks = end.wrapping_sub(start);
        Some((ticks as f64 * f64::from(period_ns)) as u64)
    } else {
        None
    }
}

/// Extracts the `(start, end)` little-endian `u64` pair stored at
/// `slot` in a resolved-timestamp byte slice.
#[must_use]
pub fn parse_timestamp_pair(bytes: &[u8], slot: usize) -> Option<(u64, u64)> {
    let offset = slot.checked_mul(SLOT_BYTES as usize)?;
    let read = |at: usize| -> Option<u64> {
        let chunk: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
        Some(u64::from_le_bytes(chunk))
    };
    Some((read(offset)?, read(offset + 8)?))
}

/// Per-slot lifecycle inside [`GpuPassTimer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Empty,
    /// End timestamp recorded at this submission index; awaiting resolve.
    Pending {
        submitted_at: u64,
    },
    /// Resolve+copy submitted and the staging buffer is being mapped.
    Resolving,
}

/// Optional GPU pass timer. See the module docs: disabled timers cost
/// one predictable branch per `begin_frame`/`end_frame` call.
#[derive(Debug)]
pub struct GpuPassTimer {
    query_set: Option<wgpu::QuerySet>,
    resolve_buffer: Option<wgpu::Buffer>,
    staging_buffer: Option<wgpu::Buffer>,
    queue: Option<wgpu::Queue>,
    timestamp_period_ns: f32,
    slots: [Slot; TIMESTAMP_SLOTS],
    next_slot: usize,
    submitted_frames: u64,
    map_receiver: Option<Receiver<Result<(), wgpu::BufferAsyncError>>>,
    map_slot: usize,
    last_duration_ns: Option<u64>,
}

impl Default for GpuPassTimer {
    fn default() -> Self {
        Self::disabled()
    }
}

impl GpuPassTimer {
    /// A disabled timer: every method is a no-op returning `false`/`None`.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            query_set: None,
            resolve_buffer: None,
            staging_buffer: None,
            queue: None,
            timestamp_period_ns: 0.0,
            slots: [Slot::Empty; TIMESTAMP_SLOTS],
            next_slot: 0,
            submitted_frames: 0,
            map_receiver: None,
            map_slot: 0,
            last_duration_ns: None,
        }
    }

    /// Builds a timer from these feature flags. Unsupported flags yield
    /// a [`Self::disabled`] timer (no query set, no buffers allocated).
    #[must_use]
    pub fn with_features(
        features: wgpu::Features,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Self {
        if !timestamp_queries_supported(features) {
            return Self::disabled();
        }
        let bytes = SLOT_BYTES * TIMESTAMP_SLOTS as u64;
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("zelo-pass-timer"),
            ty: wgpu::QueryType::Timestamp,
            count: 2 * TIMESTAMP_SLOTS as u32,
        });
        let resolve_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zelo-timestamp-resolve"),
            size: bytes,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zelo-timestamp-staging"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            query_set: Some(query_set),
            resolve_buffer: Some(resolve_buffer),
            staging_buffer: Some(staging_buffer),
            queue: Some(queue.clone()),
            timestamp_period_ns: queue.get_timestamp_period(),
            ..Self::disabled()
        }
    }

    /// Builds a timer enabled iff the adapter (and the device created
    /// from it) actually carries the timestamp-query features.
    #[must_use]
    pub fn from_adapter(
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Self {
        let features = adapter.features().intersection(device.features());
        Self::with_features(features, device, queue)
    }

    /// True when real timestamp queries were allocated.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.query_set.is_some()
    }

    /// Duration of the most recently consumed readback, in nanoseconds.
    #[must_use]
    pub const fn last_duration_ns(&self) -> Option<u64> {
        self.last_duration_ns
    }

    /// Duration of the most recently consumed readback, in milliseconds.
    #[must_use]
    pub fn last_duration_ms(&self) -> Option<f32> {
        self.last_duration_ns.map(|ns| ns as f32 / 1_000_000.0)
    }

    /// Number of slots holding completed-but-unread results.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| matches!(slot, Slot::Pending { .. } | Slot::Resolving))
            .count()
    }

    /// Writes the start timestamp for the current slot into `encoder`.
    /// Returns `false` (writing nothing) when disabled or when the
    /// current slot still awaits its readback.
    pub fn begin_frame(&mut self, encoder: &mut wgpu::CommandEncoder) -> bool {
        let Some(query_set) = self.query_set.as_ref() else {
            return false;
        };
        if self.slots[self.next_slot] != Slot::Empty {
            return false;
        }
        encoder.write_timestamp(query_set, 2 * self.next_slot as u32);
        true
    }

    /// Writes the end timestamp, marks the slot pending, and advances
    /// the ring. Returns `false` when disabled.
    pub fn end_frame(&mut self, encoder: &mut wgpu::CommandEncoder) -> bool {
        let Some(query_set) = self.query_set.as_ref() else {
            return false;
        };
        let slot = self.next_slot;
        if self.slots[slot] != Slot::Empty {
            return false;
        }
        encoder.write_timestamp(query_set, 2 * slot as u32 + 1);
        self.slots[slot] = Slot::Pending {
            submitted_at: self.submitted_frames,
        };
        self.submitted_frames += 1;
        self.next_slot = (slot + 1) % TIMESTAMP_SLOTS;
        true
    }

    /// Non-blocking readback pump, to be called once per frame *off*
    /// the present path. Returns the duration (ns) of a slot whose
    /// staged timestamps just became readable, otherwise `None`.
    ///
    /// - A slot is only resolved once it is older than
    ///   [`READBACK_DELAY_FRAMES`] submissions, so results land 2–3
    ///   frames late and the GPU has long finished with them.
    /// - Mapping is kicked off with `map_async` and completion is
    ///   checked with [`wgpu::PollType::Poll`]; nothing here waits.
    pub fn poll_readback(&mut self, device: &wgpu::Device) -> Option<u64> {
        // Non-blocking maintenance poll: drives map callbacks without
        // ever waiting for GPU work (never on the present path).
        let _ = device.poll(wgpu::PollType::Poll);
        if self.map_receiver.is_some() {
            return self.consume_mapped();
        }
        let slot = self.oldest_ready_slot()?;
        self.begin_resolve_readback(device, slot)
    }

    /// Oldest pending slot older than the readback delay, if any.
    fn oldest_ready_slot(&self) -> Option<usize> {
        let mut best: Option<(u64, usize)> = None;
        for (index, slot) in self.slots.iter().enumerate() {
            if let Slot::Pending { submitted_at } = slot
                && self.submitted_frames.saturating_sub(*submitted_at) > READBACK_DELAY_FRAMES
                && best.is_none_or(|(at, _)| *submitted_at < at)
            {
                best = Some((*submitted_at, index));
            }
        }
        best.map(|(_, index)| index)
    }

    /// Resolves one ready slot into the staging buffer and starts the
    /// asynchronous map. The result surfaces on a later poll.
    fn begin_resolve_readback(&mut self, device: &wgpu::Device, slot: usize) -> Option<u64> {
        let query_set = self.query_set.clone()?;
        let resolve = self.resolve_buffer.clone()?;
        let staging = self.staging_buffer.clone()?;
        let queue = self.queue.clone()?;
        let offset = slot as u64 * SLOT_BYTES;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("zelo-pass-timer-resolve"),
        });
        encoder.resolve_query_set(
            &query_set,
            2 * slot as u32..2 * slot as u32 + 2,
            &resolve,
            offset,
        );
        encoder.copy_buffer_to_buffer(&resolve, offset, &staging, offset, SLOT_BYTES);
        queue.submit(Some(encoder.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        staging
            .slice(offset..offset + SLOT_BYTES)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.map_receiver = Some(receiver);
        self.map_slot = slot;
        self.slots[slot] = Slot::Resolving;
        None
    }

    /// Consumes a finished map if the callback has fired. Non-blocking.
    fn consume_mapped(&mut self) -> Option<u64> {
        let receiver = self.map_receiver.as_ref()?;
        match receiver.try_recv() {
            Ok(Ok(())) => {
                let staging = self.staging_buffer.as_ref()?;
                let offset = (self.map_slot as u64) * SLOT_BYTES;
                let pair = {
                    let view = staging
                        .slice(offset..offset + SLOT_BYTES)
                        .get_mapped_range();
                    parse_timestamp_pair(&view, 0)
                };
                staging.unmap();
                self.map_receiver = None;
                self.slots[self.map_slot] = Slot::Empty;
                let duration = pair.and_then(|(start, end)| {
                    timestamp_delta_ns(start, end, self.timestamp_period_ns)
                });
                self.last_duration_ns = duration;
                duration
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                if let Some(staging) = self.staging_buffer.as_ref() {
                    staging.unmap();
                }
                self.map_receiver = None;
                self.slots[self.map_slot] = Slot::Empty;
                None
            }
            Err(TryRecvError::Empty) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_gate_requires_both_bits() {
        assert!(!timestamp_queries_supported(wgpu::Features::empty()));
        assert!(!timestamp_queries_supported(
            wgpu::Features::TIMESTAMP_QUERY
        ));
        assert!(!timestamp_queries_supported(
            wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
        ));
        assert!(timestamp_queries_supported(REQUIRED_TIMESTAMP_FEATURES));
        assert!(timestamp_queries_supported(
            REQUIRED_TIMESTAMP_FEATURES.union(wgpu::Features::DEPTH_CLIP_CONTROL)
        ));
    }

    #[test]
    fn features_for_requests_only_supported_bits() {
        assert_eq!(
            timestamp_features_for(wgpu::Features::empty()),
            wgpu::Features::empty()
        );
        assert_eq!(
            timestamp_features_for(wgpu::Features::TIMESTAMP_QUERY),
            wgpu::Features::TIMESTAMP_QUERY
        );
        assert_eq!(
            timestamp_features_for(
                REQUIRED_TIMESTAMP_FEATURES.union(wgpu::Features::DEPTH_CLIP_CONTROL)
            ),
            REQUIRED_TIMESTAMP_FEATURES,
            "extra adapter bits are not requested"
        );
    }

    #[test]
    fn delta_math_scales_and_wraps() {
        assert_eq!(timestamp_delta_ns(100, 300, 1.0), Some(200));
        assert_eq!(timestamp_delta_ns(100, 300, 0.5), Some(100));
        assert_eq!(timestamp_delta_ns(100, 100, 2.0), Some(0));
        // Wrap-around: 10 ticks past u64::MAX.
        assert_eq!(timestamp_delta_ns(u64::MAX - 4, 5, 1.0), Some(10));
        assert_eq!(timestamp_delta_ns(0, 10, 0.0), None);
        assert_eq!(timestamp_delta_ns(0, 10, f32::NAN), None);
        assert_eq!(timestamp_delta_ns(0, 10, -1.0), None);
    }

    #[test]
    fn pair_parsing_reads_le_slots() {
        let mut bytes = [0u8; 32];
        bytes[0..8].copy_from_slice(&7u64.to_le_bytes());
        bytes[8..16].copy_from_slice(&19u64.to_le_bytes());
        bytes[16..24].copy_from_slice(&1_000u64.to_le_bytes());
        bytes[24..32].copy_from_slice(&2_500u64.to_le_bytes());
        assert_eq!(parse_timestamp_pair(&bytes, 0), Some((7, 19)));
        assert_eq!(parse_timestamp_pair(&bytes, 1), Some((1_000, 2_500)));
        assert_eq!(parse_timestamp_pair(&bytes, 2), None);
        assert_eq!(parse_timestamp_pair(&bytes[..10], 0), None);
    }

    #[test]
    fn disabled_timer_is_a_noop() {
        let timer = GpuPassTimer::disabled();
        assert!(!timer.is_enabled());
        assert_eq!(timer.pending_count(), 0);
        assert_eq!(timer.last_duration_ns(), None);
        assert_eq!(timer.last_duration_ms(), None);
        // poll_readback on a disabled timer cannot run without a device;
        // the gate above (no map, no ready slot) is what keeps it inert:
        assert_eq!(timer.oldest_ready_slot(), None);
        assert!(!GpuPassTimer::default().is_enabled());
    }

    #[test]
    fn ready_slot_respects_readback_delay() {
        let mut timer = GpuPassTimer::disabled();
        timer.slots[0] = Slot::Pending { submitted_at: 0 };
        timer.submitted_frames = READBACK_DELAY_FRAMES;
        assert_eq!(timer.oldest_ready_slot(), None);
        timer.submitted_frames = READBACK_DELAY_FRAMES + 1;
        assert_eq!(timer.oldest_ready_slot(), Some(0));
        // An older pending slot in another position wins.
        timer.slots[2] = Slot::Pending { submitted_at: 0 };
        timer.slots[0] = Slot::Pending {
            submitted_at: READBACK_DELAY_FRAMES,
        };
        assert_eq!(timer.oldest_ready_slot(), Some(2));
    }
}
