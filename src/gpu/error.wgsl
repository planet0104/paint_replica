struct ErrorParams {
    canvas_w: u32,
    canvas_h: u32,
    gen: u32,
    edge_phase_gens: u32,
    partial_cols: u32,
    partial_count: u32,
    bbox_x0: u32,
    bbox_y0: u32,
    bbox_w: u32,
    bbox_h: u32,
    _pad0: u32,
    _pad1: u32,
}

@group(0) @binding(0) var<uniform> params: ErrorParams;
@group(0) @binding(1) var canvas: texture_2d<f32>;
@group(0) @binding(2) var target_tex: texture_2d<f32>;
@group(0) @binding(3) var<storage, read> weights: array<u32>;
@group(0) @binding(4) var<storage, read> edge: array<f32>;
@group(0) @binding(5) var<storage, read_write> partial_sums: array<u32>;
@group(0) @binding(6) var<storage, read_write> result: array<u32>;

var<workgroup> shared_sum: array<u32, 256>;

fn channel_u8(v: f32) -> u32 {
    return u32(round(clamp(v * 255.0, 0.0, 255.0)));
}

fn pixel_sad(canvas_rgb: vec3<f32>, target_rgb: vec3<f32>) -> u32 {
    let dr = abs(i32(channel_u8(canvas_rgb.r)) - i32(channel_u8(target_rgb.r)));
    let dg = abs(i32(channel_u8(canvas_rgb.g)) - i32(channel_u8(target_rgb.g)));
    let db = abs(i32(channel_u8(canvas_rgb.b)) - i32(channel_u8(target_rgb.b)));
    return u32(dr + dg + db);
}

fn pixel_error_factor(pixel_idx: u32) -> f32 {
    if weights[pixel_idx] == 0u {
        return 0.0;
    }
    if params.edge_phase_gens == 0u {
        return 1.0;
    }
    let t = min(f32(params.gen) / f32(params.edge_phase_gens), 1.0);
    let edge_w = edge[pixel_idx];
    return 1.0 + edge_w * 4.0 * (1.0 - t);
}

@compute @workgroup_size(8, 8, 1)
fn error_main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(workgroup_id) wid: vec3<u32>,
) {
    let local_idx = lid.y * 8u + lid.x;
    var contrib = 0u;

    // gid 是相对包围盒起点的局部坐标；bbox_x0/y0 为 0、bbox_w/h 为整幅画布时退化为全画布计算
    let x = params.bbox_x0 + gid.x;
    let y = params.bbox_y0 + gid.y;
    if gid.x < params.bbox_w && gid.y < params.bbox_h && x < params.canvas_w && y < params.canvas_h {
        let pixel_idx = y * params.canvas_w + x;
        let factor = pixel_error_factor(pixel_idx);
        if factor > 0.0 {
            let canvas_rgb = textureLoad(canvas, vec2<i32>(i32(x), i32(y)), 0).rgb;
            let target_rgb = textureLoad(target_tex, vec2<i32>(i32(x), i32(y)), 0).rgb;
            let sad = pixel_sad(canvas_rgb, target_rgb);
            contrib = u32(f32(sad) * factor);
        }
    }

    shared_sum[local_idx] = contrib;
    workgroupBarrier();

    var stride = 32u;
    loop {
        if local_idx < stride {
            shared_sum[local_idx] += shared_sum[local_idx + stride];
        }
        workgroupBarrier();
        if stride == 1u {
            break;
        }
        stride = stride >> 1u;
    }

    if local_idx == 0u {
        let wg_id = wid.y * params.partial_cols + wid.x;
        partial_sums[wg_id] = shared_sum[0];
    }
}

@compute @workgroup_size(256, 1, 1)
fn reduce_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    var sum = 0u;
    // 只累加本次 dispatch 实际写入的 partial_sums 前缀，避免包围盒较小时把
    // 缓冲区里其它候选/上一次全画布计算残留的脏数据也加进来
    let count = min(params.partial_count, arrayLength(&partial_sums));
    for (var i = gid.x; i < count; i += 256u) {
        sum += partial_sums[i];
    }

    shared_sum[gid.x] = sum;
    workgroupBarrier();

    var stride = 128u;
    loop {
        if gid.x < stride {
            shared_sum[gid.x] += shared_sum[gid.x + stride];
        }
        workgroupBarrier();
        if stride == 1u {
            break;
        }
        stride = stride >> 1u;
    }

    if gid.x == 0u {
        result[0] = shared_sum[0];
    }
}
