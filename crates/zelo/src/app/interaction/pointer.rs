//! Pointer-gesture transitions (P0-02): cancelled gestures release the
//! press without activating. Pure-move extraction from `interaction.rs`
//! for the LOC ratchet.

use zelo_core::{Arena, Point};

use super::{Interaction, Target, same_control};

impl Interaction {
    /// Folds a cancelled gesture in: the press and its capture release
    /// without activating the control, hover follows the pointer like a
    /// move, and the click sequence ends so the next press starts a
    /// fresh single click. Returns `true` when the hover or press
    /// snapshot changed.
    pub(super) fn cancel(&mut self, arena: &Arena, position: Point) -> bool {
        let hovered = Target::at(arena, position);
        let mut changed = !same_control(hovered.as_ref(), self.hovered.as_ref());
        self.hovered = hovered;
        let pressed = self.pressed.take().is_some();
        let button = self.pressed_button.take().is_some();
        if pressed || button {
            self.clicks = 0;
            self.last_press = None;
        }
        changed |= pressed || button;
        changed
    }

    /// Drops hover, press, and the click sequence (P1-09): a replaced
    /// root leaves nothing of the old identity pressed or hovered.
    pub(crate) fn clear(&mut self) {
        self.hovered = None;
        self.pressed = None;
        self.pressed_button = None;
        self.clicks = 0;
        self.last_press = None;
    }
}
