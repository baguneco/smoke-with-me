struct Camera {
    view_proj: mat4x4<f32>, light_view_proj: mat4x4<f32>,
    viewport: vec4<f32>, state: vec4<f32>, eye: vec4<f32>,
    environment: vec4<f32>, scene: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct Wisp {
    @location(0) origin_birth: vec4<f32>,
    @location(1) velocity_life: vec4<f32>,
    @location(2) appearance: vec4<f32>,
};
struct Particle {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) seed_age: vec2<f32>,
    @location(3) kind: f32,
};

fn corner(index: u32) -> vec2<f32> {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0));
    return corners[index];
}

@vertex
fn vertex_main(wisp: Wisp, @builtin(vertex_index) vertex_id: u32) -> Particle {
    if wisp.appearance.w >= 2.0 {
        let points=array<vec3<f32>,6>(vec3<f32>(1.,0.,0.),vec3<f32>(-1.,0.,0.),
            vec3<f32>(0.,1.,0.),vec3<f32>(0.,-1.,0.),vec3<f32>(0.,0.,1.),vec3<f32>(0.,0.,-1.));
        let indices=array<u32,24>(2,4,0,2,1,4,2,5,1,2,0,5,3,0,4,3,4,1,3,1,5,3,5,0);
        let p=points[indices[vertex_id]]*wisp.appearance.z;
        let a=wisp.appearance.y;
        let offset=vec3<f32>(p.x,p.y*cos(a)-p.z*sin(a),p.y*sin(a)+p.z*cos(a));
        return Particle(camera.view_proj*vec4<f32>(wisp.origin_birth.xyz+offset,1.),
            vec2<f32>(0.,0.),wisp.appearance.x,vec2<f32>(f32(vertex_id/3u),0.),wisp.appearance.w);
    }
    let age = camera.state.x - wisp.origin_birth.w;
    let life = wisp.velocity_life.w;
    let smoking = wisp.appearance.w > 0.5;
    let alive = age > 0.0 && age < life;
    let a = max(age, 0.0);
    let seed = wisp.appearance.y;
    let wind = camera.environment.x;
    let breath_drift = vec3<f32>(
        -0.11 * wind * a * a + 0.025 * sin(4.6 * camera.state.x - 6.0 * a + seed * 6.28) * a,
        0.024 * a * a,
        0.014 * a * a);
    let smoke_drift = vec3<f32>(
        -0.17 * wind * a * a + 0.052 * sin(camera.state.x * 3.0 - 6.0 * a + seed * 6.28) * a,
        0.029 * a * a,
        0.066 * a * a);
    let drift = select(breath_drift, smoke_drift, smoking);
    let world = wisp.origin_birth.xyz + wisp.velocity_life.xyz * a + drift;
    let u = a / max(life, 0.001);
    let breath_width = wisp.appearance.z * (0.021 + 0.128 * (1.0 - exp(-1.42 * a)) + 0.071 * a);
    let smoke_width = wisp.appearance.z * (1.0 + u * 6.0);
    let width = select(breath_width, smoke_width, smoking);
    let uv = corner(vertex_id);
    var clip = camera.view_proj * vec4<f32>(world, 1.0);
    clip = vec4<f32>(clip.xy + uv * width * 0.5 * vec2<f32>(camera.environment.w, camera.scene.z), clip.zw);
    let breath_fade = smoothstep(0.018, 0.175, a) * (1.0 - smoothstep(0.2, 1.0, u)) * (1.0 - 0.33 * u);
    let fade = select(breath_fade, (1.0 - u) * (1.0 - u), smoking);
    let alpha = select(0.0, wisp.appearance.x * fade, alive);
    return Particle(clip, uv, alpha, vec2<f32>(seed, a), wisp.appearance.w);
}

@fragment
fn fragment_main(input: Particle) -> @location(0) vec4<f32> {
    if input.alpha < 0.001 { discard; }
    if input.kind >= 2.0 {
        var tint=vec3<f32>(0.5804,0.502,0.4902);
        if input.kind>3.5 {tint=vec3<f32>(1.,0.5216,0.2431);}
        else if input.kind>2.5 {tint=vec3<f32>(0.8392,0.7373,0.6275);}
        return vec4<f32>(tint,input.alpha);
    }
    let q = input.uv;
    if input.kind > 0.5 {
        let density = 1.0 - smoothstep(0.12, 1.0, dot(q, q));
        let tint = mix(vec3<f32>(0.93, 0.86, 0.84), vec3<f32>(0.63, 0.73, 0.91), camera.state.y);
        return vec4<f32>(tint, input.alpha * density);
    }
    let phase = input.seed_age.x * 26.0 + input.seed_age.y * 3.0;
    let curl = 0.5 + 0.21 * sin(q.x * 9.0 + phase)
        + 0.16 * sin(q.y * 13.0 - phase * 1.31);
    let mass = 1.0 - smoothstep(0.015, 0.92, dot(q, q * vec2<f32>(1.0, 1.16)) + (0.5 - curl) * 0.29);
    let tint = mix(vec3<f32>(0.79, 0.823, 0.875), vec3<f32>(0.625, 0.715, 0.838), camera.state.y);
    return vec4<f32>(tint, input.alpha * mass * (0.31 + 1.15 * curl));
}
