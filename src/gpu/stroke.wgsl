struct BatchParams {
    half_w: f32,
    half_h: f32,
    sw: f32,
    sh: f32,
    color_r: f32,
    color_g: f32,
    color_b: f32,
    tool: u32,
    canvas_w: u32,
    canvas_h: u32,
    batch_x0: f32,
    batch_y0: f32,
    batch_w: u32,
    batch_h: u32,
    stroke_count: u32,
}

struct StrokeRecord {
    stroke_from: vec2<f32>,
    stroke_to: vec2<f32>,
    step_count: u32,
    bbox_x0: f32,
    bbox_y0: f32,
    bbox_w: u32,
    bbox_h: u32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> batch: BatchParams;
@group(0) @binding(1) var canvas: texture_storage_2d<rgba8unorm, read_write>;
@group(0) @binding(2) var grnd: texture_2d<f32>;
@group(0) @binding(3) var paper: texture_2d<f32>;
@group(0) @binding(4) var<storage, read> strokes: array<StrokeRecord>;

fn rem_euclid(a: i32, b: i32) -> i32 {
    let m = a % b;
    return select(m, m + b, m < 0);
}

fn sample_paper_bgr(pixel: vec2<i32>) -> vec3<f32> {
    let dims = textureDimensions(paper);
    let tx = rem_euclid(pixel.x, i32(dims.x));
    let ty = rem_euclid(pixel.y, i32(dims.y));
    return textureLoad(paper, vec2<i32>(tx, ty), 0).rgb * 255.0;
}

fn paper_factor(paper_bgr: vec3<f32>) -> f32 {
    let paper_lum = (paper_bgr.r + paper_bgr.g + paper_bgr.b) / 3.0;
    return min(255.0, paper_lum * 200.0 / 255.0 + 55.0);
}

fn sample_grnd_bgr(uv: vec2<f32>) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(grnd));
    let x = clamp(uv.x * dims.x, 0.0, dims.x - 1.0);
    let y = clamp(uv.y * dims.y, 0.0, dims.y - 1.0);
    let x0 = i32(floor(x));
    let y0 = i32(floor(y));
    let x1 = i32(min(f32(x0 + 1), dims.x - 1.0));
    let y1 = i32(min(f32(y0 + 1), dims.y - 1.0));
    let tx = x - f32(x0);
    let ty = y - f32(y0);

    let c00 = textureLoad(grnd, vec2<i32>(x0, y0), 0).rgb;
    let c10 = textureLoad(grnd, vec2<i32>(x1, y0), 0).rgb;
    let c01 = textureLoad(grnd, vec2<i32>(x0, y1), 0).rgb;
    let c11 = textureLoad(grnd, vec2<i32>(x1, y1), 0).rgb;
    let top = c00 * (1.0 - tx) + c10 * tx;
    let bot = c01 * (1.0 - tx) + c11 * tx;
    return (top * (1.0 - ty) + bot * ty) * 255.0;
}

fn stamp_opacity(tool: u32, grnd_bgr: vec3<f32>, paper_fac: f32) -> f32 {
    let lum = (grnd_bgr.r + grnd_bgr.g + grnd_bgr.b) / 3.0;
    let grain = min(255.0, 255.0 - lum);
    var strength = 160.0;
    if tool == 0u {
        strength = 220.0;
    } else if tool == 2u {
        strength = 120.0;
    }
    return min(255.0, floor(grain * strength * paper_fac / (255.0 * 255.0)));
}

fn mix_channel(base: f32, tex: f32, mix_f: f32) -> f32 {
    return round(clamp(base * (1.0 - mix_f) + tex * mix_f, 0.0, 255.0));
}

fn stamp_src_color(color: vec3<f32>, grnd_bgr: vec3<f32>, tool: u32) -> vec3<f32> {
    var mix_f = 0.35;
    if tool == 0u {
        mix_f = 0.15;
    } else if tool == 2u {
        mix_f = 0.55;
    }
    return vec3<f32>(
        mix_channel(color.r, grnd_bgr.b, mix_f),
        mix_channel(color.g, grnd_bgr.g, mix_f),
        mix_channel(color.b, grnd_bgr.r, mix_f),
    );
}

fn blend_channel(dst: f32, src: f32, opacity: f32) -> f32 {
    if opacity <= 0.0 {
        return dst;
    }
    if opacity >= 255.0 {
        return src;
    }
    let inv = 255.0 - opacity;
    return floor((src * opacity + dst * inv + 127.0) / 255.0);
}

fn apply_stamp_at_pixel(
    dst_rgb: vec3<f32>,
    pixel: vec2<f32>,
    center: vec2<f32>,
    paper_fac: f32,
) -> vec3<f32> {
    let lx = pixel.x + 0.5 - (center.x - batch.half_w);
    let ly = pixel.y + 0.5 - (center.y - batch.half_h);
    if lx < 0.0 || lx > batch.sw || ly < 0.0 || ly > batch.sh {
        return dst_rgb;
    }

    let u = lx / batch.sw;
    let v = ly / batch.sh;

    let du = u - 0.5;
    let dv = v - 0.5;
    let dist_sq = du * du + dv * dv;
    if dist_sq > 0.25 {
        return dst_rgb;
    }
    var edge = clamp(1.0 - sqrt(dist_sq) * 2.0, 0.0, 1.0);
    edge = edge * edge;
    if edge * 255.0 < 4.0 {
        return dst_rgb;
    }

    let grnd_bgr = sample_grnd_bgr(vec2<f32>(u, v));
    var opacity = stamp_opacity(batch.tool, grnd_bgr, paper_fac);
    opacity = min(255.0, round(opacity * edge));
    if opacity < 4.0 {
        return dst_rgb;
    }

    let src = stamp_src_color(
        vec3<f32>(batch.color_r, batch.color_g, batch.color_b),
        grnd_bgr,
        batch.tool,
    );
    return vec3<f32>(
        blend_channel(dst_rgb.r, src.r, opacity),
        blend_channel(dst_rgb.g, src.g, opacity),
        blend_channel(dst_rgb.b, src.b, opacity),
    );
}

fn apply_stroke(
    dst_rgb: vec3<f32>,
    pixel: vec2<f32>,
    pixel_i: vec2<i32>,
    rec: StrokeRecord,
    paper_fac: f32,
) -> vec3<f32> {
    let lx = pixel_i.x - i32(floor(rec.bbox_x0));
    let ly = pixel_i.y - i32(floor(rec.bbox_y0));
    if lx < 0 || ly < 0 || u32(lx) >= rec.bbox_w || u32(ly) >= rec.bbox_h {
        return dst_rgb;
    }

    var out = dst_rgb;
    let steps = rec.step_count;
    for (var i = 0u; i <= steps; i = i + 1u) {
        let t = f32(i) / f32(select(steps, 1u, steps == 0u));
        let center = mix(rec.stroke_from, rec.stroke_to, t);
        out = apply_stamp_at_pixel(out, pixel, center, paper_fac);
    }
    return out;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= batch.batch_w || gid.y >= batch.batch_h {
        return;
    }

    let x = i32(floor(batch.batch_x0)) + i32(gid.x);
    let y = i32(floor(batch.batch_y0)) + i32(gid.y);
    if x < 0 || y < 0 || x >= i32(batch.canvas_w) || y >= i32(batch.canvas_h) {
        return;
    }

    let pixel_i = vec2<i32>(x, y);
    let pixel = vec2<f32>(f32(x), f32(y));
    let paper_bgr = sample_paper_bgr(pixel_i);
    let paper_fac = paper_factor(paper_bgr);

    var dst_rgb = textureLoad(canvas, pixel_i).rgb * 255.0;

    let count = batch.stroke_count;
    for (var s = 0u; s < count; s = s + 1u) {
        dst_rgb = apply_stroke(dst_rgb, pixel, pixel_i, strokes[s], paper_fac);
    }

    textureStore(canvas, pixel_i, vec4<f32>(dst_rgb / 255.0, 1.0));
}
