//! Per-control interaction reads (pure-move extraction from
//! `runtime.rs` for the LOC ratchet).

use zelo_core::NodeKey;

/// Interaction reads registered while a view ran, per control.
///
/// Aggregate snapshot reads (`hovered_label()`, …) mark the whole view
/// global; `state_of(label)` / `state_of_key(key)` register only that
/// control. The hover/press/focus fast path then skips the rebuild when
/// the *changed* control was never read — a view may freely mix
/// state-reading controls with declarative ones.
#[derive(Debug, Clone, Default)]
pub(crate) struct InteractionReads {
    /// An aggregate pointer-channel read (`hovered_label()`, `clicks()`, …):
    /// its result depends on the pointer target, so hover/press changes
    /// must rebuild — focus changes on unread controls stay free.
    point: bool,
    /// A focus-following read (`scroll_focused_into_view`): its result
    /// depends on *which* control holds focus, so any focus change must
    /// rebuild — but hover/press changes on unread controls stay free.
    focus: bool,
    labels: Vec<String>,
    keys: Vec<NodeKey>,
}

impl InteractionReads {
    pub(crate) fn mark_point(&mut self) {
        self.point = true;
    }

    pub(crate) fn mark_focus(&mut self) {
        self.focus = true;
    }

    pub(crate) fn mark_label(&mut self, label: &str) {
        if !self.labels.iter().any(|existing| existing == label) {
            self.labels.push(label.to_owned());
        }
    }

    pub(crate) fn mark_key(&mut self, key: NodeKey) {
        if !self.keys.contains(&key) {
            self.keys.push(key);
        }
    }

    /// True when a control identified by key/label was read (or the view
    /// read interaction state wholesale).
    pub(crate) fn covers(&self, key: Option<&NodeKey>, label: Option<&str>) -> bool {
        self.point || self.reads_control(key, label)
    }

    /// Like [`Self::covers`], plus focus-following reads: a focus change
    /// anywhere must rebuild so the follower can scroll the new holder
    /// into view.
    pub(crate) fn covers_focus(&self, key: Option<&NodeKey>, label: Option<&str>) -> bool {
        self.focus || self.reads_control(key, label)
    }

    fn reads_control(&self, key: Option<&NodeKey>, label: Option<&str>) -> bool {
        key.is_some_and(|key| self.keys.contains(key))
            || label.is_some_and(|label| self.labels.iter().any(|read| read == label))
    }
}
