struct Camera {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    viewport: vec4<f32>,
    state: vec4<f32>,
    eye: vec4<f32>,
    environment: vec4<f32>,
};
struct Object {
    model: mat4x4<f32>,
    joints: array<mat4x4<f32>, 32>,
    color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> object: Object;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
    @location(6) ink_mode: f32,
};

@vertex
fn vertex_main(input: VertexInput) -> @builtin(position) vec4<f32> {
    let skin = object.joints[input.joints.x] * input.weights.x
        + object.joints[input.joints.y] * input.weights.y
        + object.joints[input.joints.z] * input.weights.z
        + object.joints[input.joints.w] * input.weights.w;
    let world = object.model * skin * vec4<f32>(input.position, 1.0);
    return camera.light_view_proj * world;
}
