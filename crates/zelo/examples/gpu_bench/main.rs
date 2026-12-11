//! Phase 8 CPU/GPU measurement bench (headless, deterministic fonts).
//!
//! Every scenario drives the same public `Runtime` + harness `Agent`
//! path on both backends; the GPU backend is the headless
//! `GpuRenderer` (offscreen target + CPU-mirror readback each frame),
//! so its numbers include readback. The windowed direct-present path
//! (`zelo::run_gpu`) skips readback and staging; that cost split is
//! documented in `docs/GPU.md`, not measured here.
//!
//! Run (release, adapter host):
//! `cargo run --release -p zelo --features gpu --example gpu_bench`
//!
//! Steady scenarios time `Agent::frame` only (the drive step — flip a
//! tick, rebuild, pointer move, scroll — runs untimed before it):
//! 31 samples after 3 warm-ups, reported as p50/p95. Cold scenarios
//! time construction plus the first frame (9 runs; 5 for text-2000).

use std::process::ExitCode;

#[cfg(all(feature = "gpu", feature = "catalog", feature = "harness"))]
mod bench {
    use std::process::ExitCode;
    use std::time::Instant;

    use zelo::app::Runtime;
    use zelo::catalog::{Catalog, PageId};
    use zelo::cpu::{CpuRenderer, RenderBackend};
    use zelo::gpu::{GpuRenderer, SharedGpu};
    use zelo::prelude::*;
    use zelo_harness::{Agent, HarnessTarget};

    mod apps;
    use apps::{
        GradientGrid, ImageGrid, LargeScene, ScrollList, ShadowGrid, Tick, TickText, cpu_scroll,
        gpu_scroll,
    };

    fn pct(sorted: &[f64], q: f64) -> f64 {
        if sorted.is_empty() {
            return 0.0;
        }
        let index = ((sorted.len() as f64 * q).ceil() as usize)
            .saturating_sub(1)
            .min(sorted.len() - 1);
        sorted.get(index).copied().unwrap_or(0.0)
    }

    fn report_line(scenario: &str, backend: &str, mut samples: Vec<f64>) {
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        println!(
            "SCENARIO {scenario} backend={backend} dpr=1.0 n={} p50_ms={:.3} p95_ms={:.3}",
            samples.len(),
            pct(&samples, 0.50),
            pct(&samples, 0.95)
        );
    }

    /// Steady-state: `drive` (untimed) mutates/queues, then one timed frame.
    fn steady<A, R, M, D>(scenario: &str, backend: &str, mut make: M, mut drive: D, samples: usize)
    where
        A: App,
        R: RenderBackend,
        M: FnMut() -> Option<Agent<Runtime<A, R>>>,
        D: FnMut(&mut Agent<Runtime<A, R>>),
    {
        let Some(mut agent) = make() else {
            println!("SCENARIO {scenario} backend={backend} SKIPPED no-adapter");
            return;
        };
        for _ in 0..3 {
            drive(&mut agent);
            agent.frame();
        }
        let mut timed = Vec::with_capacity(samples);
        for _ in 0..samples {
            drive(&mut agent);
            let start = Instant::now();
            agent.frame();
            timed.push(start.elapsed().as_secs_f64() * 1.0e3);
        }
        report_line(scenario, backend, timed);
    }

    fn cold<A, R, M>(scenario: &str, backend: &str, mut make_timed: M, runs: usize)
    where
        A: App,
        R: RenderBackend,
        M: FnMut() -> Option<Agent<Runtime<A, R>>>,
    {
        let mut timed = Vec::with_capacity(runs);
        for _ in 0..runs {
            let start = Instant::now();
            let Some(mut agent) = make_timed() else {
                println!("SCENARIO {scenario} backend={backend} SKIPPED no-adapter");
                return;
            };
            agent.frame();
            timed.push(start.elapsed().as_secs_f64() * 1.0e3);
        }
        report_line(scenario, backend, timed);
    }

    const CATALOG_SIZE: Size = Size::new(1280.0, 800.0);
    const WIDE: Size = Size::new(1920.0, 1080.0);
    const LARGE: Size = Size::new(2560.0, 1440.0);

    fn cpu_catalog(page: PageId) -> Agent<Runtime<Catalog>> {
        Agent::new(
            Runtime::new(Catalog::with_page(page, true), CATALOG_SIZE),
            1.0,
        )
    }

    fn gpu_catalog(page: PageId) -> Option<Agent<Runtime<Catalog, GpuRenderer>>> {
        let gpu = GpuRenderer::try_new(1280, 800)?;
        Some(Agent::new(
            Runtime::with_backend(Catalog::with_page(page, true), CATALOG_SIZE, gpu),
            1.0,
        ))
    }

    fn cpu_text2000() -> Option<Agent<Runtime<TickText, CpuRenderer>>> {
        Some(Agent::new(
            Runtime::new(TickText { n: 2000, tick: 0 }, WIDE),
            1.0,
        ))
    }

    fn gpu_text2000() -> Option<Agent<Runtime<TickText, GpuRenderer>>> {
        let gpu = GpuRenderer::try_new(1920, 1080)?;
        Some(Agent::new(
            Runtime::with_backend(TickText { n: 2000, tick: 0 }, WIDE, gpu),
            1.0,
        ))
    }

    fn tick_drive<A, R>(agent: &mut Agent<Runtime<A, R>>)
    where
        A: App + Tick,
        R: RenderBackend,
    {
        agent.target_mut().app_mut().bump();
        agent.target_mut().rebuild();
    }

    fn tick_scenario<A, F>(scenario: &str, size: Size, samples: usize, make_app: F)
    where
        A: App + Tick,
        F: Fn() -> A + Copy,
    {
        steady::<A, CpuRenderer, _, _>(
            scenario,
            "cpu",
            || Some(Agent::new(Runtime::new(make_app(), size), 1.0)),
            tick_drive::<A, CpuRenderer>,
            samples,
        );
        steady::<A, GpuRenderer, _, _>(
            scenario,
            "gpu",
            || {
                let gpu = GpuRenderer::try_new(size.width as u32, size.height as u32)?;
                Some(Agent::new(
                    Runtime::with_backend(make_app(), size, gpu),
                    1.0,
                ))
            },
            tick_drive::<A, GpuRenderer>,
            samples,
        );
    }

    fn hover_scenario<R>(mut agent: Option<Agent<Runtime<Catalog, R>>>, backend: &str)
    where
        R: RenderBackend,
    {
        let Some(mut agent) = agent.take() else {
            println!("SCENARIO hover-catalog-button backend={backend} SKIPPED no-adapter");
            return;
        };
        let _ = agent.wait_until_quiescent(8);
        let Some(point) = agent.label_center("Primary") else {
            println!("SCENARIO hover-catalog-button backend={backend} SKIPPED no-center");
            return;
        };
        let corner = Point::new(4.0, 4.0);
        let mut at_center = false;
        let mut drive = |a: &mut Agent<Runtime<Catalog, R>>| {
            at_center = !at_center;
            a.target_mut()
                .pointer_move(if at_center { point } else { corner });
        };
        for _ in 0..3 {
            drive(&mut agent);
            agent.frame();
        }
        let mut timed = Vec::with_capacity(31);
        for _ in 0..31 {
            drive(&mut agent);
            let start = Instant::now();
            agent.frame();
            timed.push(start.elapsed().as_secs_f64() * 1.0e3);
        }
        report_line("hover-catalog-button", backend, timed);
    }

    pub fn run() -> ExitCode {
        println!(
            "gpu_bench adapter={}",
            GpuRenderer::adapter_name().as_deref().unwrap_or("<none>")
        );
        println!(
            "DIAGNOSTIC direct_present_mirror_bytes_before_use={}",
            GpuRenderer::with_shared(std::sync::Arc::new(SharedGpu::new()), 1280, 800)
                .mirror_allocated_bytes()
        );

        cold::<Catalog, CpuRenderer, _>(
            "cold-catalog-button",
            "cpu",
            || Some(cpu_catalog(PageId::Button)),
            9,
        );
        cold::<Catalog, GpuRenderer, _>(
            "cold-catalog-button",
            "gpu",
            || gpu_catalog(PageId::Button),
            9,
        );
        cold::<TickText, CpuRenderer, _>("cold-text-2000", "cpu", cpu_text2000, 5);
        cold::<TickText, GpuRenderer, _>("cold-text-2000", "gpu", gpu_text2000, 5);

        hover_scenario::<CpuRenderer>(Some(cpu_catalog(PageId::Button)), "cpu");
        hover_scenario::<GpuRenderer>(gpu_catalog(PageId::Button), "gpu");

        steady::<ScrollList, CpuRenderer, _, _>(
            "scroll-virtual-list-100k",
            "cpu",
            || Some(cpu_scroll()),
            |agent| agent.target_mut().scroll(0.0, 72.0),
            31,
        );
        steady::<ScrollList, GpuRenderer, _, _>(
            "scroll-virtual-list-100k",
            "gpu",
            gpu_scroll,
            |agent| agent.target_mut().scroll(0.0, 72.0),
            31,
        );

        tick_scenario::<TickText, _>("steady-text-2000", WIDE, 31, || TickText {
            n: 2000,
            tick: 0,
        });
        tick_scenario::<TickText, _>("steady-text-10000", Size::new(1920.0, 1400.0), 15, || {
            TickText { n: 10_000, tick: 0 }
        });
        tick_scenario::<GradientGrid, _>("steady-gradients-1000", WIDE, 31, || GradientGrid {
            tick: 0,
        });
        tick_scenario::<ShadowGrid, _>("steady-shadows-1000", WIDE, 31, || ShadowGrid { tick: 0 });
        tick_scenario::<ImageGrid, _>("steady-images-500", WIDE, 21, || ImageGrid {
            tick: 0,
            id: None,
        });
        tick_scenario::<LargeScene, _>("large-window-2560x1440", LARGE, 15, || LargeScene {
            tick: 0,
        });
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    #[cfg(all(feature = "gpu", feature = "catalog", feature = "harness"))]
    {
        bench::run()
    }
    #[cfg(not(all(feature = "gpu", feature = "catalog", feature = "harness")))]
    {
        eprintln!("gpu_bench needs --features gpu,catalog,harness");
        ExitCode::FAILURE
    }
}
