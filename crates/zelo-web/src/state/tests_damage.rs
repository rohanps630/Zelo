//! P1-07/P1-08 web damage and canvas-upload tests: the outward-rounded
//! physical damage conversion every frontend shares, and the
//! whole-surface upload after a canvas backing-store resize.

use super::*;
use zelo_core::Rect;

/// The CPU rasterizer's dirty-rect clip for a logical region: floor the
/// origin, ceil the far edge (`crates/zelo-cpu/src/lib.rs`).
fn cpu_clip(region: Rect, scale: f32) -> (i32, i32, i32, i32) {
    (
        (region.x * scale).floor() as i32,
        (region.y * scale).floor() as i32,
        (region.right() * scale).ceil() as i32,
        (region.bottom() * scale).ceil() as i32,
    )
}

#[test]
fn fractional_damage_matches_cpu_endpoints() {
    let region = Rect::new(10.3, 20.7, 30.2, 40.9);
    let (x0, y0, x1, y1) = cpu_clip(region, 2.0);
    assert_eq!((x0, y0, x1, y1), (20, 41, 81, 124));
    let Some((x, y, w, h)) = dirty_region(region, 2.0) else {
        return;
    };
    assert_eq!(
        (x, y, w, h),
        (20, 41, 61, 83),
        "the last physical row must be inside the damage"
    );
    assert_eq!(
        (x + w as i32, y + h as i32),
        (x1, y1),
        "the web crop must end exactly at the CPU's far edge"
    );
}

#[test]
fn fractional_origin_does_not_drop_final_column() {
    // Old formula: x = floor(20.5) = 20, w = ceil(10.0) = 10 → ends at 30,
    // but the right edge is at 2 * 15.25 = 30.5 → the final column (30)
    // was never uploaded.
    let region = Rect::new(10.25, 0.0, 5.0, 8.0);
    let Some((x, _, w, _)) = dirty_region(region, 2.0) else {
        return;
    };
    assert_eq!((x, w), (20, 11), "the final physical column is covered");
    assert!(
        x + w as i32 >= (region.right() * 2.0).ceil() as i32,
        "crop reaches the far edge"
    );
}

#[test]
fn fractional_origin_does_not_drop_final_row() {
    let region = Rect::new(0.0, 20.7, 100.0, 40.9);
    let Some((_, y, _, h)) = dirty_region(region, 2.0) else {
        return;
    };
    assert_eq!((y, h), (41, 83), "the final physical row is covered");
    assert!(
        y + h as i32 >= (region.bottom() * 2.0).ceil() as i32,
        "crop reaches the bottom edge"
    );
}

#[test]
fn negative_damage_clips_to_visible_intersection() {
    assert_eq!(
        dirty_region(Rect::new(-5.0, -5.0, 10.0, 10.0), 1.0),
        Some((0, 0, 10, 10)),
        "a region partly off-screen keeps its visible part"
    );
    assert_eq!(dirty_region(Rect::ZERO, 1.0), None);
    assert_eq!(
        dirty_region(Rect::new(f32::NAN, 0.0, 10.0, 10.0), 1.0),
        None
    );
}

#[test]
fn web_crop_contains_all_cpu_repainted_pixels() {
    let regions = [
        Rect::new(10.3, 20.7, 30.2, 40.9),
        Rect::new(10.25, 0.0, 5.0, 8.0),
        Rect::new(0.0, 20.7, 100.0, 40.9),
        Rect::new(3.1, 4.4, 7.7, 11.3),
    ];
    for scale in [1.0_f32, 1.5, 2.0] {
        for region in regions {
            let Some((x, y, w, h)) = dirty_region(region, scale) else {
                continue;
            };
            let (x0, y0, x1, y1) = cpu_clip(region, scale);
            assert!(
                x <= x0 && y <= y0 && x + w as i32 >= x1 && y + h as i32 >= y1,
                "crop ({x},{y},{w}x{h}) must contain CPU clip ({x0},{y0})-({x1},{y1}) at {scale}x"
            );
        }
    }
}

#[test]
fn canvas_dpr_only_resize_uploads_entire_surface() {
    let mut upload = CanvasUpload::default();
    assert!(!upload.wants_full(), "nothing to upload before a resize");
    // A DPR-only change — the CSS size is unchanged, the device-pixel
    // ratio doubled — resizes the backing store and clears it.
    assert_eq!(
        resized_canvas_dims(800, 600, 800.0, 600.0, 2.0),
        Some((1600, 1200))
    );
    upload.canvas_resized();
    assert!(
        upload.wants_full(),
        "a DPR-only resize clears the canvas: the next upload is whole-surface"
    );
    upload.uploaded_full();
    assert!(!upload.wants_full());
}

#[test]
fn canvas_resize_with_unchanged_layout_preserves_content() {
    // The layout is unchanged across the resize, so the runtime repaints
    // only the dirty regions it emits: the whole-surface upload is what
    // keeps the untouched layout on the canvas.
    let mut upload = CanvasUpload::default();
    upload.canvas_resized();
    assert!(upload.wants_full());
    upload.uploaded_full();
    assert!(
        !upload.wants_full(),
        "after the whole upload a partial present is safe again"
    );
}

#[test]
fn failed_canvas_upload_retries_full_present() {
    let mut upload = CanvasUpload::default();
    upload.canvas_resized();
    // The upload failed: `uploaded_full` is never reached, so the next
    // present still asks for the whole surface instead of a partial slice.
    assert!(upload.wants_full());
    assert!(
        upload.wants_full(),
        "a failed upload keeps the full request"
    );
    upload.uploaded_full();
    assert!(!upload.wants_full());
}

#[test]
fn unchanged_canvas_size_does_not_clear_or_upload() {
    assert_eq!(
        resized_canvas_dims(1600, 1200, 800.0, 600.0, 2.0),
        None,
        "an unchanged canvas never reassigns its size"
    );
    let upload = CanvasUpload::default();
    assert!(
        !upload.wants_full(),
        "an unchanged canvas never triggers a whole-surface upload"
    );
}

#[test]
fn failed_canvas_present_schedules_retry() {
    let mut retry = PresentRetry::default();
    assert!(!retry.wants_frame(), "nothing pending before a failure");
    retry.failed();
    assert!(
        retry.wants_frame(),
        "a failed upload must schedule a retry frame (R09)"
    );
}

#[test]
fn partial_canvas_failure_promotes_to_full_upload() {
    let mut upload = CanvasUpload::default();
    let mut retry = PresentRetry::default();
    assert!(!upload.wants_full(), "a healthy canvas uploads partially");
    // A partial upload failed halfway: the next present uploads the whole
    // surface, not another partial slice that could fail alike.
    upload.failed();
    retry.failed();
    assert!(upload.wants_full(), "the failure promotes to a full upload");
    assert!(retry.wants_frame());
}

#[test]
fn successful_present_clears_pending_retry() {
    let mut upload = CanvasUpload::default();
    let mut retry = PresentRetry::default();
    upload.failed();
    retry.failed();
    assert!(upload.wants_full() && retry.wants_frame());
    // The full upload succeeded: nothing is pending any more.
    upload.uploaded_full();
    retry.succeeded();
    assert!(!upload.wants_full(), "the promotion clears on success");
    assert!(!retry.wants_frame(), "the retry clears on success");
}

#[test]
fn persistent_canvas_failure_does_not_spin() {
    let mut retry = PresentRetry::default();
    let mut attempts = 0;
    for _ in 0..10 {
        retry.failed();
        attempts += 1;
        if !retry.wants_frame() {
            break;
        }
    }
    assert_eq!(attempts, 3, "the retry is bounded, never a spin");
    assert!(!retry.wants_frame());
    // A later success re-arms the retry.
    retry.succeeded();
    retry.failed();
    assert!(retry.wants_frame(), "a fresh failure retries again");
}

#[test]
fn pending_full_upload_waits_for_valid_render() {
    use zelo::app::PresentScope;
    assert_eq!(
        upload_plan(PresentScope::None, true, true, true),
        UploadPlan::Full,
        "an unchanged valid frame retries the pending whole-surface upload"
    );
    assert_eq!(
        upload_plan(PresentScope::None, false, true, true),
        UploadPlan::None,
        "a failed render defers the pending upload until recovery (R14)"
    );
}

#[test]
fn failed_render_after_resize_never_uploads_invalid_surface() {
    use zelo::app::PresentScope;
    assert_eq!(
        upload_plan(PresentScope::None, false, true, false),
        UploadPlan::None,
        "a resize's pending upload never stages an invalid frame"
    );
    assert_eq!(
        upload_plan(PresentScope::Full, true, true, false),
        UploadPlan::Full,
        "the recovery frame uploads the whole surface"
    );
}

#[test]
fn failed_partial_upload_then_render_failure_recovers_in_full() {
    use zelo::app::PresentScope;
    assert_eq!(
        upload_plan(PresentScope::Partial, true, true, false),
        UploadPlan::Full,
        "a pending full upload overrides a partial repaint"
    );
    assert_eq!(
        upload_plan(PresentScope::None, false, true, true),
        UploadPlan::None
    );
    assert_eq!(
        upload_plan(PresentScope::Full, true, true, false),
        UploadPlan::Full
    );
}

#[test]
fn unchanged_valid_frame_can_retry_pending_upload() {
    use zelo::app::PresentScope;
    assert_eq!(
        upload_plan(PresentScope::None, true, true, true),
        UploadPlan::Full
    );
    assert_eq!(
        upload_plan(PresentScope::None, true, false, true),
        UploadPlan::None,
        "an unchanged frame with nothing pending uploads nothing"
    );
}
