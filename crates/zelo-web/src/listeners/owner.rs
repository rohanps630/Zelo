//! Web pointer ownership (F13): a pointer that pressed owns the
//! interaction until it releases or is cancelled. Movement, release or
//! cancellation from any other pointer is ignored, so a second touch
//! cannot overwrite the pressed state or cancel the primary drag.

/// Tracks the pointer ID that started the active gesture.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointerOwnership {
    active: Option<i32>,
}

impl PointerOwnership {
    /// Claims ownership for `id`; returns `false` while another pointer
    /// already owns the gesture.
    pub(crate) fn down(&mut self, id: i32) -> bool {
        if self.active.is_some() {
            return false;
        }
        self.active = Some(id);
        true
    }

    /// True when `id` may drive movement (owner or no active gesture).
    pub(crate) fn moved(&self, id: i32) -> bool {
        self.active.is_none_or(|owner| owner == id)
    }

    /// Releases ownership for `id`; false for a non-owner.
    pub(crate) fn release(&mut self, id: i32) -> bool {
        if self.active == Some(id) {
            self.active = None;
            true
        } else {
            false
        }
    }

    /// Cancels ownership for `id`; false for a non-owner, so a secondary
    /// pointer's cancellation never terminates the primary drag.
    pub(crate) fn cancel(&mut self, id: i32) -> bool {
        self.release(id)
    }

    /// Clears ownership when effective focus is lost (V06); returns the
    /// owner whose gesture must be cancelled.
    pub(crate) fn focus_lost(&mut self) -> Option<i32> {
        self.active.take()
    }

    /// Clears ownership when the owner's pointer capture is lost (V06).
    pub(crate) fn capture_lost(&mut self, id: i32) -> bool {
        self.release(id)
    }

    /// The active owner, if any.
    pub(crate) fn active(&self) -> Option<i32> {
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_pointer_cancel_preserves_primary_drag() {
        let mut owner = PointerOwnership::default();
        assert!(owner.down(1), "primary pointer claims the gesture");
        assert!(!owner.down(2), "a secondary pointer cannot overwrite it");
        assert!(owner.moved(1));
        assert!(!owner.moved(2), "secondary movement is ignored");
        assert!(!owner.cancel(2), "secondary cancel is ignored");
        assert_eq!(owner.active(), Some(1), "primary drag stays active");
        assert!(!owner.release(2), "secondary release is ignored");
        assert!(owner.release(1), "primary release ends the gesture");
        assert_eq!(owner.active(), None);
        assert!(owner.down(2), "ownership is free again");
    }

    #[test]
    fn window_blur_releases_pointer_ownership() {
        let mut owner = PointerOwnership::default();
        assert!(owner.down(7), "press claims ownership");
        assert_eq!(
            owner.focus_lost(),
            Some(7),
            "focus loss returns the active owner for cancellation"
        );
        assert_eq!(owner.active(), None, "focus loss always clears ownership");
        assert!(owner.down(8), "a later drag can claim ownership");
    }

    #[test]
    fn lost_pointer_capture_allows_next_drag() {
        let mut owner = PointerOwnership::default();
        assert!(owner.down(3));
        assert!(owner.capture_lost(3), "owner capture loss clears ownership");
        assert_eq!(owner.active(), None);
        assert!(!owner.release(3), "the stale release is ignored");
        assert!(owner.down(4), "the next drag is accepted");
    }
}
