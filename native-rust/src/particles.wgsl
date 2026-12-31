struct Camera { view_proj: mat4x4<f32>, light_view_proj: mat4x4<f32>, viewport: vec4<f32>, state: vec4<f32>, eye: vec4<f32>, environment: vec4<f32>, scene: vec4<f32>,
    climate: vec4<f32>, walker: vec4<f32>, styles: vec4<f32>, seasons: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;

struct Seed {
    @location(0) position_phase: vec4<f32>,
    @location(1) speed_shine: vec2<f32>,
};
struct Particle {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
};
struct SeasonalParticle {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) kind: f32,
};

fn wrap(x: f32, period: f32) -> f32 { return x - floor(x / period) * period; }

fn corner(index: u32) -> vec2<f32> {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0));
    return corners[index];
}

@vertex
fn snow_vertex(seed: Seed, @builtin(vertex_index) vertex_id: u32) -> Particle {
    let z = seed.position_phase.z;
    let t = camera.state.x;
    let a = seed.position_phase.w;
    let width = z * 2.55 + 1.1;
    let height = max(3.45, z * 2.22);
    let speed = 0.27 + seed.speed_shine.x * 0.53;
    let x = wrap(seed.position_phase.x * width - 0.29 * camera.environment.y * (0.6 + speed) + 0.139 * sin(1.4 * t + a)
        + 0.07 * cos(2.2 * t + a * 3.0), width) - width * 0.5;
    let y = wrap(seed.position_phase.y * height - t * speed
        + 0.045 * sin(a + 2.0 * t), height) - height * 0.5 + 1.35;
    let front = smoothstep(0.47, 1.18, z);
    var alpha = camera.state.z * (0.36 + 0.6 * seed.speed_shine.y)
        * (0.69 + 0.31 * sin(t * 3.0 + a)) * (0.28 + 0.72 * front);
    alpha *= smoothstep(-1.78, -1.34, y)
        * (1.0 - smoothstep(0.39, 0.5, abs(y - 1.35) / height));
    if z < 1.4 { alpha *= smoothstep(0.975, 1.107, y); }
    let size = clamp((0.005 + 0.012 * seed.speed_shine.y)
        * camera.viewport.y * camera.scene.z * 0.5 / z, 1.0, 5.0);
    var clip = camera.view_proj * vec4<f32>(x, y, -3.956 - z, 1.0);
    let uv = corner(vertex_id);
    clip = vec4<f32>(clip.xy + uv * size / camera.viewport.xy * clip.w,
        clip.zw);
    return Particle(clip, uv, alpha);
}

@fragment
fn snow_fragment(input: Particle) -> @location(0) vec4<f32> {
    if abs(input.uv.x) + abs(input.uv.y) > 1.34 || input.alpha < 0.001 { discard; }
    let color = mix(vec3<f32>(1.0, 0.976, 0.947), vec3<f32>(0.835, 0.91, 1.0), camera.state.y);
    return vec4<f32>(color, input.alpha);
}

@vertex
fn rain_vertex(seed: Seed, @builtin(vertex_index) vertex_id: u32) -> Particle {
    let z = seed.position_phase.z;
    let t = camera.state.x;
    let width = z * 2.5 + 1.3;
    let height = max(3.5, z * 2.1);
    let speed = 3.7 + seed.speed_shine.x * 2.5;
    let x = wrap(seed.position_phase.x * width - camera.environment.y * 0.193 * speed + 0.12 * sin(2.1 * t + 0.44 * z), width)
        - width * 0.5;
    let y = wrap(seed.position_phase.y * height - t * speed, height)
        - height * 0.5 + 1.32;
    let uv = corner(vertex_id);
    let dy = (uv.y + 1.0) * 0.5 * speed * (0.014 + z * 0.0019);
    let world = vec3<f32>(x + 0.193 * camera.environment.x * dy, y + dy, -3.956 - z);
    var clip = camera.view_proj * vec4<f32>(world, 1.0);
    clip = vec4<f32>(clip.xy + vec2<f32>(uv.x * clip.w / camera.viewport.x, 0.0), clip.zw);
    let front = smoothstep(0.82, 1.74, z);
    var alpha = camera.state.w * (0.13 + 0.34 * seed.speed_shine.y)
        * (0.49 + 0.51 * front) * (1.0 - 0.81 * (uv.y + 1.0) * 0.5);
    alpha *= smoothstep(-1.74, -1.4, y)
        * (1.0 - smoothstep(0.41, 0.49, abs(y - 1.32) / height));
    if z < 1.5 { alpha *= smoothstep(1.07, 1.21, y); }
    return Particle(clip, uv, alpha);
}

@fragment
fn rain_fragment(input: Particle) -> @location(0) vec4<f32> {
    if input.alpha < 0.001 { discard; }
    let color = mix(vec3<f32>(0.86, 0.94, 1.0), vec3<f32>(0.6, 0.76, 1.0), camera.state.y);
    return vec4<f32>(color, input.alpha);
}

@vertex
fn splash_vertex(seed: Seed, @builtin(vertex_index) vertex_id: u32) -> Particle {
    let x = seed.position_phase.x;
    let start = seed.position_phase.z;
    let phase = fract(camera.state.x * (1.8 + fract(x)) + fract(start * 33.0) + fract(start + x));
    let height = clamp(phase * 3.0, 0.0, 1.0);
    let uv = corner(vertex_id);
    var clip = camera.view_proj * vec4<f32>(x + 0.021 * sign(start) * height,
        1.067 + 0.064 * height * (1.0 - height), seed.position_phase.y, 1.0);
    clip = vec4<f32>(clip.xy + uv * (1.75 - height) / camera.viewport.xy * clip.w, clip.zw);
    return Particle(clip, uv, camera.state.w * (1.0 - height) * 0.84);
}

@fragment
fn splash_fragment(input: Particle) -> @location(0) vec4<f32> {
    return vec4<f32>(0.86, 0.92, 1.0, input.alpha);
}

@vertex
fn season_vertex(seed: Seed, @builtin(vertex_index) vertex_id: u32) -> SeasonalParticle {
    let z = seed.position_phase.z;
    let spring = camera.seasons.x;
    let summer = camera.seasons.y;
    let autumn = camera.seasons.z;
    let t = camera.state.x;
    let angle = seed.position_phase.w;
    let width = 2.84 * z + 1.0;
    let height = 1.48 * z + 1.0;
    let spin = sin(t * 1.42 + angle) + 0.37 * cos(t * 2.8 + angle);
    var x = wrap(seed.position_phase.x * width - camera.environment.y * (0.52 + 0.37 * seed.speed_shine.x)
        + 0.19 * spin, width) - width * 0.5;
    var y = 1.38 + wrap(seed.position_phase.y * height - t * (0.22 + 0.27 * seed.speed_shine.x)
        + 0.065 * cos(t * 2.1 + angle), height) - height * 0.5;
    let warm = autumn / max(0.0001, spring + autumn);
    var kind = warm;
    var alpha = (spring + autumn) * (0.61 + 0.38 * seed.speed_shine.y)
        * (1.0 - smoothstep(0.01, 0.5, summer));
    var color = mix(mix(vec3<f32>(1.0, 0.53, 0.71), vec3<f32>(1.0, 0.94, 0.92), seed.speed_shine.y),
        mix(vec3<f32>(0.84, 0.15, 0.039), vec3<f32>(1.0, 0.71, 0.092), seed.speed_shine.y),
        warm);
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.69, 0.67, 0.82), camera.state.y);
    var span = mix(0.022, 0.043, warm) * (0.62 + 0.78 * seed.speed_shine.y);
    if summer > 0.5 {
        x = (seed.position_phase.x - 0.5) * width + 0.25 * sin(angle + t * 0.53) - 0.13 * camera.environment.x;
        y = 0.22 + seed.position_phase.y * 1.37 + 0.16 * spin;
        span = 0.044 + 0.036 * pow(0.5 + 0.5 * sin(t * 1.66 + 31.0 * angle), 2.0);
        alpha = smoothstep(0.5, 0.98, summer) * camera.state.y
            * pow(0.5 + 0.5 * sin(t * 1.66 + 31.0 * angle), 2.0)
            * step(0.52, seed.speed_shine.x);
        color = vec3<f32>(0.89, 1.0, 0.39);
        kind = 2.0;
    }
    let rotation = angle + t * (0.98 + seed.speed_shine.x) + spin * 1.4;
    let uv = corner(vertex_id);
    var clip = camera.view_proj * vec4<f32>(x, y, -3.956 - z, 1.0);
    let size = clamp(span * camera.viewport.y * camera.scene.z * 0.5 / z, 2.0, 16.0);
    clip = vec4<f32>(clip.xy + uv * size / camera.viewport.xy * clip.w, clip.zw);
    let rotated = vec2<f32>(cos(rotation) * uv.x - sin(rotation) * uv.y,
        sin(rotation) * uv.x + cos(rotation) * uv.y);
    let effective_alpha = alpha * (1.0 - camera.state.z) * (1.0 - camera.state.w * 0.9)
        * smoothstep(-1.2, 0.1, y);
    return SeasonalParticle(clip, rotated, color, effective_alpha, kind);
}

@fragment
fn season_fragment(input: SeasonalParticle) -> @location(0) vec4<f32> {
    let radius = length(input.uv);
    if input.kind > 1.5 {
        if radius > 1.0 || input.alpha < 0.001 { discard; }
        return vec4<f32>(input.color, input.alpha * (1.0 - smoothstep(0.12, 0.97, radius))
            * select(1.0, 0.39, radius > 0.43));
    }
    if input.kind > 0.5 {
        let leaf_edge = 0.68 + 0.22 * cos(5.0 * atan2(input.uv.x, input.uv.y));
        if radius > leaf_edge && !(abs(input.uv.x) < 0.093 && input.uv.y < 0.0) { discard; }
        let face = select(0.74, 1.0, input.uv.x >= 0.0);
        return vec4<f32>(input.color * face, input.alpha);
    }
    if length(input.uv * vec2<f32>(1.53, 1.0)) > 1.0
        || input.uv.y > 0.56 + abs(input.uv.x) * 1.5 { discard; }
    return vec4<f32>(input.color, input.alpha);
}
