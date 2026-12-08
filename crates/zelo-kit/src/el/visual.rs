//! Rich-visual builders: gradient fills, uploaded paths, and text spans.

use zelo_core::{LinearGradient, PathId, TextSpan};

use crate::El;

impl El {
    /// Fills this element with a linear gradient instead of a flat colour.
    #[must_use]
    pub fn gradient(mut self, gradient: LinearGradient) -> Self {
        self.node.gradient = Some(gradient);
        self
    }

    /// Paints an uploaded vector path from this element's origin.
    #[must_use]
    pub fn path(mut self, path: PathId) -> Self {
        self.node.path = Some(path);
        self
    }

    /// Adds one inline rich-text range styling part of this element's text.
    #[must_use]
    pub fn span(mut self, span: TextSpan) -> Self {
        self.node.text_spans.push(span);
        self
    }
}
