//! Hiding a wrapper must repaint its descendants' painted extents
//! (PL-0003 phase 7): a child's shadow below the wrapper used to
//! survive the hide frame because emission dirtied only the hidden
//! node's own previous bounds. Removal under an offset grandparent
//! with an overflow-hidden parent had the twin bug: the detached
//! clip was translated bottom-up, clipping the removed child's
//! pixels out of the dirty rect.

use zelo::prelude::*;
use zelo_core::BoxShadow;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

fn dirty_covers<A: App, R: RenderBackend>(rt: &Runtime<A, R>, x: f32, y: f32) -> bool {
    rt.last_dirty()
        .as_slice()
        .iter()
        .any(|rect| rect.contains(Point::new(x, y)))
}

fn pixel<A: App, R: RenderBackend>(rt: &Runtime<A, R>, x: u32, y: u32) -> Option<Color> {
    rt.renderer().surface().pixel_at(x, y)
}

// ---------- (a) hiding a wrapper repaints a descendant's shadow ----------

struct ShadowCard {
    show: bool,
}

impl App for ShadowCard {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .key("root")
            .w(300.0)
            .h(300.0)
            .p(100.0)
            .bg(Color::WHITE)
            .child(
                col().key("wrap").visible(self.show).child(
                    El::new()
                        .w(60.0)
                        .h(60.0)
                        .bg(Color::WHITE)
                        .shadow(BoxShadow {
                            offset_x: 0.0,
                            offset_y: 20.0,
                            blur: 20.0,
                            spread: 0.0,
                            color: Color::BLACK,
                            inset: false,
                        }),
                ),
            )
    }

    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn hiding_wrapper_repaints_descendant_shadow_below_it() {
    let mut rt = Runtime::new(ShadowCard { show: true }, Size::new(300.0, 300.0));
    frame(&mut rt);
    let shaded = pixel(&rt, 130, 185).unwrap_or(Color::WHITE);
    assert!(
        shaded.r < 220,
        "shadow must be visible below the card before hiding, got {shaded:?}"
    );

    rt.app_mut().show = false;
    rt.rebuild();
    frame(&mut rt);

    assert!(
        dirty_covers(&rt, 130.0, 185.0),
        "hide frame must dirty the descendant shadow area below the wrapper, got {:?}",
        rt.last_dirty().as_slice()
    );
    let cleared = pixel(&rt, 130, 185).unwrap_or(Color::BLACK);
    assert_eq!(
        cleared,
        Color::WHITE,
        "shadow pixel must be repainted to the background after hiding"
    );

    // Nothing changed since the hide frame: the hidden subtree must
    // not re-dirty its old shadow area on the next frame.
    rt.rebuild();
    frame(&mut rt);
    assert!(
        !dirty_covers(&rt, 130.0, 185.0),
        "hidden subtree must not re-dirty itself every frame, got {:?}",
        rt.last_dirty().as_slice()
    );
}

// ---------- (b) removal under an offset grandparent + clipping parent ----------

struct OffsetRemoval {
    show: bool,
}

impl App for OffsetRemoval {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        // The victim overflows its small immediate parent, so the
        // parent's own repaint cannot mask a detached-clip error; the
        // clipping ancestor is the grandparent panel above it.
        let mut mid = col().key("mid").w(50.0).h(50.0);
        if self.show {
            mid = mid.child(
                El::new()
                    .key("victim")
                    .w(200.0)
                    .h(200.0)
                    .flex_shrink(0.0)
                    .bg(Color::BLACK),
            );
        }
        let panel = El::new()
            .key("panel")
            .overflow(Overflow::Hidden)
            .w(200.0)
            .h(200.0)
            .child(mid);
        col().key("root").w(300.0).h(300.0).bg(Color::WHITE).child(
            El::new()
                .key("gp")
                .offset(Point::new(50.0, 30.0))
                .w(300.0)
                .h(300.0)
                .child(panel),
        )
    }

    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn removal_under_offset_grandparent_clears_clipped_child_pixels() {
    let mut rt = Runtime::new(OffsetRemoval { show: true }, Size::new(300.0, 300.0));
    frame(&mut rt);
    // Victim on screen: grandparent offset (50, 30) + 200x200, clipped
    // by the panel at the same on-screen rect, so (240, 220) is inside
    // it — but outside both the small parent's repaint and the clip
    // translated without the grandparent offset.
    let painted = pixel(&rt, 240, 220).unwrap_or(Color::WHITE);
    assert_eq!(
        painted,
        Color::BLACK,
        "victim must be painted before removal"
    );

    rt.app_mut().show = false;
    rt.rebuild();
    frame(&mut rt);

    assert!(
        dirty_covers(&rt, 240.0, 220.0),
        "detached dirty must cover the removed child's on-screen pixels, got {:?}",
        rt.last_dirty().as_slice()
    );
    let cleared = pixel(&rt, 240, 220).unwrap_or(Color::BLACK);
    assert_eq!(
        cleared,
        Color::WHITE,
        "removed child's pixel must be cleared after removal"
    );
}
