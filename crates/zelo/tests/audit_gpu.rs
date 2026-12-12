//! Audit GPU-vs-CPU regression tests (G1..G6). Run with `--features gpu`.
#![cfg(feature = "gpu")]
use std::path::Path;
use std::time::Instant;

use zelo::catalog::{Catalog, PageId};
use zelo::cpu::SurfaceBuffer;
use zelo::gpu::GpuRenderer;
use zelo::prelude::*;
use zelo_harness::Agent;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

fn diff(a: &SurfaceBuffer, b: &SurfaceBuffer, tol: u8) -> usize {
    if a.width() != b.width() || a.height() != b.height() {
        return usize::MAX;
    }
    a.pixels()
        .chunks(4)
        .zip(b.pixels().chunks(4))
        .filter(|(x, y)| {
            x.iter()
                .zip(y.iter())
                .take(3)
                .any(|(p, q)| p.abs_diff(*q) > tol)
        })
        .count()
}

fn px(s: &SurfaceBuffer, x: u32, y: u32) -> Option<Color> {
    s.pixel_at(x, y)
}

fn pair<A: App>(make: impl Fn() -> A, size: Size) -> Option<(Runtime<A>, Runtime<A, GpuRenderer>)> {
    let gpu = GpuRenderer::try_new(size.width as u32, size.height as u32)?;
    let mut g = Runtime::with_backend(make(), size, gpu);
    let mut c = Runtime::new(make(), size);
    frame(&mut c);
    frame(&mut g);
    Some((c, g))
}

struct Texts {
    labels: [&'static str; 2],
}
impl App for Texts {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .w(400.0)
            .h(300.0)
            .bg(Color::WHITE)
            .gap(8.0)
            .p(8.0)
            .children(
                self.labels
                    .iter()
                    .enumerate()
                    .map(|(i, l)| text(*l).key(i).fg(Color::BLACK).font_size(24.0)),
            )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn g1_textured_bind_groups_follow_the_texture() {
    let Some((mut c, mut g)) = pair(
        || Texts {
            labels: ["AAAA", "BBBB"],
        },
        Size::new(400.0, 300.0),
    ) else {
        println!("G1 SKIPPED: no adapter");
        return;
    };
    let d1 = diff(c.renderer().surface(), g.renderer().surface(), 40);
    c.app_mut().labels = ["CCCC", "DDDD"];
    g.app_mut().labels = ["CCCC", "DDDD"];
    c.rebuild();
    g.rebuild();
    frame(&mut c);
    frame(&mut g);
    let d2 = diff(c.renderer().surface(), g.renderer().surface(), 40);
    // Second, a third frame with the original labels again.
    c.app_mut().labels = ["AAAA", "BBBB"];
    g.app_mut().labels = ["AAAA", "BBBB"];
    c.rebuild();
    g.rebuild();
    frame(&mut c);
    frame(&mut g);
    let d3 = diff(c.renderer().surface(), g.renderer().surface(), 40);
    println!("G1 cpu-vs-gpu differing px: frame1={d1} after relabel={d2} after relabel back={d3}");
    assert!(
        d2 <= d1 + 50,
        "GPU drew stale textures after the text changed"
    );
}

struct Grad;
impl App for Grad {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut g = LinearGradient::two_stop(90.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        for i in 1..11 {
            let c = if i % 2 == 0 {
                Color::rgb(255, 0, 0)
            } else {
                Color::rgb(0, 255, 0)
            };
            g = g.with_stop(GradientStop::new(i as f32 / 11.0, c));
        }
        col()
            .w(400.0)
            .h(100.0)
            .bg(Color::WHITE)
            .child(El::new().w(360.0).h(40.0).gradient(g))
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn g2_gradient_with_12_stops_matches_cpu() {
    let Some((c, g)) = pair(|| Grad, Size::new(400.0, 100.0)) else {
        println!("G2 SKIPPED");
        return;
    };
    let d = diff(c.renderer().surface(), g.renderer().surface(), 40);
    let probe: Vec<_> = [40u32, 180, 300, 340]
        .iter()
        .map(|x| {
            (
                px(c.renderer().surface(), *x, 20),
                px(g.renderer().surface(), *x, 20),
            )
        })
        .collect();
    println!("G2 differing px={d}; (cpu,gpu) at x=40,180,300,340: {probe:?}");
    assert!(d < 200, "GPU gradient diverges from CPU past 8 stops");
}

struct Img {
    id: Option<ImageId>,
}
impl App for Img {
    fn init(&mut self, cx: &mut Cx<'_>) {
        let pixels: Vec<u8> = std::iter::repeat_n([255u8, 0, 0, 255], 40 * 20)
            .flatten()
            .collect();
        self.id = cx.insert_image_rgba(40, 20, pixels);
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut img = El::new().w(100.0).h(100.0).image_fit(ImageFit::Contain);
        if let Some(id) = self.id {
            img = img.image(id);
        }
        col().w(200.0).h(200.0).bg(Color::WHITE).child(img)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn g3_image_contain_matches_cpu() {
    let Some((c, g)) = pair(|| Img { id: None }, Size::new(200.0, 200.0)) else {
        println!("G3 SKIPPED");
        return;
    };
    let top = (
        px(c.renderer().surface(), 50, 5),
        px(g.renderer().surface(), 50, 5),
    );
    let mid = (
        px(c.renderer().surface(), 50, 50),
        px(g.renderer().surface(), 50, 50),
    );
    println!("G3 Contain 40x20 in 100x100: (cpu,gpu) at (50,5)={top:?} at (50,50)={mid:?}");
    assert_eq!(top.0, top.1, "GPU ignores ImageFit::Contain");
}

struct Mono;
impl App for Mono {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(400.0).h(80.0).bg(Color::WHITE).child(
            text("iiiiiiiiii WWW")
                .fg(Color::BLACK)
                .font_size(20.0)
                .text_wrap(false)
                .font_family(FontFamily::Monospace),
        )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn g4_monospace_text_matches_cpu() {
    let Some((c, g)) = pair(|| Mono, Size::new(400.0, 80.0)) else {
        println!("G4 SKIPPED");
        return;
    };
    let ink = |s: &SurfaceBuffer| {
        let mut max_x = 0;
        for y in 0..s.height() {
            for x in 0..s.width() {
                if px(s, x, y).is_some_and(|p| p.r < 128) {
                    max_x = max_x.max(x);
                }
            }
        }
        max_x
    };
    let (ci, gi) = (ink(c.renderer().surface()), ink(g.renderer().surface()));
    let d = diff(c.renderer().surface(), g.renderer().surface(), 40);
    println!("G4 rightmost ink x: cpu={ci} gpu={gi}; differing px={d}");
    assert!(
        ci.abs_diff(gi) <= 2,
        "GPU rendered monospace text with another face"
    );
}

struct Clip;
impl App for Clip {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).bg(Color::WHITE).child(
            El::new()
                .w(200.0)
                .h(100.0)
                .overflow(Overflow::Hidden)
                .child(
                    El::new()
                        .w(200.0)
                        .h(250.0)
                        .overflow(Overflow::Hidden)
                        .radius(8.0)
                        .bg(Color::rgb(255, 0, 0)),
                ),
        )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn g5_rounded_clip_stays_inside_parent_clip() {
    let Some((c, g)) = pair(|| Clip, Size::new(300.0, 300.0)) else {
        println!("G5 SKIPPED");
        return;
    };
    let probe = (
        px(c.renderer().surface(), 100, 150),
        px(g.renderer().surface(), 100, 150),
    );
    println!("G5 (cpu,gpu) at (100,150), below the 100px-tall clip: {probe:?}");
    assert_eq!(
        probe.0, probe.1,
        "rounded child clip escaped its parent's clip on GPU"
    );
}

struct Many {
    n: usize,
    tick: u32,
}
impl App for Many {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .w(1200.0)
            .h(900.0)
            .bg(Color::WHITE)
            .child(text(format!("tick {}", self.tick)).fg(Color::BLACK))
            .child(
                row()
                    .wrap(FlexWrap::Wrap)
                    .gap(2.0)
                    .children((0..self.n).map(|i| {
                        text(format!("c{i}"))
                            .key(i)
                            .fg(Color::BLACK)
                            .font_size(10.0)
                    })),
            )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

struct ClipContent;
impl App for ClipContent {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).bg(Color::WHITE).child(
            El::new()
                .w(200.0)
                .h(100.0)
                .overflow(Overflow::Hidden)
                .child(
                    El::new()
                        .w(200.0)
                        .h(250.0)
                        .flex_shrink(0.0)
                        .overflow(Overflow::Hidden)
                        .radius(8.0)
                        .child(
                            El::new()
                                .w(200.0)
                                .h(250.0)
                                .flex_shrink(0.0)
                                .bg(Color::rgb(255, 0, 0)),
                        ),
                ),
        )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn g5b_content_inside_rounded_clip_stays_inside_parent_clip() {
    let Some((c, g)) = pair(|| ClipContent, Size::new(300.0, 300.0)) else {
        println!("G5b SKIPPED");
        return;
    };
    let below = (
        px(c.renderer().surface(), 100, 150),
        px(g.renderer().surface(), 100, 150),
    );
    let inside = (
        px(c.renderer().surface(), 100, 50),
        px(g.renderer().surface(), 100, 50),
    );
    println!("G5b below-parent-clip (cpu,gpu)={below:?}; inside (cpu,gpu)={inside:?}");
    assert_eq!(
        below.0, below.1,
        "rounded clip content escaped parent clip on GPU"
    );
    assert_eq!(below.1, Some(Color::WHITE));
    assert_eq!(inside.0, inside.1);
    assert_eq!(inside.1, Some(Color::rgb(255, 0, 0)));
}

#[test]
fn g6_gpu_frame_cost_with_many_text_runs() {
    let mut measured: Vec<(usize, f64)> = Vec::new();
    for n in [200usize, 300, 400] {
        let Some((mut c, mut g)) = pair(|| Many { n, tick: 0 }, Size::new(1200.0, 900.0)) else {
            println!("G6 SKIPPED");
            return;
        };
        // Warm both caches.
        for _ in 0..3 {
            g.app_mut().tick += 1;
            g.rebuild();
            frame(&mut g);
        }
        let start = Instant::now();
        for _ in 0..10 {
            g.app_mut().tick += 1;
            g.rebuild();
            frame(&mut g);
        }
        let gpu_ms = start.elapsed().as_secs_f64() * 100.0;
        let start = Instant::now();
        for _ in 0..10 {
            c.app_mut().tick += 1;
            c.rebuild();
            frame(&mut c);
        }
        let cpu_ms = start.elapsed().as_secs_f64() * 100.0;
        println!(
            "G6 n={n} text runs: gpu {gpu_ms:.1} ms/frame, cpu {cpu_ms:.1} ms/frame (headless, readback incl.)"
        );
        measured.push((n, gpu_ms));
    }
    // T18: no eviction cliff across the old 256-entry cap. Release-only:
    // debug timings are not meaningful budgets.
    if !cfg!(debug_assertions)
        && let Some((_, base)) = measured.first()
    {
        for (n, ms) in &measured[1..] {
            assert!(
                *ms <= base * 2.0 + 2.0,
                "n={n} frame cost {ms:.1} ms exceeds 2x of n=200 ({base:.1} ms): eviction cliff"
            );
        }
    }
}

struct FitApp {
    id: Option<ImageId>,
    fit: ImageFit,
    wide: bool,
}

impl App for FitApp {
    fn init(&mut self, cx: &mut Cx<'_>) {
        // Non-uniform image: left half red, right half blue (40x20), or a
        // 64x64 checkerboard for the downscale test.
        self.id = if self.wide {
            let mut px = Vec::with_capacity(64 * 64 * 4);
            for y in 0..64u32 {
                for x in 0..64u32 {
                    let v = if (x / 8 + y / 8) % 2 == 0 { 255 } else { 0 };
                    px.extend_from_slice(&[v, v, v, 255]);
                }
            }
            cx.insert_image_rgba(64, 64, px)
        } else {
            let mut px = Vec::with_capacity(40 * 20 * 4);
            for y in 0..20u32 {
                for x in 0..40u32 {
                    let _ = y;
                    if x < 20 {
                        px.extend_from_slice(&[255, 0, 0, 255]);
                    } else {
                        px.extend_from_slice(&[0, 0, 255, 255]);
                    }
                }
            }
            cx.insert_image_rgba(40, 20, px)
        };
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let box_px = if self.wide { 16.0 } else { 100.0 };
        let mut img = El::new().w(box_px).h(box_px).image_fit(self.fit);
        if let Some(id) = self.id {
            img = img.image(id);
        }
        col().w(200.0).h(200.0).bg(Color::WHITE).child(img)
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn image_fit_modes_match_cpu() {
    for fit in [ImageFit::Fill, ImageFit::Contain, ImageFit::Cover] {
        let Some((c, g)) = pair(
            || FitApp {
                id: None,
                fit,
                wide: false,
            },
            Size::new(200.0, 200.0),
        ) else {
            println!("fit SKIPPED for {fit:?}");
            return;
        };
        let d = diff(c.renderer().surface(), g.renderer().surface(), 40);
        println!("fit {fit:?}: differing px={d}");
        assert!(d < 200, "{fit:?} diverges CPU vs GPU ({d} px)");
    }
}

#[test]
fn image_downscale_uses_linear_sampling() {
    let Some((c, g)) = pair(
        || FitApp {
            id: None,
            fit: ImageFit::Fill,
            wide: true,
        },
        Size::new(200.0, 200.0),
    ) else {
        println!("downscale SKIPPED");
        return;
    };
    // Count hard mismatches inside the 16x16 box: nearest sampling picks
    // corner texels (black/white), bilinear averages toward grey.
    let mut hard = 0usize;
    for y in 0..16u32 {
        for x in 0..16u32 {
            let (a, b) = (
                px(c.renderer().surface(), x, y),
                px(g.renderer().surface(), x, y),
            );
            if let (Some(a), Some(b)) = (a, b)
                && (a.r.abs_diff(b.r) > 40 || a.g.abs_diff(b.g) > 40)
            {
                hard += 1;
            }
        }
    }
    println!("downscale hard mismatches in 16x16 box: {hard}/256");
    assert!(hard <= 64, "image draws must sample linearly like the CPU");
}

#[path = "audit_gpu/parity.rs"]
mod parity;
