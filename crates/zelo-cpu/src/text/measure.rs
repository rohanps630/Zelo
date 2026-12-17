//! [`EngineMeasure`]: the layout-side [`TextMeasure`] adapter over [`TextEngine`].

use super::{MeasureStyle, TextEngine};
use zelo_core::{
    FontFamily as TextFamily, FontStyle, FontWeight, Size, TextMeasure, TextOverflow, TextSpan,
};

/// Adapts a [`TextEngine`] plus a device-pixel ratio to [`TextMeasure`].
///
/// Layout calls this so `taffy` reserves exactly the space Parley will paint into.
#[derive(Debug)]
pub struct EngineMeasure<'a> {
    engine: &'a mut TextEngine,
    dpr: f32,
}

impl<'a> EngineMeasure<'a> {
    #[must_use]
    pub fn new(engine: &'a mut TextEngine, dpr: f32) -> Self {
        Self { engine, dpr }
    }
}

impl TextMeasure for EngineMeasure<'_> {
    fn measure_text(&mut self, text: &str, font_size: f32, max_width: Option<f32>) -> Size {
        self.engine
            .measure_text(text, font_size, max_width, self.dpr)
    }

    fn measure_text_styled(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        max_width: Option<f32>,
    ) -> Size {
        self.engine
            .measure_text_styled(text, font_size, weight, max_width, self.dpr)
    }

    fn measure_text_family(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: TextFamily,
        max_width: Option<f32>,
    ) -> Size {
        self.engine
            .measure_text_family(text, font_size, weight, family, max_width, self.dpr)
    }

    fn measure_text_spanned(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: TextFamily,
        spans: &[TextSpan],
        max_width: Option<f32>,
    ) -> Size {
        self.engine.measure_text_spanned(
            text,
            font_size,
            max_width,
            self.dpr,
            MeasureStyle {
                weight,
                family,
                font_style: FontStyle::Normal,
                tabular_nums: false,
                spans,
                line_height: None,
                letter_spacing: None,
                text_overflow: None,
            },
        )
    }

    fn measure_text_full(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
        spec: zelo_core::MeasureSpec<'_>,
    ) -> Size {
        self.engine.measure_text_spanned(
            text,
            font_size,
            max_width,
            self.dpr,
            MeasureStyle {
                weight: spec.weight,
                family: spec.family,
                font_style: spec.font_style,
                tabular_nums: spec.tabular_nums,
                spans: spec.spans,
                line_height: spec.style.line_height,
                letter_spacing: spec.style.letter_spacing,
                text_overflow: spec.style.overflow,
            },
        )
    }
}

impl TextEngine {
    /// Letter spacing for one type-scale step: headings tighten, captions open.
    #[must_use]
    pub fn tracking(font_size: f32) -> f32 {
        if font_size >= 20.0 {
            -0.02 * font_size
        } else if font_size >= 16.0 {
            -0.012 * font_size
        } else if font_size > 12.0 {
            0.0
        } else {
            0.15
        }
    }

    /// Line-height multiple for one type-scale step, uniform across families.
    #[must_use]
    pub fn line_height(font_size: f32) -> f32 {
        if font_size >= 20.0 {
            1.22
        } else if font_size <= 12.0 {
            1.4
        } else {
            1.34
        }
    }
    /// Shapes `text` and returns its logical-pixel extent when wrapped at `max_width`.
    ///
    /// This is the measurement used by `zelo-core` layout, so the line breaks
    /// layout reserves space for are exactly the lines painted below.
    #[must_use]
    pub fn measure_text(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
        dpr: f32,
    ) -> Size {
        self.measure_text_styled(text, font_size, FontWeight::Regular, max_width, dpr)
    }

    /// Shapes `text` at `weight` and returns its extent wrapped at `max_width`.
    ///
    /// Heavier faces set wider, so layout reserves exactly the space the bold
    /// run will paint into instead of clipping it.
    #[must_use]
    pub fn measure_text_styled(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        max_width: Option<f32>,
        dpr: f32,
    ) -> Size {
        self.measure_text_family(text, font_size, weight, TextFamily::Sans, max_width, dpr)
    }

    /// Shapes `text` at `weight` in `family` and returns its extent.
    #[must_use]
    pub fn measure_text_family(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: TextFamily,
        max_width: Option<f32>,
        dpr: f32,
    ) -> Size {
        self.measure_text_spanned(
            text,
            font_size,
            max_width,
            dpr,
            MeasureStyle {
                weight,
                family,
                font_style: FontStyle::Normal,
                tabular_nums: false,
                spans: &[],
                line_height: None,
                letter_spacing: None,
                text_overflow: None,
            },
        )
    }

    /// Shapes `text` with inline spans applied exactly as paint applies
    /// them, and returns its extent.
    #[must_use]
    pub fn measure_text_spanned(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
        dpr: f32,
        style: MeasureStyle<'_>,
    ) -> Size {
        if text.is_empty() {
            return Size::ZERO;
        }
        let scale = dpr.max(1.0);
        // Ellipsis (T33c): measure the truncated candidate directly so
        // layout reserves exactly what paint will draw.
        if style.text_overflow == Some(TextOverflow::Ellipsis)
            && let Some(max) = max_width
            && max > 0.0
        {
            let full = self.build_layout(
                text,
                font_size,
                style.weight,
                style.family,
                style.font_style,
                style.tabular_nums,
                scale,
                None,
                style.spans,
                style.line_height,
                style.letter_spacing,
            );
            if (full.width() / scale) > max {
                let boundaries = Self::grapheme_boundaries(text);
                let candidate = self.ellipsize_candidate(
                    text,
                    font_size,
                    style.weight,
                    style.family,
                    style.font_style,
                    style.tabular_nums,
                    scale,
                    max * scale,
                    style.spans,
                    style.line_height,
                    style.letter_spacing,
                    &boundaries,
                );
                let layout = self.build_layout(
                    &candidate,
                    font_size,
                    style.weight,
                    style.family,
                    style.font_style,
                    style.tabular_nums,
                    scale,
                    Some(max),
                    style.spans,
                    style.line_height,
                    style.letter_spacing,
                );
                return Size::new(layout.width() / scale, layout.height() / scale);
            }
            return Size::new(full.width() / scale, full.height() / scale);
        }
        let layout = self.build_layout(
            text,
            font_size,
            style.weight,
            style.family,
            style.font_style,
            style.tabular_nums,
            scale,
            max_width,
            style.spans,
            style.line_height,
            style.letter_spacing,
        );
        Size::new(layout.width() / scale, layout.height() / scale)
    }
}
