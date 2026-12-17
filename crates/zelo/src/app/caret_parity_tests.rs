use super::{App, AppEvent, Cx, Runtime, Update, WorkerMessage, caret::CARET_BLINK_PERIOD};
use std::time::Duration;
use zelo_core::{Key, KeyChord, Modifiers, Size};
use zelo_kit::{El, TextEdit, Theme, col};

struct Field(usize);

impl App for Field {
    fn view(&mut self, _: &mut Cx<'_>) -> El {
        col().key("root").child(
            TextEdit::single_line()
                .view_auto(&Theme::dark(), true)
                .key("input"),
        )
    }

    fn on_message(&mut self, _: WorkerMessage, _: &mut Cx<'_>) -> Update {
        self.0 += 1;
        Update::None
    }
}

#[test]
fn caret_toggles_rearms_and_stays_internal_on_both_clocks() {
    for wall in [false, true] {
        let mut rt = Runtime::new(Field(0), Size::new(300.0, 80.0));
        if !wall {
            rt.advance_timers(Duration::ZERO);
        }
        rt.frame_with_dt(300, 80, 0.0);
        rt.handle_app_event(AppEvent::KeyDown {
            key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
        });
        rt.frame_with_dt(300, 80, 0.0);
        assert!(rt.caret_visible && rt.caret_timer.is_some());
        for visible in [false, true] {
            let before = rt.caret_timer;
            if wall {
                rt.rewind_timer_wall_clock(CARET_BLINK_PERIOD);
                rt.fire_due_timers();
            } else {
                rt.advance_timers(CARET_BLINK_PERIOD);
            }
            assert_eq!(rt.caret_visible, visible, "wall={wall}");
            assert!(rt.caret_timer.is_some() && rt.caret_timer != before);
            assert!(rt.wants_paint_frame());
            assert_eq!(rt.app().0, 0);
            rt.frame_with_dt(300, 80, 0.0);
        }
        rt.handle_app_event(AppEvent::FocusChanged(false));
        assert!(!rt.caret_visible && rt.caret_timer.is_none());
    }
}
