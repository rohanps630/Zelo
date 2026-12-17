//! P1-02 shadow damage regression: incremental updates must erase the
//! complete previous primary and secondary shadow extents.

use zelo::cpu::CpuRenderer;

use zelo::prelude::*;
use zelo_core::BoxShadow;

const BG: Color = Color::rgb(245, 245, 245);

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

struct Scene {
    size: f32,
    present: bool,
    clipped: bool,
    shadows: bool,
}
impl App for Scene {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let card = El::new()
            .key("card")
            .at(80.0, 70.0)
            .w(self.size)
            .h(self.size)
            .bg(Color::WHITE);
        let card = if self.shadows {
            card.shadow(BoxShadow::new(0.0, 24.0, 18.0, 0.0, Color::BLACK))
                .shadow_secondary(BoxShadow::new(
                    18.0,
                    -8.0,
                    12.0,
                    3.0,
                    Color::rgb(90, 20, 20),
                ))
        } else {
            card
        };
        let mut host = col().key("host").w(100.0).h(100.0);
        if self.clipped {
            host = host.overflow(Overflow::Hidden);
        }
        if self.present {
            host = host.child(card);
        }
        col().w(240.0).h(220.0).bg(BG).child(host)
    }
    fn background(&self) -> Color {
        BG
    }
}

fn runtime(scene: Scene) -> Runtime<Scene, CpuRenderer> {
    Runtime::new(scene, Size::new(240.0, 220.0))
}

fn pixels(rt: &Runtime<Scene, CpuRenderer>) -> Vec<u8> {
    rt.renderer().surface().pixels().to_vec()
}

fn assert_matches_fresh(rt: &mut Runtime<Scene, CpuRenderer>, scene: Scene) {
    let mut fresh = runtime(scene);
    frame(&mut fresh);
    frame(rt);
    assert!(
        pixels(rt) == pixels(&fresh),
        "incremental image equals a fresh render"
    );
}

#[test]
fn shrinking_shadowed_node_clears_both_previous_shadow_extents() {
    let mut rt = runtime(Scene {
        size: 90.0,
        present: true,
        shadows: true,
        clipped: false,
    });
    frame(&mut rt);
    rt.app_mut().size = 28.0;
    rt.rebuild();
    assert_matches_fresh(
        &mut rt,
        Scene {
            size: 28.0,
            present: true,
            shadows: true,
            clipped: false,
        },
    );
}

#[test]
fn removing_shadowed_node_matches_fresh_scene() {
    let mut rt = runtime(Scene {
        size: 60.0,
        present: true,
        shadows: true,
        clipped: false,
    });
    frame(&mut rt);
    rt.app_mut().present = false;
    rt.rebuild();
    assert_matches_fresh(
        &mut rt,
        Scene {
            size: 60.0,
            present: false,
            shadows: true,
            clipped: false,
        },
    );
}

#[test]
fn clipped_shadow_removal_matches_fresh_scene() {
    let mut rt = runtime(Scene {
        size: 90.0,
        present: true,
        shadows: true,
        clipped: true,
    });
    frame(&mut rt);
    rt.app_mut().present = false;
    rt.rebuild();
    assert_matches_fresh(
        &mut rt,
        Scene {
            size: 90.0,
            present: false,
            shadows: true,
            clipped: true,
        },
    );
}

#[test]
fn dropping_both_layers_on_a_retained_card_erases_the_old_pixels() {
    let scene = |shadows| Scene {
        size: 42.0,
        present: true,
        clipped: false,
        shadows,
    };
    let mut rt = runtime(scene(true));
    frame(&mut rt);
    let before = pixels(&rt);
    rt.app_mut().shadows = false;
    rt.rebuild();
    assert_matches_fresh(&mut rt, scene(false));
    assert!(before != pixels(&rt));
    assert_eq!(rt.last_present(), zelo::app::PresentScope::Partial);
}
