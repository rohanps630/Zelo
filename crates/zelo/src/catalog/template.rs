//! The one page template every component page is built on.
//!
//! A page module supplies data — a preview, playground controls, a code
//! snippet, keyboard notes — and this module owns the chrome: header,
//! preview stage, playground / states / code / accessibility panels, and
//! the keyboard-notes line. Panels never read interaction state, so
//! hovering the catalog repaints declaratively instead of rebuilding.

use zelo_core::{AlignItems, FontWeight, JustifyContent, Overflow, SemanticRole};
use zelo_kit::{
    ButtonVariant, CollapsibleState, El, Theme, badge, button_auto, button_styled, col,
    collapsible_auto, divider, row, text,
};

use super::page::PageId;
use super::platform;
use super::stage;
use super::{Catalog, labels};
use crate::app::Cx;

/// Height of one snippet line in the code block.
const CODE_LINE_H: f32 = 21.0;
/// Smallest code-block height the resize handle allows.
const CODE_MIN_H: f32 = 48.0;

/// Code-panel state carried across frames: user-chosen height (0 = auto
/// from the snippet length) and internal scroll offset.
#[derive(Debug, Default)]
pub(super) struct CodePanel {
    pub height: f32,
    pub scroll: f32,
    pub content_h: f32,
}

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

impl<'a> PageSpec<'a> {
    /// A spec with no states strip (widgets without an interaction form).
    pub(super) fn new(
        preview: El,
        preview_label: String,
        playground: El,
        snippet: String,
        keyboard: &'a [&'a str],
    ) -> Self {
        Self {
            preview,
            preview_label,
            playground,
            states: Vec::new(),
            snippet,
            keyboard,
        }
    }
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
    /// Developer-info disclosure state (Phase 5, F2): the Accessibility
    /// and Keyboard panels live inside one collapsed-by-default
    /// disclosure instead of repeating in bold on every page.
    pub dev_info: CollapsibleState,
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
///
/// `copy_sink` receives the snippet so the Copy handler (in the reducer,
/// where `Cx` is mutable) puts exactly what the panel shows on the
/// clipboard. The States panel is omitted when the page supplies no
/// state copies (widgets without an interaction-state form).
pub(super) fn page(
    theme: &Theme,
    id: PageId,
    spec: PageSpec<'_>,
    panel: &mut A11yPanel,
    copy_sink: &mut String,
    code: &mut CodePanel,
) -> El {
    // Re-arm when the preview being described changes: the tick arm
    // from navigation may have been spent computing the *previous*
    // page's panel before this view mounted, which would otherwise
    // leave stale words on screen (visible on sleepy frontends).
    if panel.query.as_deref() != Some(spec.preview_label.as_str()) {
        panel.arm();
    }
    panel.query = Some(spec.preview_label.clone());
    *copy_sink = spec.snippet.clone();
    let mut root = col()
        .gap(theme.space_lg)
        .child(header(theme, id))
        .child(panel_focal(theme, "Preview", spec.preview))
        .child(panel_el(theme, "Playground", spec.playground));
    if !spec.states.is_empty() {
        root = root.child(panel_el(theme, "States", states_strip(theme, spec.states)));
    }
    root.child(panel_el(
        theme,
        "Code",
        code_body(theme, &spec.snippet, code),
    ))
    .child(collapsible_auto(
        theme,
        "Developer info",
        col()
            .gap(theme.space_lg)
            .child(panel_el(
                theme,
                "Accessibility",
                a11y_body(theme, &spec.preview_label, panel),
            ))
            .child(panel_el(
                theme,
                "Keyboard",
                keyboard_body(theme, spec.keyboard),
            )),
        panel.dev_info,
        true,
    ))
}

/// Default / hovered / focused / disabled copies of a button-like trigger,
/// for overlay pages whose preview is a trigger button. Labels carry a
/// suffix so copies never collide with the live trigger; the disabled
/// copy is labelled exactly `Disabled` (the tab-stop test looks it up).
pub(super) fn trigger_states(
    theme: &Theme,
    _base_label: &str,
    variant: ButtonVariant,
) -> Vec<(String, El)> {
    use zelo_kit::InteractionState;
    vec![
        (
            "Default".to_owned(),
            button_styled(theme, "Default".to_owned(), variant, InteractionState::IDLE),
        ),
        (
            "Hovered".to_owned(),
            button_styled(
                theme,
                "Hovered".to_owned(),
                variant,
                InteractionState::IDLE.hover(),
            ),
        ),
        (
            "Focused".to_owned(),
            button_styled(
                theme,
                "Focused".to_owned(),
                variant,
                InteractionState::IDLE.focus(),
            ),
        ),
        (
            "Disabled".to_owned(),
            button_styled(
                theme,
                "Disabled",
                ButtonVariant::Secondary,
                InteractionState::IDLE.disable(),
            ),
        ),
    ]
}

/// Page header: title, one-line purpose, and the category it lives under.
pub(super) fn header(theme: &Theme, page: PageId) -> El {
    col()
        .gap(theme.space_md)
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .wrap(zelo_core::FlexWrap::Wrap)
                .child(
                    text(page.title())
                        .role(SemanticRole::Heading)
                        .font_size(theme.font_heading)
                        .font_weight(FontWeight::Bold)
                        .fg(theme.text)
                        .text_wrap(false),
                )
                .child(badge(theme, page.category().title(), false)),
        )
        .child(
            text(page.description())
                .font_size(theme.font_md)
                .fg(theme.text_secondary),
        )
        .child(divider(theme))
}

/// One titled section: small-caps label over a hairline, body below on
/// the page background. Sections are separated by whitespace, not by
/// repeating the same bordered card — hierarchy comes from elevation
/// (Preview) and spacing, so the page reads as layers, not boxes.
pub(super) fn panel_el(theme: &Theme, title: &str, body: El) -> El {
    col()
        .gap(theme.space_sm)
        .child(
            text(title.to_uppercase())
                .font_size(theme.font_xs)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text_muted)
                .text_wrap(false),
        )
        .child(divider(theme))
        .child(body)
}

/// The Preview is the one elevated surface: raised fill, border, and a
/// soft shadow — the focal point the eye lands on first.
fn panel_focal(theme: &Theme, title: &str, body: El) -> El {
    col()
        .gap(theme.space_sm)
        .p(theme.space_lg)
        .bg(theme.surface_elevated)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .shadow(theme.shadow_md)
        .child(
            text(title.to_uppercase())
                .font_size(theme.font_xs)
                .font_weight(FontWeight::SemiBold)
                .fg(theme.text_muted)
                .text_wrap(false),
        )
        .child(body)
}

/// Side-by-side state copies, wrapping at narrow widths.
fn states_strip(theme: &Theme, states: Vec<(String, El)>) -> El {
    let items: Vec<El> = states
        .into_iter()
        .map(|(caption, widget)| {
            col()
                .gap(theme.space_xs)
                .flex_shrink(0.0)
                .child(widget)
                .child(
                    text(caption)
                        .font_size(theme.font_xs)
                        .fg(theme.text_muted)
                        .text_wrap(false),
                )
        })
        .collect();
    row()
        .gap(theme.space_md)
        // Bottom-align captions so specimens of differing heights share a baseline.
        .align(AlignItems::End)
        .wrap(zelo_core::FlexWrap::Wrap)
        // Clear space so every specimen keeps its full outer focus ring.
        .p(4.0)
        .overflow(Overflow::Hidden)
        .children(items)
}

/// The generated snippet in a resizable code block: header row with the
/// language tag and Copy (labelled by `platform` so the web build never
/// promises the system clipboard), one text row per snippet line inside
/// a clipped, internally scrollable well, and a drag handle under it
/// (arrow keys work too — it is a slider control).
fn code_body(theme: &Theme, snippet: &str, code: &mut CodePanel) -> El {
    let lines: Vec<&str> = snippet.lines().collect();
    let content_h = (lines.len() as f32) * CODE_LINE_H + theme.space_md * 2.0;
    code.content_h = content_h;
    if code.height == 0.0 {
        code.height = content_h.clamp(CODE_MIN_H, 280.0);
    }
    let max_scroll = (content_h - code.height).max(0.0);
    code.scroll = code.scroll.clamp(0.0, max_scroll);
    // Dark well in both themes from inverted tokens: light theme gets a
    // near-black block with page-background text; dark theme keeps an
    // elevated surface with primary text.
    let (well_bg, well_fg) = if theme.dark {
        (theme.surface_elevated, theme.text)
    } else {
        (theme.text, theme.bg)
    };
    let line_els: Vec<El> = lines
        .iter()
        .map(|line| {
            text(if line.is_empty() { " " } else { line })
                .monospace()
                .font_size(theme.font_sm)
                .fg(well_fg)
                .h(CODE_LINE_H)
                .center_vertical(true)
                .text_wrap(false)
        })
        .collect();
    let well = col()
        .label(labels::CODE_SNIPPET)
        .h(code.height)
        .bg(well_bg)
        .border(theme.border_hairline, theme.border)
        .radius(theme.radius_md)
        .overflow(Overflow::Hidden)
        .child(
            col()
                .px(theme.space_md, theme.space_sm)
                .gap(0.0)
                .scroll_offset(-code.scroll)
                .children(line_els),
        );
    let handle = row()
        .h(theme.space_lg)
        .align(AlignItems::Center)
        .justify(JustifyContent::Center)
        .child(
            El::new()
                .role(SemanticRole::Slider)
                .label(labels::CODE_RESIZE)
                .focusable(true)
                .w(44.0)
                .h(theme.space_xs)
                .bg(theme.border_strong)
                .radius(theme.radius_full),
        );
    col()
        .gap(theme.space_sm)
        .child(
            row()
                .gap(theme.space_sm)
                .align(AlignItems::Center)
                .child(
                    text("EL BUILDER")
                        .font_size(theme.font_xs)
                        .font_weight(FontWeight::SemiBold)
                        .fg(theme.text_muted)
                        .text_wrap(false),
                )
                .child(row().flex_grow(1.0))
                .child(button_auto(
                    theme,
                    platform::copy_label(),
                    ButtonVariant::Secondary,
                    true,
                )),
        )
        .child(well)
        .child(handle)
        .child(stage::caption(
            theme,
            "Drag the handle (or focus it and use ↑ / ↓) to resize; wheel inside the block scrolls it.",
        ))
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

/// Accessibility panel convergence (armed by navigation/props
/// changes). The first armed frame only keeps the loop alive (the
/// arena still holds the pre-change tree); the second recomputes the
/// panel from the tree the previous frame mounted and rebuilds once
/// so the new words paint. Frontends that sleep when idle therefore
/// still converge — a view-side fix-up frame might never run. Fast
/// path (initial mount): the arena already holds this page's tree
/// and its words differ from the blank panel, so one frame suffices;
/// the guard frame is only needed when the arena may still hold the
/// *previous* tree. Returns true when a rebuild is owed.
pub(super) fn tick_a11y(catalog: &mut Catalog, cx: &Cx<'_>) -> bool {
    if !catalog.a11y.stale {
        return false;
    }
    let computed = catalog
        .a11y
        .query
        .clone()
        .map(|label| read_panel(cx, &label));
    let differs = computed.as_ref().is_some_and(|(role, state)| {
        (role != "—" || state != "—")
            && (role != &catalog.a11y.role || state != &catalog.a11y.state)
    });
    if catalog.a11y.second || differs {
        if let Some((role, state)) = computed {
            catalog.a11y.role = role;
            catalog.a11y.state = state;
        }
        catalog.a11y.stale = false;
        catalog.a11y.second = false;
    } else {
        catalog.a11y.second = true;
    }
    true
}
