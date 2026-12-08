//! Pure-Rust chained styling API, semantic theme tokens, and retained element builders.

use zelo_core::{
    AlignItems, Arena, Color, Edges, FlexDirection, LayoutStyle, Node, NodeId, PhaseError,
    SemanticRole,
};

/// Semantic color and spacing tokens shared across Zelo widgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub radius_md: f32,
}

impl Theme {
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            bg: Color::rgb(18, 19, 22),
            surface: Color::rgb(30, 32, 38),
            border: Color::rgb(64, 68, 78),
            text: Color::rgb(241, 243, 244),
            text_muted: Color::rgb(160, 166, 176),
            accent: Color::rgb(110, 168, 254),
            radius_md: 8.0,
        }
    }

    #[must_use]
    pub const fn light() -> Self {
        Self {
            bg: Color::rgb(250, 250, 252),
            surface: Color::rgb(255, 255, 255),
            border: Color::rgb(212, 216, 224),
            text: Color::rgb(20, 22, 26),
            text_muted: Color::rgb(96, 102, 112),
            accent: Color::rgb(37, 117, 252),
            radius_md: 8.0,
        }
    }
}

/// Chained layout and surface styling props (`.p(16).gap(8).radius(8)`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    pub padding: Edges,
    pub gap: f32,
    pub radius: f32,
    pub fill: Option<Color>,
    pub border_width: f32,
    pub border_color: Option<Color>,
}

impl Style {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            padding: Edges::ZERO,
            gap: 0.0,
            radius: 0.0,
            fill: None,
            border_width: 0.0,
            border_color: None,
        }
    }

    #[must_use]
    pub const fn p(mut self, padding: f32) -> Self {
        self.padding = Edges::all(padding);
        self
    }

    #[must_use]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    #[must_use]
    pub const fn bg(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self
    }

    #[must_use]
    pub const fn border(mut self, width: f32, color: Color) -> Self {
        self.border_width = width;
        self.border_color = Some(color);
        self
    }
}

/// Declarative, chained pure-Rust UI builder that mounts directly into [`Arena`].
#[derive(Debug, Clone)]
pub struct El {
    node: Node,
    children: Vec<El>,
}

impl El {
    #[must_use]
    pub fn col() -> Self {
        Self {
            node: Node {
                layout: LayoutStyle {
                    direction: FlexDirection::Column,
                    ..LayoutStyle::default()
                },
                ..Node::default()
            },
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn row() -> Self {
        Self {
            node: Node {
                layout: LayoutStyle {
                    direction: FlexDirection::Row,
                    ..LayoutStyle::default()
                },
                ..Node::default()
            },
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn text(content: impl Into<String>) -> Self {
        let s = content.into();
        Self {
            node: Node {
                role: SemanticRole::Text,
                label: Some(s.clone()),
                text: Some(s),
                ..Node::default()
            },
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn button(label: impl Into<String>) -> Self {
        let s = label.into();
        Self {
            node: Node {
                role: SemanticRole::Button,
                focusable: true,
                label: Some(s.clone()),
                text: Some(s),
                layout: LayoutStyle {
                    padding: Edges::xy(14.0, 8.0),
                    height: Some(36.0),
                    ..LayoutStyle::default()
                },
                ..Node::default()
            },
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn p(mut self, padding: f32) -> Self {
        self.node.layout.padding = Edges::all(padding);
        self
    }

    #[must_use]
    pub fn gap(mut self, gap: f32) -> Self {
        self.node.layout.gap = gap;
        self
    }

    #[must_use]
    pub fn align(mut self, align: AlignItems) -> Self {
        self.node.layout.align = align;
        self
    }

    #[must_use]
    pub fn w(mut self, width: f32) -> Self {
        self.node.layout.width = Some(width);
        self
    }

    #[must_use]
    pub fn h(mut self, height: f32) -> Self {
        self.node.layout.height = Some(height);
        self
    }

    #[must_use]
    pub fn flex_grow(mut self, grow: f32) -> Self {
        self.node.layout.flex_grow = grow;
        self
    }

    #[must_use]
    pub fn bg(mut self, color: Color) -> Self {
        self.node.bg_color = Some(color);
        self
    }

    #[must_use]
    pub fn fg(mut self, color: Color) -> Self {
        self.node.fg_color = Some(color);
        self
    }

    #[must_use]
    pub fn radius(mut self, radius: f32) -> Self {
        self.node.radius = radius;
        self
    }

    #[must_use]
    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.node.border_width = width;
        self.node.border_color = color;
        self
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.node.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn child(mut self, child: El) -> Self {
        self.children.push(child);
        self
    }

    /// Mounts this element subtree into `arena` and returns the root [`NodeId`].
    pub fn mount(self, arena: &mut Arena) -> Result<NodeId, PhaseError> {
        let id = arena.insert(self.node)?;
        for child in self.children {
            let child_id = child.mount(arena)?;
            arena.append_child(id, child_id)?;
        }
        Ok(id)
    }
}

/// Convenience constructor for a column container.
#[must_use]
pub fn col() -> El {
    El::col()
}

/// Convenience constructor for a row container.
#[must_use]
pub fn row() -> El {
    El::row()
}

/// Convenience constructor for a text element.
#[must_use]
pub fn text(content: impl Into<String>) -> El {
    El::text(content)
}

/// Convenience constructor for a focusable button element.
#[must_use]
pub fn button(label: impl Into<String>) -> El {
    El::button(label)
}
