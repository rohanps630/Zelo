//! The one activation path shared by pointer release, `Enter`/`Space`, and
//! assistive-technology clicks.
//!
//! Exactly one reducer runs per activation, in this order:
//!
//! 1. an element message (`El::on_press`) goes to `App::on_message` and rebuilds
//!    once (D2);
//! 2. otherwise a typed action (`El::action`) goes to `App::on_action`;
//! 3. otherwise a keyed node raises [`AppEvent::Activate`].
//!
//! A disabled or invisible node never activates, and an unkeyed control with a
//! message still delivers (the message check happens before the key match).

use zelo_core::NodeId;

use super::Runtime;
use crate::app::{App, AppEvent};
use zelo_cpu::RenderBackend;

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Runs exactly one reducer for an activation of `node`.
    ///
    /// `key`/`label` are the hit-test values the pointer path already resolved;
    /// keyboard and AccessKit pass the node's own key and label.
    pub(super) fn activate_with(
        &mut self,
        node: NodeId,
        key: Option<zelo_core::NodeKey>,
        label: Option<String>,
    ) -> bool {
        let Some(target) = self.arena.get(node) else {
            return false;
        };
        if !target.visible
            || target.disabled
            || !zelo_core::is_effectively_visible(&self.arena, node)
        {
            return false;
        }
        let message = target.message().cloned();
        let action = target.action;
        if let Some(message) = message {
            if action.is_some() {
                // One report per distinct condition: `.action` is ignored for
                // this control because the message carries the payload.
                self.note_once_at(
                    "action and on_press",
                    "action and on_press: a control declared both .action(..) and \
                     .on_press(..); the element message is delivered and the typed action \
                     is ignored — keep exactly one"
                        .to_owned(),
                    Some(node),
                );
            }
            return self.deliver_element_message(message);
        }
        match action {
            Some(action) => {
                let update = self.dispatch_action(action);
                self.apply(update)
            }
            None => {
                let Some(key) = key else {
                    return false;
                };
                let update = self.dispatch(AppEvent::Activate { node, key, label });
                self.apply(update)
            }
        }
    }
}
