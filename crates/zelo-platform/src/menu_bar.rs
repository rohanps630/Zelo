//! Declarative native menu-bar specification and its `muda` construction.
//!
//! The spec itself is dependency-free data on [`crate::WindowOptions`].
//! Since Phase 7 (J3) every desktop window also gets a *default*
//! App/Edit/Window menu when no custom spec is supplied, so a plain
//! `zelo::run` app behaves like a Mac app out of the box.

use zelo_core::ActionId;

/// One clickable entry in a [`MenuSpec`], routed to `App::on_action`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItemSpec {
    pub id: ActionId,
    pub title: String,
    /// Optional accelerator such as `"CmdOrCtrl+Q"` (parsed by `muda`).
    pub accelerator: Option<String>,
}

impl MenuItemSpec {
    #[must_use]
    pub fn new(id: ActionId, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            accelerator: None,
        }
    }

    #[must_use]
    pub fn accelerator(mut self, accelerator: impl Into<String>) -> Self {
        self.accelerator = Some(accelerator.into());
        self
    }
}

/// One top-level menu (File, Edit, …) with its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuSpec {
    pub title: String,
    pub items: Vec<MenuItemSpec>,
}

impl MenuSpec {
    #[must_use]
    pub fn new(title: impl Into<String>, items: Vec<MenuItemSpec>) -> Self {
        Self {
            title: title.into(),
            items,
        }
    }
}

/// The whole native menu bar declared for a window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuBarSpec {
    pub menus: Vec<MenuSpec>,
}

impl MenuBarSpec {
    #[must_use]
    pub fn new(menus: Vec<MenuSpec>) -> Self {
        Self { menus }
    }

    /// Action a native menu id activates (ids are action names).
    #[must_use]
    pub fn resolve(&self, menu_id: &str) -> Option<ActionId> {
        self.menus
            .iter()
            .flat_map(|menu| menu.items.iter())
            .find(|item| item.id.name() == menu_id)
            .map(|item| item.id)
    }
}

/// Action ids of the default menu (Phase 7/J3). The runner intercepts
/// the `window.*` ids itself; `edit.*` ids route to the runtime, which
/// replays them as the same key chords the text-edit fallback handles.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const DEFAULT_MENU_ACTIONS: &[ActionId] = &[
    ActionId::new("window.quit"),
    ActionId::new("window.minimize"),
    ActionId::new("window.zoom"),
    ActionId::new("window.close"),
    ActionId::new("edit.undo"),
    ActionId::new("edit.redo"),
    ActionId::new("edit.cut"),
    ActionId::new("edit.copy"),
    ActionId::new("edit.paste"),
    ActionId::new("edit.select-all"),
];

/// Resolves a stream of native menu ids into typed actions, in order,
/// skipping unknown ids. Pure so the mapping is testable without `muda`.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) fn resolve_events<'a>(
    events: impl Iterator<Item = &'a str>,
    spec: &MenuBarSpec,
) -> Vec<ActionId> {
    events.filter_map(|id| spec.resolve(id)).collect()
}

/// Builds the default macOS menu (J3): App (About/Services/Hide…/Quit),
/// Edit (Undo…Select All), Window (Minimize/Zoom/Close).
///
/// Edit and Window/Minimize/Close items are *regular* muda items with
/// accelerators, not `PredefinedMenuItem`s: the standard selectors
/// (`copy:`, `performClose:`…) are sent to the first responder, which
/// for a winit view is not a text field, so they would silently do
/// nothing while still consuming the key equivalent. Regular items
/// surface as typed actions the runner/runtime already know how to
/// perform (veto-aware close, text-edit chords). About/Services/Hide
/// stay predefined because those selectors act on `NSApplication`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn build_default_menu(app_name: &str) -> Option<muda::Menu> {
    use muda::accelerator::{Accelerator, Code, Modifiers};

    fn accel(code: Code) -> Option<Accelerator> {
        Accelerator::new(Some(Modifiers::META), code).into()
    }
    fn item(id: &str, title: &str, code: Code) -> muda::MenuItem {
        muda::MenuItem::with_id(muda::MenuId::new(id), title, true, accel(code))
    }
    fn sep(menu: &muda::Submenu) -> Option<()> {
        menu.append(&muda::PredefinedMenuItem::separator()).ok()
    }

    let menu = muda::Menu::new();
    // App menu: predefined system items plus our quit (so the app's
    // CloseRequested veto/flush path runs through the runner instead of
    // `terminate:` bypassing it).
    let app = muda::Submenu::new(app_name, true);
    let _ = app.append(&muda::PredefinedMenuItem::about(
        Some(&format!("About {app_name}")),
        None,
    ));
    let _ = sep(&app);
    let _ = app.append(&muda::PredefinedMenuItem::services(None));
    let _ = sep(&app);
    let _ = app.append(&muda::PredefinedMenuItem::hide(Some(&format!(
        "Hide {app_name}"
    ))));
    let _ = app.append(&muda::PredefinedMenuItem::hide_others(None));
    let _ = app.append(&muda::PredefinedMenuItem::show_all(None));
    let _ = sep(&app);
    let _ = app.append(&item(
        "window.quit",
        &format!("Quit {app_name}"),
        Code::KeyQ,
    ));
    // Edit menu.
    let edit = muda::Submenu::new("Edit", true);
    let _ = edit.append(&item("edit.undo", "Undo", Code::KeyZ));
    let redo = muda::MenuItem::with_id(
        muda::MenuId::new("edit.redo"),
        "Redo",
        true,
        Accelerator::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyZ).into(),
    );
    let _ = edit.append(&redo);
    let _ = sep(&edit);
    let _ = edit.append(&item("edit.cut", "Cut", Code::KeyX));
    let _ = edit.append(&item("edit.copy", "Copy", Code::KeyC));
    let _ = edit.append(&item("edit.paste", "Paste", Code::KeyV));
    let _ = edit.append(&item("edit.select-all", "Select All", Code::KeyA));
    // Window menu.
    let window = muda::Submenu::new("Window", true);
    let _ = window.append(&item("window.minimize", "Minimize", Code::KeyM));
    let _ = window.append(&muda::MenuItem::with_id(
        muda::MenuId::new("window.zoom"),
        "Zoom",
        true,
        None,
    ));
    let _ = window.append(&item("window.close", "Close", Code::KeyW));
    for sub in [&app, &edit, &window] {
        if menu.append(sub).is_err() {
            return None;
        }
    }
    Some(menu)
}

/// Builds the native menu for `spec`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn build_menu(spec: &MenuBarSpec) -> Option<muda::Menu> {
    let menu = muda::Menu::new();
    for menu_spec in &spec.menus {
        let submenu = muda::Submenu::new(&menu_spec.title, true);
        for item in &menu_spec.items {
            let accelerator = item
                .accelerator
                .as_deref()
                .and_then(|text| text.parse::<muda::accelerator::Accelerator>().ok());
            let native_item = muda::MenuItem::with_id(
                muda::MenuId::new(item.id.name()),
                &item.title,
                true,
                accelerator,
            );
            if submenu.append(&native_item).is_err() {
                return None;
            }
        }
        if menu.append(&submenu).is_err() {
            return None;
        }
    }
    Some(menu)
}

/// Attaches a built menu to its platform surface.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn init_platform(menu: &muda::Menu, _window: &std::sync::Arc<winit::window::Window>) {
    #[cfg(target_os = "macos")]
    menu.init_for_nsapp();
    // Windows attachment needs `Menu::init_for_hwnd`, an `unsafe` call this
    // workspace denies outright; the menu is built but not attached there
    // until muda grows a safe surface API.
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (menu, _window);
    }
}

/// Drains pending native menu clicks into typed actions. With a custom
/// `spec` (`Some`) ids resolve against it; otherwise (`None`, the
/// default menu) they resolve against [`DEFAULT_MENU_ACTIONS`].
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn drain_menu_events(spec: Option<&MenuBarSpec>) -> Vec<ActionId> {
    let mut drained = Vec::new();
    while let Ok(event) = muda::MenuEvent::receiver().try_recv() {
        drained.push(event.id.as_ref().to_owned());
    }
    match spec {
        Some(spec) => resolve_events(drained.iter().map(String::as_str), spec),
        None => drained
            .iter()
            .filter_map(|id| {
                DEFAULT_MENU_ACTIONS
                    .iter()
                    .find(|action| action.name() == id)
                    .copied()
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIT: ActionId = ActionId::new("app.quit");
    const OPEN: ActionId = ActionId::new("app.open");

    #[test]
    fn spec_resolves_native_ids_back_to_actions() {
        let spec = MenuBarSpec::new(vec![MenuSpec::new(
            "File",
            vec![
                MenuItemSpec::new(OPEN, "Open…").accelerator("CmdOrCtrl+O"),
                MenuItemSpec::new(QUIT, "Quit"),
            ],
        )]);
        assert_eq!(spec.resolve("app.open"), Some(OPEN));
        assert_eq!(spec.resolve("app.quit"), Some(QUIT));
        assert_eq!(spec.resolve("app.missing"), None);
    }

    #[test]
    fn resolve_events_preserves_order_and_skips_unknown() {
        let spec = MenuBarSpec::new(vec![MenuSpec::new(
            "File",
            vec![
                MenuItemSpec::new(OPEN, "Open…"),
                MenuItemSpec::new(QUIT, "Quit"),
            ],
        )]);
        assert_eq!(
            resolve_events(
                ["app.quit", "nope", "app.open", "app.quit"].into_iter(),
                &spec
            ),
            [QUIT, OPEN, QUIT]
        );
        assert!(resolve_events(std::iter::empty(), &spec).is_empty());
    }
}
