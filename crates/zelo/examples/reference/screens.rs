//! Reference application views: header/shell, Settings, Records,
//! Tasks, palette, confirm dialog, and toast. Pure functions of app
//! state plus the `Cx` snapshot; identity (`.key(..)`) is explicit on
//! every ancestor of every routed control (see the guide §4 note on
//! `field_with` wrappers).

use zelo::prelude::*;
use zelo_core::FontWeight;

use super::state::{
    DEPARTMENTS, NARROW_WIDTH, OPEN_PALETTE, ReferenceApp, SAVE_SETTINGS, SCREEN_LABELS,
    SELECT_TOGGLE, Screen, TOGGLE_MENU, TOGGLE_THEME, WIDE_WIDTH,
};

impl ReferenceApp {
    pub fn view_root(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        let width = cx.viewport.width;
        let mut root = col()
            .key("reference")
            .w(cx.viewport.width)
            .h(cx.viewport.height)
            .p(16.0)
            .gap(12.0)
            .bg(theme.bg)
            .child(self.header_view(width))
            .child(tabs_auto(&theme, &SCREEN_LABELS, self.screen.index(), true).key("screens"));
        if self.menu_open {
            let theme = self.theme();
            root = root.child(
                menu_auto(
                    &theme,
                    &[
                        MenuItem::new("Go to Settings"),
                        MenuItem::new("Go to Records"),
                        MenuItem::new("Go to Tasks"),
                    ],
                )
                .key("menu"),
            );
        }
        root = root.child(match self.screen {
            Screen::Settings => self.settings_view(width),
            Screen::Records => self.records_view(cx),
            Screen::Tasks => self.tasks_view(width),
        });
        // Reserve bottom space for the toast pill at narrow widths so
        // it cannot cover the Records actions (Phase 7 review); the
        // records list shrinks by the same amount in records_view.
        // Settings/Tasks are top-aligned and clear the pill already —
        // a spacer there only squeezes their fixed-height forms.
        if width < NARROW_WIDTH && self.screen == Screen::Records && self.toast.is_some() {
            root = root.child(El::new().key("toast-space").h(56.0).flex_shrink(0.0));
        }
        if self.palette_open {
            root = root.child(self.palette_view(width));
        }
        if self.confirm_open {
            root = root.child(self.confirm_view());
        }
        if let Some(message) = &self.toast {
            let theme = self.theme();
            root = root.child(toast_auto(&theme, message, true).key("toast"));
        }
        root
    }

    fn header_view(&self, width: f32) -> El {
        let theme = self.theme();
        let title = text("Reference")
            .role(SemanticRole::Heading)
            .label("Reference app")
            .font_size(20.0)
            .font_weight(FontWeight::Bold)
            .fg(theme.text);
        let controls = row()
            .key("header-controls")
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .align(AlignItems::Center)
            .child(
                toggle_auto(&theme, "Dark mode", self.dark, true)
                    .key("theme-toggle")
                    .action(TOGGLE_THEME),
            )
            .child(
                button_auto(&theme, "Open commands", ButtonVariant::Secondary, true)
                    .key("palette-button")
                    .action(OPEN_PALETTE),
            )
            .child(
                button_auto(&theme, "Menu", ButtonVariant::Secondary, true)
                    .key("menu-button")
                    .action(TOGGLE_MENU),
            );
        if width < NARROW_WIDTH {
            col()
                .key("header")
                .gap(8.0)
                .child(row().key("header-title").child(title))
                .child(controls)
        } else {
            row()
                .key("header")
                .gap(8.0)
                .align(AlignItems::Center)
                .child(title)
                .child(El::new().flex_grow(1.0))
                .child(controls)
        }
    }

    fn settings_view(&self, width: f32) -> El {
        let theme = self.theme();
        let wide = width >= WIDE_WIDTH;
        let field_w = if wide {
            (width * 0.42).clamp(240.0, 380.0)
        } else {
            (width - 32.0).max(200.0)
        };
        let department = self
            .department
            .and_then(|index| DEPARTMENTS.get(index).copied());
        let mut form = col()
            .key("form")
            .gap(12.0)
            .child(
                field_with(
                    &theme,
                    "Name",
                    true,
                    self.name.view_auto(&theme, true).key("name").w(field_w),
                    Some("As on your passport."),
                    self.name_error().as_deref(),
                )
                .key("name-field"),
            )
            .child(
                field_with(
                    &theme,
                    "Email",
                    true,
                    self.email.view_auto(&theme, true).key("email").w(field_w),
                    Some("We never share your address."),
                    self.email_error().as_deref(),
                )
                .key("email-field"),
            )
            .child(
                field_with(
                    &theme,
                    "Department",
                    false,
                    select_auto(&theme, "Choose a department", department, true)
                        .expanded(self.select_open)
                        .key("department")
                        .action(SELECT_TOGGLE)
                        .w(field_w),
                    Some("Where your team sits."),
                    None,
                )
                .key("department-field"),
            );
        if self.select_open {
            form = form.child(
                select_menu_auto(&theme, &DEPARTMENTS, department, field_w).key("department-menu"),
            );
        }
        form = form
            .child(
                // toggle_auto (not switch_auto): the pill paints its
                // label where sighted users can see it.
                toggle_auto(&theme, "Notifications", self.notify, true)
                    .key("notify-switch")
                    .w(200.0),
            )
            .child(
                row().key("settings-actions").gap(8.0).child(
                    button_auto(&theme, "Save settings", ButtonVariant::Primary, true)
                        .key("save-button")
                        .action(SAVE_SETTINGS),
                ),
            );
        if let Some(summary) = &self.saved_summary {
            form = form.child(
                text(format!("Saved: {summary}"))
                    .key("saved-line")
                    .font_size(theme.font_sm)
                    .fg(theme.accent),
            );
        }

        let summary = col()
            .key("summary")
            .p(16.0)
            .gap(8.0)
            .bg(theme.surface)
            .border(theme.border_hairline, theme.border)
            .radius(theme.radius_md)
            .child(
                text("Summary")
                    .role(SemanticRole::Heading)
                    .font_size(theme.font_title)
                    .font_weight(FontWeight::SemiBold)
                    .fg(theme.text),
            )
            .child(self.summary_line("Name", self.name.text()))
            .child(self.summary_line("Email", self.email.text()))
            .child(self.summary_line("Department", department.unwrap_or("(not chosen)")))
            .child(self.summary_line("Notifications", if self.notify { "on" } else { "off" }));

        let mut screen = col().key("settings").flex_grow(1.0).min_h(0.0);
        if wide {
            screen = screen.child(
                col()
                    .key("split-area")
                    .label("Settings split area")
                    .flex_grow(1.0)
                    .min_h(0.0)
                    .child(
                        split_pane_auto(
                            &theme,
                            SplitOrientation::Horizontal,
                            "Settings split",
                            &self.split,
                            form,
                            summary,
                        )
                        .flex_grow(1.0),
                    ),
            );
        } else {
            // Narrow: the summary pane collapses away (the form and
            // the saved line carry the same information); stacking it
            // would overflow a 640px-tall viewport.
            drop(summary);
            screen = screen.child(form);
        }
        screen
    }

    fn summary_line(&self, label: &str, value: &str) -> El {
        let theme = self.theme();
        row()
            .key(format!("summary-{label}"))
            .gap(8.0)
            .child(
                text(format!("{label}:"))
                    .font_size(theme.font_sm)
                    .font_weight(FontWeight::Medium)
                    .fg(theme.text_secondary),
            )
            .child(
                text(if value.is_empty() {
                    "(not entered)".to_owned()
                } else {
                    value.to_owned()
                })
                .font_size(theme.font_sm)
                .fg(theme.text),
            )
    }
}
