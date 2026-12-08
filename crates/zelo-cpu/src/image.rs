//! CPU RGBA8 texture blitting and PNG decoding, respecting dirty rects and rounded clips.

use std::io::Cursor;

use zelo_core::{Color, ImageData, ImageFit, Rect};

use crate::{DrawContext, SurfaceBuffer};

/// Largest image `decode_png` will materialise, in pixels (4096×4096).
///
/// The cap is enforced from the IHDR *before* any pixel buffer is allocated:
/// `Reader::output_buffer_size` is derived from untrusted header dimensions,
/// and the `png` decoder's own byte limit does not cover the caller-side
/// `vec![0; output_buffer_size]` allocation below.
pub const MAX_IMAGE_PIXELS: u64 = 16 * 1024 * 1024;
/// Largest single image dimension `decode_png` will materialise.
pub const MAX_IMAGE_DIM: u32 = 16_384;

/// Decodes a PNG byte slice into `(width, height, rgba8_pixels)`.
pub fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    // Bound the decoder's internal allocations too (decompression bombs):
    // input bytes are already in memory; this caps expanded scratch.
    decoder.set_limits(png::Limits {
        bytes: (MAX_IMAGE_PIXELS as usize).saturating_mul(4),
    });
    let mut reader = decoder
        .read_info()
        .map_err(|err| format!("png header: {err}"))?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM || pixels > MAX_IMAGE_PIXELS {
        return Err(format!(
            "png dimensions {width}x{height} exceed the decode limit ({MAX_IMAGE_PIXELS} pixels, {MAX_IMAGE_DIM}px per side)"
        ));
    }
    let buffer_size = reader.output_buffer_size();
    let mut raw = vec![0u8; buffer_size];
    let info = reader
        .next_frame(&mut raw)
        .map_err(|err| format!("png frame: {err}"))?;
    let frame = raw
        .get(..info.buffer_size())
        .ok_or_else(|| "png frame truncated".to_owned())?;
    // RGBA frames are moved out of the decode buffer instead of copied.
    if info.color_type == png::ColorType::Rgba {
        raw.truncate(info.buffer_size());
        return Ok((info.width, info.height, raw));
    }
    let pixel_count = (info.width as usize).saturating_mul(info.height as usize);
    let mut rgba = Vec::with_capacity(pixel_count.saturating_mul(4));
    match info.color_type {
        // Handled by the early return above; kept so the match stays exhaustive
        // without an unreachable panic path.
        png::ColorType::Rgba => rgba.extend_from_slice(frame),
        png::ColorType::Rgb => {
            for &[r, g, b] in frame.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for &[gray, alpha] in frame.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[gray, gray, gray, alpha]);
            }
        }
        png::ColorType::Grayscale => {
            for &gray in frame {
                rgba.extend_from_slice(&[gray, gray, gray, 255]);
            }
        }
        png::ColorType::Indexed => {
            return Err("unexpected unexpanded indexed PNG".to_owned());
        }
    }
    Ok((info.width, info.height, rgba))
}

/// Blits `image` into `surface` inside `rect`, applying `fit`, corner `radius`, and `ctx`.
pub(crate) fn draw_image(
    surface: &mut SurfaceBuffer,
    rect: Rect,
    radius: f32,
    image: &ImageData,
    fit: ImageFit,
    ctx: DrawContext,
) {
    if rect.is_empty() || ctx.opacity <= 0.0 {
        return;
    }
    let rx0 = rect.x * ctx.scale;
    let ry0 = rect.y * ctx.scale;
    let rx1 = rect.right() * ctx.scale;
    let ry1 = rect.bottom() * ctx.scale;
    let box_w = (rx1 - rx0).max(0.0);
    let box_h = (ry1 - ry0).max(0.0);
    if box_w <= 0.0 || box_h <= 0.0 {
        return;
    }

    let img_w = image.width() as f32;
    let img_h = image.height() as f32;
    let (draw_x, draw_y, draw_w, draw_h) = match fit {
        ImageFit::Fill => (rx0, ry0, box_w, box_h),
        ImageFit::Contain => {
            let scale = (box_w / img_w).min(box_h / img_h);
            let w = img_w * scale;
            let h = img_h * scale;
            (rx0 + (box_w - w) * 0.5, ry0 + (box_h - h) * 0.5, w, h)
        }
        ImageFit::Cover => {
            let scale = (box_w / img_w).max(box_h / img_h);
            let w = img_w * scale;
            let h = img_h * scale;
            (rx0 + (box_w - w) * 0.5, ry0 + (box_h - h) * 0.5, w, h)
        }
    };

    let x0 = (rx0.max(draw_x).floor().max(0.0) as u32).max(ctx.clip[0]);
    let y0 = (ry0.max(draw_y).floor().max(0.0) as u32).max(ctx.clip[1]);
    let x1 = (rx1.min(draw_x + draw_w).ceil().max(0.0) as u32).min(ctx.clip[2]);
    let y1 = (ry1.min(draw_y + draw_h).ceil().max(0.0) as u32).min(ctx.clip[3]);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let half_w = box_w * 0.5;
    let half_h = box_h * 0.5;
    let cx = rx0 + half_w;
    let cy = ry0 + half_h;
    let r = (radius * ctx.scale).clamp(0.0, half_w.min(half_h));

    for y in y0..y1 {
        let py = (y as f32) + 0.5;
        let v = ((py - draw_y) / draw_h).clamp(0.0, 1.0);
        for x in x0..x1 {
            let px = (x as f32) + 0.5;
            let rounded_cov = if r > 0.0 {
                let qx = (px - cx).abs() - (half_w - r);
                let qy = (py - cy).abs() - (half_h - r);
                let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                (0.5 - dist).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let cov = rounded_cov * ctx.opacity * ctx.clip_coverage(x, y);
            if cov <= 0.0 {
                continue;
            }
            let u = ((px - draw_x) / draw_w).clamp(0.0, 1.0);
            let sample = sample_bilinear(image, u, v);
            surface.blend_pixel(x, y, sample, cov);
        }
    }
}

fn sample_bilinear(image: &ImageData, u: f32, v: f32) -> Color {
    let w = image.width();
    let h = image.height();
    let fx = (u * (w as f32) - 0.5).clamp(0.0, (w.saturating_sub(1)) as f32);
    let fy = (v * (h as f32) - 0.5).clamp(0.0, (h.saturating_sub(1)) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w.saturating_sub(1));
    let y1 = (y0 + 1).min(h.saturating_sub(1));
    let tx = fx - (x0 as f32);
    let ty = fy - (y0 as f32);

    let p00 = pixel_at(image, x0, y0);
    let p10 = pixel_at(image, x1, y0);
    let p01 = pixel_at(image, x0, y1);
    let p11 = pixel_at(image, x1, y1);

    let lerp = |a: u8, b: u8, c: u8, d: u8| -> u8 {
        let top = f32::from(a) * (1.0 - tx) + f32::from(b) * tx;
        let bot = f32::from(c) * (1.0 - tx) + f32::from(d) * tx;
        (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8
    };
    Color::rgba(
        lerp(p00[0], p10[0], p01[0], p11[0]),
        lerp(p00[1], p10[1], p01[1], p11[1]),
        lerp(p00[2], p10[2], p01[2], p11[2]),
        lerp(p00[3], p10[3], p01[3], p11[3]),
    )
}

fn pixel_at(image: &ImageData, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y as usize) * (image.width() as usize) + (x as usize)) * 4;
    match image.pixels().get(idx..idx + 4) {
        Some([r, g, b, a]) => [*r, *g, *b, *a],
        _ => [0, 0, 0, 0],
    }
}
