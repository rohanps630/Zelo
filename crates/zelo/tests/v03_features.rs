//! End-to-end tests for v0.3.0 features: worker wakeup channel, `PaintCommand::Image`
//! (RGBA8 + PNG), draggable scrollbars, `SplitPane`, and `Table`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelo::app::{App, AppEvent, Cx, Runtime, Update, WorkerMessage};
use zelo::platform::{PlatformApp, PlatformEvent};
use zelo::prelude::*;
use zelo_harness::check_invariants;
use zelo_kit::{split_pane, table};

struct WorkerApp {
    status: String,
    rgba_img: Option<ImageId>,
    png_img: Option<ImageId>,
    split: SplitState,
    table_state: TableState,
    rows: Vec<Vec<String>>,
}

impl WorkerApp {
    fn new() -> Self {
        Self {
            status: "idle".to_owned(),
            rgba_img: None,
            png_img: None,
            split: SplitState::new(0.45),
            table_state: TableState::new(),
            rows: vec![
                vec!["alpha.rs".to_owned(), "12 KB".to_owned()],
                vec!["beta.rs".to_owned(), "4 KB".to_owned()],
                vec!["gamma.rs".to_owned(), "28 KB".to_owned()],
            ],
        }
    }
}

/// Encodes a solid-color 4x4 RGBA8 PNG in memory for testing `insert_image_png`.
fn solid_png(r: u8, g: u8, b: u8) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        let mut data = Vec::with_capacity(4 * 4 * 4);
        for _ in 0..16 {
            data.extend_from_slice(&[r, g, b, 255]);
        }
        writer.write_image_data(&data)?;
    }
    Ok(bytes)
}

impl App for WorkerApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        // Upload a 2x2 bright-green RGBA8 texture.
        let mut green = Vec::with_capacity(16);
        for _ in 0..4 {
            green.extend_from_slice(&[20, 220, 40, 255]);
        }
        self.rgba_img = cx.insert_image_rgba(2, 2, green);

        // Upload a 4x4 bright-red PNG texture.
        if let Ok(png_bytes) = solid_png(230, 30, 40) {
            self.png_img = cx.insert_image_png(&png_bytes).ok();
        }
    }

    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        let columns = [
            TableColumn::new("File", 160.0).sortable(),
            TableColumn::new("Size", 80.0).align(TextAlign::End),
        ];

        let mut left =
            col()
                .p(theme.space_md)
                .gap(theme.space_sm)
                .children([text(self.status.clone())
                    .font_size(theme.font_md)
                    .fg(theme.text)]);
        if let Some(id) = self.rgba_img {
            left = left.child(
                image(id)
                    .image_fit(ImageFit::Fill)
                    .w(40.0)
                    .h(40.0)
                    .radius(4.0),
            );
        }
        if let Some(id) = self.png_img {
            left = left.child(image(id).image_fit(ImageFit::Contain).w(40.0).h(40.0));
        }

        let right = col().p(theme.space_md).gap(theme.space_sm).child(table(
            &theme,
            &columns,
            &self.rows,
            &mut self.table_state,
            120.0,
            |idx| cx.state_of(&self.rows[idx][0]),
        ));

        col().w(640.0).h(320.0).bg(theme.bg).child(
            split_pane(
                &theme,
                SplitOrientation::Horizontal,
                "Split handle",
                &self.split,
                left,
                right,
                cx.state_of("Split handle"),
            )
            .flex_grow(1.0),
        )
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if let Ok(text) = message.downcast::<String>() {
            self.status = *text;
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn background_thread_wakes_runtime_and_delivers_typed_message() {
    let mut runtime = Runtime::new(WorkerApp::new(), Size::new(640.0, 320.0));
    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_clone = Arc::clone(&wakes);
    runtime.set_waker(Arc::new(move || {
        let _ = wakes_clone.fetch_add(1, Ordering::SeqCst);
    }));
    runtime.frame(640, 320);

    let sender = runtime.wakeup_sender();
    let handle = std::thread::spawn(move || {
        sender.send("loaded 42 items".to_owned());
    });
    assert!(handle.join().is_ok());
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        1,
        "worker invoked platform waker"
    );

    // PlatformEvent::Wakeup drains the queue and triggers a rebuild.
    assert!(runtime.on_event(PlatformEvent::Wakeup));
    runtime.frame(640, 320);
    assert_eq!(runtime.app().status, "loaded 42 items");
}

#[test]
fn rgba_and_png_images_render_pixels_and_split_table_pass_invariants() {
    let mut runtime = Runtime::new(WorkerApp::new(), Size::new(640.0, 320.0));
    runtime.frame(640, 320);

    assert!(runtime.app().rgba_img.is_some());
    assert!(runtime.app().png_img.is_some());

    // Verify both textures actually painted their distinct colors onto the framebuffer.
    let surface = runtime.renderer().surface();
    let mut saw_green = false;
    let mut saw_red = false;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if let Some(px) = surface.pixel_at(x, y) {
                if px.g > 200 && px.r < 40 && px.b < 60 {
                    saw_green = true;
                }
                if px.r > 210 && px.g < 50 && px.b < 60 {
                    saw_red = true;
                }
            }
        }
    }
    assert!(saw_green, "RGBA8 image painted green pixels");
    assert!(saw_red, "PNG image painted red pixels");

    // SplitPane + Table layout passes all Zelo geometry/contrast invariants.
    let violations = check_invariants(runtime.arena(), Rect::new(0.0, 0.0, 640.0, 320.0));
    assert!(violations.is_empty(), "violations: {violations:?}");
}
