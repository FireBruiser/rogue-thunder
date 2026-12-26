#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput
#import bevy_render::view::View

struct PrintSettings {
    world: vec4<f32>,
    clouds: vec4<f32>,
    weather: vec4<f32>,
    aircraft: array<vec4<f32>, 8>,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
#ifdef MULTISAMPLED
@group(0) @binding(1) var depth: texture_depth_multisampled_2d;
#else
@group(0) @binding(1) var depth: texture_depth_2d;
#endif
@group(0) @binding(2) var<uniform> view: View;
@group(0) @binding(3) var<uniform> film: PrintSettings;
@group(0) @binding(4) var bank: texture_2d<f32>;
@group(0) @binding(5) var linear_sampler: sampler;

// Choose inks in approximately perceptual space. Output goes back to linear HDR.
const INK = vec3f(0.023, 0.103, 0.151);
const PINE = vec3f(0.044, 0.244, 0.293);
const HORIZON = vec3f(0.417, 0.637, 0.63);
const CREAM = vec3f(1.0, 0.898, 0.718);
const VERMILION = vec3f(0.89, 0.182, 0.082);

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.26, 0.62, 0.12));
}

fn hash(p: vec2f) -> f32 {
    var n = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    n += dot(n, n.yzx + 33.33);
    return fract((n.x + n.y) * n.z);
}

fn noise(p: vec2f) -> f32 {
    let a = floor(p);
    let w = smoothstep(vec2f(0.), vec2f(1.), fract(p));
    return mix(mix(hash(a), hash(a + vec2f(1., 0.)), w.x),
               mix(hash(a + vec2f(0., 1.)), hash(a + 1.), w.x), w.y);
}

// Project two distant belts onto world directions, with parallax and wind drift.
// Integer repeats around the azimuth keep the join continuous through a full roll.
fn sky(ray: vec3f, src: vec3f) -> vec3f {
    let dir = normalize(ray);
    let coverage = film.clouds.x;
    let eye = view.world_position;
    let displacement = eye.xz - film.world.xy;
    let toward = dir.xz + displacement / 54000.;
    let angle = atan2(toward.y, toward.x);
    let turn = angle / 6.2831853;
    let height = (eye.y - film.clouds.y) / 37000.;
    let elevation = dir.y + height;
    let size = clamp(0.11 + coverage * 0.31 + film.clouds.z * 0.000033, 0.16, 0.62);
    let h = size * (0.98 + 0.12 * sin(angle * 4.0 + 1.4) + 0.08 * sin(angle * 7.0));
    let uv = vec2f(fract(turn * 4. + 0.24), clamp(0.84 - (elevation - 0.001) / h, 0., 1.));
    let far_uv = vec2f(fract(turn * 6. + 0.56), clamp(0.83 - (dir.y + height * 0.55) / 0.075, 0., 1.));
    let tower = textureSampleLevel(bank, linear_sampler, uv, 0.);
    let far = textureSampleLevel(bank, linear_sampler, far_uv, 0.);
    var color = mix(vec3f(0.50, 0.697, 0.674), vec3f(0.01, 0.342, 0.435),
                    smoothstep(-0.066, 0.14, dir.y));
    color = mix(color, vec3f(0.013, 0.156, 0.252), smoothstep(0.10, 0.79, dir.y));
    color += (luma(src) - 0.74) * 0.30;
    color = mix(color, sqrt(far.rgb), far.a * (0.26 + coverage * 0.32));
    let cloud = mix(sqrt(tower.rgb), CREAM, vec3f(0.12));
    color = mix(color, cloud, tower.a * smoothstep(-0.016, 0.036, elevation));
    // Dark smoke and local cloud shadows remain in front of the illustrated sky.
    color = mix(color, mix(INK, src, 0.52), 1. - smoothstep(0.17, 0.50, luma(src)));
    // Retain the original sun disk and bright effects.
    return mix(color, CREAM, smoothstep(0.90, 0.997, luma(src)));
}

fn fields(src: vec3f, distance: f32) -> vec3f {
    // Compensate for the existing aerial haze before separating the inks.
    let haze = smoothstep(2300., 34000., distance);
    let value = luma(src) + (src.r - src.b) * 0.27 - haze * 0.188 + 0.021;
    var c = mix(INK, PINE, smoothstep(0.17, 0.345, value));
    c = mix(c, vec3f(0.245, 0.377, 0.33), smoothstep(0.372, 0.399, value));
    c = mix(c, vec3f(0.491, 0.494, 0.311), smoothstep(0.418, 0.453, value));
    c = mix(c, vec3f(0.735, 0.591, 0.321), smoothstep(0.477, 0.509, value));
    c = mix(c, vec3f(0.983, 0.731, 0.373), smoothstep(0.536, 0.578, value));
    c = mix(c, CREAM, smoothstep(0.622, 0.78, value));
    c = mix(c, mix(PINE, CREAM, smoothstep(0.22, 0.72, value)), film.weather.z * 0.75);
    let air = 0.29 * smoothstep(2600., 14000., distance) + 0.59 * haze;
    return mix(c, vec3f(0.171, 0.399, 0.427), air);
}

fn ocean(p: vec2f, distance: f32, light: f32) -> vec3f {
    // Stretched highlights stay fixed on the sea as the aircraft banks.
    let waves = noise(p * vec2f(0.0015, 0.009));
    let wake = noise(p * vec2f(0.005, 0.066));
    var c = mix(vec3f(0.007, 0.208, 0.294), vec3f(0.043, 0.455, 0.5), waves * 0.46 + light * 0.4);
    c = mix(c, CREAM, smoothstep(0.74, 0.86, waves * 0.48 + wake * 0.52) * 0.55 * (1. - smoothstep(3000., 18000., distance)));
    return mix(c, HORIZON, smoothstep(18500., 82000., distance));
}

fn enamel(src: vec3f, light: f32) -> vec3f {
    var c = mix(INK, vec3f(0.114, 0.222, 0.275), smoothstep(0.128, 0.20, light));
    c = mix(c, vec3f(0.297, 0.380, 0.404), smoothstep(0.289, 0.341, light));
    c = mix(c, vec3f(0.626, 0.606, 0.508), smoothstep(0.414, 0.482, light));
    c = mix(c, vec3f(0.909, 0.773, 0.566), smoothstep(0.512, 0.575, light));
    c = mix(c, CREAM, smoothstep(0.66, 0.80, light));
    // Preserve panel shading and the blue reflections in silver wings.
    c += (light - 0.65) * 0.24;
    let red = smoothstep(0.043, 0.15, src.r - max(src.g,src.b));
    c = mix(c + (src - light) * 0.76, VERMILION * (0.46 + src.r), red);
    return c;
}

fn aircraft_mask(p: vec3f, range: f32) -> f32 {
    if range < 560. {
        for (var i = 0; i < 8; i++) {
            let sphere = film.aircraft[i];
            if sphere.w <= 0. { break; }
            let offset = p - sphere.xyz;
            if dot(offset, offset) < sphere.w * sphere.w {
                return 1. - smoothstep(270., 560., range);
            }
        }
    }
    return 0.;
}

fn read_color(px: vec2i) -> vec3f {
    return sqrt(saturate(textureLoad(scene, px, 0).rgb));
}

fn read_depth(px: vec2i) -> f32 {
    return textureLoad(depth, clamp(px, vec2i(0), vec2i(textureDimensions(depth)) - 1), 0);
}

// Reverse-Z is affine on a flat surface. Average the four samples at the
// pixel centre to reconstruct a level sea even at very shallow view angles.
// At silhouettes use the nearest sample instead of inventing intermediate depth.
fn centre_depth(px: vec2i) -> f32 {
#ifdef MULTISAMPLED
    let depths = vec4f(read_depth(px), textureLoad(depth, px, 1),
                       textureLoad(depth, px, 2), textureLoad(depth, px, 3));
    let nearest = max(max(depths.x, depths.y), max(depths.z, depths.w));
    let furthest = min(min(depths.x, depths.y), min(depths.z, depths.w));
    return select(dot(depths, vec4f(0.25)), nearest, furthest < nearest * 0.75);
#else
    return read_depth(px);
#endif
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4f {
    let px = vec2i(in.position.xy);
    let src = read_color(px);
    let light = luma(src);
    let ndc = in.uv * vec2f(2., -2.) + vec2f(-1., 1.);
    // Depth can be at a lower resolution when temporal upscaling is active.
    let dp = vec2i(in.uv * vec2f(textureDimensions(depth)));
    let d = centre_depth(dp);
    let centre = (vec2f(dp) + 0.5) / vec2f(textureDimensions(depth));
    let sample_ndc = centre * vec2f(2., -2.) + vec2f(-1., 1.);
    let z = view.clip_from_view[3].z / max(d, 1e-8);
    let ray = (view.world_from_view * vec4f((view.view_from_clip * vec4f(sample_ndc, 1., 1.)).xyz, 0.)).xyz;
    let world = view.world_position + z * ray;
    let distance = z * length(ray);
    let dx = vec2i(1, 0);
    let dy = vec2i(0, 1);
    let samples = vec4f(read_depth(dp - dx), read_depth(dp + dx), read_depth(dp - dy), read_depth(dp + dy));
    let closest = max(max(samples.x, samples.y), max(samples.z, samples.w));
    let farthest = min(min(samples.x, samples.y), min(samples.z, samples.w));
    let outside = smoothstep(0.17, 0.65, (closest - d) / max(closest, 1e-8));
    let inside = smoothstep(0.18, 0.65, (d - farthest) / max(d, 1e-8));
    let near = aircraft_mask(world, distance);
    var color: vec3f;
    if d == 0. {
        let axis = vec3f(ndc.x / view.clip_from_view[0].x, ndc.y / view.clip_from_view[1].y, -1.);
        color = sky((view.world_from_view * vec4f(axis, 0.)).xyz, src);
    } else if abs(world.y - film.world.z) < 0.18 + distance * 0.000002 {
        color = ocean(world.xz, distance, light);
    } else {
        color = fields(src, distance);
        let shore = 1. - smoothstep(0., 1.5 + min(3., distance * 0.00028), abs(world.y - film.world.z));
        color = mix(color, CREAM, shore * 0.91);
        if near > 0. {
            let limit = vec2i(textureDimensions(scene)) - 1;
            let edge = abs(luma(read_color(min(px + dx, limit))) - luma(read_color(max(px - dx, vec2i(0))))) +
                       abs(luma(read_color(min(px + dy, limit))) - luma(read_color(max(px - dy, vec2i(0)))));
            let detail = smoothstep(0.06, 0.39, edge) * (1. - smoothstep(0.54, 0.86, light) * 0.83);
            color = mix(color, mix(enamel(src, light), INK, detail * 0.72), near);
        }
    }
    // Partial MSAA coverage at the very edge of a map may resolve to either
    // land or water. Fade both into the same atmospheric colour at that range.
    if d > 0. {
        color = mix(color, HORIZON, smoothstep(47000., 80000., distance));
    }
    // Restrict pen lines to actual silhouettes, never trace the distant ocean mesh.
    let pen = smoothstep(0.00024, 0.0035, max(d, closest) / view.clip_from_view[3].z);
    var outline = max(outside * pen, inside * (0.62 + 0.38 * near) * (1. - smoothstep(1100., 8400., distance)));
    if pen > 0.9 {
        let corners = vec4f(read_depth(dp - dx - dy), read_depth(dp + dx - dy),
                            read_depth(dp - dx + dy), read_depth(dp + dx + dy));
        let cutoff = max(d, max(closest, max(max(corners.x, corners.y), max(corners.z, corners.w)))) * 0.52;
        let coverage = dot(step(vec4f(cutoff), samples), vec4f(0.16)) + dot(step(vec4f(cutoff), corners), vec4f(0.09));
        outline = max(outline * 0.69, smoothstep(0.02, 0.52, 1. - abs(coverage - 0.5) * 2.));
    }
    color = mix(color, INK, outline);
    let storm = saturate(1. - film.clouds.w);
    let mist = saturate(film.weather.x + 0.38 * film.weather.y + 0.15 * film.weather.z);
    let overcast = smoothstep(0.28, 0.73, storm) * smoothstep(2500., 14000., distance);
    color = mix(color, vec3f(0.11, 0.23, 0.31) + color * 0.42, overcast);
    color = mix(color, color * vec3f(0.49, 0.65, 0.78) + vec3f(0.018, 0.049, 0.064), storm);
    color = mix(color, vec3f(0.69, 0.764, 0.751), mist * smoothstep(60., 3600., distance));
    color += film.weather.w * 0.27;

    // Keep tracers, fires, bright navigation markers and flares legible.
    let chroma = max(src.r, max(src.g, src.b)) - min(src.r, min(src.g, src.b));
    color = mix(color, src, smoothstep(0.18, 0.37, chroma) * smoothstep(0.54, 0.92, max(src.r, max(src.g, src.b))));
    let paper = (hash(in.position.xy) - 0.5) * 0.039 + (noise(in.position.xy * 0.36) - 0.5) * 0.036;
    color = saturate(color * (1.035 - 0.067 * dot(ndc, ndc)) + paper);
    return vec4f(color * color, 1.);
}
