//! Declarative native menu-bar specification and (behind the `menu-bar`
//! feature) its `muda` construction.
//!
//! The spec itself is dependency-free data on [`crate::WindowOptions`]; only
//! building the native menu needs `muda`, so the feature stays opt-in.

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

/// Resolves a stream of native menu ids into typed actions, in order,
/// skipping unknown ids. Pure so the mapping is testable without `muda`.
#[cfg(any(feature = "menu-bar", test))]
pub(crate) fn resolve_events<'a>(
    events: impl Iterator<Item = &'a str>,
    spec: &MenuBarSpec,
) -> Vec<ActionId> {
    events.filter_map(|id| spec.resolve(id)).collect()
}

/// Builds the native menu for `spec` (feature `menu-bar` only).
#[cfg(feature = "menu-bar")]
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
#[cfg(feature = "menu-bar")]
pub(crate) fn init_platform(menu: &muda::Menu, _window: &std::sync::Arc<winit::window::Window>) {
    #[cfg(target_os = "macos")]
    menu.init_for_nsapp();
    // Windows attachment needs `Menu::init_for_hwnd`, an `unsafe` call this
    // workspace denies outright; the menu is built but not attached there
    // until muda grows a safe surface API.
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (menu, _window);
    }
}

/// Drains pending native menu clicks into typed actions.
#[cfg(feature = "menu-bar")]
pub(crate) fn drain_menu_events(spec: &MenuBarSpec) -> Vec<ActionId> {
    let mut drained = Vec::new();
    while let Ok(event) = muda::MenuEvent::receiver().try_recv() {
        drained.push(event.id.as_ref().to_owned());
    }
    resolve_events(drained.iter().map(String::as_str), spec)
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
