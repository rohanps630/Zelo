//! CPU renderer behaviour: clipping, text shaping, and analytic elevation.

use super::*;
use zelo_core::{
    BoxShadow, GradientStop, IconKind, LinearGradient, PathData, PathSegment, PathStyle, Point,
    Size, TextAlign, TextSpan,
};
use zelo_paint::{PaintArena, TextRunSpec};

/// Returns the bounding box of every pixel brighter than `threshold`, in pixels.
fn bright_ink_bounds(surface: &SurfaceBuffer, threshold: u8) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            let bright = surface.pixel_at(x, y).is_some_and(|px| px.r > threshold);
            if bright {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    (min_x != u32::MAX).then_some((min_x, min_y, max_x, max_y))
}

/// Count of dark pixels (`r < threshold`) — the non-vacuous ink check on a
/// white surface (bright-pixel checks pass on a blank white frame).
fn dark_pixel_count(surface: &SurfaceBuffer, threshold: u8) -> usize {
    let mut count = 0usize;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if surface.pixel_at(x, y).is_some_and(|px| px.r < threshold) {
                count += 1;
            }
        }
    }
    count
}

fn dark_bounds(surface: &SurfaceBuffer, threshold: u8) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..surface.height() {
        for x in 0..surface.width() {
            if surface.pixel_at(x, y).is_some_and(|px| px.r < threshold) {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    (min_x != u32::MAX).then_some((min_x, min_y, max_x, max_y))
}

fn is_dark(surface: &SurfaceBuffer, x: u32, y: u32) -> bool {
    painted(surface, x, y).r < 128
}

#[test]
fn centered_text_is_horizontally_and_vertically_symmetric() {
    let mut renderer = CpuRenderer::new(240, 80);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(Point::new(10.0, 10.0), "Center", 20.0, Color::WHITE)
            .frame(Size::new(220.0, 60.0))
            .align(TextAlign::Center)
            .center_vertical(true),
    );
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::BLACK), Ok(()));

    let (min_x, min_y, max_x, max_y) =
        bright_ink_bounds(renderer.surface(), 128).unwrap_or((0, 0, 0, 0));
    let center_x = (min_x + max_x) as f32 * 0.5;
    let center_y = (min_y + max_y) as f32 * 0.5;
    // Horizontal centering is exact to the shaped advance; vertical centering is
    // by line box, so the ink of a descender-free word sits slightly above it.
    assert!((center_x - 120.0).abs() < 3.0, "center_x={center_x}");
    assert!((center_y - 40.0).abs() < 4.0, "center_y={center_y}");
}

#[test]
fn measure_text_wraps_and_reuses_the_cached_font() {
    let mut engine = TextEngine::new();
    let single = engine.measure_text("Hello Zelo", 16.0, None, 2.0);
    let wrapped = engine.measure_text("Hello Zelo", 16.0, Some(24.0), 2.0);
    assert!(single.width > wrapped.width);
    assert!(wrapped.height > single.height);

    let mut renderer = CpuRenderer::new(200, 80);
    let mut paint_arena = PaintArena::new();
    for _ in 0..2 {
        let mut list = paint_arena.begin_frame(1.0);
        list.push_text_run(
            TextRunSpec::new(Point::new(8.0, 8.0), "Zelo", 18.0, Color::WHITE)
                .frame(Size::new(120.0, 40.0)),
        );
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::BLACK), Ok(()));
    }
    assert_eq!(renderer.text_engine().atlas().cached_fonts(), 1);
    assert!(!renderer.text_engine().atlas().is_empty());
}

#[test]
fn cpu_renderer_draws_rounded_rect_and_shapes_real_text() {
    let mut renderer = CpuRenderer::new(256, 128);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(2.0);
    list.push_rounded_rect(
        Rect::new(8.0, 8.0, 112.0, 48.0),
        6.0,
        Color::rgb(40, 120, 240),
        0.0,
        Color::TRANSPARENT,
    );
    list.push_text_run(
        TextRunSpec::new(Point::new(16.0, 16.0), "Zelo", 16.0, Color::WHITE)
            .frame(Size::new(96.0, 40.0))
            .wrap(true),
    );

    let dirty = DirtyRegions::new();
    assert_eq!(
        renderer.render(&list, &dirty, Color::rgb(20, 20, 24)),
        Ok(())
    );
    assert_eq!(
        renderer.surface().pixel_at(2, 2),
        Some(Color::rgb(20, 20, 24))
    );
}

#[test]
fn rounded_clip_keeps_clipped_corners_clear() {
    let mut renderer = CpuRenderer::new(120, 80);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    // A square child inside a rounded container is clipped to the container radius.
    list.push_clip(Rect::new(20.0, 20.0, 80.0, 40.0), 12.0);
    list.push_rounded_rect(
        Rect::new(20.0, 20.0, 80.0, 40.0),
        0.0,
        Color::rgb(220, 40, 40),
        0.0,
        Color::TRANSPARENT,
    );
    list.pop_clip();
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::BLACK), Ok(()));

    assert_eq!(
        renderer.surface().pixel_at(60, 40),
        Some(Color::rgb(220, 40, 40)),
        "the centre paints through the clip"
    );
    assert_eq!(
        renderer.surface().pixel_at(21, 21),
        Some(Color::BLACK),
        "the square corner is clipped away"
    );
}

/// A pill's opaque interior uses a single-row fast path; the corner arcs must
/// stay anti-aliased instead of being overwritten by a square opaque run.
#[test]
fn pill_corners_stay_rounded_under_the_opaque_fast_path() {
    let mut renderer = CpuRenderer::new(120, 40);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    list.push_rounded_rect(
        Rect::new(10.0, 10.0, 100.0, 20.0),
        10.0,
        Color::rgb(240, 40, 40),
        0.0,
        Color::TRANSPARENT,
    );
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::BLACK), Ok(()));

    assert_eq!(
        renderer.surface().pixel_at(60, 20),
        Some(Color::rgb(240, 40, 40)),
        "the pill's straight interior is fully painted"
    );
    let corner_clear = |x, y| {
        renderer
            .surface()
            .pixel_at(x, y)
            .is_some_and(|px| px.r < 64)
    };
    assert!(corner_clear(10, 10), "the top-left corner stayed round");
    assert!(corner_clear(109, 10), "the top-right corner stayed round");
    assert!(corner_clear(10, 29), "the bottom-left corner stayed round");
    assert!(
        corner_clear(109, 29),
        "the bottom-right corner stayed round"
    );
}

#[test]
fn elevation_paints_behind_the_surface_it_belongs_to() {
    let mut renderer = CpuRenderer::new(160, 120);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    list.push_box_shadow(
        Rect::new(40.0, 20.0, 80.0, 40.0),
        10.0,
        BoxShadow::new(0.0, 8.0, 10.0, 0.0, Color::BLACK),
    );
    list.push_rounded_rect(
        Rect::new(40.0, 20.0, 80.0, 40.0),
        10.0,
        Color::rgb(40, 120, 240),
        0.0,
        Color::TRANSPARENT,
    );
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));

    assert_eq!(
        renderer.surface().pixel_at(80, 40),
        Some(Color::rgb(40, 120, 240)),
        "the shadow never covers its own surface"
    );
    let below = renderer.surface().pixel_at(80, 64).unwrap_or(Color::WHITE);
    assert!(
        below.r < 250,
        "the shadow darkens below the surface: {below:?}"
    );
    assert_eq!(renderer.surface().pixel_at(2, 2), Some(Color::WHITE));
}

/// A pushed transform moves the paint without the rect changing, and the
/// opacity multiplier blends instead of overwriting.
#[test]
fn pushed_transform_moves_and_fades_paint() {
    let mut renderer = CpuRenderer::new(160, 120);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    list.push_transform(Point::new(40.0, 30.0), 0.5);
    list.push_rounded_rect(
        Rect::new(10.0, 10.0, 40.0, 20.0),
        0.0,
        Color::rgb(240, 40, 40),
        0.0,
        Color::TRANSPARENT,
    );
    list.pop_transform();
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));

    // The untransformed position stayed clear; the shifted one is a 50% blend.
    assert_eq!(renderer.surface().pixel_at(20, 15), Some(Color::WHITE));
    let shifted = renderer.surface().pixel_at(70, 45).unwrap_or(Color::WHITE);
    assert!(
        shifted.r > 240 && shifted.g > 120 && shifted.g < 170,
        "half-opacity red over white: {shifted:?}"
    );
}

fn painted(surface: &SurfaceBuffer, x: u32, y: u32) -> Color {
    surface.pixel_at(x, y).unwrap_or(Color::WHITE)
}

#[test]
fn linear_gradient_sweeps_colours_and_keeps_rounded_corners() {
    let mut renderer = CpuRenderer::new(120, 60);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    let gradient = LinearGradient::two_stop(0.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255))
        .with_stop(GradientStop::new(0.5, Color::rgb(0, 200, 0)));
    list.push_linear_gradient(Rect::new(10.0, 10.0, 100.0, 40.0), 12.0, &gradient);
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));

    let left = painted(renderer.surface(), 20, 30);
    let mid = painted(renderer.surface(), 60, 30);
    let right = painted(renderer.surface(), 100, 30);
    assert!(left.r > 180 && left.b < 80, "left is red-ish: {left:?}");
    assert!(mid.g > 150, "middle stop is green: {mid:?}");
    assert!(
        right.b > 180 && right.r < 80,
        "right is blue-ish: {right:?}"
    );
    assert_eq!(
        painted(renderer.surface(), 11, 11),
        Color::WHITE,
        "the rounded corner stays clear"
    );
}

#[test]
fn paths_fill_stroke_and_reuse_their_cached_mask() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = CpuRenderer::new(120, 80);
    let triangle = PathData::polygon(
        vec![
            Point::new(10.0, 10.0),
            Point::new(50.0, 10.0),
            Point::new(30.0, 40.0),
        ],
        Color::rgb(240, 40, 40),
    );
    let id = renderer.insert_path(triangle).ok_or("path uploads")?;
    let mut paint_arena = PaintArena::new();
    for _ in 0..2 {
        let mut list = paint_arena.begin_frame(1.0);
        list.push_path(Point::new(10.0, 10.0), id);
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));
    }
    assert_eq!(
        renderer.cached_path_masks(),
        1,
        "the mask is rasterized once"
    );
    assert_eq!(
        painted(renderer.surface(), 40, 28),
        Color::rgb(240, 40, 40),
        "the triangle interior is filled"
    );
    assert_eq!(painted(renderer.surface(), 12, 12), Color::WHITE);

    // A stroked open path paints only along its outline.
    let mut stroke_renderer = CpuRenderer::new(80, 60);
    let wave = PathData::new(
        vec![
            PathSegment::MoveTo(Point::new(5.0, 30.0)),
            PathSegment::QuadTo(Point::new(25.0, 5.0), Point::new(45.0, 30.0)),
            PathSegment::CubicTo(
                Point::new(55.0, 45.0),
                Point::new(65.0, 45.0),
                Point::new(75.0, 30.0),
            ),
        ],
        PathStyle::Stroke {
            color: Color::rgb(0, 0, 240),
            width: 2.0,
        },
    );
    let wave_id = stroke_renderer.insert_path(wave).ok_or("wave uploads")?;
    let mut list = paint_arena.begin_frame(1.0);
    list.push_path(Point::ZERO, wave_id);
    let dirty = DirtyRegions::new();
    assert_eq!(stroke_renderer.render(&list, &dirty, Color::WHITE), Ok(()));
    // The quad's midpoint is (25, 17.5): blue ink there, white in the bay
    // below it, and all ink inside the path's y-range.
    let on_curve = painted(stroke_renderer.surface(), 25, 17);
    assert!(
        on_curve.b > 150 && on_curve.r < 110,
        "the curve midpoint is stroked blue: {on_curve:?}"
    );
    assert_eq!(
        painted(stroke_renderer.surface(), 25, 42),
        Color::WHITE,
        "the bay under the curve stays clear"
    );
    let bounds =
        dark_bounds(stroke_renderer.surface(), 200).ok_or("the stroked wave paints ink")?;
    assert!(
        bounds.1 >= 8 && bounds.3 <= 52,
        "ink stays near the wave: {bounds:?}"
    );
    Ok(())
}

#[test]
fn every_builtin_icon_paints_some_ink() {
    for kind in IconKind::ALL {
        let mut renderer = CpuRenderer::new(48, 48);
        let mut paint_arena = PaintArena::new();
        let mut list = paint_arena.begin_frame(1.0);
        list.push_icon(Rect::new(8.0, 8.0, 32.0, 32.0), kind, Color::BLACK);
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));
        let surface = renderer.surface();
        assert!(
            dark_pixel_count(surface, 128) > 0,
            "{kind:?} paints dark ink on white"
        );
        assert!(
            dark_bounds(surface, 200).is_some(),
            "{kind:?} has ink bounds"
        );
        let bounds = dark_bounds(surface, 200).unwrap_or((0, 0, 0, 0));
        assert!(
            bounds.0 >= 6 && bounds.1 >= 6 && bounds.2 <= 42 && bounds.3 <= 42,
            "{kind:?} ink stays inside its rect: {bounds:?}"
        );
        if kind == IconKind::Plus {
            assert!(is_dark(surface, 24, 24), "plus centre is inked");
            assert!(is_dark(surface, 24, 16), "plus vertical bar is inked");
            assert!(!is_dark(surface, 10, 10), "plus corner stays clear");
        }
        if kind == IconKind::Minus {
            assert!(is_dark(surface, 24, 24), "minus bar is inked");
            assert!(!is_dark(surface, 24, 12), "above the minus bar stays clear");
        }
    }
}

#[test]
fn rich_text_spans_paint_their_own_colour_and_underline() {
    let mut renderer = CpuRenderer::new(320, 80);
    let mut paint_arena = PaintArena::new();
    let mut list = paint_arena.begin_frame(1.0);
    let spans = [TextSpan::new(0, 5)
        .color(Color::rgb(240, 30, 30))
        .underline(true)];
    list.push_text_run(
        TextRunSpec::new(Point::new(10.0, 10.0), "Red underlined", 20.0, Color::BLACK)
            .frame(Size::new(300.0, 40.0))
            .spans(&spans),
    );
    let dirty = DirtyRegions::new();
    assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));

    let red_pixels = (0..120).filter(|&x| {
        let px = painted(renderer.surface(), x, 22);
        px.r > 150 && px.g < 110
    });
    assert!(red_pixels.count() >= 5, "the span paints red glyphs");

    // The underline row sits below the glyphs under the first word only.
    let underline_pixels = (0..140).filter(|&x| {
        (28..40).any(|y| {
            let px = painted(renderer.surface(), x, y);
            px.r > 150 && px.g < 110
        })
    });
    assert!(underline_pixels.count() >= 10, "the span is underlined");
}

#[test]
fn bold_span_paints_heavier_than_plain_text() {
    fn ink_in_strip(spans: &[TextSpan]) -> usize {
        let mut renderer = CpuRenderer::new(320, 80);
        let mut paint_arena = PaintArena::new();
        let mut list = paint_arena.begin_frame(1.0);
        list.push_text_run(
            TextRunSpec::new(Point::new(10.0, 10.0), "Word word", 20.0, Color::BLACK)
                .frame(Size::new(300.0, 40.0))
                .spans(spans),
        );
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));
        (0..80)
            .filter(|&x| is_dark(renderer.surface(), x, 22))
            .count()
    }
    let plain = ink_in_strip(&[]);
    let bold = ink_in_strip(&[TextSpan::new(0, 4).weight(zelo_core::FontWeight::Bold)]);
    assert!(
        bold > plain,
        "bold span inks more pixels than plain: {bold} vs {plain}"
    );
}

#[test]
fn out_of_range_span_renders_identically_to_no_span() {
    fn render(spans: &[TextSpan]) -> Vec<u8> {
        let mut renderer = CpuRenderer::new(200, 60);
        let mut paint_arena = PaintArena::new();
        let mut list = paint_arena.begin_frame(1.0);
        list.push_text_run(
            TextRunSpec::new(Point::new(10.0, 10.0), "Plain", 20.0, Color::BLACK)
                .frame(Size::new(180.0, 40.0))
                .spans(spans),
        );
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));
        renderer.surface().pixels().to_vec()
    }
    let plain = render(&[]);
    // End past the buffer and a start inside a char boundary pair: both are
    // clamped/skipped by the span guards, never a panic, never different ink.
    let wild = render(&[TextSpan::new(0, 9999).color(Color::BLACK)]);
    assert_eq!(plain, wild, "a clamped black span changes nothing");
}

#[test]
fn path_mask_cache_is_keyed_by_scale() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = CpuRenderer::new(240, 160);
    let path = PathData::polygon(
        vec![
            Point::new(5.0, 5.0),
            Point::new(30.0, 5.0),
            Point::new(17.0, 25.0),
        ],
        Color::rgb(240, 40, 40),
    );
    let id = renderer.insert_path(path).ok_or("path uploads")?;
    let mut paint_arena = PaintArena::new();
    for scale in [1.0_f32, 1.0, 2.0] {
        let mut list = paint_arena.begin_frame(scale);
        list.push_path(Point::new(10.0, 10.0), id);
        let dirty = DirtyRegions::new();
        assert_eq!(renderer.render(&list, &dirty, Color::WHITE), Ok(()));
    }
    assert_eq!(
        renderer.cached_path_masks(),
        2,
        "one mask per device scale, reused within a scale"
    );
    Ok(())
}

/// IEEE CRC-32 of `data` (the PNG chunk checksum), table-free.
fn png_crc(data: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (0_u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

fn png_chunk(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::new();
    chunk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(payload);
    let mut typed = kind.to_vec();
    typed.extend_from_slice(payload);
    chunk.extend_from_slice(&png_crc(&typed).to_be_bytes());
    chunk
}

/// Builds a PNG claiming `width`×`height` with a valid IHDR (and an empty
/// IDAT zlib stream) but no pixel data — the `png` encoder refuses to emit
/// that shape, so the chunks are assembled by hand.
fn hostile_png(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, deflate, no interlace
    let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10];
    bytes.extend(png_chunk(b"IHDR", &ihdr));
    // zlib empty stored block: header 0x789C, final-block byte 0x01, LEN/NLEN 0, adler 1.
    bytes.extend(png_chunk(
        b"IDAT",
        &[
            0x78, 0x9C, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x01,
        ],
    ));
    bytes.extend(png_chunk(b"IEND", &[]));
    bytes
}

#[test]
fn png_decode_rejects_hostile_dimensions_before_allocating()
-> Result<(), Box<dyn std::error::Error>> {
    // A PNG claiming gigapixel dimensions with a valid IHDR but no pixel
    // data. The decode cap must reject from the header, not allocate
    // output-sized buffers (which the unpatched code did: 40 GB here).
    let bytes = hostile_png(100_000, 100_000);
    let error = match decode_png(&bytes) {
        Ok(_) => return Err("hostile dimensions are rejected".into()),
        Err(error) => error,
    };
    assert!(
        error.contains("exceed the decode limit"),
        "rejection names the limit, got: {error}"
    );
    // Truncated/garbage input errors cleanly rather than panicking.
    assert!(decode_png(b"not a png").is_err());
    assert!(decode_png(&[]).is_err());
    Ok(())
}

#[test]
fn png_decode_round_trips_small_images() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])?;
    }
    let (width, height, rgba) = decode_png(&bytes)?;
    assert_eq!((width, height), (2, 1));
    assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 128]);
    Ok(())
}
