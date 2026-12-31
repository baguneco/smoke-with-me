use std::mem::size_of;
use wgpu::util::DeviceExt;

const SNOW_COUNT: u32 = 5300;
const RAIN_COUNT: u32 = 4050;
const SEASON_COUNT: u32 = 217;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Seed {
    position_phase: [f32; 4],
    speed_shine: [f32; 2],
}

/// Deterministic seed buffers; all movement and camera occlusion run on the GPU.
pub struct WeatherParticles {
    seeds: wgpu::Buffer,
    rain_seeds: wgpu::Buffer,
    splash_seeds: wgpu::Buffer,
    splash_count: u32,
    season_seeds: wgpu::Buffer,
    snow: wgpu::RenderPipeline,
    rain: wgpu::RenderPipeline,
    splash: wgpu::RenderPipeline,
    seasonal: wgpu::RenderPipeline,
}

impl WeatherParticles {
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
    ) -> Self {
        let mut state = 9981_u32;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32
        };
        let seeds: Vec<Seed> = (0..SNOW_COUNT)
            .map(|i| {
                let z = if i < 135 {
                    0.52 + random() * 1.04
                } else {
                    1.56 + 15.0 * random().powf(1.5)
                };
                Seed {
                    position_phase: [random(), random(), z, random() * std::f32::consts::TAU],
                    speed_shine: [random(), random()],
                }
            })
            .collect();
        let seeds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("weather seeds"),
            contents: bytemuck::cast_slice(&seeds),
            usage: wgpu::BufferUsages::VERTEX,
        });
        // Match the source rain stream. The spray uses the same generator
        // after all 4050 drops, with a gap around the phone on the railing.
        let mut rain_state = 9981_u64;
        let mut rain_sample = || {
            rain_state = rain_state * 16807 % 2147483647;
            rain_state as f64 / 2147483647.0
        };
        let drops: Vec<Seed> = (0..RAIN_COUNT)
            .map(|i| {
                let z = if i < 72 {
                    0.83 + rain_sample() * 0.74
                } else {
                    1.51 + rain_sample().powf(1.45) * 14.0
                };
                Seed {
                    position_phase: [rain_sample() as f32, rain_sample() as f32, z as f32, 0.0],
                    speed_shine: [rain_sample() as f32, rain_sample() as f32],
                }
            })
            .collect();
        let rain_seeds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rain seeds"),
            contents: bytemuck::cast_slice(&drops),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut splashes = Vec::new();
        for _ in 0..64 {
            let x = rain_sample() * 2.7 - 1.35;
            let z = -5.287 + (rain_sample() - 0.5) * 0.192;
            if (x - 0.255).abs() < 0.105 {
                continue;
            }
            let start = rain_sample();
            for offset in [-2.0, 2.0] {
                splashes.push(Seed {
                    position_phase: [x as f32, z as f32, (start + offset) as f32, 0.0],
                    speed_shine: [0.0; 2],
                });
            }
        }
        let splash_seeds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("railing splash seeds"),
            contents: bytemuck::cast_slice(&splashes),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut season_state = 54313_u32;
        let mut random = || {
            season_state = season_state
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            season_state as f32 / 4_294_967_296.0
        };
        let season_seeds: Vec<Seed> = (0..SEASON_COUNT)
            .map(|_| Seed {
                position_phase: [
                    random(),
                    random(),
                    1.36 + random().powf(1.55) * 7.1,
                    random() * std::f32::consts::TAU,
                ],
                speed_shine: [random(), random()],
            })
            .collect();
        let season_seeds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("seasonal particle seeds"),
            contents: bytemuck::cast_slice(&season_seeds),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("weather particles"),
            source: wgpu::ShaderSource::Wgsl(include_str!("particles.wgsl").into()),
        });
        let snow = pipeline(device, layout, &shader, format, true);
        let rain = pipeline(device, layout, &shader, format, false);
        let splash = splash_pipeline(device, layout, &shader, format);
        let seasonal = seasonal_pipeline(device, layout, &shader, format);
        Self {
            seeds,
            rain_seeds,
            splash_seeds,
            splash_count: splashes.len() as u32,
            season_seeds,
            snow,
            rain,
            splash,
            seasonal,
        }
    }

    pub fn render<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        camera_bind: &'a wgpu::BindGroup,
        snow: f32,
        rain: f32,
    ) {
        pass.set_bind_group(0, camera_bind, &[0]);
        pass.set_pipeline(&self.seasonal);
        pass.set_vertex_buffer(0, self.season_seeds.slice(..));
        pass.draw(0..6, 0..SEASON_COUNT);
        pass.set_vertex_buffer(0, self.seeds.slice(..));
        if snow > 0.001 {
            pass.set_pipeline(&self.snow);
            pass.draw(0..6, 0..SNOW_COUNT);
        }
        if rain > 0.001 {
            pass.set_pipeline(&self.rain);
            pass.set_vertex_buffer(0, self.rain_seeds.slice(..));
            pass.draw(0..6, 0..RAIN_COUNT);
            pass.set_pipeline(&self.splash);
            pass.set_vertex_buffer(0, self.splash_seeds.slice(..));
            pass.draw(0..6, 0..self.splash_count);
        }
    }
}

fn seasonal_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("seasonal petals leaves and fireflies"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("season_vertex"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: size_of::<Seed>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("season_fragment"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

fn splash_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("railing rain splashes"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("splash_vertex"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: size_of::<Seed>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("splash_fragment"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    snow: bool,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if snow { "falling snow" } else { "falling rain" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(if snow { "snow_vertex" } else { "rain_vertex" }),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: size_of::<Seed>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if snow {
                "snow_fragment"
            } else {
                "rain_fragment"
            }),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}
