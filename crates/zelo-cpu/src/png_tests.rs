//! Audit regression tests: PNG decode hardening and per-region dirty repaints.

use super::*;
use zelo_paint::PaintArena;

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

#[test]
fn distant_dirty_regions_repaint_without_touching_the_gap() -> Result<(), Box<dyn std::error::Error>>
{
    // Frame 1 (no dirty regions = full repaint): grey ground, red left,
    // blue right. Frame 2: the ground colour changes to black and the two
    // blocks change colour, but only the two block rects are dirty. The
    // clean gap between them must keep frame 1's grey — the old
    // bounding-rect repaint cleared and redrew the whole span.
    let mut renderer = CpuRenderer::new(200, 60);
    let mut paint_arena = PaintArena::new();
    let block = |list: &mut PaintList<'_>, ground: Color, left: Color, right: Color| {
        list.push_rounded_rect(
            Rect::new(0.0, 0.0, 200.0, 60.0),
            0.0,
            ground,
            0.0,
            Color::TRANSPARENT,
        );
        list.push_rounded_rect(
            Rect::new(10.0, 10.0, 20.0, 20.0),
            0.0,
            left,
            0.0,
            Color::TRANSPARENT,
        );
        list.push_rounded_rect(
            Rect::new(170.0, 10.0, 20.0, 20.0),
            0.0,
            right,
            0.0,
            Color::TRANSPARENT,
        );
    };
    let grey = Color::rgb(200, 200, 200);
    {
        let mut list = paint_arena.begin_frame(1.0);
        block(
            &mut list,
            grey,
            Color::rgb(255, 0, 0),
            Color::rgb(0, 0, 255),
        );
        renderer.render(&list, &DirtyRegions::new(), Color::WHITE)?;
    }
    assert_eq!(renderer.surface().pixel_at(100, 30), Some(grey));

    let mut dirty = DirtyRegions::new();
    dirty.push(Rect::new(10.0, 10.0, 20.0, 20.0));
    dirty.push(Rect::new(170.0, 10.0, 20.0, 20.0));
    {
        let mut list = paint_arena.begin_frame(1.0);
        block(
            &mut list,
            Color::rgb(10, 10, 10),
            Color::rgb(0, 255, 0),
            Color::rgb(255, 255, 0),
        );
        renderer.render(&list, &dirty, Color::WHITE)?;
    }
    assert_eq!(
        renderer.surface().pixel_at(100, 30),
        Some(grey),
        "the clean gap is neither cleared nor redrawn"
    );
    assert_eq!(
        renderer.surface().pixel_at(20, 20),
        Some(Color::rgb(0, 255, 0))
    );
    assert_eq!(
        renderer.surface().pixel_at(180, 20),
        Some(Color::rgb(255, 255, 0))
    );
    Ok(())
}
