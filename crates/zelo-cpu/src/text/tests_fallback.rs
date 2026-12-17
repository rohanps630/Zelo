//! Font-policy and fallback coverage (fix-batch P2, H1/H2).
//!
//! Three oracles, strongest first:
//! 1. Default policy: Latin/Greek/Cyrillic shape *and paint*
//!    identically to a BundledOnly engine (bundled Inter wins over
//!    system fonts), while fallback scripts shape real glyphs
//!    (strict on macOS, where every script has a system face;
//!    emoji ink is strict everywhere bundled, via the embedded
//!    monochrome subset).
//! 2. Deterministic assets: a BundledOnly engine plus each shipped
//!    web subset (read from `crates/zelo-web/assets/fonts/`) shapes
//!    its script with no `.notdef` and paints ink — on every host.
//! 3. Pending detection: a BundledOnly engine reports the scripts
//!    it cannot shape, which is the web loader's fetch trigger.

use super::*;
use crate::CpuRenderer;
use parley::PositionedLayoutItem;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const LATIN: &str = "Hello world 123 Zelo";
#[cfg(feature = "bundled-font")]
const GREEK: &str = "\u{0393}\u{03b5}\u{03b9}\u{03b1} \u{03c3}\u{03bf}\u{03c5}";
#[cfg(feature = "bundled-font")]
const CYRILLIC: &str = "\u{041f}\u{0440}\u{0438}\u{0432}\u{0435}\u{0442} \u{043c}\u{0438}\u{0440}";
pub(super) const CHINESE: &str = "\u{4f60}\u{597d}\u{4e16}\u{754c}\u{8fd9}\u{662f}\u{6d4b}\u{8bd5}";
const JAPANESE: &str = "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\u{4e16}\u{754c}";
const KOREAN: &str = "\u{c548}\u{b155}\u{d558}\u{c138}\u{acc4}";
const ARABIC: &str = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}";
const HEBREW: &str = "\u{05e9}\u{05dc}\u{05d5}\u{05dd}";
const DEVANAGARI: &str = "\u{0928}\u{092e}\u{0938}\u{094d}\u{0924}\u{0947} \u{0926}\u{0941}\u{0928}\u{093f}\u{092f}\u{093e}";
const THAI: &str = "\u{0e2a}\u{0e27}\u{0e31}\u{0e2a}\u{0e14}\u{0e35} \u{0e0a}\u{0e32}\u{0e27}\u{0e42}\u{0e25}\u{0e01}";
const EMOJI: &str = "\u{1f44b} \u{1f600} \u{1f389}";

#[cfg(not(feature = "bundled-font"))]
const BARE_INTER: &[u8] = include_bytes!("../../assets/Inter-Regular.ttf");

/// `BundledOnly` engine for tests that also register a shipped
/// per-script subset. Under `bundled-font`, `with_policy` already
/// registers Inter; bare, `crate::BUNDLED_SANS` does not exist
/// (feature-gated in `lib.rs`), so register the same Inter bytes
/// directly — otherwise the ASCII space in samples such as
/// `DEVANAGARI` has no face and shapes `.notdef`.
#[allow(unused_mut)]
fn bundled_only_engine() -> TextEngine {
    let mut engine = TextEngine::with_policy(FontPolicy::BundledOnly);
    #[cfg(not(feature = "bundled-font"))]
    engine.register_font_data(BARE_INTER.to_vec());
    engine
}

/// (glyph count, .notdef count, font blob lengths) for one run.
pub(super) fn run_stats(engine: &mut TextEngine, text: &str) -> (usize, usize, Vec<usize>) {
    let layout = engine.build_layout(
        text,
        24.0,
        FontWeight::Regular,
        TextFamily::Sans,
        FontStyle::Normal,
        false,
        1.0,
        None,
        &[],
        None,
        None,
    );
    let (mut total, mut notdef) = (0_usize, 0_usize);
    let mut fonts = Vec::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(gr) = item else {
                continue;
            };
            let len = gr.run().font().data.as_ref().len();
            if !fonts.contains(&len) {
                fonts.push(len);
            }
            for glyph in gr.positioned_glyphs() {
                total += 1;
                if glyph.id == 0 {
                    notdef += 1;
                }
            }
        }
    }
    (total, notdef, fonts)
}

fn ink_with_engine(renderer: &CpuRenderer) -> usize {
    let surface = renderer.surface();
    let mut ink = 0_usize;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if surface.pixel_at(x, y).is_some_and(|p| p.r > 32) {
                ink += 1;
            }
        }
    }
    ink
}

fn paint_ink_with(register: impl FnOnce(&mut TextEngine), text: &str) -> usize {
    let mut renderer = CpuRenderer::new(640, 48);
    register(renderer.text_engine_mut());
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), text, 24.0, Color::WHITE)
            .frame(Size::new(620.0, 36.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    ink_with_engine(&renderer)
}

#[test]
fn default_policy_latin_is_identical_to_bundled_only() {
    #[cfg(feature = "bundled-font")]
    {
        let mut default_engine = TextEngine::new();
        assert_eq!(
            default_engine.policy(),
            FontPolicy::BundledWithSystemFallback,
            "the default engine is bundled + system fallback"
        );
        let mut bundled_engine = TextEngine::with_policy(FontPolicy::BundledOnly);
        for text in [LATIN, GREEK, CYRILLIC] {
            let d = default_engine.measure_text_styled(text, 24.0, FontWeight::Regular, None, 1.0);
            let b = bundled_engine.measure_text_styled(text, 24.0, FontWeight::Regular, None, 1.0);
            assert_eq!(
                (d.width, d.height),
                (b.width, b.height),
                "default policy measures {text:?} exactly like BundledOnly"
            );
            let (_, d_notdef, d_fonts) = run_stats(&mut default_engine, text);
            assert_eq!(d_notdef, 0, "default policy shapes {text:?} for real");
            assert!(
                d_fonts.contains(&crate::BUNDLED_SANS.len()),
                "default policy resolves {text:?} to bundled Inter, fonts={d_fonts:?}"
            );
        }
        // Paint-level identity is pinned by the harness hash +
        // catalog goldens (unchanged in P2); here the font-face
        // identity above is the shaping half of that proof.
        let ink = paint_ink_with(|_| {}, LATIN);
        assert!(ink > 0, "Latin paints ink");
    }
    #[cfg(not(feature = "bundled-font"))]
    {
        // Bare build: default is system-only by definition.
        let engine = TextEngine::new();
        assert_eq!(engine.policy(), FontPolicy::SystemOnly);
    }
}

#[test]
fn default_policy_shapes_fallback_scripts_with_real_glyphs() {
    let mut engine = TextEngine::new();
    // Emoji is deterministic under bundled-font (embedded
    // monochrome subset on non-wasm): real glyphs + ink everywhere.
    #[cfg(feature = "bundled-font")]
    {
        let (total, notdef, _) = run_stats(&mut engine, EMOJI);
        assert!(
            total > 0 && notdef == 0,
            "emoji shapes real glyphs: {total}/{notdef}"
        );
        let ink = paint_ink_with(|_| {}, EMOJI);
        assert!(ink > 0, "emoji paints monochrome ink: {ink}");
    }
    // System-face scripts: strict where the host ships the faces
    // (macOS). Other hosts are covered deterministically by the
    // shipped-asset test below; here we only require that a script
    // either shapes fully or not at all (never a partial mix that
    // would hide missing coverage mid-run on macOS).
    for (name, text) in [
        ("chinese", CHINESE),
        ("japanese", JAPANESE),
        ("korean", KOREAN),
        ("arabic", ARABIC),
        ("hebrew", HEBREW),
        ("devanagari", DEVANAGARI),
        ("thai", THAI),
    ] {
        let (total, notdef, _) = run_stats(&mut engine, text);
        assert!(total > 0, "{name} shapes glyphs");
        #[cfg(target_os = "macos")]
        assert_eq!(notdef, 0, "macOS system fallback shapes {name} for real");
        // Each space shapes as one real glyph from the bundled Latin
        // face even when the script itself has no face, so "not at all"
        // means every non-space glyph is `.notdef`.
        #[cfg(not(target_os = "macos"))]
        let spaces = text.chars().filter(|c| *c == ' ').count();
        #[cfg(not(target_os = "macos"))]
        assert!(
            notdef == 0 || notdef == total || notdef + spaces == total,
            "{name} shapes fully or not at all on this host: {notdef}/{total} ({spaces} spaces)"
        );
        if notdef == 0 {
            let ink = paint_ink(|_| {}, text);
            // Colour-emoji is the only script whose real glyph can
            // still paint blank; these scripts must ink.
            assert!(ink > 0, "{name} paints real-glyph ink");
        }
        let _ = name;
    }
}

fn paint_ink(register: impl FnOnce(&mut TextEngine), text: &str) -> usize {
    paint_ink_with(register, text)
}

fn shipped_asset(script: FallbackScript) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../zelo-web/assets/fonts")
        .join(script.asset_file().trim_start_matches("fonts/"));
    let bytes = std::fs::read(&path).unwrap_or_default();
    assert!(
        !bytes.is_empty(),
        "shipped web subset must exist for {} at {}",
        script.asset_id(),
        path.display()
    );
    bytes
}

#[test]
fn shipped_web_assets_shape_each_script_for_real() {
    let cases: [(FallbackScript, &str, &str); 8] = [
        (FallbackScript::Arabic, ARABIC, "arabic"),
        (FallbackScript::Hebrew, HEBREW, "hebrew"),
        (FallbackScript::Devanagari, DEVANAGARI, "devanagari"),
        (FallbackScript::Thai, THAI, "thai"),
        (FallbackScript::CjkZh, CHINESE, "chinese"),
        (
            FallbackScript::CjkJa,
            JAPANESE,
            "japanese kana (han via cjk-zh)",
        ),
        (FallbackScript::CjkKo, KOREAN, "korean"),
        (FallbackScript::Emoji, EMOJI, "emoji"),
    ];
    for (script, text, name) in cases {
        let bytes = shipped_asset(script);
        let mut engine = bundled_only_engine();
        assert!(
            engine.register_fallback_font_data(bytes.clone()),
            "{name} asset registers a face"
        );
        let (total, notdef, _) = run_stats(&mut engine, text);
        if script == FallbackScript::CjkJa {
            // The kana asset intentionally carries no kanji; the
            // sample's kana must be real, its han may be .notdef
            // until the cjk-zh asset is also registered (next).
            assert!(total > notdef, "japanese kana shapes real glyphs");
            assert!(
                engine.register_fallback_font_data(shipped_asset(FallbackScript::CjkZh)),
                "cjk-zh asset registers"
            );
            let (_, notdef2, _) = run_stats(&mut engine, text);
            assert_eq!(notdef2, 0, "kana + han complete with both assets");
        } else {
            assert_eq!(
                notdef, 0,
                "{name} shapes with no .notdef from its shipped asset"
            );
        }
        let ink = paint_ink_with(
            |e| {
                // Bare paint engine is SystemOnly; give it the same
                // Inter primary (before the fallback append) so the
                // sample's spaces shape deterministically.
                #[cfg(not(feature = "bundled-font"))]
                e.register_font_data(BARE_INTER.to_vec());
                let _ = e.register_fallback_font_data(bytes.clone());
                if script == FallbackScript::CjkJa {
                    let _ = e.register_fallback_font_data(shipped_asset(FallbackScript::CjkZh));
                }
            },
            text,
        );
        assert!(ink > 0, "{name} paints ink from its shipped asset");
    }
}

#[test]
fn devanagari_clusters_and_cjk_advances() {
    // Devanagari conjuncts: glyphs fewer than codepoints (clusters).
    let bytes = shipped_asset(FallbackScript::Devanagari);
    let mut engine = bundled_only_engine();
    assert!(engine.register_fallback_font_data(bytes));
    let (total, notdef, _) = run_stats(&mut engine, DEVANAGARI);
    assert_eq!(notdef, 0, "devanagari real glyphs");
    assert!(
        total < DEVANAGARI.chars().count(),
        "devanagari clusters: {total} glyphs for {} codepoints",
        DEVANAGARI.chars().count()
    );
    // CJK ideographs advance ~1em each at 24px.
    let zh = shipped_asset(FallbackScript::CjkZh);
    let mut zh_engine = bundled_only_engine();
    assert!(zh_engine.register_fallback_font_data(zh));
    let measured = zh_engine.measure_text_styled(CHINESE, 24.0, FontWeight::Regular, None, 1.0);
    let expect = CHINESE.chars().count() as f32 * 24.0;
    assert!(
        measured.width > expect * 0.8 && measured.width < expect * 1.2,
        "CJK advances ~1em/ideograph: width={} expect~{expect}",
        measured.width
    );
}

#[test]
fn bundled_only_reports_pending_fallback_scripts() {
    let mut engine = TextEngine::with_policy(FontPolicy::BundledOnly);
    let _ = engine.measure_text_styled(CHINESE, 16.0, FontWeight::Regular, None, 1.0);
    let _ = engine.measure_text_styled(ARABIC, 16.0, FontWeight::Regular, None, 1.0);
    let pending = engine.take_pending_fallback_scripts();
    assert!(
        pending.contains(&FallbackScript::CjkZh) && pending.contains(&FallbackScript::Arabic),
        "bundled-only engine reports missing scripts: {pending:?}"
    );
    // Drained: Latin alone adds nothing on a fresh take.
    let _ = engine.measure_text_styled(LATIN, 16.0, FontWeight::Regular, None, 1.0);
    assert!(
        engine.take_pending_fallback_scripts().is_empty(),
        "latin adds no pending fallback scripts"
    );
    // Registering the asset behind the primaries keeps Latin on the
    // bundled face (append, not replace).
    #[cfg(feature = "bundled-font")]
    {
        let mut e2 = bundled_only_engine();
        assert!(e2.register_fallback_font_data(shipped_asset(FallbackScript::Arabic)));
        let (_, notdef, fonts) = run_stats(&mut e2, LATIN);
        assert_eq!(notdef, 0, "latin still shapes after fallback append");
        assert!(
            fonts.contains(&crate::BUNDLED_SANS.len()),
            "latin still resolves to bundled Inter after append: {fonts:?}"
        );
    }
}

#[test]
fn fallback_script_mapping_covers_the_listed_scripts() {
    assert_eq!(
        FallbackScript::for_char('\u{4f60}'),
        Some(FallbackScript::CjkZh)
    );
    assert_eq!(
        FallbackScript::for_char('\u{3053}'),
        Some(FallbackScript::CjkJa)
    );
    assert_eq!(
        FallbackScript::for_char('\u{ac00}'),
        Some(FallbackScript::CjkKo)
    );
    assert_eq!(
        FallbackScript::for_char('\u{0645}'),
        Some(FallbackScript::Arabic)
    );
    assert_eq!(
        FallbackScript::for_char('\u{05e9}'),
        Some(FallbackScript::Hebrew)
    );
    assert_eq!(
        FallbackScript::for_char('\u{0928}'),
        Some(FallbackScript::Devanagari)
    );
    assert_eq!(
        FallbackScript::for_char('\u{0e2a}'),
        Some(FallbackScript::Thai)
    );
    assert_eq!(
        FallbackScript::for_char('\u{1f600}'),
        Some(FallbackScript::Emoji)
    );
    // Symbols bundled Inter already covers must not plan a fetch.
    assert_eq!(FallbackScript::for_char('\u{2318}'), None, "⌘ is in Inter");
    assert_eq!(
        FallbackScript::for_char('\u{2764}'),
        None,
        "❤ is in Inter (FE0F still triggers)"
    );
    assert_eq!(
        FallbackScript::for_char('\u{fe0f}'),
        Some(FallbackScript::Emoji)
    );
    for ch in ['A', '\u{03b1}', '\u{0416}'] {
        assert_eq!(
            FallbackScript::for_char(ch),
            None,
            "bundled-covered script char {ch:?} maps to no lazy asset"
        );
    }
}
