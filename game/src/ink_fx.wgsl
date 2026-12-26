#import bevy_render::view::View
@group(0) @binding(0) var<uniform> view: View;
#ifdef MULTISAMPLED
@group(0) @binding(1) var depth: texture_depth_multisampled_2d;
#else
@group(0) @binding(1) var depth: texture_depth_2d;
#endif
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var atlas_sampler: sampler;

// Sheets 0..8 follow the three rows of the atlas. 9 and 10 are analytic brush
// strokes, so that even the tip of a tracer remains sharp at grazing angles.
struct InkVertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) kind: u32,
    @location(2) style: vec4f,
    @location(3) inv_z: f32,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @location(0) origin: vec4f,
          @location(1) axis: vec4f, @location(2) style: vec4f) -> InkVertex {
    let corners = array<vec2f, 6>(vec2f(0.,0.),vec2f(0.,1.),vec2f(1.,1.),
                                  vec2f(0.,0.),vec2f(1.,1.),vec2f(1.,0.));
    let uv = corners[i];
    let kind = u32(origin.w);
    let p = (view.view_from_world * vec4f(origin.xyz,1.)).xyz;
    let z = max(-p.z, 0.1);
    let focal = vec2f(view.clip_from_view[0].x, view.clip_from_view[1].y);
    let px = 2. / (view.viewport.w * focal.y);
    let unit = (uv - 0.5) * vec2f(1., -1.);
    let dir = vec2f(cos(style.y),sin(style.y));
    var coord = p.xy / z;
    var inv_z = 1. / z;
    var opacity = style.x * smoothstep(0.25, 1., -p.z);

    if kind == 7u || kind >= 9u {
        // Project both endpoints. The bright head follows the projectile itself.
        // Clip the rear of a close flyby at the near plane.
        let v = (view.view_from_world * vec4f(axis.xyz, 0.)).xyz;
        let q = p + v * clamp((z - 0.25) / max(v.z, 0.001), 0., 1.);
        let delta = q.xy / max(-q.z, 0.25) - coord;
        let span = length(delta);
        let along = select(dir, delta / max(span, 1e-6), span > 1e-6);
        let across = vec2f(-along.y, along.x);
        var w = axis.w / z;
        var len = span;
        if kind == 7u {
            // Flash points away from the barrel. The artwork's root is at u=0.064.
            w = min(w, 0.96 * span);
            coord += along * ((uv.x - 0.064) * len) + across * (unit.y * w);
        } else {
            let tracer = kind == 9u;
            let scale = clamp(view.viewport.w / 800., 0.86, 2.5);
            w = clamp(w, select(1.6, mix(4.5, 1.6, smoothstep(55.,385.,z)), tracer) * px * scale, select(5., 8., tracer) * px * scale);
            len = clamp(len, w * select(1.3, 2.6, tracer), select(0.26, 0.34, tracer));
            coord += along * (uv.x * len) + across * (unit.y * w);
        }
        inv_z = mix(1. / z, 1. / max(-q.z,0.25), uv.x);
    } else {
        let rotated = unit.x * dir + unit.y * vec2f(-dir.y,dir.x);
        coord += rotated * (axis.w / z);
        // Fade smoke as it passes through the chase camera.
        if kind < 3u || kind == 4u || kind == 5u {
            opacity *= smoothstep(5., 15., z);
        }
    }
    var out: InkVertex;
    out.position = vec4f(select(vec2f(2.), coord * focal, opacity > 0.001), 0.5, 1.);
    out.uv = uv;
    out.kind = kind;
    out.style = vec4f(opacity, style.yzw);
    out.inv_z = inv_z;
    return out;
}

fn streak(uv: vec2f, enemy: f32) -> vec4f {
    let t = uv.x;
    let side = abs(uv.y * 2. - 1.);
    let width = (1. - 0.94 * t) * smoothstep(0., 0.095, t);
    let alpha = 1. - smoothstep(width - 0.21, width + 0.13, side);
    let core = 1. - smoothstep(0.28, 0.54, side + 0.64 * t);
    let gold = mix(vec3f(1.,0.27,0.012),vec3f(1.,0.084,0.013),enemy);
    let shell = mix(gold, vec3f(0.88,0.025,0.004), smoothstep(0.24,0.90,t));
    return vec4f(mix(shell, vec3f(1.,0.93,0.60),core),alpha * (1. - smoothstep(0.80,1.,t)));
}

@fragment
fn fragment(in: InkVertex) -> @location(0) vec4f {
    let uv = (in.position.xy - view.viewport.xy) / view.viewport.zw;
    let pos = vec2i(uv * vec2f(textureDimensions(depth)));
    let scene_z = view.clip_from_view[3].z / max(textureLoad(depth,pos,0),1e-9);
    // Bias only within the thickness of the puff, so collisions blend into metal
    // and a mountain still occludes every effect behind it.
    let visible = smoothstep(-0.08, 0.08, scene_z - 1. / in.inv_z + in.style.z);
    var color: vec4f;
    if in.kind >= 9u {
        color = streak(in.uv, in.style.w);
    } else {
        let tile = vec2f(f32(in.kind % 3u), f32(in.kind / 3u));
        let atlas_uv = (tile + clamp(in.uv, vec2f(0.006), vec2f(0.994))) / 3.;
        color = textureSampleLevel(atlas,atlas_sampler,atlas_uv,0.);
    }
    return vec4f(color.rgb, color.a * in.style.x * visible);
}
