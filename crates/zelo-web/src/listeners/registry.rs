//! Listener registry core (T36): target-kind bookkeeping that
//! compiles and tests natively, extracted from `listeners.rs` for
//! the per-file LOC ratchet (pure move).

/// One registered listener (target label + event kind).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListenerRecord {
    pub target: String,
    pub kind: String,
}

/// Records registered listeners; `remove_all` empties the registry and
/// reports how many records were dropped (the wasm side removes each
/// real DOM listener as its record clears).
#[derive(Debug, Default)]
pub(crate) struct ListenerRegistry {
    records: Vec<ListenerRecord>,
}

impl ListenerRegistry {
    pub(crate) fn register(&mut self, target: &str, kind: &str) {
        self.records.push(ListenerRecord {
            target: target.to_owned(),
            kind: kind.to_owned(),
        });
    }

    /// Drops every record, returning the count removed.
    pub(crate) fn remove_all(&mut self) -> usize {
        let count = self.records.len();
        self.records.clear();
        count
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.records.len()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn records(&self) -> &[ListenerRecord] {
        &self.records
    }
}

/// Whether a DOM event target belongs to this mount: the canvas itself
/// or a descendant of it (T36a). Pure so the decision is testable
/// without a browser; the wasm side feeds it real `contains()` results.
#[must_use]
pub(crate) const fn event_target_belongs(is_canvas: bool, is_descendant: bool) -> bool {
    is_canvas || is_descendant
}
