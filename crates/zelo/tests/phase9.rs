//! Phase 9 (H6/H7): the textarea caret stays in view while typing and
//! arrowing (H7, through the real `Cx::edit_text` path, not the model
//! alone), and the reference Records table's selected row paints no
//! stray edge pixel (H6).

use zelo::kit::{ClipboardText, TextEdit, Theme};
use zelo::prelude::*;
use zelo_core::effective_bounds;
use zelo_harness::{Agent, HarnessTarget};

// The journey runners are exercised by `reference_journeys.rs`; this
// binary drives the app directly, so its CLI-journey helpers are dead here.
#[allow(dead_code)]
#[path = "../examples/reference/main.rs"]
mod reference_app;

// ---------------------------------------------------------------------------
// H7: caret-follow through Cx::edit_text (Text + keys) and the kit key map.
// ---------------------------------------------------------------------------

struct Area {
    edit: TextEdit,
}

impl App for Area {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("root")
            .w(300.0)
            .h(140.0)
            .child(self.edit.view_auto(&theme, true).key("area"))
    }
    fn on_event(&mut self, e: AppEvent, cx: &mut Cx<'_>) -> Update {
        if cx.focused_key() == Some(NodeKey::path(&["root", "area"])) {
            let outcome = cx.edit_text(&mut self.edit, &e);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

/// Logical caret line geometry, mirroring `text_edit/viewport.rs`
/// (line height 1.32 * font size; font size is the model's 14px default).
fn caret_visible(edit: &TextEdit) -> bool {
    let line = edit.text()[..edit.cursor().min(edit.text().len())]
        .matches('\n')
        .count() as f32;
    let line_h = 14.0 * 1.32;
    let top = line * line_h;
    top >= edit.scroll_y() - 0.01 && top + line_h <= edit.scroll_y() + edit.viewport_height() + 0.01
}

#[test]
fn textarea_caret_stays_visible_while_typing_and_arrowing() -> Result<(), zelo_harness::HarnessError>
{
    let mut agent = Agent::new(
        Runtime::new(
            Area {
                edit: TextEdit::multiline(),
            },
            Size::new(300.0, 140.0),
        ),
        1.0,
    );
    agent.frame();
    agent.press_key(Key::Tab)?;
    // Type ten lines (Enter exercises the key path, text the Text path).
    for index in 1..=10 {
        agent.type_text(&format!("line{index}"))?;
        agent.press_key(Key::Enter)?;
        assert!(
            caret_visible(&agent.target().app().edit),
            "caret must stay in view while typing line {index} \
             (scroll_y={}, cursor={})",
            agent.target().app().edit.scroll_y(),
            agent.target().app().edit.cursor(),
        );
    }
    assert!(
        agent.target().app().edit.scroll_y() > 0.0,
        "ten lines in a 96px well must scroll the content"
    );

    // ArrowUp walks back up and the caret stays in view at every step.
    for _ in 0..3 {
        agent.press_key(Key::ArrowUp)?;
        assert!(
            caret_visible(&agent.target().app().edit),
            "caret must stay in view after ArrowUp"
        );
    }
    agent.press_key(Key::Home)?;
    assert!(
        caret_visible(&agent.target().app().edit),
        "caret must stay in view after Home"
    );
    agent.press_key(Key::End)?;
    assert!(
        caret_visible(&agent.target().app().edit),
        "caret must stay in view after End"
    );

    // Scroll away with the wheel, then typing brings the caret back.
    agent.scroll(0.0, -10_000.0)?;
    assert!(
        !caret_visible(&agent.target().app().edit),
        "wheel away must leave the caret out of view (test setup)"
    );
    agent.type_text("x")?;
    assert!(
        caret_visible(&agent.target().app().edit),
        "typing after wheeling away must scroll the caret back into view"
    );
    Ok(())
}

struct NoClipboard;

impl ClipboardText for NoClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        Ok(String::new())
    }
    fn set_text(&mut self, _text: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn multiline_home_key_scrolls_back_and_reports_changed() {
    // Caret already at the line start, scrolled far below it: Home moves
    // neither text nor caret, so only the scroll follow can mark changed.
    let mut edit = TextEdit::multiline().with_text("a\nb\nc\nd\ne\nf\ng\nh");
    edit.set_cursor(0);
    edit.scroll_by(10_000.0);
    assert!(edit.scroll_y() > 0.0, "setup: scrolled away from the caret");
    let outcome = edit.handle_key(KeyChord::new(Key::Home), &mut NoClipboard);
    assert_eq!(edit.scroll_y(), 0.0, "Home scrolls the caret line back in");
    assert!(
        outcome.changed,
        "a scroll-only caret-follow must report changed (repaint due)"
    );
}

// ---------------------------------------------------------------------------
// H6: selected-row edge pixel on the 1x surface.
// ---------------------------------------------------------------------------

fn settle(agent: &mut Agent<Runtime<reference_app::ReferenceApp>>) {
    for _ in 0..24 {
        if !agent.frame() {
            return;
        }
    }
}

fn pixel(agent: &Agent<Runtime<reference_app::ReferenceApp>>, x: f32, y: f32) -> Color {
    let surface = agent.target().surface();
    let width = surface.width() as usize;
    let at = ((y.floor() as usize) * width + x.floor() as usize) * 4;
    let pixels = surface.pixels();
    Color::rgb(
        pixels.get(at).copied().unwrap_or(0),
        pixels.get(at + 1).copied().unwrap_or(0),
        pixels.get(at + 2).copied().unwrap_or(0),
    )
}

#[test]
fn selected_record_row_has_no_stray_edge_pixel() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(reference_app::ReferenceApp::new(), Size::new(1280.0, 800.0)),
        1.0,
    );
    settle(&mut agent);
    agent.click_label("Records")?;
    settle(&mut agent);
    let first = agent.target().app().record_at(0).map(|record| {
        (
            record.id,
            format!("{} {} {}", record.name, record.size, record.kind),
        )
    });
    let (first_id, first_label) = first.ok_or("first record mounted")?;
    agent.click_label(&first_label)?;
    settle(&mut agent);
    assert_eq!(
        agent.target().app().selected_id,
        Some(first_id),
        "the first row is selected"
    );

    let arena = agent.arena();
    let row = arena
        .iter()
        .find(|(_, node)| {
            node.visible && node.role == SemanticRole::TableRow && node.checked == Some(true)
        })
        .and_then(|(id, _)| effective_bounds(arena, id))
        .ok_or("selected row bounds")?;
    // Scan the row's bottom strip (below the centred text) end to
    // end: every fully-covered column must carry the interior colour.
    // The H6 defect was a stray brighter pixel at the row edges where
    // the translucent tint let the container border bleed through.
    let y = row.y + row.height - 3.0;
    let interior = pixel(&agent, row.x + row.width * 0.5, y);
    let mut stray: Vec<(i32, Color)> = Vec::new();
    let x0 = row.x.ceil() as i32;
    let x1 = row.right().ceil() as i32 - 1;
    for x in x0..=x1 {
        let color = pixel(&agent, x as f32, y);
        if color != interior {
            stray.push((x, color));
        }
    }
    assert!(
        stray.is_empty(),
        "selected row strip must be one flat colour (row {row:?}, interior \
         {interior:?}); first strays: {:?}",
        &stray[..stray.len().min(6)]
    );
    Ok(())
}
