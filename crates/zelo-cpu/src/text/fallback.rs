//! Font policy, system-font collection caching, and lazy-fallback
//! script detection (fix-batch P2, findings H1/H2).
//!
//! Policy: bundled faces (when the `bundled-font` feature is on) are
//! registered first and system fonts sit behind them in fontique's
//! generic-family order, so Latin/Greek/Cyrillic keep resolving to
//! bundled Inter (deterministic, pixel-identical to the P1 goldens)
//! while scripts Inter lacks resolve through system fallback on
//! desktop and through lazily fetched per-script assets on the web.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock};

use parley::fontique::Collection;
use parley::{FontContext, LayoutContext};

use super::{GlyphAtlas, TextEngine, cache};

/// One explicit font policy for every engine (fix-batch P2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontPolicy {
    /// Bundled primaries first, host system fonts second for glyphs
    /// the bundled faces lack. The default on desktop when the
    /// `bundled-font` feature is enabled (the facade default), so a
    /// plain `zelo::run` app, the catalog, and the harness all shape
    /// with the same stack. On wasm32 there are no system fonts; the
    /// web loader appends lazily fetched fallback assets instead.
    BundledWithSystemFallback,
    /// Bundled primaries only; no system scan. Deterministic for
    /// tests/goldens that must not depend on the host at all. Latin
    /// pixels are the same as the default policy (Latin resolves to
    /// the bundled face either way); non-Latin scripts shape
    /// `.notdef` and are reported through
    /// [`TextEngine::take_pending_fallback_scripts`].
    BundledOnly,
    /// Host system fonts only, with no bundled registration. The
    /// behaviour of a bare `zelo-cpu` build without `bundled-font`,
    /// kept as the explicit opt-out.
    SystemOnly,
}

impl Default for FontPolicy {
    /// Bundled-with-system-fallback under `bundled-font` (the facade
    /// default); system-only for a bare `zelo-cpu` build.
    fn default() -> Self {
        #[cfg(feature = "bundled-font")]
        {
            Self::BundledWithSystemFallback
        }
        #[cfg(not(feature = "bundled-font"))]
        {
            Self::SystemOnly
        }
    }
}

impl FontPolicy {
    /// True when the collection should load host system fonts.
    #[must_use]
    pub const fn uses_system(self) -> bool {
        matches!(
            self,
            FontPolicy::BundledWithSystemFallback | FontPolicy::SystemOnly
        )
    }

    /// True when bundled faces should be registered first.
    #[must_use]
    pub const fn uses_bundled(self) -> bool {
        !matches!(self, FontPolicy::SystemOnly)
    }
}

/// A script that bundled Inter/Plex cannot shape and that the web
/// build fetches as a separate lazy asset (see
/// `crates/zelo-web/assets/fonts/manifest.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FallbackScript {
    /// Arabic (0600-06FF, 0750-077F, 08A0-08FF, FB50-FDFF, FE70-FEFF).
    Arabic,
    /// Hebrew (0590-05FF, FB1D-FB4F).
    Hebrew,
    /// Devanagari (0900-097F, A8E0-A8FF).
    Devanagari,
    /// Thai (0E00-0E7F).
    Thai,
    /// Han ideographs + fullwidth forms: the Chinese asset also
    /// serves Han glyphs in Japanese/Korean text (main block).
    CjkZh,
    /// Kana + CJK punctuation: the Japanese asset.
    CjkJa,
    /// Hangul syllables/jamo/compatibility jamo: the Korean asset.
    CjkKo,
    /// Emoji-presentational codepoints (see `for_char`): triggers
    /// the emoji asset, whose ranges are broader.
    Emoji,
}

impl FallbackScript {
    /// Maps a character to its lazy fallback asset, if any. The
    /// ranges mirror the shipped subsets' Unicode ranges; Latin,
    /// Greek and Cyrillic deliberately map to nothing (bundled Inter
    /// covers them, so system/lazy fonts must never displace it).
    #[must_use]
    pub fn for_char(ch: char) -> Option<Self> {
        match ch as u32 {
            0x0590..=0x05FF | 0xFB1D..=0xFB4F => Some(Self::Hebrew),
            0x0600..=0x06FF
            | 0x0750..=0x077F
            | 0x08A0..=0x08FF
            | 0xFB50..=0xFDFF
            | 0xFE70..=0xFEFF => Some(Self::Arabic),
            0x0900..=0x097F | 0xA8E0..=0xA8FF => Some(Self::Devanagari),
            0x0E00..=0x0E7F => Some(Self::Thai),
            0x3000..=0x303F
            | 0x3040..=0x309F
            | 0x30A0..=0x30FF
            | 0x31F0..=0x31FF
            | 0xFF66..=0xFF9D => Some(Self::CjkJa),
            0x1100..=0x11FF
            | 0x3130..=0x318F
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7AF
            | 0xD7B0..=0xD7FF => Some(Self::CjkKo),
            0x4E00..=0x9FFF | 0xF900..=0xFAFF => Some(Self::CjkZh),
            0xFF00..=0xFFEF => Some(Self::CjkZh),
            // Emoji trigger is narrower than the emoji asset's
            // ranges: bundled Inter already covers the common
            // symbols in the 2000/2300/2600 blocks (•, ⌘, ★, ❤),
            // so only emoji-presentational codepoints Inter lacks
            // plan a fetch. The asset still covers the full symbol
            // blocks once fetched by a real emoji in the same run.
            0x20E3
            | 0x231A..=0x231B
            | 0x2328
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
            | 0xFE00..=0xFE0F => Some(Self::Emoji),
            _ => None,
        }
    }

    /// Manifest id of this script's asset (`arabic`, `cjk-zh`, ...).
    #[must_use]
    pub const fn asset_id(self) -> &'static str {
        match self {
            Self::Arabic => "arabic",
            Self::Hebrew => "hebrew",
            Self::Devanagari => "devanagari",
            Self::Thai => "thai",
            Self::CjkZh => "cjk-zh",
            Self::CjkJa => "cjk-ja",
            Self::CjkKo => "cjk-ko",
            Self::Emoji => "emoji",
        }
    }

    /// Relative URL of this script's asset next to the web page.
    #[must_use]
    pub const fn asset_file(self) -> &'static str {
        match self {
            Self::Arabic => "fonts/arabic.ttf",
            Self::Hebrew => "fonts/hebrew.ttf",
            Self::Devanagari => "fonts/devanagari.ttf",
            Self::Thai => "fonts/thai.ttf",
            Self::CjkZh => "fonts/cjk-zh.ttf",
            Self::CjkJa => "fonts/cjk-ja.ttf",
            Self::CjkKo => "fonts/cjk-ko.ttf",
            Self::Emoji => "fonts/emoji.ttf",
        }
    }

    /// Every script with a lazy asset, in manifest order.
    #[must_use]
    pub const fn all() -> [Self; 8] {
        [
            Self::Arabic,
            Self::Hebrew,
            Self::Devanagari,
            Self::Thai,
            Self::CjkZh,
            Self::CjkJa,
            Self::CjkKo,
            Self::Emoji,
        ]
    }
}

/// Common CJK UI families appended (when installed) behind the system
/// Han pick, covering Simplified, Traditional and Japanese.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const HAN_FALLBACK_FAMILIES: &[&str] = &[
    "Microsoft YaHei",
    "Microsoft YaHei UI",
    "SimSun",
    "Microsoft JhengHei",
    "Yu Gothic",
    "Meiryo",
    "PingFang SC",
    "Hiragino Sans GB",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "Droid Sans Fallback",
];

/// Widens the Han (no locale) fallback list. Fontique stores ONE
/// system-picked family per (script, locale) key; on Windows that is
/// a locale-dependent face (often Japanese or Traditional) lacking
/// Simplified-only characters, which then shape as `.notdef`. The
/// system pick stays first (hosts where it already covers everything
/// are unchanged); installed common CJK UI families follow, in
/// order. Parley tries the list per cluster and keeps the first
/// family whose charmap maps it, so the extras only matter for
/// characters the system pick lacks.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn widen_han_fallbacks(collection: &mut Collection) {
    let key =
        parley::fontique::FallbackKey::new(parley::fontique::Script::from_bytes(*b"Hani"), None);
    let mut ids: Vec<_> = collection.fallback_families(key).collect();
    let system_len = ids.len();
    for name in HAN_FALLBACK_FAMILIES {
        if let Some(id) = collection.family_id(name)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    collection.append_fallbacks(key, ids.drain(system_len..));
}

/// Process-wide template for the (expensive) host system-font scan.
/// Fontique clones are independent collections that share nothing,
/// so engines clone this pristine template instead of re-scanning
/// per engine/frame. Cloning under the lock keeps the template
/// itself immutable after construction. Native only: the wasm32
/// system backend is empty by construction, so web engines build a
/// fresh empty collection and never pull in the template machinery.
#[cfg(not(target_arch = "wasm32"))]
fn system_collection_template() -> Collection {
    static TEMPLATE: OnceLock<Mutex<Collection>> = OnceLock::new();
    let cell = TEMPLATE.get_or_init(|| {
        let mut collection = Collection::new(parley::fontique::CollectionOptions {
            shared: false,
            system_fonts: true,
        });
        widen_han_fallbacks(&mut collection);
        Mutex::new(collection)
    });
    match cell.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

/// Fresh font context for `policy`: a cloned system-scan template
/// when the policy uses system fonts, an empty collection otherwise
/// (wasm32 system backends are empty by construction).
fn font_context_for(policy: FontPolicy) -> FontContext {
    #[cfg(not(target_arch = "wasm32"))]
    let system_collection = || system_collection_template();
    #[cfg(target_arch = "wasm32")]
    let system_collection = || {
        Collection::new(parley::fontique::CollectionOptions {
            shared: false,
            system_fonts: true,
        })
    };
    FontContext {
        collection: if policy.uses_system() {
            system_collection()
        } else {
            Collection::new(parley::fontique::CollectionOptions {
                shared: false,
                system_fonts: false,
            })
        },
        source_cache: parley::fontique::SourceCache::default(),
    }
}

impl TextEngine {
    /// Builds an engine with an explicit [`FontPolicy`]. Bundled
    /// registration (with the `bundled-font` feature) happens here
    /// for every policy except [`FontPolicy::SystemOnly`].
    #[must_use]
    #[allow(unused_mut)]
    pub fn with_policy(policy: FontPolicy) -> Self {
        let mut engine = Self {
            font_cx: font_context_for(policy),
            layout_cx: LayoutContext::new(),
            atlas: GlyphAtlas::new(),
            layout_cache: cache::LayoutCache::default(),
            policy,
            pending_fallbacks: Vec::new(),
        };
        #[cfg(feature = "bundled-font")]
        if policy.uses_bundled() {
            crate::register_bundled_fonts(&mut engine);
            // Desktop monochrome emoji: a host colour-emoji face
            // (COLR/CBDT/sbix) shapes to a real glyph id but
            // rasterizes blank in the CPU atlas, so the monochrome
            // subset (same bytes as the web lazy asset) is appended
            // ahead of the system generics on non-wasm targets only.
            // It is never compiled into the wasm.
            #[cfg(not(target_arch = "wasm32"))]
            engine.register_fallback_font_data(crate::FALLBACK_EMOJI.to_vec());
        }
        #[cfg(not(feature = "bundled-font"))]
        let _ = policy;
        engine
    }

    /// The policy this engine was built with.
    #[must_use]
    pub const fn policy(&self) -> FontPolicy {
        self.policy
    }

    /// Appends embedded font bytes *behind* the bundled primaries
    /// (and ahead of the host system generics) instead of replacing
    /// the generic stack like [`TextEngine::register_font_data`].
    /// This is the registration seam for lazily fetched web fallback
    /// assets and the desktop monochrome emoji face: glyphs the
    /// bundled faces cover still resolve to them, glyphs they lack
    /// resolve to the appended face. Clears the layout cache (every
    /// cached layout may shape differently now). Returns true when
    /// at least one face was registered.
    pub fn register_fallback_font_data(&mut self, data: Vec<u8>) -> bool {
        self.layout_cache.clear();
        let families: Vec<_> = self
            .font_cx
            .collection
            .register_fonts(parley::fontique::Blob::from(data), None)
            .iter()
            .map(|(id, _fonts)| *id)
            .collect();
        if families.is_empty() {
            return false;
        }
        for generic in [
            parley::style::GenericFamily::SystemUi,
            parley::style::GenericFamily::SansSerif,
        ] {
            self.font_cx
                .collection
                .append_generic_families(generic, families.iter().copied());
        }
        true
    }

    /// Scripts whose glyphs shaped to `.notdef` in layouts built
    /// since the last take. The web loader drains this after each
    /// frame, fetches only the named assets, registers them with
    /// [`TextEngine::register_fallback_font_data`], and re-runs one
    /// layout/paint. Desktop engines with system fallback normally
    /// report nothing (the host faces cover the glyph); a still
    /// reported script after registration means the asset did not
    /// cover it. Steady state is empty and allocation-free.
    pub fn take_pending_fallback_scripts(&mut self) -> Vec<FallbackScript> {
        std::mem::take(&mut self.pending_fallbacks)
    }

    /// Records the fallback scripts of any `.notdef` glyph runs in a
    /// freshly built layout. Called once per layout-cache miss from
    /// `build_layout`; runs whose glyphs all resolve (the steady
    /// state) add nothing.
    pub(crate) fn note_missing_scripts(&mut self, _layout: &parley::Layout<[u8; 4]>, text: &str) {
        // Cheap gated text scan (P2 wasm-size budget): only engines
        // that can actually be missing glyphs scan — BundledOnly
        // engines, and every wasm engine (no system faces there).
        // Desktop engines with system fallback resolve these
        // scripts through the host, so pending stays empty. A few
        // bundled-covered symbols (e.g. U+2764 in Inter) may plan
        // one asset fetch on wasm; the tracker makes that once-only.
        if self.policy != FontPolicy::BundledOnly && !cfg!(target_arch = "wasm32") {
            return;
        }
        for ch in text.chars() {
            if let Some(script) = FallbackScript::for_char(ch)
                && !self.pending_fallbacks.contains(&script)
            {
                self.pending_fallbacks.push(script);
            }
        }
    }
}
