//! Recipe: a panel that slides open with a spring — the app owns a
//! `SpringTrack`, steps it in `on_tick` until settled, and paints the
//! panel at a transform offset (paint-only: no layout per frame).
//! Reduce Motion snaps the track straight to its target.
//! Run with `cargo run -p zelo --example recipe_animation`.

use std::process::ExitCode;

use zelo::prelude::*;

/// Toggle payload (D1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Toggle,
}

/// Spring value 0 (closed) .. 1 (open), stepped from `on_tick`.
#[derive(Debug)]
pub struct AnimApp {
    pub spring: SpringTrack,
    pub open: bool,
}

impl AnimApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            spring: SpringTrack::new(0.0, SpringConfig::SNAPPY),
            open: false,
        }
    }
}

impl Default for AnimApp {
    fn default() -> Self {
        Self::new()
    }
}

impl App for AnimApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let progress = self.spring.value.clamp(0.0, 1.0);
        let panel_x = (1.0 - progress) * 480.0;
        row()
            .key("root")
            .gap(theme.space_md)
            .p(theme.space_xl)
            .children([
                button("Toggle panel").on_press(Msg::Toggle),
                col()
                    .key("panel")
                    .w(280.0)
                    .h(200.0)
                    .bg(theme.surface_elevated)
                    .radius(theme.radius_md)
                    .p(theme.space_md)
                    .offset(Point::new(panel_x, 0.0))
                    .children([
                        text("Panel").font_size(theme.font_lg).fg(theme.text),
                        text("It slides; layout never recomputes.").fg(theme.text_secondary),
                    ]),
            ])
    }

    fn on_tick(&mut self, dt: f32, cx: &mut Cx<'_>) -> Update {
        if cx.accessibility().reduce_motion {
            self.spring.value = self.spring.target;
            self.spring.velocity = 0.0;
            return Update::None;
        }
        if self.spring.step(dt) {
            Update::Rebuild
        } else {
            Update::None
        }
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Toggle) {
            self.open = !self.open;
            self.spring.set_target(if self.open { 1.0 } else { 0.0 });
        }
        Update::None // Element messages rebuild automatically (D2).
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Spring panel").size(640.0, 360.0);
    match run(options, AnimApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("animation example error: {error}");
            ExitCode::FAILURE
        }
    }
}
