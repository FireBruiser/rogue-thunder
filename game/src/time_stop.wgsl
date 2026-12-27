#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput
#import bevy_render::view::View

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> stop: vec4f;
@group(0) @binding(2) var scene: texture_2d<f32>;
#ifdef MULTISAMPLED
@group(0) @binding(3) var depth: texture_depth_multisampled_2d;
#else
@group(0) @binding(3) var depth: texture_depth_2d;
#endif

@fragment
fn blue_print(in: FullscreenVertexOutput) -> @location(0) vec4f {
    let original = textureLoad(scene, vec2i(in.position.xy), 0);
    // Remap the printed ink values to Prussian blue, cobalt and icy paper.
    // Retain the paper grain and local contrast, including very dark terrain.
    let c = sqrt(max(original.rgb, vec3f(0.)));
    let value = dot(c, vec3f(0.26, 0.62, 0.12));
    let shadows = vec3f(0.008, 0.024, 0.094);
    let mid = vec3f(0.075, 0.382, 0.756);
    let paper = vec3f(0.792, 0.955, 1.0);
    let low = mix(shadows, mid, saturate(value * 2.));
    let high = mix(mid, paper, saturate((value - 0.5) * 2.));
    var blue = mix(low, high, smoothstep(0.43, 0.57, value));
    blue += (c - value) * 0.10;
    // A short ice-blue wave travels outwards from the aircraft on activation.
    let projected = view.clip_from_world * vec4f(stop.xyz, 1.);
    let origin = projected.xy / max(projected.w, 0.001) * vec2f(0.5, -0.5) + 0.5;
    let delta = (in.uv - origin) * vec2f(view.viewport.z / view.viewport.w, 1.);
    let radius = length(delta);
    let wave = radius - (10. - stop.w) * 3.8;
    let rim = 1. - smoothstep(0., 0.075, abs(wave));
    blue += vec3f(0.33, 0.49, 0.53) * rim;
    blue *= 1. - smoothstep(0.26, 1.2, radius) * 0.14;
    let strength = smoothstep(0., 0.32, stop.w) * (1. - 0.32 * smoothstep(0., 0.18, wave));
    return vec4f(mix(original.rgb, blue * blue, strength), original.a);
}

@vertex
fn airframe_vertex(@location(0) x: vec4f, @location(1) y: vec4f,
                   @location(2) z: vec4f, @location(3) w: vec4f,
                   @location(4) position: vec3f) -> @builtin(position) vec4f {
    let world = mat4x4f(x, y, z, w) * vec4f(position, 1.);
    return view.clip_from_world * world;
}

@fragment
fn restore(@builtin(position) p: vec4f) -> @location(0) vec4f {
    // Only restore a pixel when its visible surface is on the player mesh.
    // Transparent propeller discs, cutouts and foreground objects do not mask
    // the sky or an enemy, even at point-blank range.
    let uv = p.xy / vec2f(textureDimensions(scene));
    let texel = vec2i(uv * vec2f(textureDimensions(depth)));
    let z = textureLoad(depth, texel, 0);
    var error = abs(z - p.z);
#ifdef MULTISAMPLED
    for (var i = 1; i < 4; i++) {
        error = min(error, abs(textureLoad(depth, texel, i) - p.z));
    }
#endif
    if error > p.z * 0.002 + min(fwidth(p.z), p.z * 0.055) {
        discard;
    }
    return textureLoad(scene, vec2i(p.xy), 0);
}
