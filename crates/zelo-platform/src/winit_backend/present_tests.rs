use crate::{PlatformApp, PlatformEvent};

struct ExistingApp;

impl PlatformApp for ExistingApp {
    fn on_event(&mut self, _event: PlatformEvent) -> bool {
        false
    }

    fn render(&mut self, _width: u32, _height: u32, _scale: f32) -> &[u8] {
        &[]
    }
}

struct FrameStatus(bool);

impl PlatformApp for FrameStatus {
    fn on_event(&mut self, _event: PlatformEvent) -> bool {
        false
    }

    fn render(&mut self, _width: u32, _height: u32, _scale: f32) -> &[u8] {
        &[]
    }

    fn render_with_status(&mut self, _width: u32, _height: u32, _scale: f32) -> (bool, &[u8]) {
        (self.0, &[])
    }
}

#[test]
fn presentability_hook_keeps_existing_apps_compatible() {
    assert!(ExistingApp.render_with_status(1, 1, 1.0).0);
}

#[test]
fn presentability_hook_can_skip_failed_frames_and_replay_clean_frames() {
    assert!(!FrameStatus(false).render_with_status(1, 1, 1.0).0);
    assert!(FrameStatus(true).render_with_status(1, 1, 1.0).0);
}
