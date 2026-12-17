//! WGSL for the instanced SDF paint pipeline.
//!
//! One fullscreen triangle covers the surface; every draw is a handful of
//! uniforms describing one rect and how to shade it (kind 0 = rounded rect,
//! 1 = linear gradient, 2 = analytic shadow, 3 = textured quad). Coverage
//! comes from the same rounded-box signed distance the CPU rasterizer uses,
//! so GPU and CPU corners agree pixel-for-pixel at the same resolution.

pub(crate) const SHADER: &str = r#"
struct Uniforms {
    rect: vec4<f32>,          // x, y, w, h in physical pixels
    radius: f32,
    kind: f32,
    angle: f32,               // gradient angle (radians) or shadow blur
    border_width: f32,
    fill: vec4<f32>,          // straight RGBA 0..1
    border_color: vec4<f32>,
    clip_rect: vec4<f32>,     // x, y, w, h in physical pixels
    clip_radius: f32,
    opacity: f32,
    stop_count: f32,
    viewport_w: f32,
    viewport_h: f32,
    srgb_output: f32,   // 1.0 when the render target is an sRGB format
    stops: array<vec4<f32>, 32>,
    offsets: array<vec4<f32>, 32>,
    quad: vec4<f32>,           // geometry rect (may exceed `rect` for shadows)
    uv: vec4<f32>,             // normalized source rect for textured draws
    clip_rect2: vec4<f32>,      // parent rounded clip (T37a)
    clip_radius2: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) px: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> VertexOut {
    // Two triangles covering exactly the (possibly oversized) quad rect, so
    // fragment cost scales with dirty area, not surface area.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let corner = corners[index];
    let px = u.quad.xy + corner * u.quad.zw;
    var out: VertexOut;
    out.clip = vec4<f32>(
        (px.x / max(u.viewport_w, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(u.viewport_h, 1.0)) * 2.0,
        0.0,
        1.0,
    );
    out.px = px;
    return out;
}

fn rounded_distance(p: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
    // Mirror the CPU SDF: half-extents clamp at 0 and the radius clamps into
    // 0..=min(half). A negative-spread shadow can invert its rect (negative
    // w/h) and drive radius + spread below zero; unclamped, both corrupt
    // the distance instead of degrading to the degenerate box the CPU paints.
    let raw_half = rect.zw * 0.5;
    let half = max(raw_half, vec2<f32>(0.0, 0.0));
    let r = min(max(radius, 0.0), min(half.x, half.y));
    let center = rect.xy + raw_half;
    let q = abs(p - center) - (half - vec2<f32>(r, r));
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn coverage(distance: f32) -> f32 {
    return clamp(0.5 - distance, 0.0, 1.0);
}

fn clip_coverage(p: vec2<f32>) -> f32 {
    // T37a: minimum over the two innermost rounded boxes. A radius of 0 is a
    // plain box, not "no clip": the default full-surface box has coverage 1
    // at every pixel centre (0.5 px inside each edge), so applying both
    // boxes unconditionally keeps the no-clip case a no-op.
    let cov1 = coverage(rounded_distance(p, u.clip_rect, u.clip_radius));
    let cov2 = coverage(rounded_distance(p, u.clip_rect2, u.clip_radius2));
    return min(cov1, cov2);
}

fn sample_stops(t: f32) -> vec4<f32> {
    let count = i32(u.stop_count);
    if count <= 0 {
        return vec4<f32>(0.0);
    }
    if count == 1 || t <= u.offsets[0].x {
        return u.stops[0];
    }
    for (var i = 0; i < 31; i = i + 1) {
        if i + 1 >= count {
            break;
        }
        if t <= u.offsets[i + 1].x {
            let span = max(u.offsets[i + 1].x - u.offsets[i].x, 0.00001);
            let local = clamp((t - u.offsets[i].x) / span, 0.0, 1.0);
            // Premultiplied mix (T37b, matches the CPU rasterizer):
            // fade toward transparent through the hue, not grey.
            let pa = u.stops[i];
            let pb = u.stops[i + 1];
            let ma = mix(pa.a, pb.a, local);
            let mrgb = mix(pa.rgb * pa.a, pb.rgb * pb.a, local);
            let rgb = select(vec3<f32>(0.0), mrgb / max(ma, 0.00001), ma > 0.00001);
            return vec4<f32>(rgb, ma);
        }
    }
    return u.stops[count - 1];
}

// Paint values arrive sRGB-encoded (the CPU rasterizer's byte space). For
// an sRGB render target the hardware re-encodes on store, so fragments must
// be linear: decode here (the exact inverse of `srgb_to_linear` on the CPU
// side, also used for the clear colour).
fn encoded_to_linear(c: vec3<f32>) -> vec3<f32> {
    let hi = pow(max((c + 0.055) / 1.055, vec3<f32>(0.0)), vec3<f32>(2.4));
    let lo = c / 12.92;
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(@location(0) p: vec2<f32>) -> @location(0) vec4<f32> {
    let color = shade(p);
    if u.srgb_output > 0.5 {
        return vec4<f32>(encoded_to_linear(color.rgb), color.a);
    }
    return color;
}

fn shade(p: vec2<f32>) -> vec4<f32> {
    let clipped = clip_coverage(p);
    if clipped <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let distance = rounded_distance(p, u.rect, u.radius);

    if u.kind < 0.5 {
        // Rounded rect with optional border ring.
        let outer = coverage(distance) * u.opacity * clipped;
        if outer <= 0.0 {
            return vec4<f32>(0.0);
        }
        if u.border_width > 0.0 {
            // Sequential compositing identical to the CPU rasterizer: fill
            // first, then the border ring over it.
            let inner = coverage(distance + u.border_width) * u.opacity * clipped;
            let border_cov = max(outer - inner, 0.0);
            let fill_a = inner * u.fill.a;
            let border_a = border_cov * u.border_color.a;
            let total = border_a + fill_a * (1.0 - border_a);
            if total <= 0.0 {
                return vec4<f32>(0.0);
            }
            let rgb = (u.border_color.rgb * border_a + u.fill.rgb * fill_a * (1.0 - border_a)) / total;
            return vec4<f32>(rgb, total);
        }
        return vec4<f32>(u.fill.rgb, outer * u.fill.a);
    }

    if u.kind < 1.5 {
        // Linear gradient along the angle through the rect centre.
        let outer = coverage(distance) * u.opacity * clipped;
        if outer <= 0.0 {
            return vec4<f32>(0.0);
        }
        let dir = vec2<f32>(cos(u.angle), sin(u.angle));
        let center = u.rect.xy + u.rect.zw * 0.5;
        let half = (abs(u.rect.z) * abs(dir.x) + abs(u.rect.w) * abs(dir.y)) * 0.5;
        let t = clamp(dot(p - center, dir) / (2.0 * max(half, 0.0001)) + 0.5, 0.0, 1.0);
        let color = sample_stops(t);
        return vec4<f32>(color.rgb, outer * color.a);
    }

    if u.kind < 2.5 {
        // Analytic shadow: smoothstep falloff past the (spread) rect edge.
        let blur = max(u.angle, 0.5);
        let tt = clamp((distance + blur) / (2.0 * blur), 0.0, 1.0);
        let soft = 1.0 - tt;
        let falloff = soft * soft * (3.0 - 2.0 * soft);
        // Single smoothstep (Phase 5): matches the CPU backend and the
        // Chrome Gaussian profile at the edge; squaring it halved both.
        let cov = falloff * u.opacity * clipped;
        return vec4<f32>(u.fill.rgb, cov * u.fill.a);
    }

    if u.kind < 3.5 {
        // Textured quad (CPU-rasterized text/path/icon/image masks).
        let outer = coverage(distance) * u.opacity * clipped;
        if outer <= 0.0 {
            return vec4<f32>(0.0);
        }
        let local = (p - u.rect.xy) / max(u.rect.zw, vec2<f32>(0.0001, 0.0001));
        let uv = u.uv.xy + local * u.uv.zw;
        let texel = textureSample(tex, samp, uv);
        return vec4<f32>(texel.rgb * u.fill.rgb * outer, outer * texel.a * u.fill.a);
    }

    // Inset shadow: invert the SDF inside the rounded box so the rim is
    // strongest at the edge and falls off toward the interior. The same
    // smoothstep profile as the outer shadow keeps both backends in parity.
    let depth = max(-distance, 0.0);
    let blur = max(u.angle, 0.5);
    let t = clamp(depth / blur, 0.0, 1.0);
    let soft = 1.0 - t;
    let falloff = soft * soft * (3.0 - 2.0 * soft);
    let inside = select(0.0, 1.0, distance <= 0.0);
    return vec4<f32>(u.fill.rgb, falloff * inside * u.opacity * clipped * u.fill.a);
}
"#;
