//! Verification-scoped diagnostic collection (P1-12).
//!
//! The runtime clears its diagnostic list at the start of every frame, so a
//! report raised in a frame the agent drives internally — the settle frames
//! inside `Agent::resize`, the press frames of Tab travel — is gone by the
//! time that helper returns. [`DiagnosticLog`] keeps one deduplicated entry
//! per problem across every frame the agent runs; `verify_app` reads it
//! (see `verify.rs`).

use zelo_core::{Diagnostic, Severity};

/// Every diagnostic an agent's frames raised, kept across frame resets.
#[derive(Debug, Default)]
pub(crate) struct DiagnosticLog {
    entries: Vec<Diagnostic>,
    enabled: bool,
}

impl DiagnosticLog {
    /// Starts recording: clears anything kept from an earlier run.
    pub(crate) fn begin(&mut self) {
        self.enabled = true;
        self.entries.clear();
    }

    /// Keeps `captured`'s diagnostics and `last_error`, in frame order,
    /// once each. A clean frame adds nothing.
    pub(crate) fn record(&mut self, captured: &[Diagnostic], last_error: Option<&str>) {
        if !self.enabled {
            return;
        }
        for diagnostic in captured {
            self.push(diagnostic.clone());
        }
        if let Some(error) = last_error {
            // The runtime records the same message in its list with a
            // classified code; only an error the list did not carry (a
            // sticky report that predates the list) becomes its own entry.
            if !self.entries.iter().any(|seen| seen.message == error) {
                self.push(
                    Diagnostic::new("runtime.error", error.to_owned())
                        .with_severity(Severity::Error),
                );
            }
        }
    }

    /// Diagnostics kept since [`Self::begin`], oldest first.
    pub(crate) fn entries(&self) -> &[Diagnostic] {
        &self.entries
    }

    fn push(&mut self, diagnostic: Diagnostic) {
        if !self.entries.iter().any(|seen| seen.same_as(&diagnostic)) {
            self.entries.push(diagnostic);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_diagnostics_across_frames_are_kept_once() {
        let mut log = DiagnosticLog::default();
        log.begin();
        let seen = Diagnostic::new("ZELO-001", "duplicate sibling key");
        log.record(std::slice::from_ref(&seen), None);
        log.record(std::slice::from_ref(&seen), None);
        log.record(std::slice::from_ref(&seen), Some("duplicate sibling key"));
        assert_eq!(log.entries().len(), 1, "one problem, one entry");
    }

    #[test]
    fn an_error_only_surfaced_as_last_error_is_kept() {
        let mut log = DiagnosticLog::default();
        log.begin();
        log.record(&[], Some("render: injected"));
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries()[0].code, "runtime.error");
    }
}
