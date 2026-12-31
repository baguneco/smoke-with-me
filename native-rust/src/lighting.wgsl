struct Camera {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    viewport: vec4<f32>,
    state: vec4<f32>,
    eye: vec4<f32>,
    environment: vec4<f32>,
    scene: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct Glow {
    @location(0) position_radius: vec4<f32>,
    @location(1) color_intensity: vec4<f32>,
};
struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) intensity: f32,
};

@vertex
fn vertex_main(glow: Glow, @builtin(vertex_index) vertex_id: u32) -> Output {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0));
    let uv = corners[vertex_id];
    let center = glow.position_radius.xyz;
    let clip = camera.view_proj * vec4<f32>(center, 1.0);
    let radius = 0.5 * glow.position_radius.w * vec2<f32>(camera.environment.w, camera.scene.z);
    var out: Output;
    out.position = vec4<f32>(clip.xy + uv * radius, clip.zw);
    out.color = glow.color_intensity.rgb;
    out.uv = uv;
    out.intensity = glow.color_intensity.a;
    return out;
}

@fragment
fn fragment_main(input: Output) -> @location(0) vec4<f32> {
    let radius = length(input.uv);
    if radius >= 1.0 { discard; }
    let weather_visibility = 0.12 + 0.88 * max(camera.state.y, camera.state.w * 0.72);
    let radial = exp(-radius * radius * 4.2) * (1.0 - smoothstep(0.72, 1.0, radius));
    let energy = input.intensity * weather_visibility * radial;
    return vec4<f32>(input.color * energy, energy);
}
