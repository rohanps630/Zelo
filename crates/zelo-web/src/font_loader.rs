//! Lazy per-script web font fallback (fix-batch P2, H1).
//!
//! The wasm carries only the bundled Inter/Plex primaries. When a
//! shaped run contains glyphs no registered face covers (the text
//! engine records those scripts, see
//! `TextEngine::take_pending_fallback_scripts`), the loader fetches
//! exactly that script's subset from `fonts/<script>.ttf` next to
//! the page (copied there by `scripts/build_web.sh` from
//! `crates/zelo-web/assets/fonts/`), registers it behind the
//! primaries, and runs one more frame. Nothing is fetched up front
//! and the first frame never blocks on a font. While a fetch is in
//! flight the glyph keeps its layout advance as the documented
//! `.notdef` placeholder; a failed fetch is reported once (console
//! error via `log_error`, no retry loop) and the placeholder stays
//! until a later explicit reload — a visible error state is P8.

use std::cell::RefCell;
use std::rc::Rc;

use zelo::app::App;
use zelo_cpu::FallbackScript;

#[cfg(target_arch = "wasm32")]
use crate::presenter::{js_err, log_error};
use crate::state::WebState;

/// Per-script fetch bookkeeping: each script is planned once, then
/// loading, loaded, or failed (never retried in a loop).
#[derive(Debug, Default)]
pub(super) struct FallbackTracker {
    loading: Vec<FallbackScript>,
    loaded: Vec<FallbackScript>,
    failed: Vec<FallbackScript>,
}

impl FallbackTracker {
    /// Scripts from `pending` that still need a fetch, in order.
    pub(super) fn plan(&self, pending: &[FallbackScript]) -> Vec<FallbackScript> {
        pending
            .iter()
            .copied()
            .filter(|script| {
                !self.loading.contains(script)
                    && !self.loaded.contains(script)
                    && !self.failed.contains(script)
            })
            .collect()
    }

    /// Marks a script in flight (removing any stale loaded mark).
    pub(super) fn mark_loading(&mut self, script: FallbackScript) {
        self.loaded.retain(|s| *s != script);
        if !self.loading.contains(&script) {
            self.loading.push(script);
        }
    }

    /// Marks a script fetched and registered. (Wasm completion path;
    /// host-tested via the tracker tests.)
    #[allow(dead_code)]
    pub(super) fn mark_loaded(&mut self, script: FallbackScript) {
        self.loading.retain(|s| *s != script);
        if !self.loaded.contains(&script) {
            self.loaded.push(script);
        }
    }

    /// Marks a script's fetch as failed; it is never planned again.
    #[allow(dead_code)]
    pub(super) fn mark_failed(&mut self, script: FallbackScript) {
        self.loading.retain(|s| *s != script);
        if !self.failed.contains(&script) {
            self.failed.push(script);
        }
    }
}

/// Relative URL of a script's lazy asset next to the page.
#[allow(dead_code)]
pub(super) fn fallback_url(script: FallbackScript) -> &'static str {
    script.asset_file()
}

#[cfg(target_arch = "wasm32")]
async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or_else(|| "no window".to_owned())?;
    let promise = window.fetch_with_str(url);
    let value = wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map_err(|error| js_err(error))?;
    let response: web_sys::Response = value
        .dyn_into()
        .map_err(|_| "font fetch did not return a Response".to_owned())?;
    if !response.ok() {
        return Err(format!("GET {url} -> HTTP {}", response.status()));
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(
        response.array_buffer().map_err(|error| js_err(error))?,
    )
    .await
    .map_err(|error| js_err(error))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

// B01: the host `fetch_bytes` stub was unreachable (only the wasm-gated
// `spawn_font_fetch` ever called it, and its host twin is empty), so it
// is deleted rather than kept as dead code.

impl<A: App> WebState<A> {
    /// Drains pending fallback scripts after a frame and starts a
    /// fetch for each script not already loading/loaded/failed.
    /// Called at the end of every frame; an empty pending set (the
    /// steady state) costs one vec take.
    pub(super) fn poll_fallback_fonts(&mut self) {
        let pending = self.runtime.take_pending_fallback_scripts();
        if pending.is_empty() {
            return;
        }
        let to_fetch = self.font_tracker.plan(&pending);
        let Some(rc) = self.self_state.clone() else {
            return;
        };
        for script in to_fetch {
            self.font_tracker.mark_loading(script);
            spawn_font_fetch(rc.clone(), script);
        }
    }
}

/// Starts the async fetch for one script. On success the bytes are
/// registered on the runtime (which schedules the re-layout frame);
/// on failure the script is marked failed and reported once.
#[cfg(target_arch = "wasm32")]
fn spawn_font_fetch<A: App>(state: Rc<RefCell<WebState<A>>>, script: FallbackScript) {
    let url = fallback_url(script);
    wasm_bindgen_futures::spawn_local(async move {
        match fetch_bytes(url).await {
            Ok(bytes) => {
                let mut state = state.borrow_mut();
                if state.wakes_cancelled {
                    return; // unmounted while the fetch was in flight
                }
                if state.runtime.register_fallback_font(bytes) {
                    state.font_tracker.mark_loaded(script);
                    state.frame();
                } else {
                    state.font_tracker.mark_failed(script);
                    log_error(
                        "zelo-web fallback font registration failed",
                        script.asset_id(),
                    );
                }
            }
            Err(error) => {
                let mut state = state.borrow_mut();
                if state.wakes_cancelled {
                    return; // unmounted while the fetch was in flight
                }
                state.font_tracker.mark_failed(script);
                log_error(
                    &format!(
                        "zelo-web fallback font fetch failed ({})",
                        script.asset_id()
                    ),
                    &error,
                );
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_font_fetch<A: App>(_state: Rc<RefCell<WebState<A>>>, _script: FallbackScript) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_plans_each_script_once() {
        let mut tracker = FallbackTracker::default();
        let pending = [FallbackScript::Arabic, FallbackScript::Thai];
        assert_eq!(tracker.plan(&pending), pending.to_vec());
        tracker.mark_loading(FallbackScript::Arabic);
        assert_eq!(
            tracker.plan(&pending),
            vec![FallbackScript::Thai],
            "in-flight scripts are not re-planned"
        );
        tracker.mark_loaded(FallbackScript::Arabic);
        tracker.mark_failed(FallbackScript::Thai);
        assert!(
            tracker.plan(&pending).is_empty(),
            "loaded and failed scripts never re-plan (no retry loop)"
        );
        // A fresh explicit load can re-plan a loaded script only via
        // mark_loading bookkeeping above; loaded stays loaded.
        tracker.mark_loading(FallbackScript::Arabic);
        assert!(
            !tracker.loaded.contains(&FallbackScript::Arabic),
            "mark_loading clears a stale loaded mark"
        );
    }

    #[test]
    fn fallback_urls_match_the_shipped_manifest_ids() {
        for script in FallbackScript::all() {
            let url = fallback_url(script);
            assert_eq!(url, script.asset_file());
            assert!(
                url.starts_with("fonts/") && url.ends_with(".ttf"),
                "asset served next to the page: {url}"
            );
            assert!(
                url.contains(script.asset_id()),
                "url names its manifest id {}: {url}",
                script.asset_id()
            );
        }
    }

    #[test]
    fn every_manifest_script_has_an_asset_id() {
        let ids: Vec<&str> = FallbackScript::all().iter().map(|s| s.asset_id()).collect();
        for expected in [
            "arabic",
            "hebrew",
            "devanagari",
            "thai",
            "cjk-zh",
            "cjk-ja",
            "cjk-ko",
            "emoji",
        ] {
            assert!(ids.contains(&expected), "manifest id {expected} present");
        }
    }
}
