//! The one page template every component page is built on.
//!
//! A page module supplies data — a preview, playground controls, a code
//! snippet, keyboard notes — and this module owns the chrome: header,
//! preview stage, playground / states / code / accessibility panels, and
//! the keyboard-notes line. Panels never read interaction state, so
//! hovering the catalog repaints declaratively instead of rebuilding.

use zelo_core::{AlignItems, FontWeight, Overflow, SemanticRole};
use zelo_kit::{ButtonVariant, El, Theme, badge, button_auto, card, col, row, text};

use super::page::PageId;
use super::platform;
use super::stage;
use crate::app::Cx;

/// Everything a page hands the template.
pub(super) struct PageSpec<'a> {
    /// The live widget under its playground props.
    pub preview: El,
    /// Semantic label of the preview widget (read by the a11y panel).
    pub preview_label: String,
    /// Controls bound to the preview's props.
    pub playground: El,
    /// Default / hovered / focused / disabled (+ error) copies of the
    /// preview widget, built from declarative styles.
    pub states: Vec<(String, El)>,
    /// `El` builder snippet producing the current preview.
    pub snippet: String,
    /// One line per key the widget answers.
    pub keyboard: &'a [&'a str],
}

/// Accessibility-panel state carried across frames on the catalog.
///
/// `view()` cannot read the panel's values from the arena it is about to
/// mount (it still holds last frame's tree), and frontends correctly
/// stop pumping frames when the app goes idle — so a view-side fix-up
/// frame may never run. Instead the view only records *which* preview to
/// describe (`query`), and `Catalog::on_tick` computes the panel from the
/// mounted tree, armed by navigation/activation handlers (`stale`) so
/// the frame loop stays alive for exactly the two frames convergence
/// needs.
#[derive(Debug, Default)]
pub(super) struct A11yPanel {
    /// Preview label the panel should describe, set by the last template view.
    pub query: Option<String>,
    /// Last computed role/state words, rendered by the panel.
    pub role: String,
    pub state: String,
    /// A recompute is armed (navigation or prop change happened).
    pub stale: bool,
    /// The armed recompute already spent its first (pre-rebuild) frame.
    pub second: bool,
}

impl A11yPanel {
    /// Marks the panel for recompute on the next tick cycle.
    pub(super) fn arm(&mut self) {
        self.stale = true;
        self.second = false;
    }

    /// Resets the rendered words (shown until the recompute lands).
    pub(super) fn blank(&mut self) {
        self.role = "—".to_owned();
        self.state = "—".to_owned();
    }
}

/// Reads one preview node's role and state words from the retained tree.
pub(super) fn read_panel(cx: &Cx<'_>, preview_label: &str) -> (String, String) {
    // A button's text child carries the same label as the button node, so
    // prefer the control-role node over an earlier text leaf.
    let found = cx
        .arena
        .iter()
        .find(|(_, node)| {
            node.visible && node.role.is_control() && node.label.as_deref() == Some(preview_label)
        })
        .or_else(|| {
            cx.arena
                .iter()
                .find(|(_, node)| node.visible && node.label.as_deref() == Some(preview_label))
        });
    match found {
        Some((_, node)) => (format!("{:?}", node.role), state_words(node)),
        None => ("—".to_owned(), "—".to_owned()),
    }
}

/// Assembles a full component page from its spec.
pub(super) fn page(theme: &Theme, id: PageId, spec: PageSpec<'_>, panel: &mut A11yPanel) -> El {
    panel.query = Some(spec.preview_label.clone());
    col()
        .gap(theme.space_md)
        .child(header(theme, id))
        .child(panel_el(theme, "Preview", spec.preview))
        .child(panel_el(theme, "Playground", spec.playground))
        .child(panel_el(theme, "States", states_strip(theme, spec.states)))
        .child(panel_el(theme, "Code", code_body(theme, &spec.snippet)))
        .child(panel_el(
            theme,
            "Accessibility",
            a11y_body(theme, &spec.preview_label, panel),
        ))
        .child(panel_el(
            theme,
            "Keyboard",
            keyboard_body(theme, spec.keyboard),
        ))
}

/// Page header: title, one-line purpose, and the category it lives under.
pub(super) fn header(theme: &Theme, page: PageId) -> El {
    col()
        .gap(theme.space_sm)
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .child(
                    text(page.title())
                        .role(SemanticRole::Heading)
                        .font_size(theme.font_heading)
                        .font_weight(FontWeight::Bold)
                        .fg(theme.text)
                        .text_wrap(false),
                )
                .child(badge(theme, page.category().title(), true)),
        )
        .child(
            text(page.description())
                .font_size(theme.font_md)
                .fg(theme.text_secondary),
        )
}

/// One titled card panel.
pub(super) fn panel_el(theme: &Theme, title: &str, body: El) -> El {
    card(theme, title, body)
}

/// Side-by-side state copies, wrapping at narrow widths.
fn states_strip(theme: &Theme, states: Vec<(String, El)>) -> El {
    let items: Vec<El> = states
        .into_iter()
        .map(|(caption, widget)| {
            col().gap(theme.space_xs).child(widget).child(
                text(caption)
                    .font_size(theme.font_xs)
                    .fg(theme.text_muted)
                    .text_wrap(false),
            )
        })
        .collect();
    row()
        .gap(theme.space_md)
        .align(AlignItems::Start)
        .wrap(zelo_core::FlexWrap::Wrap)
        .overflow(Overflow::Hidden)
        .children(items)
}

/// The generated snippet plus its Copy button. The button is the only
/// control here; its label comes from `platform` so the web build never
/// promises the system clipboard.
fn code_body(theme: &Theme, snippet: &str) -> El {
    col()
        .gap(theme.space_sm)
        .child(
            text(snippet.to_owned())
                .font_size(theme.font_sm)
                .fg(theme.text)
                .bg(theme.input_bg)
                .radius(theme.radius_sm)
                .px(theme.space_md, theme.space_sm)
                .overflow(Overflow::Hidden),
        )
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .child(button_auto(
                    theme,
                    platform::copy_label(),
                    ButtonVariant::Secondary,
                )),
        )
}

/// Role, name, and states rows. The words come from `panel`, computed by
/// `Catalog::on_tick` from the retained tree (see [`A11yPanel`]); this
/// view only records the query and paints the last computed words.
fn a11y_body(theme: &Theme, preview_label: &str, panel: &A11yPanel) -> El {
    col()
        .gap(theme.space_xs)
        .child(stage::prop(theme, "Role", &panel.role))
        .child(stage::prop(theme, "Name", preview_label))
        .child(stage::prop(theme, "States", &panel.state))
}

/// The state words a screen reader announces for one node, space-joined.
fn state_words(node: &zelo_core::Node) -> String {
    let mut words: Vec<&str> = Vec::new();
    if node.disabled {
        words.push("disabled");
    }
    if node.invalid {
        words.push("invalid");
    }
    if node.required {
        words.push("required");
    }
    if node.checked == Some(true) {
        words.push("checked");
    }
    if node.expanded == Some(true) {
        words.push("expanded");
    }
    if node.numeric.is_some() {
        words.push("numeric");
    }
    if words.is_empty() {
        "enabled".to_owned()
    } else {
        words.join(" ")
    }
}

/// One muted line per keyboard behaviour.
fn keyboard_body(theme: &Theme, notes: &[&str]) -> El {
    col().gap(theme.space_xs).children(
        notes
            .iter()
            .map(|note| {
                text(*note)
                    .font_size(theme.font_sm)
                    .fg(theme.text_secondary)
            })
            .collect::<Vec<_>>(),
    )
}
