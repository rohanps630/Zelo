//! Page/DPR/theme GPU-vs-CPU parity matrix (Phase 8): every catalog
//! page × light/dark × DPR 1.0/1.5/2.0, GPU offscreen readback vs the
//! CPU reference. Split from `audit_gpu.rs` for the 550-line ratchet;
//! it is a submodule of that test target, not a new suite.

use super::*;

/// Per-block (32×32 physical px) mean-luminance difference plus a global
/// count of strongly differing pixels (any channel delta > 40):
/// averaging over a block absorbs one-pixel AA drift while catching
/// layout/colour/shading regressions (same metric family as the CPU
/// golden grid). Partial blocks at the surface's right/bottom edge are
/// excluded from the block worst: at the clipped stage corner on the
/// surface edge the two rasterisers' edge coverage diverges by a few
/// pixels (worst observed combo: 444 px of 2.45M, all in the last rows),
/// which a half-area edge block would amplify past any sane tolerance.
/// Those pixels still count toward the strong-diff bound, so a real
/// edge regression (missing element, wrong colour region) still fails.
fn block_stats(a: &SurfaceBuffer, b: &SurfaceBuffer) -> (u32, usize) {
    let (w, h) = (a.width().min(b.width()), a.height().min(b.height()));
    let (mut worst, mut strong) = (0_u32, 0_usize);
    let mut by = 0_u32;
    while by < h {
        let mut bx = 0_u32;
        while bx < w {
            let (mut sa, mut sb, mut n) = (0_u64, 0_u64, 0_u64);
            for y in by..(by + 32).min(h) {
                for x in bx..(bx + 32).min(w) {
                    if let (Some(p), Some(q)) = (a.pixel_at(x, y), b.pixel_at(x, y)) {
                        sa += u64::from(p.r) + u64::from(p.g) + u64::from(p.b);
                        sb += u64::from(q.r) + u64::from(q.g) + u64::from(q.b);
                        n += 1;
                        if p.r.abs_diff(q.r) > 40
                            || p.g.abs_diff(q.g) > 40
                            || p.b.abs_diff(q.b) > 40
                        {
                            strong += 1;
                        }
                    }
                }
            }
            let full = by + 32 <= h && bx + 32 <= w;
            if full && n > 0 {
                worst = worst.max((sa / (3 * n)).abs_diff(sb / (3 * n)) as u32);
            }
            bx += 32;
        }
        by += 32;
    }
    (worst, strong)
}

/// A04: a parity cell is valid only when the GPU renderer is still
/// GPU-backed and has not latched the CPU fallback after device loss.
fn require_active_gpu(is_gpu: bool, loss_fallback_latched: bool, name: &str) -> Result<(), String> {
    if is_gpu && !loss_fallback_latched {
        return Ok(());
    }
    Err(format!(
        "{name}: GPU renderer fell back to CPU (is_gpu={is_gpu}, loss_fallback_latched={loss_fallback_latched})"
    ))
}

/// A05: settling a parity cell must succeed; a terminal runtime failure or
/// an unsettled cell rejects the comparison instead of accepting stale output.
fn settle_parity_cell<T: zelo_harness::HarnessTarget>(
    agent: &mut Agent<T>,
    role: &str,
    name: &str,
) -> Result<(), String> {
    agent
        .wait_until_quiescent(8)
        .map(|_| ())
        .map_err(|error| format!("{name}: {role} settle failed: {error}"))
}

/// Phase 8 parity matrix: every catalog page × light/dark × DPR 1.0/1.5/2.0,
/// GPU offscreen readback vs the CPU reference at the golden viewport.
/// Tolerances (documented in `docs/GPU.md`): worst full-block mean
/// luminance ≤ 6/255 and strongly-differing pixels ≤ 0.1% at integer
/// DPRs / ≤ 1% at 1.5 (observed on Metal: ≤0.05% integer, ≤0.58% at
/// 1.5, where nearest-sampled masks at fractional offsets legitimately
/// move glyph-edge pixels while block means stay ≤5; see
/// `block_stats`). Both PNGs are written to
/// `CARGO_TARGET_TMPDIR/gpu-parity` on mismatch. The matrix skips only
/// when no adapter exists and `ZELO_REQUIRE_GPU_TESTS` is unset.
#[test]
fn catalog_page_dpr_theme_parity_matrix() -> Result<(), Box<dyn std::error::Error>> {
    const TOL: u32 = 6;
    if !GpuRenderer::probe_adapter() {
        assert!(
            std::env::var_os("ZELO_REQUIRE_GPU_TESTS").is_none(),
            "ZELO_REQUIRE_GPU_TESTS is set but no GPU adapter exists"
        );
        println!("parity matrix SKIPPED: no adapter");
        return Ok(());
    }
    let size = Size::new(900.0, 680.0);
    let mut mismatches: Vec<String> = Vec::new();
    let mut worst_overall = 0_u32;
    for &page in &PageId::ALL {
        for dark in [false, true] {
            for dpr in [1.0_f32, 1.5, 2.0] {
                let slug = page
                    .title()
                    .to_ascii_lowercase()
                    .replace(' ', "-")
                    .replace('&', "and");
                let theme = if dark { "dark" } else { "light" };
                let name = format!("{slug}-{theme}-{dpr:.1}x");
                let Some(gpu) = GpuRenderer::try_new((900.0 * dpr) as u32, (680.0 * dpr) as u32)
                else {
                    mismatches.push(format!("{name}: no GPU device"));
                    continue;
                };
                let mut cpu = Agent::new(Runtime::new(Catalog::with_page(page, dark), size), dpr);
                let mut gpu_agent = Agent::new(
                    Runtime::with_backend(Catalog::with_page(page, dark), size, gpu),
                    dpr,
                );
                if let Err(error) = settle_parity_cell(&mut cpu, "CPU", &name) {
                    mismatches.push(error);
                    continue;
                }
                if let Err(error) = settle_parity_cell(&mut gpu_agent, "GPU", &name) {
                    mismatches.push(error);
                    continue;
                }
                let renderer = gpu_agent.target().renderer();
                if let Err(error) =
                    require_active_gpu(renderer.is_gpu(), renderer.loss_fallback_latched(), &name)
                {
                    mismatches.push(error);
                    continue;
                }
                let (cs, gs) = (
                    cpu.target().renderer().surface(),
                    gpu_agent.target().renderer().surface(),
                );
                if cs.width() != gs.width() || cs.height() != gs.height() {
                    mismatches.push(format!(
                        "{name}: size cpu {}x{} gpu {}x{}",
                        cs.width(),
                        cs.height(),
                        gs.width(),
                        gs.height()
                    ));
                    continue;
                }
                let (worst, strong) = block_stats(cs, gs);
                worst_overall = worst_overall.max(worst);
                let pixels = (cs.width() as usize) * (cs.height() as usize);
                let strong_fraction = if dpr == 1.5 { 0.01 } else { 0.001 };
                let strong_ok = (strong as f64) <= strong_fraction * pixels as f64;
                println!("parity {name} worst_block={worst} strong_px={strong}/{pixels}");
                if worst > TOL || !strong_ok {
                    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gpu-parity");
                    std::fs::create_dir_all(&dir)?;
                    std::fs::write(dir.join(format!("{name}-cpu.png")), cpu.encode_png()?)?;
                    std::fs::write(dir.join(format!("{name}-gpu.png")), gpu_agent.encode_png()?)?;
                    mismatches.push(format!(
                        "{name}: worst block {worst} (tol {TOL}), strong {strong}/{pixels} (tol {strong_fraction})"
                    ));
                }
            }
        }
    }
    println!("parity matrix worst overall {worst_overall} (tol {TOL})");
    assert!(
        mismatches.is_empty(),
        "GPU/CPU page parity mismatches:\n{}",
        mismatches.join("\n")
    );
    Ok(())
}

#[test]
fn gpu_parity_rejects_cpu_fallback_after_device_loss() {
    assert!(require_active_gpu(true, false, "cell").is_ok());
    let latched = require_active_gpu(false, true, "cell");
    assert!(latched.is_err(), "latched CPU fallback must reject parity");
    assert!(
        latched
            .err()
            .is_some_and(|error| error.contains("fell back to CPU")),
        "diagnostic names the fallback"
    );
    assert!(
        require_active_gpu(false, false, "cell").is_err(),
        "a renderer without a GPU device must reject parity"
    );
}

#[cfg(test)]
mod settle_tests {
    use super::*;
    use zelo_core::{Arena, Key, Modifiers, Point, Size};
    use zelo_cpu::SurfaceBuffer;
    use zelo_harness::HarnessTarget;

    struct FailingTarget {
        arena: Arena,
        surface: SurfaceBuffer,
        terminal: Option<&'static str>,
        always_dirty: bool,
    }

    impl FailingTarget {
        fn terminal(message: &'static str) -> Self {
            Self {
                arena: Arena::new(),
                surface: SurfaceBuffer::new(4, 4),
                terminal: Some(message),
                always_dirty: false,
            }
        }

        fn unsettled() -> Self {
            Self {
                arena: Arena::new(),
                surface: SurfaceBuffer::new(4, 4),
                terminal: None,
                always_dirty: true,
            }
        }
    }

    impl HarnessTarget for FailingTarget {
        fn pointer_move(&mut self, _position: Point) {}
        fn pointer_down(&mut self, _position: Point) {}
        fn pointer_up(&mut self, _position: Point) {}
        fn scroll(&mut self, _delta_x: f32, _delta_y: f32) {}
        fn key(&mut self, _key: Key, _modifiers: Modifiers) {}
        fn text(&mut self, _text: &str) {}
        fn resize(&mut self, _size: Size, _scale_factor: f32) {}
        fn set_scale_factor(&mut self, _scale_factor: f32) {}
        fn frame(&mut self) -> bool {
            self.always_dirty
        }
        fn arena(&self) -> &Arena {
            &self.arena
        }
        fn surface(&self) -> &SurfaceBuffer {
            &self.surface
        }
        fn settle(&mut self) {}
        fn terminal_frame_error(&self) -> Option<String> {
            self.terminal.map(str::to_owned)
        }
    }

    #[test]
    fn gpu_matrix_rejects_terminal_runtime_failure() {
        for message in ["layout exhausted", "render exhausted"] {
            let mut agent = Agent::new(FailingTarget::terminal(message), 1.0);
            let error = settle_parity_cell(&mut agent, "GPU", "page-dark-2.0x");
            assert!(error.is_err(), "terminal failure must reject the cell");
            assert!(
                error
                    .err()
                    .is_some_and(|text| text.contains(message) && text.contains("page-dark-2.0x")),
                "diagnostic names the cell and cause"
            );
        }
    }

    #[test]
    fn gpu_matrix_rejects_unsettled_cells() {
        let mut agent = Agent::new(FailingTarget::unsettled(), 1.0);
        let error = settle_parity_cell(&mut agent, "CPU", "page-light-1.5x");
        assert!(error.is_err(), "unsettled cell must reject the comparison");
        assert!(
            error
                .err()
                .is_some_and(|text| text.contains("page-light-1.5x")),
            "diagnostic names the unsettled cell"
        );
    }
}
