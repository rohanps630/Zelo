//! Web mirror action forwarding at the runtime seam (Phase 4b):
//! the mirror cannot name AccessKit action types (no `accesskit`
//! dependency in `zelo-web`), so Click is forwarded as a primary
//! press/release at the node's centre and Focus by tabbing the
//! runtime ring to the node. This test proves both synthesised
//! paths against the real `Runtime` — the exact events
//! `zelo-web`'s bridge dispatches — including that a disabled
//! control never activates through the press/release path.

use zelo::prelude::*;

#[derive(Debug, Default)]
struct ContractApp {
    activations: Vec<Option<String>>,
}

impl App for ContractApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(320.0).h(200.0).children([
            El::button("Save").key("save").w(120.0).h(32.0),
            El::button("Off").key("off").disabled(true).w(120.0).h(32.0),
            El::new()
                .role(SemanticRole::TextInput)
                .key("name")
                .label("Name")
                .focusable(true)
                .text_display("Ada")
                .w(160.0)
                .h(28.0),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::Activate { label, .. } => {
                self.activations.push(label);
                Update::Rebuild
            }
            _ => Update::None,
        }
    }
}

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let size = rt.viewport();
    let scale = rt.scale_factor();
    rt.frame_with_dt(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
        1.0 / 60.0,
    );
}

fn center_of(arena: &Arena, label: &str) -> Option<Point> {
    let (id, _) = arena
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))?;
    let bounds = zelo_core::effective_bounds(arena, id)?;
    Some(Point::new(
        bounds.x + bounds.width * 0.5,
        bounds.y + bounds.height * 0.5,
    ))
}

/// The exact synthesis `zelo-web` performs for a mirror Click.
fn mirror_click(rt: &mut Runtime<ContractApp, impl RenderBackend>, label: &str) -> bool {
    let Some(center) = center_of(rt.arena(), label) else {
        return false;
    };
    rt.handle_app_event(AppEvent::PointerMoved(center));
    rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: center,
    });
    rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: center,
    });
    frame(rt);
    true
}

#[test]
fn mirror_click_synthesis_activates_only_enabled_controls() {
    let mut rt = Runtime::new(ContractApp::default(), Size::new(320.0, 200.0));
    frame(&mut rt);

    assert!(mirror_click(&mut rt, "Save"), "Save is mounted");
    assert_eq!(
        rt.app().activations,
        vec![Some("Save".to_owned())],
        "press/release at the centre activates through the pointer path"
    );

    assert!(mirror_click(&mut rt, "Off"), "disabled control is mounted");
    assert_eq!(
        rt.app().activations.len(),
        1,
        "a disabled control never activates through mirror click synthesis"
    );
}

#[test]
fn mirror_focus_synthesis_tabs_to_the_node_without_activating() {
    let mut rt = Runtime::new(ContractApp::default(), Size::new(320.0, 200.0));
    frame(&mut rt);

    // The bridge's Focus path: Tab until the ring reaches the node.
    let target = rt
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some("Save"))
        .map(|(id, _)| id);
    assert!(target.is_some(), "Save is mounted");
    for _ in 0..16 {
        if rt.arena().focused() == target {
            break;
        }
        rt.handle_app_event(AppEvent::KeyDown {
            key: KeyChord::new(Key::Tab),
        });
        frame(&mut rt);
    }
    assert_eq!(
        rt.arena().focused(),
        target,
        "tabbing reaches the mirror node"
    );
    assert_eq!(
        rt.focused_label(),
        Some("Save".to_owned()),
        "runtime focus names the mirrored control"
    );
    assert!(
        rt.app().activations.is_empty(),
        "focus forwarding alone never activates"
    );
}
