//! Multiline vertical scrolling (T29a): `scroll_y` state, caret-follow,
//! and wheel delta application. Line geometry here is logical (lines ×
//! line-height); wrapped-line geometry belongs to the shaping engine
//! (T35b) and replaces the line count when it lands.

use super::TextEdit;

impl TextEdit {
    /// Current vertical shift of a multiline field, in logical pixels.
    #[must_use]
    pub fn scroll_y(&self) -> f32 {
        self.scroll_y
    }

    /// Viewport height used for caret-follow and wheel clamping.
    #[must_use]
    pub fn viewport_height(&self) -> f32 {
        self.view_height
    }

    /// Sets the viewport height (the well height the caller paints).
    pub fn set_viewport_height(&mut self, height: f32) {
        if height.is_finite() && height > 0.0 {
            self.view_height = height;
        }
        self.clamp_scroll_y();
    }

    fn line_height(&self) -> f32 {
        self.font_size * 1.32
    }

    fn content_height(&self) -> f32 {
        let lines = self.text.matches('\n').count() + 1;
        lines as f32 * self.line_height()
    }

    fn clamp_scroll_y(&mut self) {
        let max = (self.content_height() - self.view_height).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max);
    }

    /// Scrolls by `delta_y` logical pixels (positive scrolls content up,
    /// revealing lower lines), clamped to the content extent.
    pub fn scroll_by(&mut self, delta_y: f32) {
        if !delta_y.is_finite() {
            return;
        }
        self.scroll_y += delta_y;
        self.clamp_scroll_y();
    }

    /// Adjusts `scroll_y` the minimum amount that keeps the caret line
    /// inside the viewport. Called by `scroll_caret_into_view` for
    /// multiline fields and directly by hosts that know their height.
    pub fn scroll_caret_into_view_h(&mut self, height: f32) {
        self.set_viewport_height(height);
        if !self.multiline {
            return;
        }
        let cursor = self.cursor.min(self.text.len());
        let line = self.text[..cursor].matches('\n').count() as f32;
        let caret_top = line * self.line_height();
        let caret_bottom = caret_top + self.line_height();
        if caret_bottom > self.scroll_y + self.view_height {
            self.scroll_y = caret_bottom - self.view_height;
        } else if caret_top < self.scroll_y {
            self.scroll_y = caret_top;
        }
        self.clamp_scroll_y();
    }
    /// Approximate horizontal caret position in logical pixels.
    ///
    /// The exact advance needs a shaping engine, which views do not own; the
    /// 0.55em approximation is only used to decide whether to shift the well.
    #[must_use]
    pub fn caret_offset_x(&self) -> f32 {
        let caret = self.cursor.min(self.text.len());
        let chars = self
            .text
            .char_indices()
            .take_while(|(index, _)| *index < caret)
            .count();
        chars as f32 * self.font_size * 0.55
    }

    /// Current horizontal shift of a single-line field, in logical pixels.
    #[must_use]
    pub fn scroll_x(&self) -> f32 {
        self.scroll_x
    }

    /// Horizontal caret position measured with a real shaping measure
    /// (`prefix_width` maps the text before the caret to logical pixels).
    /// The `chars * 0.55em` approximation scrolls wide (CJK) or narrow
    /// text wrong; engine-backed callers supply the measured prefix (T27d).
    #[must_use]
    pub fn caret_offset_x_with(&self, prefix_width: &mut dyn FnMut(&str) -> f32) -> f32 {
        let caret = self.cursor.min(self.text.len());
        prefix_width(&self.text[..caret])
    }

    /// Shifts a single-line field just enough to keep the caret visible.
    ///
    /// Multiline fields wrap, so they never scroll horizontally.
    pub fn scroll_caret_into_view(&mut self, content_width: f32) {
        if self.multiline {
            let height = self.view_height;
            self.scroll_caret_into_view_h(height);
            return;
        }
        let font_size = self.font_size;
        self.scroll_caret_into_view_with(content_width, &mut |prefix: &str| {
            prefix.chars().count() as f32 * font_size * 0.55
        });
    }

    /// [`Self::scroll_caret_into_view`] with a measured caret position.
    pub fn scroll_caret_into_view_with(
        &mut self,
        content_width: f32,
        prefix_width: &mut dyn FnMut(&str) -> f32,
    ) {
        if self.multiline || !content_width.is_finite() || content_width <= 0.0 {
            return;
        }
        let caret = self.caret_offset_x_with(prefix_width);
        if caret > self.scroll_x + content_width {
            self.scroll_x = caret - content_width;
        } else if caret < self.scroll_x {
            self.scroll_x = caret;
        }
        self.scroll_x = self.scroll_x.max(0.0);
    }
}
