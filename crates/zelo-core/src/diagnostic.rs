//! One structured, source-located diagnostic shared by the runtime, the
//! harness and the CLI.
//!
//! The runtime records these instead of a single string, so a frame that hits
//! several problems reports all of them. Fields are stable:
//!
//! - `code` — `ZELO-NNN` for framework mistakes, or a stable slug for harness
//!   findings (`a11y.missing_name`); codes are never renumbered;
//! - `message` — what happened, in one sentence;
//! - `node` / `node_key` / `node_role` / `node_label` — the element that caused
//!   it, when one is known;
//! - `at` — the app's `file:line:col` where the element was built (debug builds
//!   only, so release binaries carry no `Location`);
//! - `fix` — one actionable line;
//! - `severity` — ranks reports (errors before warnings before info).

use std::fmt;
use std::panic::Location;

use crate::{NodeId, NodeKey, SemanticRole};

/// How serious a [`Diagnostic`] is. Ordered so that sorting a report puts
/// errors first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The frame (or the app) is wrong: a real bug.
    Error,
    /// Likely a mistake, or a condition worth fixing.
    Warning,
    /// Informational: nothing is broken.
    Info,
}

impl Severity {
    /// Lower-case name used in reports (`"error"`, `"warning"`, `"info"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A structured framework diagnostic: what happened, where, and how to fix it.
///
/// Built by the runtime (per-frame notices), by the harness (`verify_app`) and
/// by the CLI (`zelo inspect`). The type lives in `zelo-core` so every layer
/// shares one shape; it has no OS or renderer dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable `ZELO-NNN` code, or a stable slug for a non-runtime finding.
    pub code: &'static str,
    /// One-sentence description of what happened.
    pub message: String,
    /// How serious it is.
    pub severity: Severity,
    /// The element that caused it, when known.
    pub node: Option<NodeId>,
    /// Stable key of that element, when it had one.
    pub node_key: Option<NodeKey>,
    /// Role of that element, when known.
    pub node_role: Option<SemanticRole>,
    /// Accessible label of that element, when it had one.
    pub node_label: Option<String>,
    /// Where the element was constructed (`file:line:col`), debug builds only.
    pub at: Option<&'static Location<'static>>,
    /// One actionable line naming the fix.
    pub fix: Option<String>,
}

impl Diagnostic {
    /// A diagnostic with `code` and `message` and no location yet.
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            severity: Severity::Error,
            node: None,
            node_key: None,
            node_role: None,
            node_label: None,
            at: None,
            fix: None,
        }
    }

    /// Sets the severity.
    #[must_use]
    pub fn with_severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }

    /// Sets the actionable fix line.
    #[must_use]
    pub fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    /// Attaches the element that caused this diagnostic.
    #[must_use]
    pub fn with_node(mut self, node: NodeId) -> Self {
        self.node = Some(node);
        self
    }

    /// Attaches the key of the element that caused this diagnostic.
    #[must_use]
    pub fn with_node_key(mut self, key: NodeKey) -> Self {
        self.node_key = Some(key);
        self
    }

    /// Attaches the role of the element that caused this diagnostic.
    #[must_use]
    pub fn with_node_role(mut self, role: SemanticRole) -> Self {
        self.node_role = Some(role);
        self
    }

    /// Attaches the accessible label of the element that caused this diagnostic.
    #[must_use]
    pub fn with_node_label(mut self, label: impl Into<String>) -> Self {
        self.node_label = Some(label.into());
        self
    }

    /// Attaches the construction site (`file:line:col` in debug builds).
    #[must_use]
    pub fn with_at(mut self, at: Option<&'static Location<'static>>) -> Self {
        self.at = at;
        self
    }

    /// `file:line:col` of the construction site, when known.
    #[must_use]
    pub fn at_text(&self) -> Option<String> {
        self.at
            .map(|at| format!("{}:{}:{}", at.file(), at.line(), at.column()))
    }

    /// `true` when both diagnostics describe the same problem, so a repeating
    /// condition is recorded once (same code, message and node).
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        self.code == other.code && self.message == other.message && self.node == other.node
    }

    /// One-line rendering: `error ZELO-001 at src/view.rs:12:5: … (fix: …)`.
    #[must_use]
    pub fn line(&self) -> String {
        let mut out = String::with_capacity(self.message.len() + 48);
        out.push_str(self.severity.as_str());
        out.push(' ');
        out.push_str(self.code);
        out.push_str(": ");
        out.push_str(&self.message);
        if let Some(at) = self.at_text() {
            out.push_str(" [at ");
            out.push_str(&at);
            out.push(']');
        }
        if let Some(fix) = &self.fix {
            out.push_str(" (fix: ");
            out.push_str(fix);
            out.push(')');
        }
        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.line())
    }
}
