//! Device-loss forcing tests (V6-14): errors are injected through the
//! same sink the wgpu handlers write to, and the headless rebuild
//! failure is forced through a `#[cfg(test)]` seam. No real device is
//! killed — Metal offers no safe way to force device loss in a test
//! runner — so the windowed presenter rebuild itself is NOT VERIFIED
//! here; the renderer policy, shared-cell flag, generation re-adoption,
//! and CPU latch are. Skips without an adapter, like the parity tests.

use super::*;
use zelo_core::{Color, Point, Rect, Size};
use zelo_cpu::{CpuRenderer, RenderBackend as _};
use zelo_paint::{PaintArena, Renderer as _, TextRunSpec};

fn loss_scene<'a>(arena: &'a mut PaintArena) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    list.push_rounded_rect(
        Rect::new(10.0, 10.0, 80.0, 40.0),
        8.0,
        Color::rgb(40, 120, 240),
        2.0,
        Color::rgb(20, 20, 20),
    );
    list.push_text_run(
        TextRunSpec::new(Point::new(100.0, 12.0), "Zelo", 16.0, Color::BLACK)
            .frame(Size::new(90.0, 24.0)),
    );
    list
}

fn render_scene(gpu: &mut GpuRenderer, arena: &mut PaintArena) -> Result<(), String> {
    let list = loss_scene(arena);
    gpu.render(&list, &DirtyRegions::new(), Color::WHITE)
}

fn inject_error(sink: &crate::shared_gpu::DeviceErrorSink, message: &str) {
    let mut slot = sink.lock().unwrap_or_else(|poison| poison.into_inner());
    *slot = Some(message.to_owned());
}

fn assert_scene_painted(gpu: &GpuRenderer) {
    assert_eq!(
        gpu.surface().pixel_at(50, 30),
        Some(Color::rgb(40, 120, 240)),
        "fill interior painted"
    );
    assert_eq!(
        gpu.surface().pixel_at(11, 30),
        Some(Color::rgb(20, 20, 20)),
        "border interior painted"
    );
}

#[test]
fn injected_device_error_rebuilds_headless_device_once_and_renders() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert_scene_painted(&gpu);
    assert_eq!(gpu.rebuild_attempts, 0);
    // Force the loss through the sink the device handlers write to.
    assert!(gpu.is_gpu());
    if let Some(device) = &gpu.device {
        inject_error(&device.device_error, "wgpu device lost (injected)");
    }
    // The same frame retries on the rebuilt device and succeeds.
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert_eq!(gpu.rebuild_attempts, 1, "exactly one rebuild attempt");
    assert!(gpu.is_gpu(), "still GPU-backed after the rebuild");
    assert!(!gpu.loss_fallback_latched());
    assert_scene_painted(&gpu);
    // A following clean frame does not rebuild again.
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert_eq!(gpu.rebuild_attempts, 1);
    // The successful retry re-armed the policy: a later isolated loss
    // gets its own single rebuild.
    if let Some(device) = &gpu.device {
        inject_error(&device.device_error, "wgpu device lost (injected again)");
    }
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert_eq!(gpu.rebuild_attempts, 2);
    assert_scene_painted(&gpu);
}

#[test]
fn failed_rebuild_latches_cpu_fallback_and_stays_there() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    gpu.fail_next_rebuild = true;
    if let Some(device) = &gpu.device {
        inject_error(&device.device_error, "wgpu device lost (injected)");
    }
    // The rebuild is forced to fail: one clear Err surfaces, then the
    // renderer latches to its CPU fallback for its lifetime.
    let failed = render_scene(&mut gpu, &mut arena);
    assert!(
        failed.is_err(),
        "exhausted recovery surfaces one Err: {failed:?}"
    );
    assert!(gpu.loss_fallback_latched(), "CPU fallback latched");
    assert!(!gpu.is_gpu(), "no GPU device after latch");
    assert_eq!(
        gpu.rebuild_attempts, 1,
        "exactly one rebuild attempt, no loop"
    );
    // Subsequent frames render through the CPU fallback and match a
    // direct CPU render of the same scene.
    let mut cpu = CpuRenderer::new(200, 140);
    {
        let list = loss_scene(&mut arena);
        assert_eq!(
            cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
            Ok(())
        );
    }
    for _ in 0..3 {
        assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
        assert!(!gpu.is_gpu(), "stays on CPU fallback");
        assert!(gpu.loss_fallback_latched());
        assert_scene_painted(&gpu);
        let differing = gpu
            .surface()
            .pixels()
            .chunks(4)
            .zip(cpu.surface().pixels().chunks(4))
            .filter(|(a, b)| {
                a.iter()
                    .zip(b.iter())
                    .take(3)
                    .any(|(p, q)| p.abs_diff(*q) > 40)
            })
            .count();
        assert!(
            differing <= 300,
            "CPU-fallback frame matches CPU: {differing} px"
        );
    }
    assert_eq!(gpu.rebuild_attempts, 1, "no rebuild loop after latch");
}

#[test]
fn direct_mode_loss_flags_shared_rebuild_and_readopts_after_presenter_rebuild() {
    let Some(_) = super::tests::try_gpu_or_report() else {
        return;
    };
    let Some((device, queue)) = super::tests::require_device_or_report() else {
        return;
    };
    let shared = std::sync::Arc::new(SharedGpu::new());
    shared.install(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let generation_before = shared.generation();
    let mut gpu = GpuRenderer::with_shared(shared.clone(), 200, 140);
    let mut arena = PaintArena::new();
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(gpu.is_gpu(), "adopted the shared device");
    assert!(
        shared.take_source().is_some(),
        "direct frame handed to presenter"
    );
    // Inject a loss into the shared sink (adopted devices share it).
    inject_error(
        &shared.device_error_sink(),
        "wgpu device lost (injected, direct)",
    );
    // Direct mode: the renderer drops the dead device, renders this
    // frame on CPU, and flags the shared cell for the presenter.
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(!gpu.is_gpu(), "dead device dropped");
    assert_scene_painted(&gpu);
    assert!(
        shared.take_loss_pending_rebuild(),
        "presenter rebuild flagged on the shared cell"
    );
    assert!(
        !shared.take_loss_pending_rebuild(),
        "the flag is consumed exactly once"
    );
    assert!(
        !gpu.loss_fallback_latched(),
        "not latched: presenter may rebuild"
    );
    // Simulate the presenter's rebuild: a fresh device install bumps
    // the generation; the next render re-adopts and renders direct.
    let Some((device2, queue2)) = super::tests::require_device_or_report() else {
        return;
    };
    shared.install(device2, queue2, wgpu::TextureFormat::Rgba8Unorm);
    assert!(shared.generation() > generation_before);
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(gpu.is_gpu(), "re-adopted the rebuilt shared device");
    assert!(!gpu.loss_fallback_latched());
    assert!(
        shared.take_source().is_some(),
        "direct rendering resumed after re-adoption"
    );
}

#[test]
fn second_device_loss_presents_cpu_frames_after_rebuild() {
    let Some(_) = super::tests::try_gpu_or_report() else {
        return;
    };
    let Some((device, queue)) = super::tests::require_device_or_report() else {
        return;
    };
    let shared = std::sync::Arc::new(SharedGpu::new());
    shared.install(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut gpu = GpuRenderer::with_shared(shared.clone(), 200, 140);
    let mut arena = PaintArena::new();
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(matches!(
        shared.take_present(),
        crate::shared_gpu::PresentHandoff::Fresh(_)
    ));
    // First device loss: direct mode drops the device and renders CPU.
    inject_error(&shared.device_error_sink(), "first loss");
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(!gpu.is_gpu());
    assert!(matches!(
        shared.take_present(),
        crate::shared_gpu::PresentHandoff::Cpu
    ));
    // Presenter rebuild installs a new generation, then a second device
    // loss occurs before any successful GPU frame.
    let Some((device2, queue2)) = super::tests::require_device_or_report() else {
        return;
    };
    shared.install(device2, queue2, wgpu::TextureFormat::Rgba8Unorm);
    inject_error(&shared.device_error_sink(), "second loss before success");
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(gpu.loss_fallback_latched(), "CPU fallback is latched");
    assert!(!gpu.is_gpu());
    assert_scene_painted(&gpu);
    // The presenter must still receive CPU frames after the latch (F02).
    assert!(
        matches!(
            shared.take_present(),
            crate::shared_gpu::PresentHandoff::Cpu
        ),
        "CPU fallback stays connected to the presenter after repeated loss"
    );
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(matches!(
        shared.take_present(),
        crate::shared_gpu::PresentHandoff::Cpu
    ));
}

#[test]
fn latched_cpu_fallback_survives_later_presenter_rebuild() {
    let Some(_) = super::tests::try_gpu_or_report() else {
        return;
    };
    let Some((device, queue)) = super::tests::require_device_or_report() else {
        return;
    };
    let shared = std::sync::Arc::new(SharedGpu::new());
    shared.install(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut gpu = GpuRenderer::with_shared(shared.clone(), 200, 140);
    let mut arena = PaintArena::new();
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(matches!(
        shared.take_present(),
        crate::shared_gpu::PresentHandoff::Fresh(_)
    ));
    // First loss: direct mode drops the device and renders CPU.
    inject_error(&shared.device_error_sink(), "first loss");
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(matches!(
        shared.take_present(),
        crate::shared_gpu::PresentHandoff::Cpu
    ));
    // Presenter rebuild, then second loss before a GPU frame: CPU latches.
    let Some((device2, queue2)) = super::tests::require_device_or_report() else {
        return;
    };
    shared.install(device2, queue2, wgpu::TextureFormat::Rgba8Unorm);
    inject_error(&shared.device_error_sink(), "second loss");
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert!(gpu.loss_fallback_latched());
    assert!(matches!(
        shared.take_present(),
        crate::shared_gpu::PresentHandoff::Cpu
    ));
    // A later presenter rebuild must keep the CPU handoff visible: the
    // runtime takes the unchanged fast path because fallback is latched.
    let Some((device3, queue3)) = super::tests::require_device_or_report() else {
        return;
    };
    shared.install(device3, queue3, wgpu::TextureFormat::Rgba8Unorm);
    gpu.frame_unchanged();
    assert!(
        matches!(
            shared.take_present(),
            crate::shared_gpu::PresentHandoff::Cpu
        ),
        "latched CPU fallback survives a later presenter rebuild"
    );
}

#[test]
fn zero_size_resize_is_clamped_and_recovers() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    let mut arena = PaintArena::new();
    gpu.resize_surface(0, 0);
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert_eq!(
        (gpu.surface().width(), gpu.surface().height()),
        (1, 1),
        "zero size clamps to 1x1 instead of panicking or allocating"
    );
    gpu.resize_surface(200, 140);
    assert_eq!(render_scene(&mut gpu, &mut arena), Ok(()));
    assert_scene_painted(&gpu);
}
