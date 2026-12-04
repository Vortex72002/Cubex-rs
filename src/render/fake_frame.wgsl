struct FakeFrameUniform {
    inv_curr_vp: mat4x4<f32>,
    prev_vp: mat4x4<f32>,
    params: vec4<f32>, // x = mode (0 = blit, 1 = reproject), y = t (0.5), z = inv_w, w = inv_h
}

@group(0) @binding(0)
var<uniform> u: FakeFrameUniform;
@group(0) @binding(1)
var curr_tex: texture_2d<f32>;
@group(0) @binding(2)
var prev_tex: texture_2d<f32>;
@group(0) @binding(3)
var curr_depth: texture_depth_2d;
@group(0) @binding(4)
var lin_samp: sampler;
@group(0) @binding(5)
var prev_depth: texture_depth_2d;

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> FsOut {
    var out: FsOut;
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_fake_frame(in: FsOut) -> @location(0) vec4<f32> {
    if (u.params.x < -0.5) {
        return vec4<f32>(textureSampleLevel(prev_tex, lin_samp, in.uv, 0.0).rgb, 1.0);
    }
    let curr_col = textureSampleLevel(curr_tex, lin_samp, in.uv, 0.0);
    if (u.params.x < 0.5) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }

    let dims = vec2<i32>(textureDimensions(curr_depth, 0));
    let max_px = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0, 0), max_px);
    let raw_depth = textureLoad(curr_depth, px, 0);
    // Avoid shimmering reprojection across sky pixels
    if (raw_depth >= 0.9998) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }
    let d = min(raw_depth, 0.9995);

    let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, d, 1.0);
    let world_h = u.inv_curr_vp * ndc;
    if (world_h.w <= 1e-5) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }
    let world_pos = world_h.xyz / world_h.w;
    let prev_clip = u.prev_vp * vec4<f32>(world_pos, 1.0);
    if (prev_clip.w <= 1e-4) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }

    let prev_ndc = prev_clip.xyz / prev_clip.w;
    let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
    if (any(prev_uv < vec2<f32>(0.0, 0.0)) || any(prev_uv > vec2<f32>(1.0, 1.0))) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }

    let mv = prev_uv - in.uv;
    if (length(mv) > 0.22) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }

    // Reject disoccluded geometry by comparing reprojected depth against previous depth buffer
    let prev_px = clamp(vec2<i32>(prev_uv * vec2<f32>(dims)), vec2<i32>(0, 0), max_px);
    let prev_d = textureLoad(prev_depth, prev_px, 0);
    let depth_eps = 0.003 + (1.0 - d) * 0.012;
    if (abs(prev_ndc.z - prev_d) > depth_eps) {
        return vec4<f32>(curr_col.rgb, 1.0);
    }

    let t = clamp(u.params.y, 0.0, 1.0);
    let uv_prev = clamp(in.uv + mv * t, vec2<f32>(0.0), vec2<f32>(1.0));
    let uv_curr = clamp(in.uv - mv * (1.0 - t), vec2<f32>(0.0), vec2<f32>(1.0));

    let c_sample = textureSampleLevel(curr_tex, lin_samp, uv_curr, 0.0).rgb;

    // 3x3 neighborhood color-clamp centered on uv_curr to eliminate shadow/edge ghosting
    let texel = vec2<f32>(u.params.z, u.params.w);
    var min_color = c_sample;
    var max_color = c_sample;
    for (var oy = -1; oy <= 1; oy = oy + 1) {
        for (var ox = -1; ox <= 1; ox = ox + 1) {
            let suv = clamp(uv_curr + vec2<f32>(f32(ox), f32(oy)) * texel, vec2<f32>(0.0), vec2<f32>(1.0));
            let srgb = textureSampleLevel(curr_tex, lin_samp, suv, 0.0).rgb;
            min_color = min(min_color, srgb);
            max_color = max(max_color, srgb);
        }
    }

    let raw_prev = textureSampleLevel(prev_tex, lin_samp, uv_prev, 0.0).rgb;
    let p_sample = clamp(raw_prev, min_color, max_color);
    let blended = mix(p_sample, c_sample, t);

    let diff = length(p_sample - c_sample);
    let stability = clamp(1.0 - smoothstep(0.24, 0.72, diff), 0.15, 1.0);
    let final_rgb = mix(c_sample, blended, stability);
    return vec4<f32>(final_rgb, 1.0);
}
