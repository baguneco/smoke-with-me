struct Camera { view_proj: mat4x4<f32>, light_view_proj: mat4x4<f32>, viewport: vec4<f32>, state: vec4<f32>, eye: vec4<f32>, environment: vec4<f32>, scene: vec4<f32>,
    climate: vec4<f32>, walker: vec4<f32>, styles: vec4<f32>, seasons: vec4<f32>, levels: array<vec4<f32>, 256>,
};
struct Object {
    model: mat4x4<f32>,
    joints: array<mat4x4<f32>, 32>,
    color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> object: Object;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var tex_sampler: sampler;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_sampler: sampler_comparison;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
    @location(6) ink_mode: f32,
};
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) world: vec3<f32>,
    @location(4) ink_mode: f32,
    @location(5) shadow_coord: vec4<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let skin = object.joints[input.joints.x] * input.weights.x
        + object.joints[input.joints.y] * input.weights.y
        + object.joints[input.joints.z] * input.weights.z
        + object.joints[input.joints.w] * input.weights.w;
    var local = input.position;
    // The exported hair uses the original locks material tag. Keep the roots
    // attached to the animated head while the lower strands lag in the wind.
    if input.ink_mode > -3.27 && input.ink_mode < -3.23 {
        let tip = 1.0 - smoothstep(1.28, 1.58, local.y);
        let bend = tip * tip * camera.environment.x;
        let phase = camera.state.x * 2.7 + local.x * 17.0 + local.z * 13.0;
        local.x += bend * (-0.018 + 0.022 * sin(phase));
        local.z += bend * (0.008 + 0.014 * cos(phase * 0.83));
    }
    if input.ink_mode < -2.11 && input.ink_mode > -2.19 {
        let world_pos = (object.model * skin * vec4<f32>(local, 1.0)).xyz;
        let time = camera.state.x;
        let gust = camera.environment.x;
        let phase = time * 2.6 + world_pos.x * 2.3 + world_pos.z * 0.58;
        let flow = gust * (0.88 + 0.12 * sin(phase));
        if input.ink_mode > -2.13 {
            let root = smoothstep(-0.81, 0.51, world_pos.y);
            local.x -= root * 0.105 * flow;
            local.y += 0.024 * root * flow * sin(phase * 1.77);
        } else if input.ink_mode > -2.15 {
            let u = fract((world_pos.x + 2.52) / 9.6);
            let slack = sin(3.141593 * u);
            local.z += slack * flow * (0.16 + 0.05 * sin(phase * 0.24));
            local.y += slack * 0.077 * flow;
        } else if input.ink_mode > -2.17 {
            let w = input.uv.y * input.uv.y;
            local.x -= flow * w * 0.147;
            local.z += flow * w * (0.107 + 0.091 * sin(phase + 4.0 * input.uv.y));
            local.y += flow * w * (0.05 + 0.028 * sin(1.52 * phase + input.uv.y * 4.0));
        } else {
            local.x -= smoothstep(0.22, 1.15, world_pos.y) * 0.081 * flow;
            local.y += 0.018 * flow * sin(phase + 4.0 * world_pos.x);
        }
    }
    let world = object.model * skin * vec4<f32>(local, 1.0);
    var clip = camera.view_proj * world;
    // Same low-resolution vertex snap used by the source wallpaper.
    if clip.w > 0.15 && input.ink_mode > -3.5 && input.ink_mode < 99.0 {
        let ndc = clip.xy / clip.w;
        let snapped = floor(ndc * camera.viewport.xy + vec2<f32>(0.5)) / camera.viewport.xy;
        clip = vec4<f32>(mix(clip.xy, snapped * clip.w, 0.68), clip.zw);
    }
    var out: VertexOutput;
    out.position = clip;
    out.uv = input.uv;
    out.color = input.color * object.color;
    out.normal = normalize((object.model * skin * vec4<f32>(input.normal, 0.0)).xyz);
    out.world = world.xyz;
    out.ink_mode = input.ink_mode;
    out.shadow_coord = camera.light_view_proj * world;
    return out;
}

// Exported light maps carry their original black-to-white intensity in alpha.
@fragment
fn additive_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(tex, tex_sampler, input.uv) * input.color;
}

@fragment
fn fragment_main(input: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let dark = camera.state.y;
    let snow = camera.state.z;
    let rain = camera.state.w;
    let spring = camera.seasons.x;
    let summer = camera.seasons.y;
    let autumn = camera.seasons.z;
    let winter = camera.seasons.w;
    if input.ink_mode > 99.0 {
        let dir = normalize(input.world - camera.eye.xyz);
        let h = max(0.0, dir.y);
        let sun_dir = normalize(vec3<f32>(0.232, 0.098, -1.0));
        let moon_dir = normalize(vec3<f32>(0.248, 0.212, -1.0));
        let d = distance(dir, sun_dir);
        let md = distance(dir, moon_dir);
        let daylight = camera.scene.x;
        let angle = atan2(dir.x, -dir.z);
        let cloud = textureSample(tex, tex_sampler,
            vec2<f32>(angle * 0.42 + camera.state.x * 0.0017, dir.y * 1.95)).r;
        var sky = mix(vec3<f32>(1.0, 0.755, 0.48), vec3<f32>(1.0, 0.423, 0.37), smoothstep(0.0, 0.19, h));
        sky = mix(sky, vec3<f32>(0.32, 0.245, 0.55), smoothstep(0.11, 0.55, h));
        sky = mix(sky, mix(vec3<f32>(0.32, 0.51, 0.67), vec3<f32>(0.04, 0.045, 0.19),
            smoothstep(0.0, 0.39, h)), dark);
        sky += mix(vec3<f32>(0.45, 0.31, 0.06), vec3<f32>(0.21, 0.31, 0.4), dark) * exp(-d * 6.0);
        sky = mix(sky, mix(vec3<f32>(1.0, 0.87, 0.53), vec3<f32>(0.32, 0.42, 0.56), dark), cloud * 0.67);
        sky = mix(sky, vec3<f32>(1.0, 0.99, 0.84), 1.0 - smoothstep(0.043, 0.046, d));
        var night = mix(vec3<f32>(0.185, 0.228, 0.435), vec3<f32>(0.035, 0.049, 0.158), smoothstep(0.0, 0.42, h));
        let star_uv = vec2<f32>(angle, asin(dir.y)) * 58.0;
        let star_cell = floor(star_uv);
        let key = fract(sin(dot(star_cell, vec2<f32>(127.1, 311.7))) * 43758.54);
        let sparkle = 1.0 - smoothstep(0.027, 0.099, length(fract(star_uv) - vec2<f32>(0.5)));
        let twinkle = 0.65 + 0.25 * sin(camera.state.x * 1.7 + key * 403.0);
        night += vec3<f32>(0.82, 0.9, 1.0) * step(0.903, key) * twinkle * sparkle * smoothstep(0.04, 0.14, h);
        night += vec3<f32>(0.239, 0.354, 0.525) * exp(-md * 10.0);
        night = mix(night, vec3<f32>(0.91, 0.962, 1.0), 1.0 - smoothstep(0.038, 0.041, md));
        night = mix(night, vec3<f32>(0.214, 0.265, 0.435), cloud * 0.54);
        let altitude = smoothstep(0.015, 0.39, h);
        let season_hue = spring * mix(vec3<f32>(0.034, 0.025, 0.085), vec3<f32>(0.07, 0.034, 0.14), altitude)
            + summer * mix(vec3<f32>(-0.01, 0.075, 0.025), vec3<f32>(-0.12, 0.09, 0.145), altitude)
            + autumn * mix(vec3<f32>(0.058, 0.02, -0.096), vec3<f32>(0.07, -0.043, -0.074), altitude)
            + winter * mix(vec3<f32>(-0.065, 0.06, 0.12), vec3<f32>(-0.15, 0.105, 0.18), altitude);
        night += smoothstep(0.041, 0.085, md) * (1.0 - 0.63 * altitude)
            * (spring * vec3<f32>(0.092, 0.003, 0.052)
                + summer * vec3<f32>(-0.07, 0.062, 0.038)
                + autumn * vec3<f32>(0.078, 0.016, -0.066)
                + winter * vec3<f32>(0.038, 0.064, 0.095));
        var blue_sky = mix(vec3<f32>(0.99, 0.83, 0.7), vec3<f32>(0.27, 0.56, 0.88), smoothstep(0.015, 0.39, h));
        blue_sky = mix(blue_sky, vec3<f32>(0.96, 0.94, 0.94), cloud * 0.68);
        blue_sky += vec3<f32>(0.44, 0.39, 0.28) * exp(-distance(dir, normalize(vec3<f32>(0.24, 0.41, -1.0))) * 14.0);
        sky = mix(sky, blue_sky, daylight);
        sky += season_hue * (0.93 - 0.48 * daylight) * smoothstep(0.04, 0.09, d);
        sky = mix(sky, night, dark);
        let overcast = mix(mix(vec3<f32>(0.94, 0.72, 0.65), vec3<f32>(0.35, 0.415, 0.625),
            smoothstep(0.0, 0.38, h)), vec3<f32>(0.135, 0.191, 0.32), dark)
            + vec3<f32>(0.098, 0.114, 0.124) * cloud;
        sky = mix(sky, overcast, snow * (0.63 - 0.28 * dark));
        sky += 0.25 * snow * exp(-d * 13.0) * (1.0 - dark);
        let storm = textureSample(tex, tex_sampler,
            vec2<f32>(angle * 0.64 + camera.state.x * 0.006, h * 3.5 + 0.27)).r;
        var drizzle = mix(mix(vec3<f32>(0.74, 0.66, 0.72), vec3<f32>(0.21, 0.265, 0.4),
            smoothstep(0.0, 0.32, h)), vec3<f32>(0.092, 0.133, 0.231), dark);
        drizzle += (cloud * 0.075 - storm * 0.14) * (1.0 - dark * 0.6);
        drizzle += mix(vec3<f32>(0.28, 0.135, 0.061), vec3<f32>(0.09, 0.17, 0.24), dark)
            * exp(-d * 8.0);
        sky = mix(sky, drizzle, rain * 0.96);
        let arc = (length(vec2<f32>(dir.x - 0.28, h + 0.087)) - 0.351) * 32.0;
        let bands = vec3<f32>(0.54) + 0.45 * cos(vec3<f32>(-2.0, 0.0, 2.0) + arc * 2.95);
        sky = mix(sky, bands, 0.23 * camera.scene.y * (1.0 - dark)
            * (1.0 - smoothstep(0.5, 1.0, abs(arc))));
        return vec4<f32>(sky, 1.0);
    }
    if input.ink_mode < -99.5 {
        let room = round(-100.0 - input.ink_mode);
        let q = (floor(input.uv * vec2<f32>(22.0, 24.0)) + vec2<f32>(0.5))
            / vec2<f32>(22.0, 24.0);
        let blind = step(0.84, q.y) * step(0.5, fract(room * 0.371));
        let drape = step(q.x, 0.13) * step(0.55, fract(room * 0.787));
        let glass = mix(vec3<f32>(0.284, 0.19, 0.242),
            vec3<f32>(0.064, 0.084, 0.168), dark);
        let shade = 0.84 + 0.14 * q.y + 0.06 * step(0.78, q.y)
            - 0.26 * blind - 0.21 * drape;
        let id = u32(room);
        let level = camera.levels[id / 4u][id % 4u];
        let light = input.color.rgb * level;
        var pane = glass + (light - 0.64 * glass * light.r) * shade;
        if abs(room - camera.walker.x) < 0.25 {
            let stride = sin(camera.walker.z);
            let p = q - vec2<f32>(camera.walker.y, 0.632 + 0.019 * stride);
            let head = length((p - vec2<f32>(0.014 * stride, 0.0))
                * vec2<f32>(7.45, 6.39));
            let width = 0.217 + 0.055 * stride * p.y;
            let bust = max(max(abs(p.x) - width, -p.y - 0.66),
                p.y + 0.173 + 0.105 * pow(abs(p.x / width), 3.0));
            let neck = max(abs(p.x) - 0.065, abs(p.y + 0.14) - 0.099);
            let silhouette = 1.0 - smoothstep(-0.015, 0.025,
                min((head - 1.0) * 0.13, min(neck, bust)));
            pane = mix(pane, glass * 0.68 + vec3<f32>(0.118, 0.055, 0.076),
                silhouette * 0.94);
        }
        pane = mix(pane, mix(vec3<f32>(0.62, 0.56, 0.65),
            vec3<f32>(0.16, 0.225, 0.355), dark), 0.15 * snow + 0.18 * rain);
        return vec4<f32>(pane, 1.0);
    }
    let sampled = textureSample(tex, tex_sampler, input.uv);
    let color = sampled * input.color;
    if input.ink_mode < -4.5 { return color; }
    if color.a < 0.05 { discard; }
    let normal = normalize(select(-input.normal, input.normal, front));
    let shadow_ndc = input.shadow_coord.xyz / input.shadow_coord.w;
    let shadow_uv = vec2<f32>(shadow_ndc.x * 0.5 + 0.5, 0.5 - shadow_ndc.y * 0.5);
    var shadow = 1.0;
    if shadow_uv.x > 0.0 && shadow_uv.x < 1.0 && shadow_uv.y > 0.0 && shadow_uv.y < 1.0
        && shadow_ndc.z > 0.0 && shadow_ndc.z < 1.0 {
        let texel = 1.0 / vec2<f32>(textureDimensions(shadow_tex));
        shadow = 0.0;
        for (var y = -1; y <= 1; y += 1) {
            for (var x = -1; x <= 1; x += 1) {
                shadow += textureSampleCompare(shadow_tex, shadow_sampler,
                    shadow_uv + vec2<f32>(f32(x), f32(y)) * texel, shadow_ndc.z - 0.004) / 9.0;
            }
        }
    }
    let sun = normalize(vec3<f32>(-0.56, 0.74, 0.41));
    var lit = color.rgb;
    if input.ink_mode < -2.5 {
        var key = 0.683 + 0.227 * max(dot(normal, sun), 0.0) + 0.056 * normal.y - 0.037 * normal.x;
        if input.ink_mode < -3.2 && input.ink_mode > -3.4 && !front {
            key *= 0.64;
        }
        if input.world.y < 0.13 {
            key *= 0.68 + 0.32 * smoothstep(0.0, 0.13, input.world.y);
        }
        if input.ink_mode < -3.5 {
            let face_light = dot(normal, normalize(vec3<f32>(-0.47, 0.71, 0.67)));
            key = 0.654 + 0.18 * max(face_light, 0.0)
                + 0.104 * smoothstep(-0.05, 0.4, face_light) + 0.046 * normal.y;
        }
        let soft = mix(vec3<f32>(0.988, 0.963, 0.945), vec3<f32>(0.53, 0.67, 0.93), dark);
        let rim = pow(1.0 - max(dot(normalize(camera.eye.xyz - input.world), normal), 0.0), 3.0);
        lit *= key * soft * mix(0.74, 1.0, shadow);
        lit += step(-3.5, input.ink_mode) * rim
            * mix(vec3<f32>(0.44, 0.26, 0.11), vec3<f32>(0.09, 0.25, 0.34), dark)
            * max(0.0, 0.25 - normal.x);
        lit += vec3<f32>(0.03, 0.017, 0.04)
            + dark * color.rgb * vec3<f32>(0.14, 0.065, 0.04) * max(0.0, normal.z);
        lit *= 1.0 - 0.174 * exp(-pow(abs(input.world.y - 1.078) * 14.0, 2.0));
        lit *= 1.0 - 0.095 * exp(-pow(abs(input.world.y - 0.655) * 24.0, 2.0));
        lit = min(lit, vec3<f32>(0.84, 0.814, 0.778))
            + max(lit - vec3<f32>(0.84, 0.814, 0.778), vec3<f32>(0.0)) * 0.37;
    } else if input.ink_mode < -1.5 {
        if input.ink_mode < -2.11 && input.ink_mode > -2.13 {
            let cell = floor(input.world * 18.0);
            let speck = fract(sin(dot(cell, vec3<f32>(12.9898, 78.233, 39.35))) * 43758.54);
            let lightness = clamp(2.25 * input.color.r - 0.45 + 0.23 * normal.y
                + 0.32 * (speck - 0.5), 0.0, 1.0);
            let blossom = mix(vec3<f32>(0.64, 0.27, 0.45), vec3<f32>(1.08, 0.91, 0.97), lightness);
            let leaves = mix(vec3<f32>(0.08, 0.26, 0.23), vec3<f32>(0.43, 0.82, 0.34), lightness);
            let maple = mix(vec3<f32>(0.53, 0.085, 0.095), vec3<f32>(1.02, 0.58, 0.095), lightness);
            let evergreen = mix(vec3<f32>(0.16, 0.22, 0.29), vec3<f32>(0.51, 0.59, 0.62), lightness);
            lit = spring * blossom + summer * leaves + autumn * maple + winter * evergreen;
            lit += step(0.91, speck) * vec3<f32>(0.24, 0.19, 0.14) * (1.0 - winter);
        }
        lit *= (0.82 + 0.18 * normal.y + 0.12 * normal.x + 0.1 * normal.z)
            * mix(vec3<f32>(1.0, 0.78, 0.77), vec3<f32>(0.24, 0.29, 0.52), dark);
        lit *= mix(0.62, 1.0, shadow);
        let haze = 1.0 - exp(-max(0.0, length(input.world.xz) - 6.0) * 0.036);
        lit = mix(lit, mix(vec3<f32>(1.0, 0.57, 0.49), vec3<f32>(0.16, 0.27, 0.47), dark), haze);
        let powder = camera.climate.x;
        let p = input.world;
        if input.ink_mode < -2.2 && powder < 0.99 {
            let cell = floor(input.position.xy / 2.0);
            if fract(sin(dot(cell, vec2<f32>(12.971, 75.171))) * 43112.1) > powder { discard; }
        }
        if powder > 0.0 {
            let cell = floor(p.xz * 58.0);
            let speck = fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.54);
            var cover = smoothstep(0.39, 0.91, normal.y + 0.23 * (speck - 0.5));
            if p.y < -1.69 && p.z < -9.0 && p.z > -12.6 {
                cover *= 0.19 + 0.34 * smoothstep(0.18, 0.38, abs(abs(p.z + 10.93) - 0.69));
            }
            if p.z > -5.45 && p.y > 1.0 && p.y < 1.09 { cover *= 0.18; }
            if input.ink_mode < -2.2 { cover = 0.98; }
            let frost = mix(vec3<f32>(0.79, 0.79, 0.865), vec3<f32>(0.29, 0.364, 0.546), dark)
                * (0.75 + 0.21 * normal.y + 0.07 * speck);
            lit = mix(lit, frost, cover * powder);
        }
    } else {
        let p = input.world;
        let room = clamp((p.z + 3.72) * 10.0, 0.0, 1.0);
        let window_vector = vec3<f32>(p.x * 0.88, (p.y - 1.0) * 0.6, p.z + 3.55);
        let window_light = 1.0 / (1.0 + 0.24 * dot(window_vector, window_vector));
        var ambient = mix(vec3<f32>(0.372, 0.406, 0.531), vec3<f32>(0.125, 0.14, 0.26), dark)
            * (0.88 + 0.23 * normal.y - 0.09 * normal.z);
        ambient += window_light * mix(vec3<f32>(0.473, 0.36, 0.27),
            vec3<f32>(0.17, 0.35, 0.52), dark) * (0.92 - 0.36 * normal.z);
        ambient *= 1.0 + 0.18 * normal.x;
        let wall = min(2.51 - abs(p.x), min(p.z + 3.59, 3.74 - p.z));
        var corners = 0.62 + 0.38 * smoothstep(0.0, 0.62,
            wall + 0.12 + 0.5 * (1.0 - abs(normal.y)));
        corners *= 0.67 + 0.33 * smoothstep(0.0, 0.47,
            min(p.y, 2.67 - p.y) + 0.48 * abs(normal.y));
        let z = max(0.0, p.z + 3.52);
        let hit = vec2<f32>(p.x + z * 0.32, p.y + z * 0.414);
        let pen = 0.008 + z * 0.009;
        var beam_visibility = 1.0 - smoothstep(0.99 - pen, 0.99 + pen, abs(hit.x));
        beam_visibility *= 1.0 - smoothstep(2.22 - pen, 2.22 + pen, hit.y);
        beam_visibility *= smoothstep(0.022 - pen, 0.026 + pen, abs(hit.x))
            * smoothstep(0.02 - pen, 0.03 + pen, abs(hit.y - 1.03));
        beam_visibility *= smoothstep(0.013 - pen, 0.023 + pen,
            abs(fract((hit.x + 0.67) / 0.32) * 0.32 - 0.16) + step(1.52, hit.y));
        beam_visibility *= smoothstep(0.014 - pen, 0.027 + pen, abs(hit.y - 1.59));
        let sun_beam = mix(1.0, beam_visibility, room)
            * (0.17 + max(dot(normal, normalize(vec3<f32>(0.32, 0.414, -1.0))), 0.0) * 1.19);
        let warm = mix(vec3<f32>(1.6, 0.94, 0.33), vec3<f32>(0.17, 0.36, 0.65), dark)
            * sun_beam * mix(0.55, 1.0, shadow);
        lit *= (ambient + warm) * mix(1.0, corners, room);
        lit += vec3<f32>(0.056, 0.028, 0.078)
            + window_light * mix(vec3<f32>(0.16, 0.052, 0.012), vec3<f32>(0.014, 0.052, 0.09), dark);
        if input.ink_mode > 0.0 { lit = mix(lit, color.rgb * input.ink_mode, min(1.0, input.ink_mode)); }
    }
    let haze = smoothstep(1.4, 24.0, length(camera.eye.xyz - input.world));
    lit = mix(lit, mix(vec3<f32>(0.64, 0.62, 0.72),
        vec3<f32>(0.16, 0.225, 0.355), dark), snow * haze * 0.43);
    let p = input.world;
    let puddles = camera.climate.y;
    if rain > 0.001 || puddles > 0.001 {
        if input.ink_mode >= -2.5 && input.ink_mode < -1.5 {
            let storm = color.rgb * mix(vec3<f32>(0.59, 0.64, 0.76), vec3<f32>(0.182, 0.24, 0.43), dark)
                * (0.83 + 0.17 * normal.y + 0.09 * normal.z);
            lit = mix(lit, storm, max(rain, puddles * 0.51) * 0.81);
            if normal.y > 0.6 {
                let cell = floor(p.xz * vec2<f32>(29.0, 108.0));
                let spark = fract(sin(dot(cell, vec2<f32>(17.13, 61.73))) * 31739.0);
                let mirror = pow(max(0.0, 1.0 - abs(p.x - 0.23 * (camera.eye.z - p.z)) * 0.58), 3.0);
                if p.y < -1.68 && p.z > -12.65 && p.z < -9.0 {
                    lit += puddles * (0.034 + 0.052 * spark + mirror * 0.16)
                        * mix(vec3<f32>(0.78, 0.68, 0.67), vec3<f32>(0.29, 0.55, 0.94), dark);
                } else if p.z > -5.45 && p.y > 1.04 && p.y < 1.08 {
                    lit += puddles * (0.09 + 0.07 * spark + mirror * 0.23)
                        * mix(vec3<f32>(1.0, 0.84, 0.73), vec3<f32>(0.39, 0.64, 1.0), dark);
                } else {
                    lit += puddles * 0.075 * vec3<f32>(0.7, 0.83, 1.0);
                }
            }
        } else if input.ink_mode < -2.5 {
            lit *= mix(vec3<f32>(1.0), vec3<f32>(0.89, 0.94, 1.0), rain);
        }
        lit = mix(lit, mix(vec3<f32>(0.503, 0.546, 0.658), vec3<f32>(0.12, 0.183, 0.304), dark),
            rain * haze * select(0.68, 0.2, input.ink_mode > 0.0));
    }
    let beacon = camera.climate.zw;
    if beacon.y > 0.001 && input.ink_mode < -1.5 {
        let dx = beacon.x - p.x;
        let red = vec3<f32>(1.0, 0.077, 0.069);
        if p.z > -5.55 {
            let incident = normalize(vec3<f32>(dx, -0.92 - p.y, -11.65 - p.z));
            let face = max(0.0, dot(normal, incident));
            let edge = 1.0 - abs(dot(normal, normalize(camera.eye.xyz - p)));
            let wash = 1.0 - smoothstep(0.55, 6.8, abs(dx));
            let sweep = 1.0 - smoothstep(0.0, 1.14, abs(0.26 * beacon.x - p.x + 0.29 * (p.y - 1.1)));
            let response = select(0.075 + 0.33 * face + 0.19 * edge * edge,
                0.19 + 0.28 * face + 0.11 * rain, input.ink_mode >= -2.5);
            lit += red * response * beacon.y * wash * (0.24 + 0.76 * sweep) * (0.67 + 0.44 * dark);
        } else if p.z > -13.9 && p.z < -8.6 {
            if abs(input.ink_mode + 2.1) < 0.01 { lit += color.rgb * (0.11 + 0.18 * dark + 0.06 * rain); }
            let spread = 1.0 - smoothstep(0.12, 2.65, abs(dx));
            let road = 1.0 - smoothstep(0.1, 2.85, abs(p.z + 11.65));
            let reflection = select(0.105, (0.28 + 0.22 * rain) * max(0.0, normal.y), p.y < -1.67);
            lit += red * reflection * beacon.y * spread * road;
        }
    }
    return vec4<f32>(lit, color.a);
}
