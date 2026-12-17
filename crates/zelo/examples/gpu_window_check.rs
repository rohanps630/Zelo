//! Opt-in native smoke test. Runs on the main thread, as required by AppKit.
//! cargo run -p zelo --features gpu --example gpu_window_check

use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};
use zelo::app::PresentScope;
use zelo::prelude::*;
use zelo_gpu::{GpuRenderer, SharedGpu, WgpuPresenter};

struct Scene;
impl App for Scene {
    fn view(&mut self, _: &mut Cx<'_>) -> El {
        col()
            .bg(Color::rgb(25, 65, 110))
            .child(text("Zelo GPU redraw check"))
    }
}

struct Check {
    window: Arc<Window>,
    shared: Arc<SharedGpu>,
    rt: Runtime<Scene, GpuRenderer>,
    presenter: Option<WgpuPresenter>,
    clean: usize,
    initial: PhysicalSize<u32>,
    resized: bool,
    rebuilt: bool,
    restore: Option<Instant>,
    done: bool,
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

impl Check {
    fn new(events: &ActiveEventLoop) -> Result<Self> {
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Zelo GPU redraw check")
                    .with_inner_size(PhysicalSize::new(480, 320)),
            )?,
        );
        let initial = window.inner_size();
        let shared = Arc::new(SharedGpu::new());
        let presenter = WgpuPresenter::new_with_shared(
            shared.clone(),
            window.clone(),
            initial.width,
            initial.height,
        )?;
        let renderer = GpuRenderer::with_shared(shared.clone(), initial.width, initial.height);
        let rt = Runtime::with_backend(Scene, Size::new(480., 320.), renderer);
        window.request_redraw();
        Ok(Self {
            window,
            shared,
            rt,
            presenter: Some(presenter),
            clean: 0,
            initial,
            resized: false,
            rebuilt: false,
            restore: None,
            done: false,
        })
    }

    fn draw(&mut self) -> Result<()> {
        if self.restore.is_some() {
            return Ok(());
        }
        let size = self.window.inner_size();
        let (w, h) = (size.width, size.height);
        if w == 0 || h == 0 {
            return Ok(());
        }
        let rebuild = self.resized && !self.rebuilt;
        if rebuild {
            self.presenter = None;
            self.presenter = Some(WgpuPresenter::new_with_shared(
                self.shared.clone(),
                self.window.clone(),
                w,
                h,
            )?);
            self.rebuilt = true;
        }
        self.rt.set_viewport(Size::new(w as f32, h as f32), 1.0);
        self.rt.frame(w, h);
        if let Some(error) = self.rt.last_error() {
            return Err(error.to_owned().into());
        }
        if !self.rt.renderer().is_gpu() || self.rt.renderer().mirror_allocated_bytes() > 4 {
            return Err("direct GPU frame fell back to CPU".into());
        }
        let presenter = self.presenter.as_mut().ok_or("no presenter")?;
        presenter.resize(w, h)?;
        // A placeholder mirror cannot satisfy CPU staging for this extent.
        presenter.present(self.rt.renderer().surface().pixels())?;
        if rebuild {
            if self.rt.last_present() != PresentScope::Full {
                return Err("missing rebuild repaint".into());
            }
        } else if self.rebuilt && self.rt.last_present() == PresentScope::None {
            self.done = true;
            return Ok(());
        } else if size != self.initial && self.clean >= 100 {
            self.resized = true;
            self.window.set_minimized(true);
            self.restore = Some(Instant::now() + Duration::from_millis(700));
            return Ok(());
        } else if self.rt.last_present() == PresentScope::None {
            self.clean += 1;
            if self.clean == 100 {
                let _ = self.window.request_inner_size(PhysicalSize::new(540, 360));
            }
        }
        self.window.request_redraw();
        Ok(())
    }
}

#[derive(Default)]
struct Runner {
    check: Option<Check>,
    error: Option<String>,
    timeout: Option<Instant>,
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.check.is_some() {
            return;
        }
        self.timeout = Some(Instant::now() + Duration::from_secs(30));
        match Check::new(events) {
            Ok(check) => self.check = Some(check),
            Err(e) => {
                self.error = Some(e.to_string());
                events.exit();
            }
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(check) = &mut self.check else {
            return;
        };
        if matches!(event, WindowEvent::CloseRequested) {
            events.exit();
        }
        if matches!(event, WindowEvent::RedrawRequested) {
            if let Err(e) = check.draw() {
                self.error = Some(e.to_string());
                events.exit();
            }
            if check.done {
                events.exit();
            }
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(end) = self.timeout else {
            return;
        };
        if Instant::now() >= end {
            self.error = Some("window check timed out".into());
            events.exit();
            return;
        }
        events.set_control_flow(ControlFlow::WaitUntil(end));
        if let Some(check) = &mut self.check
            && let Some(when) = check.restore
        {
            if Instant::now() >= when {
                check.restore = None;
                check.window.set_minimized(false);
                check.window.request_redraw();
            } else {
                events.set_control_flow(ControlFlow::WaitUntil(when.min(end)));
            }
        }
    }
}

fn main() -> Result<()> {
    let mut runner = Runner::default();
    EventLoop::new()?.run_app(&mut runner)?;
    if let Some(error) = runner.error {
        return Err(error.into());
    }
    if !runner.check.is_some_and(|check| check.done) {
        return Err("window check interrupted".into());
    }
    println!(
        "PASS: 100 clean direct redraws, resize, minimize/restore requests, presenter recreation"
    );
    Ok(())
}
