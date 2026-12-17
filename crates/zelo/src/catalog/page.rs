//! Catalog page registry: every component page, the category it belongs to, and
//! the accessibility role and state its live preview demonstrates.

/// Sidebar grouping of the catalog's pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Overview,
    Display,
    Inputs,
    Data,
    Overlays,
    Layout,
}

impl Category {
    /// Groupings in sidebar order.
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Display,
        Self::Inputs,
        Self::Data,
        Self::Overlays,
        Self::Layout,
    ];

    /// Heading drawn above the category's pages.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Display => "Display",
            Self::Inputs => "Inputs & Controls",
            Self::Data => "Data",
            Self::Overlays => "Overlays & Menus",
            Self::Layout => "Layout & Runtime",
        }
    }
}

/// One showcase page of the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageId {
    Overview,
    Text,
    Badge,
    Progress,
    Image,
    Divider,
    Button,
    Toggles,
    Selection,
    Slider,
    RangeSlider,
    TextFields,
    NumberInput,
    Select,
    Combobox,
    ColorPicker,
    Table,
    VirtualList,
    Tree,
    Dialog,
    Toast,
    Menu,
    Tooltip,
    Popover,
    Drawer,
    ContextMenu,
    Cards,
    ScrollView,
    SplitPane,
    Worker,
    Collapsible,
    Accordion,
}

impl PageId {
    /// Every page, in sidebar order.
    pub const ALL: [Self; 32] = [
        Self::Overview,
        Self::Text,
        Self::Badge,
        Self::Progress,
        Self::Image,
        Self::Divider,
        Self::Button,
        Self::Toggles,
        Self::Selection,
        Self::Slider,
        Self::RangeSlider,
        Self::TextFields,
        Self::NumberInput,
        Self::Select,
        Self::Combobox,
        Self::ColorPicker,
        Self::Table,
        Self::VirtualList,
        Self::Tree,
        Self::Dialog,
        Self::Toast,
        Self::Menu,
        Self::Tooltip,
        Self::Popover,
        Self::Drawer,
        Self::ContextMenu,
        Self::Cards,
        Self::ScrollView,
        Self::SplitPane,
        Self::Worker,
        Self::Collapsible,
        Self::Accordion,
    ];

    /// Category this page is grouped under.
    #[must_use]
    pub const fn category(self) -> Category {
        match self {
            Self::Overview => Category::Overview,
            Self::Text | Self::Badge | Self::Progress | Self::Image | Self::Divider => {
                Category::Display
            }
            Self::Button
            | Self::Toggles
            | Self::Selection
            | Self::Slider
            | Self::RangeSlider
            | Self::TextFields
            | Self::NumberInput
            | Self::Select
            | Self::Combobox
            | Self::ColorPicker => Category::Inputs,
            Self::Table | Self::VirtualList | Self::Tree => Category::Data,
            Self::Dialog
            | Self::Toast
            | Self::Menu
            | Self::Tooltip
            | Self::Popover
            | Self::Drawer
            | Self::ContextMenu => Category::Overlays,
            Self::Cards
            | Self::ScrollView
            | Self::SplitPane
            | Self::Worker
            | Self::Collapsible
            | Self::Accordion => Category::Layout,
        }
    }

    /// Page title, used by the sidebar, the overview grid, and the window title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Text => "Text",
            Self::Badge => "Badge",
            Self::Progress => "Progress",
            Self::Image => "Image",
            Self::Divider => "Divider",
            Self::Button => "Button",
            Self::Toggles => "Toggle & Switch",
            Self::Selection => "Checkbox & Radio",
            Self::Slider => "Slider",
            Self::RangeSlider => "Range Slider",
            Self::TextFields => "TextInput & Textarea",
            Self::NumberInput => "Number Input",
            Self::Select => "Select",
            Self::Combobox => "Combobox",
            Self::ColorPicker => "Colour Picker",
            Self::Table => "Table",
            Self::VirtualList => "VirtualList",
            Self::Tree => "Tree",
            Self::Dialog => "Dialog",
            Self::Toast => "Toast",
            Self::Menu => "Menu",
            Self::Tooltip => "Tooltip",
            Self::Popover => "Popover",
            Self::Drawer => "Drawer",
            Self::ContextMenu => "Context Menu",
            Self::Cards => "Card & Tabs",
            Self::ScrollView => "ScrollView",
            Self::SplitPane => "SplitPane",
            Self::Worker => "Worker Wakeup",
            Self::Collapsible => "Collapsible",
            Self::Accordion => "Accordion",
        }
    }

    /// One-line description of what the page demonstrates.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Overview => "Every component Zelo ships, grouped the way the sidebar navigates.",
            Self::Text => {
                "The type scale, weights, alignment, and wrapping drawn by the CPU text engine."
            }
            Self::Badge => "Small status pills: an accent tint for information, neutral for idle.",
            Self::Progress => "A determinate bar with a percentage caption, driven by live state.",
            Self::Image => {
                "A decoded PNG and a raw RGBA8 texture, with Contain, Cover, and Fill scaling."
            }
            Self::Divider => "Hairline separators that keep a crisp single pixel at any DPR.",
            Self::Button => {
                "Primary, secondary, and ghost actions plus a disabled control, one activation path."
            }
            Self::Toggles => "A pill toggle and a spring-animated switch driven by Space or Enter.",
            Self::Selection => {
                "Checkbox and radio groups with checked state and a disabled sample."
            }
            Self::Slider => "A draggable slider with keyboard stepping and a live numeric value.",
            Self::RangeSlider => "A clamped, snapped range value with Home/End and arrow stepping.",
            Self::TextFields => {
                "Single-line and multi-line editing with selection, undo, and IME preedit."
            }
            Self::NumberInput => "A numeric field with steppers, clamping, and text sync.",
            Self::Select => "An anchored dropdown that announces its expanded state.",
            Self::Combobox => "A select field with an in-flow option panel and a chosen value.",
            Self::ColorPicker => "Hue, saturation, and value editing with a live swatch.",
            Self::Table => {
                "Sortable columns, row selection, and a scrolling body with hairline rows."
            }
            Self::VirtualList => {
                "One hundred thousand rows, of which only the viewport is mounted."
            }
            Self::Tree => "Expandable branches with arrow-key navigation between rows.",
            Self::Dialog => "A modal scrim that traps focus and dismisses on Escape.",
            Self::Toast => "A non-blocking pill that never steals focus from the page.",
            Self::Menu => "A command menu with shortcuts, a divider, and destructive rows.",
            Self::Tooltip => "A hover hint that floats under its trigger and stays on screen.",
            Self::Popover => "An anchored floating panel that dismisses on Escape.",
            Self::Drawer => "A slide-over sheet with a scrim and its own close action.",
            Self::ContextMenu => "A menu at the pointer, opened by right-click or the playground.",
            Self::Cards => "Nested surfaces plus a segmented tab strip that swaps the body.",
            Self::ScrollView => "A stateful scroll container with a draggable scrollbar thumb.",
            Self::SplitPane => "Nested horizontal and vertical splits with draggable handles.",
            Self::Worker => {
                "A real background thread that wakes a sleeping loop through the wakeup channel."
            }
            Self::Collapsible => "A disclosure whose collapsed body unmounts entirely.",
            Self::Accordion => "Exclusive sections: opening one closes the others.",
        }
    }

    /// AccessKit roles and state this page announces, shown as badges.
    #[must_use]
    pub const fn access(self) -> &'static [&'static str] {
        match self {
            Self::Overview => &["container", "text"],
            Self::Text => &["text", "wrapping"],
            Self::Badge => &["text", "pill"],
            Self::Progress => &["progress", "text"],
            Self::Image => &["image", "rgba8"],
            Self::Divider => &["separator"],
            Self::Button => &["button", "disabled"],
            Self::Toggles => &["switch", "toggle", "checked"],
            Self::Selection => &["checkbox", "radio", "disabled"],
            Self::Slider => &["slider", "numeric", "min/max"],
            Self::RangeSlider => &["slider", "numeric", "min/max"],
            Self::TextFields => &["text-input", "selection", "ime"],
            Self::NumberInput => &["numeric", "steppers"],
            Self::Select => &["menu", "expanded", "selected"],
            Self::Combobox => &["combo-box", "expanded", "selected"],
            Self::ColorPicker => &["slider", "numeric", "hue"],
            Self::Table => &["button", "checked", "sortable"],
            Self::VirtualList => &["scroll-view", "virtual"],
            Self::Tree => &["tree-item", "expanded", "selected"],
            Self::Dialog => &["dialog", "modal"],
            Self::Toast => &["button", "live-region"],
            Self::Menu => &["menu", "menuitem", "expanded"],
            Self::Tooltip => &["tooltip", "hover"],
            Self::Popover => &["dialog", "expanded"],
            Self::Drawer => &["dialog", "modal"],
            Self::ContextMenu => &["menu", "menuitem"],
            Self::Cards => &["container", "tab", "checked"],
            Self::ScrollView => &["slider", "scroll-view"],
            Self::SplitPane => &["slider", "numeric"],
            Self::Worker => &["live-region", "worker"],
            Self::Collapsible => &["expanded"],
            Self::Accordion => &["expanded"],
        }
    }

    /// True when the page belongs to `category`.
    #[must_use]
    pub const fn in_category(self, category: Category) -> bool {
        matches!(
            (self.category(), category),
            (Category::Overview, Category::Overview)
                | (Category::Display, Category::Display)
                | (Category::Inputs, Category::Inputs)
                | (Category::Data, Category::Data)
                | (Category::Overlays, Category::Overlays)
                | (Category::Layout, Category::Layout)
        )
    }

    /// True when the page title or its category matches a lower-case `query`.
    #[must_use]
    pub fn matches(self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        self.title().to_lowercase().contains(query)
            || self.category().title().to_lowercase().contains(query)
    }

    /// Page whose title is exactly `title`, used by the sidebar and overview chips.
    #[must_use]
    pub fn from_title(title: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|page| page.title().eq_ignore_ascii_case(title))
    }

    /// First page of `category`, which a category card jumps to.
    #[must_use]
    pub fn first_in(category: Category) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|page| page.in_category(category))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_unique_titled_and_grouped() {
        let mut titles: Vec<&str> = PageId::ALL.iter().map(|page| page.title()).collect();
        titles.sort_unstable();
        titles.dedup();
        assert_eq!(titles.len(), PageId::ALL.len(), "page titles are unique");

        for page in PageId::ALL {
            assert!(
                PageId::from_title(page.title()) == Some(page),
                "{} resolves from its title",
                page.title()
            );
            assert!(
                !page.description().is_empty() && !page.access().is_empty(),
                "{} documents itself",
                page.title()
            );
        }
        for category in Category::ALL {
            assert!(
                PageId::first_in(category).is_some(),
                "{category:?} holds a page"
            );
        }
    }

    #[test]
    fn filtering_matches_titles_and_categories_case_insensitively() {
        assert!(PageId::Text.matches(""));
        assert!(PageId::Text.matches("tex"));
        assert!(PageId::Text.matches("display"));
        assert!(PageId::Slider.matches("inputs"));
        assert!(!PageId::Slider.matches("overlay"));
    }
}
