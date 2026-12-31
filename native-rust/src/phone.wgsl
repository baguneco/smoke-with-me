@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var pixels: sampler;
struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex fn vertex_main(@builtin(vertex_index) i: u32) -> Vertex {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Vertex(vec4<f32>(uv * vec2<f32>(2., -2.) + vec2<f32>(-1., 1.), 0., 1.), uv);
}
@fragment fn fragment_main(v: Vertex) -> @location(0) vec4<f32> {
    return textureSample(screen, pixels, v.uv);
}
