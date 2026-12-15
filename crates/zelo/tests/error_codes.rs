//! Structured error codes (Phase 10, A2): every `ZELO-NNN` row in
//! `docs/ERRORS.md` is pinned here — code strings never renumber,
//! classifiers map the real error types, and a live runtime frame
//! with a duplicate sibling key surfaces ZELO-001 via
//! `Runtime::last_error_code`.

use zelo::app::{App, AppEvent, Cx, ErrorCode, Runtime, Update};
use zelo::core::{FramePhase, NodeKey, PhaseError};
use zelo::kit::{El, col, text};
use zelo::platform::PlatformError;
use zelo::prelude::Size;

#[test]
fn code_table_is_stable_and_unique() {
    let table = [
        (ErrorCode::DuplicateSiblingKey, "ZELO-001"),
        (ErrorCode::ViewMutation, "ZELO-002"),
        (ErrorCode::InvalidPhaseTransition, "ZELO-003"),
        (ErrorCode::CycleOrDepthLimit, "ZELO-004"),
        (ErrorCode::MissingFeature, "ZELO-005"),
        (ErrorCode::WrongFieldKey, "ZELO-006"),
        (ErrorCode::BadScaleFactor, "ZELO-007"),
        (ErrorCode::MissingGpuAdapter, "ZELO-008"),
        (ErrorCode::InvalidManifest, "ZELO-009"),
        (ErrorCode::LayoutFailed, "ZELO-010"),
        (ErrorCode::RenderFailed, "ZELO-011"),
        (ErrorCode::ViewDepthTruncated, "ZELO-012"),
        (ErrorCode::WindowCreateFailed, "ZELO-013"),
        (ErrorCode::RuntimeNotice, "ZELO-014"),
        (ErrorCode::ActionMessageConflict, "ZELO-015"),
        (ErrorCode::PositionalIdentityShift, "ZELO-016"),
        (ErrorCode::ZeroSizedVisible, "ZELO-017"),
        (ErrorCode::OffscreenFocus, "ZELO-018"),
        (ErrorCode::OverlappingInteractiveTargets, "ZELO-019"),
        (ErrorCode::ClippedByParent, "ZELO-020"),
        (ErrorCode::LowContrast, "ZELO-021"),
        (ErrorCode::TextOverflow, "ZELO-022"),
        (ErrorCode::SpawnFailed, "ZELO-023"),
    ];
    let mut codes: Vec<&str> = table.iter().map(|(_, code)| *code).collect();
    for (variant, code) in table {
        assert_eq!(variant.code(), code);
        assert!(
            !variant.message().is_empty() && variant.message().len() > 20,
            "{} needs actionable guidance",
            variant.code()
        );
        assert!(
            variant.to_string().starts_with(code),
            "Display prints the code first: {variant}"
        );
    }
    codes.sort_unstable();
    let total = codes.len();
    codes.dedup();
    assert_eq!(codes.len(), total, "codes are unique");
}

#[test]
fn phase_errors_classify() {
    assert_eq!(
        ErrorCode::from_phase_error(&PhaseError::MutationDuringPaint),
        ErrorCode::ViewMutation
    );
    assert_eq!(
        ErrorCode::from_phase_error(&PhaseError::InvalidPhaseTransition {
            from: FramePhase::InputMutation,
            to: FramePhase::InputMutation,
        }),
        ErrorCode::InvalidPhaseTransition
    );
    assert_eq!(
        ErrorCode::from_phase_error(&PhaseError::CycleOrDepthLimit),
        ErrorCode::CycleOrDepthLimit
    );
}

#[test]
fn mutation_during_paint_is_rejected_with_its_code() -> Result<(), Box<dyn std::error::Error>> {
    use zelo::core::Arena;
    let mut arena = Arena::new();
    arena.transition_phase(FramePhase::LayoutFlush)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;
    let err = arena.clear_all_dirty();
    assert_eq!(err, Err(PhaseError::MutationDuringPaint));
    assert!(err.is_err(), "paint-phase mutation must be rejected");
    if let Err(error) = err {
        assert_eq!(ErrorCode::from_phase_error(&error).code(), "ZELO-002");
    }
    Ok(())
}

#[test]
fn platform_errors_classify() {
    assert_eq!(
        ErrorCode::from_platform_error(&PlatformError::Unsupported("no native window on web")),
        ErrorCode::MissingFeature
    );
    assert_eq!(
        ErrorCode::from_platform_error(&PlatformError::DialogUnavailable("headless".to_owned())),
        ErrorCode::MissingFeature
    );
    assert_eq!(
        ErrorCode::from_platform_error(&PlatformError::ClipboardUnavailable("x".to_owned())),
        ErrorCode::MissingFeature
    );
    assert_eq!(
        ErrorCode::from_platform_error(&PlatformError::PresentFailed("lost".to_owned())),
        ErrorCode::RenderFailed
    );
    assert_eq!(
        ErrorCode::from_platform_error(&PlatformError::WindowCreateFailed("no display".to_owned())),
        ErrorCode::WindowCreateFailed
    );
}

#[test]
fn wrong_field_key_and_gpu_probe_helpers() {
    let key = NodeKey::path(&["form", "name"]);
    let other = NodeKey::path(&["form", "email"]);
    assert_eq!(ErrorCode::wrong_field_key(Some(&key), &key), None);
    assert_eq!(
        ErrorCode::wrong_field_key(Some(&other), &key),
        Some(ErrorCode::WrongFieldKey)
    );
    assert_eq!(
        ErrorCode::wrong_field_key(None, &key),
        Some(ErrorCode::WrongFieldKey)
    );
    assert_eq!(ErrorCode::from_gpu_probe(true), None);
    assert_eq!(
        ErrorCode::from_gpu_probe(false),
        Some(ErrorCode::MissingGpuAdapter)
    );
    assert_eq!(ErrorCode::MissingGpuAdapter.code(), "ZELO-008");
}

#[test]
fn runtime_messages_classify_without_changing_text() {
    assert_eq!(
        ErrorCode::from_runtime_message("duplicate sibling key X: later occurrences re-keyed"),
        Some(ErrorCode::DuplicateSiblingKey)
    );
    assert_eq!(
        ErrorCode::from_runtime_message(
            "App::view mutated the arena through Cx; view must be pure"
        ),
        Some(ErrorCode::ViewMutation)
    );
    assert_eq!(
        ErrorCode::from_runtime_message(
            "view depth exceeds MAX_EL_DEPTH (512); deepest content was truncated"
        ),
        Some(ErrorCode::ViewDepthTruncated)
    );
    assert_eq!(
        ErrorCode::from_runtime_message("layout: taffy exploded"),
        Some(ErrorCode::LayoutFailed)
    );
    assert_eq!(
        ErrorCode::from_runtime_message("render: device lost"),
        Some(ErrorCode::RenderFailed)
    );
    assert_eq!(ErrorCode::from_runtime_message("something else"), None);
}

struct DuplicateKeys;

impl App for DuplicateKeys {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .children([text("a").key("dup"), text("b").key("dup")])
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn duplicate_sibling_key_frame_reports_its_code() {
    let mut runtime = Runtime::new(DuplicateKeys, Size::new(200.0, 100.0));
    runtime.frame(200, 100);
    let message = runtime.last_error().unwrap_or_default();
    assert!(
        message.contains("duplicate sibling key"),
        "frame must report the duplicate, got {message:?}"
    );
    assert_eq!(
        runtime.last_error_code(),
        Some(ErrorCode::DuplicateSiblingKey)
    );
    assert_eq!(
        runtime.last_error_code().map(|c| c.code()),
        Some("ZELO-001")
    );
}

#[test]
fn invalid_scale_is_rejected_with_its_code() {
    struct Tiny;
    impl App for Tiny {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            text("hi")
        }
        fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
            Update::None
        }
    }
    let runtime = Runtime::new(Tiny, Size::new(200.0, 100.0));
    let err = zelo_harness::Agent::try_new(runtime, 0.0);
    let code = err
        .err()
        .and_then(|e| ErrorCode::from_harness_error(&e))
        .map(|c| c.code());
    assert_eq!(code, Some("ZELO-007"));
    // The classifier also covers the constructed variant directly.
    let direct = zelo_harness::HarnessError::InvalidScale { scale: f32::NAN };
    assert_eq!(
        ErrorCode::from_harness_error(&direct),
        Some(ErrorCode::BadScaleFactor)
    );
}
