//! Pointer gestures on the harness driver: click and cancel (P0-02).
//!
//! Pure-move extraction from `driver.rs` for the LOC ratchet.

use super::{Agent, HarnessTarget};
use crate::HarnessError;
use zelo_core::{Point, PointerButton};

impl<T: HarnessTarget> Agent<T> {
    /// Points at `position`, presses, releases, and settles the frames.
    pub fn click_at(&mut self, position: Point) -> Result<(), HarnessError> {
        self.target.pointer_move(position);
        self.target.pointer_down(position);
        self.target.pointer_up(position);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Clicks `position` with an explicit pointer `button` (down + up).
    pub fn click_at_with(
        &mut self,
        button: PointerButton,
        position: Point,
    ) -> Result<(), HarnessError> {
        self.target.pointer_move(position);
        self.target.pointer_down_button(button, position);
        self.target.pointer_up_button(button, position);
        self.wait_until_quiescent(8)?;
        Ok(())
    }

    /// Cancels the pointer gesture at `position` (P0-02): the press is
    /// released on the target without activating the control under it,
    /// then the frames settle.
    pub fn cancel_pointer(&mut self, position: Point) -> Result<(), HarnessError> {
        self.target.pointer_cancel(position);
        self.wait_until_quiescent(8)?;
        Ok(())
    }
}
