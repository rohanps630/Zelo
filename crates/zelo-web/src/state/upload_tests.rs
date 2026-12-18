//! A08: skipped or deferred presents are not confirmed as physical frames.

use super::*;

#[test]
fn failed_first_web_frame_does_not_mark_ever_presented() {
    use zelo::app::PresentScope;
    // A failed first frame has no valid surface: the plan uploads nothing.
    let plan = upload_plan(PresentScope::None, false, false, true);
    assert_eq!(plan, UploadPlan::None);
    assert!(!plan.uploads(), "a failed frame uploads nothing");
    // The frame loop confirms presentation only for an uploaded status.
    assert!(
        !PresentStatus::Skipped.confirms_frame(),
        "a skipped plan must not mark the frame presented"
    );
    assert!(
        PresentStatus::Uploaded.confirms_frame(),
        "a successful upload confirms presentation"
    );
}

#[test]
fn uploaded_plans_report_uploads() {
    assert!(UploadPlan::Full.uploads());
    assert!(UploadPlan::Partial.uploads());
}

#[test]
fn fully_offscreen_crop_does_not_confirm_presentation() {
    use crate::presenter::clipped_crop;
    for crop in [
        (100, 0, 1, 1),
        (0, 80, 100, 80),
        (-10, -5, 10, 5),
        (0, 0, 0, 1),
    ] {
        assert_eq!(clipped_crop(crop, 100, 80), None);
    }
    assert_eq!(clipped_crop((-1, 79, 3, 3), 100, 80), Some((0, 79, 2, 1)));
}

#[test]
fn skipped_upload_preserves_pending_recovery() {
    let mut retry = PresentRetry::default();
    retry.failed();
    assert!(!retry.completed(PresentStatus::Skipped));
    assert!(retry.wants_frame());
    assert!(retry.completed(PresentStatus::Uploaded));
    assert!(!retry.wants_frame());
}

#[test]
fn mixed_empty_and_valid_crops_confirm_once() {
    let mut status = PresentStatus::Skipped;
    status.include(PresentStatus::Skipped);
    assert!(!status.confirms_frame());
    status.include(PresentStatus::Uploaded);
    status.include(PresentStatus::Skipped);
    assert!(status.confirms_frame());
}
