//! Scenario apps for `gpu_bench`: text/gradient/shadow/image grids, a
//! large-window scene, and a wheel-scrolled 100k-row virtual list.

use zelo::app::Runtime;
use zelo::cpu::CpuRenderer;
use zelo::gpu::GpuRenderer;
use zelo::prelude::*;
use zelo_harness::Agent;

pub(super) trait Tick {
    fn bump(&mut self);
}
macro_rules! tick_impl {
    ($t:ty) => {
        impl Tick for $t {
            fn bump(&mut self) {
                self.tick = self.tick.wrapping_add(1);
            }
        }
    };
}

pub(super) struct TickText {
    pub(super) n: usize,
    pub(super) tick: u32,
}
tick_impl!(TickText);
impl App for TickText {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let tick_color = if self.tick.is_multiple_of(2) {
            Color::BLACK
        } else {
            Color::rgb(200, 30, 30)
        };
        col()
            .w(1920.0)
            .bg(Color::WHITE)
            .child(
                text(format!("tick {}", self.tick))
                    .fg(tick_color)
                    .font_size(20.0),
            )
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

pub(super) struct GradientGrid {
    pub(super) tick: u32,
}
tick_impl!(GradientGrid);
impl App for GradientGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let base = if self.tick.is_multiple_of(2) {
            Color::rgb(255, 90, 40)
        } else {
            Color::rgb(40, 90, 255)
        };
        col().w(1920.0).h(1080.0).bg(Color::WHITE).child(
            row()
                .wrap(FlexWrap::Wrap)
                .gap(4.0)
                .children((0..1000).map(|i| {
                    let end = if i % 3 == 0 {
                        Color::rgb(20, 200, 120)
                    } else {
                        base
                    };
                    El::new()
                        .key(i)
                        .w(56.0)
                        .h(36.0)
                        .gradient(LinearGradient::two_stop(45.0, base, end))
                })),
        )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

pub(super) struct ShadowGrid {
    pub(super) tick: u32,
}
tick_impl!(ShadowGrid);
impl App for ShadowGrid {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let bg = if self.tick.is_multiple_of(2) {
            Color::rgb(240, 240, 245)
        } else {
            Color::rgb(220, 230, 250)
        };
        let shadow = Theme::dark().shadow_md;
        col().w(1920.0).h(1080.0).bg(Color::WHITE).child(
            row()
                .wrap(FlexWrap::Wrap)
                .gap(10.0)
                .p(12.0)
                .children((0..1000).map(|i| {
                    El::new()
                        .key(i)
                        .w(56.0)
                        .h(36.0)
                        .radius(8.0)
                        .bg(bg)
                        .border(1.0, Color::rgb(160, 160, 170))
                        .shadow(shadow)
                })),
        )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

pub(super) struct ImageGrid {
    pub(super) tick: u32,
    pub(super) id: Option<ImageId>,
}
tick_impl!(ImageGrid);
impl App for ImageGrid {
    fn init(&mut self, cx: &mut Cx<'_>) {
        let mut px = Vec::with_capacity(256 * 256 * 4);
        for y in 0..256u32 {
            for x in 0..256u32 {
                let v = if (x / 16 + y / 16) % 2 == 0 { 220 } else { 40 };
                px.extend_from_slice(&[v, 90, 255 - v, 255]);
            }
        }
        self.id = cx.insert_image_rgba(256, 256, px);
    }
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let id = self.id;
        let bar = if self.tick.is_multiple_of(2) {
            Color::BLACK
        } else {
            Color::rgb(200, 30, 30)
        };
        col()
            .w(1920.0)
            .h(1080.0)
            .bg(Color::WHITE)
            .child(
                text(format!("images tick {}", self.tick))
                    .fg(bar)
                    .font_size(20.0),
            )
            .child(
                row()
                    .wrap(FlexWrap::Wrap)
                    .gap(2.0)
                    .children((0..500).map(move |i| {
                        let mut cell = El::new().key(i).w(64.0).h(64.0).image_fit(ImageFit::Fill);
                        if let Some(image) = id {
                            cell = cell.image(image);
                        }
                        cell
                    })),
            )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

pub(super) struct LargeScene {
    pub(super) tick: u32,
}
tick_impl!(LargeScene);
impl App for LargeScene {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let accent = if self.tick.is_multiple_of(2) {
            Color::rgb(30, 32, 40)
        } else {
            Color::rgb(52, 58, 70)
        };
        col()
            .w(2560.0)
            .h(1440.0)
            .bg(Color::rgb(24, 26, 32))
            .child(
                text(format!("large tick {}", self.tick))
                    .fg(Color::WHITE)
                    .font_size(28.0),
            )
            .child(
                row()
                    .wrap(FlexWrap::Wrap)
                    .gap(4.0)
                    .children((0..2000).map(|i| {
                        let bg = if i % 2 == 0 {
                            accent
                        } else {
                            Color::rgb(38, 42, 54)
                        };
                        El::new().key(i).w(60.0).h(40.0).radius(6.0).bg(bg)
                    })),
            )
            .child(
                El::new()
                    .w(2400.0)
                    .h(300.0)
                    .gradient(LinearGradient::two_stop(
                        90.0,
                        Color::rgb(255, 90, 40),
                        Color::rgb(40, 90, 255),
                    )),
            )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

/// 100k-row virtual list scrolled by wheel events: the frame after a
/// scroll step rebuilds and repaints the viewport rows.
pub(super) struct ScrollList {
    pub(super) list: VirtualList,
}
impl App for ScrollList {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        self.list.set_viewport_height(800.0);
        let range = self.list.visible_range();
        let lead = self.list.lead_offset();
        let trailing = self.list.trailing_height();
        let rows: Vec<El> = range
            .map(|index| {
                text(format!("Row {index}"))
                    .font_size(13.0)
                    .fg(theme.text)
                    .px(12.0, 6.0)
                    .h(24.0)
            })
            .collect();
        col()
            .w(1280.0)
            .h(800.0)
            .bg(theme.bg)
            .overflow(Overflow::Hidden)
            .child(
                col()
                    .scroll_offset(lead)
                    .children(rows)
                    .child(col().h(trailing)),
            )
    }
    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Scroll { delta_y, .. } = event {
            let before = self.list.offset();
            self.list.wheel(delta_y / 24.0);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

pub(super) fn cpu_scroll() -> Agent<Runtime<ScrollList, CpuRenderer>> {
    Agent::new(
        Runtime::new(
            ScrollList {
                list: VirtualList::new(100_000, 24.0).with_overscan(2),
            },
            Size::new(1280.0, 800.0),
        ),
        1.0,
    )
}

pub(super) fn gpu_scroll() -> Option<Agent<Runtime<ScrollList, GpuRenderer>>> {
    let gpu = GpuRenderer::try_new(1280, 800)?;
    Some(Agent::new(
        Runtime::with_backend(
            ScrollList {
                list: VirtualList::new(100_000, 24.0).with_overscan(2),
            },
            Size::new(1280.0, 800.0),
            gpu,
        ),
        1.0,
    ))
}
