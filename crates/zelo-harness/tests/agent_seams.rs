//! Agent seam tests (T31a/T31d): focus loss, IME, close veto, access
//! actions, label ambiguity, scale validation, and a real-Runtime
//! viewport audit.

use zelo::kit::TextEdit;
use zelo::prelude::*;
use zelo_harness::{AccessActionKind, Agent, HarnessError, HarnessTarget};

#[derive(Default)]
struct SeamApp {
    activations: usize,
    steps: Vec<i32>,
    focus_events: Vec<bool>,
    ime_texts: Vec<Option<String>>,
    themes: Vec<bool>,
    close_requests: usize,
    veto: bool,
    edit: Option<TextEdit>,
}

impl App for SeamApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = zelo::kit::Theme::dark();
        let slider = El::new()
            .role(SemanticRole::Slider)
            .key("vol")
            .label("Volume")
            .focusable(true)
            .numeric(0.5, 0.0, 1.0)
            .w(120.0)
            .h(20.0);
        let mut root = col()
            .w(300.0)
            .h(200.0)
            .children([El::button("Go").key("go").w(80.0).h(30.0), slider]);
        if let Some(edit) = &self.edit {
            root = root.child(edit.view_auto(&theme, true).key("field"));
        }
        root
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        match e {
            AppEvent::Activate { .. } => self.activations += 1,
            AppEvent::Step { direction, .. } => {
                self.steps.push(direction);
                return Update::Rebuild;
            }
            AppEvent::FocusChanged(focused) => self.focus_events.push(focused),
            AppEvent::ImePreedit { text, .. } => {
                self.ime_texts.push(text.clone());
                if let Some(edit) = &mut self.edit {
                    let _ = edit.display_text();
                }
            }
            AppEvent::ThemeChanged(dark) => self.themes.push(dark),
            AppEvent::CloseRequested => {
                self.close_requests += 1;
                if self.veto {
                    cx.cancel_close();
                }
            }
            _ => {}
        }
        Update::None
    }
}

fn seam_app() -> SeamApp {
    SeamApp {
        edit: Some(TextEdit::single_line().with_text("hello")),
        ..SeamApp::default()
    }
}

#[test]
fn focus_loss_seam_clears_press() -> Result<(), HarnessError> {
    let mut agent = Agent::new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 1.0);
    agent.frame();
    agent.click_label("Go")?;
    assert_eq!(agent.target().app().activations, 1);
    // Press without release, then lose window focus: release must not fire.
    let point = agent.label_center("Go").unwrap_or(Point::ZERO);
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.set_window_focus(false)?;
    agent.target_mut().pointer_up(point);
    agent.frame();
    assert_eq!(
        agent.target().app().activations,
        1,
        "release after focus loss must not activate"
    );
    assert_eq!(agent.target().app().focus_events.last(), Some(&false));
    Ok(())
}

#[test]
fn ime_and_theme_seams_deliver_events() -> Result<(), HarnessError> {
    let mut agent = Agent::new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 1.0);
    agent.frame();
    agent.ime_preedit(Some("あ".to_owned()), None)?;
    agent.theme_change(true)?;
    assert_eq!(agent.target().app().ime_texts, vec![Some("あ".to_owned())]);
    assert_eq!(agent.target().app().themes, vec![true]);
    agent.ime_preedit(None, None)?;
    assert_eq!(agent.target().app().ime_texts.len(), 2);
    Ok(())
}

#[test]
fn close_request_seam_honours_veto() -> Result<(), HarnessError> {
    let mut agent = Agent::new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 1.0);
    agent.frame();
    agent.target_mut().app_mut().veto = true;
    assert!(!agent.close_request()?, "vetoed close reports not-allowed");
    agent.target_mut().app_mut().veto = false;
    assert!(agent.close_request()?, "unvetoed close is allowed");
    assert_eq!(agent.target().app().close_requests, 2);
    Ok(())
}

#[test]
fn access_increment_seam_steps_slider() -> Result<(), HarnessError> {
    let mut agent = Agent::new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 1.0);
    agent.frame();
    agent.access_action_on("Volume", AccessActionKind::Increment)?;
    agent.access_action_on("Volume", AccessActionKind::Decrement)?;
    assert_eq!(agent.target().app().steps, vec![1, -1]);
    Ok(())
}

#[test]
fn ambiguous_label_is_an_error_and_nth_works() -> Result<(), HarnessError> {
    struct Dup;
    impl App for Dup {
        fn view(&mut self, _cx: &mut Cx<'_>) -> El {
            col()
                .w(200.0)
                .h(100.0)
                .children([El::button("Same").key("a"), El::button("Same").key("b")])
        }
        fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
            Update::None
        }
    }
    let mut agent = Agent::new(Runtime::new(Dup, Size::new(200.0, 100.0)), 1.0);
    agent.frame();
    let result = agent.click_label("Same");
    assert!(
        matches!(result, Err(HarnessError::AmbiguousLabel { count: 2, .. })),
        "expected AmbiguousLabel, got {result:?}"
    );
    agent.click_label_nth("Same", 1)?;
    Ok(())
}

#[test]
fn invalid_scale_is_rejected_and_sub_one_clamps() -> Result<(), HarnessError> {
    assert!(matches!(
        Agent::try_new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 0.0),
        Err(HarnessError::InvalidScale { .. })
    ));
    assert!(matches!(
        Agent::try_new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), f32::NAN),
        Err(HarnessError::InvalidScale { .. })
    ));
    let mut agent = Agent::new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 1.0);
    agent.frame();
    assert!(agent.resize(Size::new(300.0, 200.0), -1.0).is_err());
    agent.resize(Size::new(300.0, 200.0), 0.5)?;
    assert_eq!(
        agent.scale_factor(),
        1.0,
        "sub-1.0 scales clamp to 1.0 (the renderer minimum, V6-29)"
    );
    assert_eq!(
        agent.viewport_rect().width,
        300.0,
        "viewport_rect follows the window size set by resize"
    );
    Ok(())
}

#[test]
fn key_down_up_seams_split_press_and_release() -> Result<(), HarnessError> {
    let mut agent = Agent::new(Runtime::new(seam_app(), Size::new(300.0, 200.0)), 1.0);
    agent.frame();
    agent.press_key(Key::Tab)?;
    agent.key_down(Key::Enter, Modifiers::NONE)?;
    // Activation happens on the press (Enter path).
    assert_eq!(agent.target().app().activations, 1);
    agent.key_up(Key::Enter, Modifiers::NONE)?;
    assert_eq!(
        agent.target().app().activations,
        1,
        "release alone does not re-activate"
    );
    agent.key_repeat(Key::Enter, Modifiers::NONE)?;
    assert_eq!(
        agent.target().app().activations,
        1,
        "repeat does not re-activate"
    );
    Ok(())
}

#[test]
fn audit_viewports_runs_on_a_real_runtime() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(SeamApp::default(), Size::new(300.0, 200.0)),
        1.0,
    );
    agent.frame();
    let dir = std::env::temp_dir().join(format!("zelo-audit-seams-{}", std::process::id()));
    let specs = [
        zelo_harness::ViewportSpec {
            name: "small",
            size: Size::new(320.0, 240.0),
            scale_factor: 1.0,
        },
        zelo_harness::ViewportSpec {
            name: "large",
            size: Size::new(800.0, 600.0),
            scale_factor: 2.0,
        },
    ];
    let reports = agent.audit_viewports("seams", &dir, &specs)?;
    assert_eq!(reports.len(), 2);
    assert!(
        reports.iter().all(|r| r.violation_count == 0),
        "{reports:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

struct SweepApp {
    broken: bool,
}

impl App for SweepApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        if self.broken {
            // Zero-sized visible focusable control: a seeded violation.
            col()
                .w(200.0)
                .h(100.0)
                .child(El::button("Broken").key("broken").w(0.0).h(0.0))
        } else {
            col()
                .w(200.0)
                .h(100.0)
                .child(El::button("Fine").key("fine").w(80.0).h(24.0))
        }
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn sweep_reports_violations_for_a_broken_app_and_clean_for_a_fine_one()
-> Result<(), Box<dyn std::error::Error>> {
    let specs = [zelo_harness::ViewportSpec::new(
        "main",
        Size::new(300.0, 200.0),
        1.0,
    )];
    let broken = zelo_harness::sweep(
        |_spec| {
            Agent::new(
                Runtime::new(SweepApp { broken: true }, Size::new(300.0, 200.0)),
                1.0,
            )
        },
        &specs,
        2,
    );
    let broken = broken?;
    assert!(!broken.is_clean(), "broken app must not sweep clean");
    assert!(broken.violations > 0);

    let fine = zelo_harness::sweep(
        |_spec| {
            Agent::new(
                Runtime::new(SweepApp { broken: false }, Size::new(300.0, 200.0)),
                1.0,
            )
        },
        &specs,
        2,
    );
    let fine = fine?;
    assert!(fine.is_clean(), "fine app sweeps clean: {fine:?}");
    Ok(())
}
