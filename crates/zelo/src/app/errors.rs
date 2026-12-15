//! Stable structured error codes (Phase 10, A2).
//!
//! Every common framework mistake maps to one `ZELO-NNN` code with a
//! fixed, actionable message, so agents and CI can match on the code
//! instead of scraping prose. The mapping is **additive and
//! source-compatible**: existing error types (`PhaseError`,
//! `PlatformError`, `HarnessError`, `Runtime::last_error`) keep their
//! shapes and messages; codes are derived from them. The full table
//! lives in `docs/ERRORS.md`; codes are never reused or renumbered.

use zelo_core::{NodeKey, PhaseError};
use zelo_platform::PlatformError;

/// A stable, machine-matchable error code for a framework mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// Two siblings under one parent declared the same `.key(..)`.
    DuplicateSiblingKey,
    /// The arena was mutated during `PaintReadOnly` (or `view()`
    /// mutated it through `Cx`).
    ViewMutation,
    /// An illegal `FramePhase` transition was requested.
    InvalidPhaseTransition,
    /// A tree attach would form a cycle or exceed the depth cap.
    CycleOrDepthLimit,
    /// The operation needs a feature/backend this build or platform
    /// does not provide (unsupported platform op, dialog, clipboard).
    MissingFeature,
    /// Text routing targeted a field whose key is not the focused key.
    WrongFieldKey,
    /// A scale factor / DPR was not finite and positive.
    BadScaleFactor,
    /// No GPU adapter was found by the startup probe.
    MissingGpuAdapter,
    /// A manifest document failed schema-v1 validation.
    InvalidManifest,
    /// A layout pass failed; the frame was not recorded as laid out.
    LayoutFailed,
    /// Rendering/presenting a frame failed; the frame will retry.
    RenderFailed,
    /// The view exceeded `MAX_EL_DEPTH`; deepest content truncated.
    ViewDepthTruncated,
    /// The native window could not be created.
    WindowCreateFailed,
    /// A runtime condition with no more specific code (queue pressure, a
    /// dropped message, a swallowed pipeline detail).
    RuntimeNotice,
    /// A control declared both `.action(..)` and `.on_press(..)`; the typed
    /// message is delivered and the action is ignored.
    ActionMessageConflict,
    /// An unkeyed dynamic list changed size around the focused (or
    /// motion/interaction-live) node, so positional identity shifted
    /// focus or state to the wrong row. Debug builds only.
    PositionalIdentityShift,
    /// A visible node has zero size (harness invariant).
    ZeroSizedVisible,
    /// The focused node lies outside the viewport (harness invariant).
    OffscreenFocus,
    /// Two interactive targets overlap (harness invariant).
    OverlappingInteractiveTargets,
    /// A child extends past its visible-overflow parent (harness invariant).
    ClippedByParent,
    /// Text/background contrast is below the WCAG floor (harness invariant).
    LowContrast,
    /// Measured text overflows its node's bounds (harness invariant).
    TextOverflow,
    /// A background task could not be started (`TaskSlot::spawn`).
    SpawnFailed,
}

impl ErrorCode {
    /// The stable `ZELO-NNN` code string. Never renumbered.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DuplicateSiblingKey => "ZELO-001",
            Self::ViewMutation => "ZELO-002",
            Self::InvalidPhaseTransition => "ZELO-003",
            Self::CycleOrDepthLimit => "ZELO-004",
            Self::MissingFeature => "ZELO-005",
            Self::WrongFieldKey => "ZELO-006",
            Self::BadScaleFactor => "ZELO-007",
            Self::MissingGpuAdapter => "ZELO-008",
            Self::InvalidManifest => "ZELO-009",
            Self::LayoutFailed => "ZELO-010",
            Self::RenderFailed => "ZELO-011",
            Self::ViewDepthTruncated => "ZELO-012",
            Self::WindowCreateFailed => "ZELO-013",
            Self::RuntimeNotice => "ZELO-014",
            Self::ActionMessageConflict => "ZELO-015",
            Self::PositionalIdentityShift => "ZELO-016",
            Self::ZeroSizedVisible => "ZELO-017",
            Self::OffscreenFocus => "ZELO-018",
            Self::OverlappingInteractiveTargets => "ZELO-019",
            Self::ClippedByParent => "ZELO-020",
            Self::LowContrast => "ZELO-021",
            Self::TextOverflow => "ZELO-022",
            Self::SpawnFailed => "ZELO-023",
        }
    }

    /// Short actionable guidance for the mistake.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::DuplicateSiblingKey => {
                "duplicate sibling key: keys must be unique under one parent; \
                 later occurrences were re-keyed positionally (identity stable) — \
                 give each dynamic row a distinct .key(..)"
            }
            Self::ViewMutation => {
                "cannot mutate the UI arena during paint or view(): build and \
                 mutate the tree in App::view planning / input handlers \
                 (InputMutation/LayoutFlush), never in PaintReadOnly"
            }
            Self::InvalidPhaseTransition => {
                "invalid frame-phase transition: phases advance \
                 InputMutation -> LayoutFlush -> PaintReadOnly -> InputMutation"
            }
            Self::CycleOrDepthLimit => {
                "tree attach refused: it would form a cycle or exceed the \
                 arena depth cap; check the parent/child wiring"
            }
            Self::MissingFeature => {
                "this operation is unavailable in the current build or \
                 platform backend; enable the documented feature or use \
                 the headless/web fallback (see docs/PLATFORMS.md)"
            }
            Self::WrongFieldKey => {
                "text was routed to a field that does not own focus: call \
                 cx.edit_field(&mut self.field, &event) so the focused \
                 field's instance id decides, or match cx.focused_key() \
                 against the field's .key(..) — never route by label"
            }
            Self::BadScaleFactor => {
                "scale factor must be finite and positive; sub-1.0 scales \
                 are clamped to 1.0 by the harness, zero/NaN is rejected"
            }
            Self::MissingGpuAdapter => {
                "no GPU adapter was found; run_gpu falls back to the CPU \
                 renderer at startup (no auto-switching later)"
            }
            Self::InvalidManifest => {
                "manifest document failed schema-v1 validation; regenerate \
                 it with `zelo manifest` (see docs/MANIFEST.md)"
            }
            Self::LayoutFailed => {
                "layout failed this frame; bounds are stale and the next \
                 frame recomputes instead of trusting them"
            }
            Self::RenderFailed => {
                "rendering failed this frame; the surface was not marked \
                 valid and the frame retries on the next redraw"
            }
            Self::ViewDepthTruncated => {
                "view depth exceeds MAX_EL_DEPTH (512); deepest content \
                 was truncated — flatten the view tree"
            }
            Self::WindowCreateFailed => {
                "the native window could not be created; check the display \
                 server / desktop session (see docs/PLATFORMS.md)"
            }
            Self::RuntimeNotice => {
                "a runtime condition was reported; read the diagnostic \
                 message — it names the queue or pipeline that dropped work"
            }
            Self::ActionMessageConflict => {
                "a control declared both .action(..) and .on_press(..): the \
                 element message is delivered and the typed action is ignored \
                 — keep exactly one of the two on a control"
            }
            Self::PositionalIdentityShift => {
                "an unkeyed dynamic list changed size around the focused or \
                 live control, so identity shifted by slot: focus/state now \
                 belongs to a different row — give dynamic rows a stable \
                 .key(..) (debug builds only)"
            }
            Self::ZeroSizedVisible => {
                "give the node a size (.w(..)/.h(..) or layout) or hide it \
                 (.visible(false))"
            }
            Self::OffscreenFocus => {
                "scroll or resize so the focused control stays in the viewport; \
                 check focus is not restored to an offscreen row"
            }
            Self::OverlappingInteractiveTargets => {
                "separate the two controls (layout gap or stack) so their \
                 bounds no longer overlap"
            }
            Self::ClippedByParent => {
                "give the parent .overflow(Overflow::Scroll) or reduce the \
                 child's .w(..)"
            }
            Self::LowContrast => {
                "darken or lighten the text or its background until the \
                 contrast ratio meets the requirement (check the theme tokens)"
            }
            Self::TextOverflow => {
                "shorten the text, widen the node, or clip it deliberately \
                 (.overflow(Overflow::Hidden))"
            }
            Self::SpawnFailed => {
                "a background task could not be started: check thread limits \
                 and retry, or fall back to a tagged timer/worker message"
            }
        }
    }

    /// Code for a [`PhaseError`] from the core arena.
    #[must_use]
    pub const fn from_phase_error(error: &PhaseError) -> Self {
        match error {
            PhaseError::MutationDuringPaint => Self::ViewMutation,
            PhaseError::InvalidPhaseTransition { .. } => Self::InvalidPhaseTransition,
            PhaseError::CycleOrDepthLimit => Self::CycleOrDepthLimit,
        }
    }

    /// Code for a [`PlatformError`] from the windowing backend.
    #[must_use]
    pub const fn from_platform_error(error: &PlatformError) -> Self {
        match error {
            PlatformError::WindowCreateFailed(_) => Self::WindowCreateFailed,
            PlatformError::PresentFailed(_) => Self::RenderFailed,
            PlatformError::ClipboardUnavailable(_)
            | PlatformError::DialogUnavailable(_)
            | PlatformError::Unsupported(_) => Self::MissingFeature,
        }
    }

    /// Code for the stuck-focus routing mistake: `focused` is the
    /// key `Cx::focused_key()` reported, `expected` the field the
    /// event was routed to. `Some` only on a mismatch.
    #[must_use]
    pub fn wrong_field_key(focused: Option<&NodeKey>, expected: &NodeKey) -> Option<Self> {
        match focused {
            Some(key) if key == expected => None,
            _ => Some(Self::WrongFieldKey),
        }
    }

    /// Code for a GPU adapter probe: `Some` ([`Self::MissingGpuAdapter`])
    /// when no adapter is available, `None` when one was found.
    #[must_use]
    pub const fn from_gpu_probe(adapter_available: bool) -> Option<Self> {
        if adapter_available {
            None
        } else {
            Some(Self::MissingGpuAdapter)
        }
    }

    /// Classifies a `Runtime::last_error` message. The runtime keeps
    /// its historical message strings; codes are derived from the
    /// prefixes those messages already carry, so adding codes never
    /// changes observable error text.
    #[must_use]
    pub fn from_runtime_message(message: &str) -> Option<Self> {
        if message.contains("duplicate sibling key") {
            Some(Self::DuplicateSiblingKey)
        } else if message.contains("mutated the arena") || message.contains("during PaintReadOnly")
        {
            Some(Self::ViewMutation)
        } else if message.contains("MAX_EL_DEPTH") {
            Some(Self::ViewDepthTruncated)
        } else if message.contains("invalid frame phase transition") {
            Some(Self::InvalidPhaseTransition)
        } else if message.starts_with("layout:") {
            Some(Self::LayoutFailed)
        } else if message.starts_with("render:") {
            Some(Self::RenderFailed)
        } else if message.contains("action and on_press") {
            Some(Self::ActionMessageConflict)
        } else if message.contains("positional identity shift") {
            Some(Self::PositionalIdentityShift)
        } else if message.contains("surface clamped") {
            Some(Self::MissingFeature)
        } else {
            None
        }
    }
}

#[cfg(feature = "harness")]
impl ErrorCode {
    /// Code for a harness driver error (the scale-factor path is the
    /// load-bearing mapping; other harness errors keep their text).
    #[must_use]
    pub const fn from_harness_error(error: &zelo_harness::HarnessError) -> Option<Self> {
        match error {
            zelo_harness::HarnessError::InvalidScale { .. } => Some(Self::BadScaleFactor),
            _ => None,
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}
