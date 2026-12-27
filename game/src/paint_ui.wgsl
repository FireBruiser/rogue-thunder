#import bevy_ui::ui_vertex_output::UiVertexOutput

// fill position, last lift position, remaining dry paint, direction
@group(1) @binding(0) var<uniform> frame: vec4<f32>;
@group(1) @binding(1) var<uniform> pigment: vec4<f32>;
@group(1) @binding(2) var stencil: texture_2d<f32>;
@group(1) @binding(3) var stencil_sampler: sampler;
@group(1) @binding(4) var<uniform> shape: vec4<f32>;

fn grain(p: vec2<f32>) -> f32 {
    var v = fract(vec3<f32>(p.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    v += dot(v, v.yzx + vec3<f32>(33.33));
    return fract((v.x + v.y) * v.z);
}

fn reach(t: f32) -> f32 {
    return -0.06 + 1.24 * (t + 0.19 * t * (1.0 - t));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    // Compress only the two rough edges on rectangular cards.
    let margin = min(uv.x, 1.0 - uv.x);
    let source = min(margin / shape.x, 0.5);
    let brush_uv = vec2<f32>(select(source, 1.0 - source, uv.x > 0.5), uv.y);
    let mask = textureSample(stencil, stencil_sampler, brush_uv).a;
    let width = max(1.0, in.size.x);
    let px = 1.0 / width;
    let xy = uv * in.size;
    // A sloping bundle of long and short bristles. Seed from their height,
    // not the animation time, to avoid sparkling on interrupted strokes.
    let y = uv.y + 0.045 * uv.x + 0.009 * sin(uv.x * 9.0 + uv.y * 3.2);
    let bundle = grain(vec2<f32>(floor(y * 12.0), 0.7));
    let hair = grain(vec2<f32>(floor(y * clamp(in.size.y * 0.65, 26., 112.)), 4.3));
    let speck = grain(floor(xy * 0.77));
    let dry = grain(floor(vec2<f32>(xy.x * 0.065, y * in.size.y)));
    let skew = 0.115 * (uv.y - 0.5);
    let bristle = (bundle - 0.5) * 0.108 + (hair - 0.5) * 0.13;
    let x = uv.x + skew - bristle + (speck - 0.5) * 0.014;
    let front = reach(frame.x);
    let gap = front - x;
    let edge = smoothstep(-px, px, gap);
    let wet = 1.0 - smoothstep(0.0, 0.235, abs(gap));
    let moving = smoothstep(0.0, 0.08, frame.x) * (1.0 - smoothstep(0.85, 1.0, frame.x));
    let tooth = smoothstep(0.7, 0.94, dry) * 0.7 + smoothstep(0.87, 1.0, speck) * 0.38;
    let stroke = edge * (1.0 - wet * moving * tooth) * smoothstep(0.0, 0.06, frame.x);

    // Short slivers and droplets stay at the lift point after the main swipe retracts.
    let lift = reach(frame.y) - 0.085 * (1.0 - frame.z);
    let trail = (1.0 - smoothstep(0.0, 0.24, abs(lift - x))) *
        smoothstep(0.55, 0.94, dry) * smoothstep(0.32, 0.82, hair);
    let cell = vec2<f32>((uv.x + skew - lift) * width / 9.0, xy.y / 6.0);
    let dot_seed = grain(floor(cell));
    let radius = length((fract(cell) - 0.5) * vec2<f32>(0.86, 1.2));
    let drops = smoothstep(0.73, 1., dot_seed) * (1.0 - smoothstep(0.08, 0.32, radius)) *
        (1.0 - smoothstep(0.02, 0.18, abs(uv.x + skew - lift)));
    let residue = min(1., trail + drops) * frame.z * smoothstep(0., 0.1, frame.y);
    let painted = max(stroke, residue);
    let opacity = mask * max(shape.y, painted);
    let tint = 0.97 + 0.055 * dry + 0.035 * (speck - 0.5) +
        moving * wet * (0.11 + 0.32 * hair) * (0.6 + 0.4 * frame.w);
    return vec4<f32>(pigment.rgb * tint * (1.0 + 0.31 * shape.y * painted), opacity * pigment.a);
}
