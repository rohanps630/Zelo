//! Focused regression tests for `App::init`, `Ctrl+Tab` keymap precedence,
//! AccessKit `Action::Focus`, stale hover pruning, and disabled input cursors.

use accesskit::{Action, ActionRequest, NodeId as AccessNodeId, TreeId};
use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::platform::{CursorIcon, PlatformApp, PlatformEvent};
use zelo::prelude::*;

const SWITCH_TAB: ActionId = ActionId::new("ergonomics.switch_tab");

struct InitAndShortcutApp {
    ready: bool,
    switched: u32,
    disable_button: bool,
}

impl App for InitAndShortcutApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        self.ready = true;
        cx.keymap.bind(
            None,
            KeyChord::with_modifiers(Key::Tab, Modifiers::CTRL),
            SWITCH_TAB,
        );
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let label = if self.ready { "Ready" } else { "Stale" };
        col().key("root").p(8.0).gap(8.0).children([
            button(label)
                .key("btn")
                .w(120.0)
                .h(32.0)
                .disabled(self.disable_button),
            El::new()
                .key("input")
                .role(SemanticRole::TextInput)
                .focusable(false)
                .disabled(true)
                .w(120.0)
                .h(32.0),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if event == AppEvent::Text("disable".to_owned()) {
            self.disable_button = true;
            return Update::Rebuild;
        }
        Update::None
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == SWITCH_TAB {
            self.switched = self.switched.saturating_add(1);
            return Update::Rebuild;
        }
        Update::None
    }
}

fn center_of(runtime: &Runtime<InitAndShortcutApp>, key: NodeKey) -> Option<(NodeId, Point)> {
    runtime
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.key == Some(key))
        .map(|(id, node)| {
            (
                id,
                Point::new(
                    node.bounds.x + node.bounds.width * 0.5,
                    node.bounds.y + node.bounds.height * 0.5,
                ),
            )
        })
}

#[test]
fn init_runs_before_first_view_and_ctrl_tab_reaches_keymap() {
    let mut runtime = Runtime::new(
        InitAndShortcutApp {
            ready: false,
            switched: 0,
            disable_button: false,
        },
        Size::new(300.0, 200.0),
    );
    runtime.frame(300, 200);

    // `init()` ran before the first `view()`, so frame 1 already renders "Ready".
    let btn_key = NodeKey::path(&["root", "btn"]);
    let btn_label = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.key == Some(btn_key))
        .and_then(|(_, node)| node.label.clone());
    assert_eq!(btn_label.as_deref(), Some("Ready"));

    // `Ctrl+Tab` resolves to the keymap action instead of moving focus.
    assert!(runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::CTRL,
        repeat: false,
    }));
    assert_eq!(runtime.app().switched, 1);
    assert_eq!(runtime.focused_key(), None);
}

#[test]
fn accesskit_focus_stale_hover_pruning_and_disabled_input_cursor() {
    let mut runtime = Runtime::new(
        InitAndShortcutApp {
            ready: false,
            switched: 0,
            disable_button: false,
        },
        Size::new(300.0, 200.0),
    );
    runtime.frame(300, 200);

    let btn_key = NodeKey::path(&["root", "btn"]);
    let input_key = NodeKey::path(&["root", "input"]);
    let Some((btn_id, btn_pos)) = center_of(&runtime, btn_key) else {
        return;
    };
    let Some((input_id, input_pos)) = center_of(&runtime, input_key) else {
        return;
    };

    // AccessKit Action::Focus focuses an enabled control and ignores a disabled one.
    assert!(runtime.on_access_action(ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: AccessNodeId(btn_id.raw()),
        data: None,
    }));
    assert_eq!(runtime.focused_key(), Some(btn_key));
    assert!(!runtime.on_access_action(ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: AccessNodeId(input_id.raw()),
        data: None,
    }));
    assert_eq!(runtime.focused_key(), Some(btn_key));

    // A disabled TextInput keeps the default cursor instead of an I-beam.
    runtime.on_event(PlatformEvent::PointerMoved(input_pos));
    assert_eq!(runtime.cursor_icon(), CursorIcon::Default);

    // Hovering a control that then becomes disabled drops stale hover on rebuild.
    runtime.on_event(PlatformEvent::PointerMoved(btn_pos));
    assert_eq!(runtime.hovered_key(), Some(btn_key));
    runtime.on_event(PlatformEvent::TextCommitted("disable".to_owned()));
    runtime.frame(300, 200);
    assert_eq!(runtime.hovered_key(), None);
    assert_eq!(runtime.focused_key(), None);
}
