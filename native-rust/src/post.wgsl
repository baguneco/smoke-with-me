@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

struct Camera {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    viewport: vec4<f32>,
    state: vec4<f32>,
    eye: vec4<f32>,
    environment: vec4<f32>,
    scene: vec4<f32>,
    climate: vec4<f32>,
    walker: vec4<f32>,
    styles: vec4<f32>,
};
@group(0) @binding(2) var<uniform> camera: Camera;

struct Fullscreen {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> Fullscreen {
    let positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var out: Fullscreen;
    let p = positions[index];
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn grade(base: vec3<f32>, look: u32, uv: vec2<f32>, pixel: vec2<f32>, grain: f32, glow: vec3<f32>, row: f32) -> vec3<f32> {
    if look == 0u { return base; }
    let luma = select(vec3<f32>(0.299, 0.587, 0.114), vec3<f32>(0.29, 0.58, 0.13), look <= 2u);
    let luminance = clamp(dot(base, luma), 0.0, 1.0);
    let midtone = 4.0 * luminance * (1.0 - luminance);
    let noise = (grain - 0.5) * (0.025 + 0.037 * midtone);
    let dye = clamp(base, vec3<f32>(0.0), vec3<f32>(1.1));
    let fall = dot(uv - vec2<f32>(0.5), uv - vec2<f32>(0.5));
    let halo = glow / 16.0;
    if look == 1u || look == 2u {
        let edge = uv - vec2<f32>(0.5);
        let fringe = (vec2<f32>(1.0, 0.0) + edge * 0.68) * pixel;
        let red = textureSample(source, source_sampler, uv + fringe).rgb;
        let blue = textureSample(source, source_sampler, uv - fringe).rgb;
        let raw = textureSample(source, source_sampler, uv).rgb;
        let split = vec3<f32>(red.r - raw.r, 0.0, blue.b - raw.b);
        let blur = red + blue - 2.0 * raw;
        let halo_luminance = dot(halo, vec3<f32>(0.3, 0.59, 0.11));
        if look == 1u {
            var warm = base + 0.12 * blur + split * (0.075 + 0.32 * fall);
            warm = warm * vec3<f32>(1.036, 0.946, 0.865) + vec3<f32>(0.074, 0.022, 0.058);
            warm += midtone * vec3<f32>(0.067, 0.026, 0.014);
            warm += vec3<f32>(0.026, 0.001, 0.039) * (1.0 - luminance);
            warm += halo_luminance * vec3<f32>(0.19, 0.115, 0.095);
            warm = mix(warm, vec3<f32>(1.0, 0.96, 0.855), smoothstep(0.77, 1.23, luminance) * 0.58);
            warm += exp(-uv.x * 8.0 - (0.81 - uv.y) * (0.81 - uv.y) * 6.0) * vec3<f32>(0.225, 0.065, 0.023);
            warm += vec3<f32>(0.104, 0.033, 0.08) * smoothstep(0.11, 0.53, fall);
            warm -= max(warm - vec3<f32>(0.84), vec3<f32>(0.0)) * 0.53;
            return warm + (grain - 0.5) * 0.012;
        }
        var cool = base + 0.077 * blur + split * (0.16 + 0.49 * fall);
        cool = mix(cool, vec3<f32>(luminance), 0.34) * vec3<f32>(0.74, 1.018, 1.125);
        cool += vec3<f32>(0.023, 0.032, 0.093) + midtone * vec3<f32>(-0.022, 0.048, 0.061);
        cool += halo * vec3<f32>(0.036, 0.133, 0.191) + halo_luminance * vec3<f32>(0.08, 0.098, 0.15);
        cool += smoothstep(0.62, 1.0, luminance) * vec3<f32>(0.132, 0.032, 0.013);
        cool *= 1.0 - vec3<f32>(0.54, 0.40, 0.19) * fall;
        cool += vec3<f32>(0.036, 0.021, 0.078) * smoothstep(0.1, 0.46, fall);
        let amber = smoothstep(0.045, 0.36, raw.r - raw.b);
        cool = mix(cool, base, amber * 0.58 + 0.13 * smoothstep(0.26, 0.63, luminance));
        cool.r += 0.052 * midtone + 0.029 * amber;
        cool.b -= 0.028 * midtone;
        cool *= 1.0 + 0.035 * (row - 2.0 * floor(row / 2.0) - 0.5);
        cool -= max(cool - vec3<f32>(0.82), vec3<f32>(0.0)) * 0.55;
        return cool + (grain - 0.5) * 0.023;
    }
    if look == 3u {
        var gold = mix(dye, smoothstep(vec3<f32>(0.025), vec3<f32>(0.98), dye), 0.27);
        gold = mix(vec3<f32>(luminance), gold, 1.075);
        gold = gold * vec3<f32>(1.06, 1.007, 0.843) + vec3<f32>(0.038, 0.026, 0.026);
        gold += midtone * vec3<f32>(0.066, 0.049, -0.032) + halo * vec3<f32>(0.142, 0.081, 0.03);
        gold = mix(gold, vec3<f32>(1.0, 0.969, 0.854), 0.52 * smoothstep(0.79, 1.12, luminance));
        gold -= max(gold - vec3<f32>(0.85), vec3<f32>(0.0)) * 0.48;
        return gold * (1.0 - 0.32 * fall) + noise;
    }
    if look == 4u {
        let skin = smoothstep(0.03, 0.37, dye.r - dye.b) * smoothstep(0.26, 0.72, luminance);
        var fuji = mix(dye, smoothstep(vec3<f32>(0.018), vec3<f32>(0.985), dye), 0.32);
        fuji = mix(vec3<f32>(luminance), fuji, 1.12);
        fuji = fuji * vec3<f32>(0.88, 1.044, 1.043) + vec3<f32>(0.018, 0.061, 0.061);
        fuji += vec3<f32>(-0.046, 0.061, 0.029) * midtone + vec3<f32>(0.053, -0.044, -0.058) * luminance * luminance;
        fuji += halo * vec3<f32>(0.061, 0.078, 0.091);
        fuji = mix(fuji, dye * vec3<f32>(1.04, 0.942, 1.033) + vec3<f32>(0.022, 0.02, 0.037), skin * 0.56);
        fuji -= max(fuji - vec3<f32>(0.85), vec3<f32>(0.0)) * 0.5;
        return fuji * (1.0 - 0.29 * fall) + noise * 1.14;
    }
    let grey = dot(dye, vec3<f32>(0.32, 0.59, 0.09));
    var acros = mix(grey, smoothstep(0.038, 0.958, grey), 0.46)
        + dot(halo, vec3<f32>(0.021, 0.052, 0.009));
    acros = 0.023 + 0.975 * acros + noise * 0.67;
    acros -= max(acros - 0.9, 0.0) * 0.37;
    return vec3<f32>(acros * (1.0 - 0.46 * fall));
}

@fragment
fn fragment_main(input: Fullscreen) -> @location(0) vec4<f32> {
    let dimensions = vec2<f32>(textureDimensions(source));
    let pixel = 1.0 / dimensions;
    let coord = floor(input.uv * dimensions);
    let uv = (coord + vec2<f32>(0.5)) * pixel;
    var color = textureSample(source, source_sampler, uv).rgb;
    var glow = vec3<f32>(0.0);
    for (var i = 0; i < 16; i += 1) {
        let j = f32(i);
        let angle = j * 2.4;
        let radius = (1.0 + j * 0.68) * pixel;
        let sample_uv = uv + vec2<f32>(cos(angle), -sin(angle)) * radius;
        let sample_color = textureSample(source, source_sampler, sample_uv).rgb;
        glow += sample_color * smoothstep(0.62, 1.0, dot(sample_color, vec3<f32>(0.33, 0.52, 0.15)));
    }
    color += glow * 0.032;
    let centered = uv - vec2<f32>(0.5);
    let vignette = 1.0 - 0.50 * dot(centered, centered);
    color = (color * vignette - vec3<f32>(0.40)) * 0.95 + vec3<f32>(0.40);
    let screen = vec2<f32>(coord.x, dimensions.y - 1.0 - coord.y);
    let grain = fract(sin(dot(screen, vec2<f32>(12.4, 44.15)) + floor(camera.state.x * 12.0)) * 1289.0);
    let base = color;
    if camera.viewport.z > 0.0 {
        color += camera.viewport.z * (grade(base, 1u, uv, pixel, grain, glow, screen.y) - base);
    }
    if camera.viewport.w > 0.0 {
        color += camera.viewport.w * (grade(base, 2u, uv, pixel, grain, glow, screen.y) - base);
    }
    if camera.styles.x > 0.0 {
        color += camera.styles.x * (grade(base, 3u, uv, pixel, grain, glow, screen.y) - base);
    }
    if camera.styles.y > 0.0 {
        color += camera.styles.y * (grade(base, 4u, uv, pixel, grain, glow, screen.y) - base);
    }
    if camera.styles.z > 0.0 {
        color += camera.styles.z * (grade(base, 5u, uv, pixel, grain, glow, screen.y) - base);
    }
    let dither = dot(screen - 2.0 * floor(screen / 2.0), vec2<f32>(0.5, 0.75))
        - (screen.x - 2.0 * floor(screen.x / 2.0)) * (screen.y - 2.0 * floor(screen.y / 2.0));
    color = floor(color * 31.0 + dither + 0.135 + (grain - 0.5) * 0.65) / 31.0;
    return vec4<f32>(color, 1.0);
}
