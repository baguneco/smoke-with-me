use crate::model::Asset;
use bytemuck::Zeroable;
use std::mem::size_of;
use wgpu::util::DeviceExt;

const MAX_GLOWS: usize = 24;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Glow {
    position_radius: [f32; 4],
    color_intensity: [f32; 4],
}

pub struct LightEffects {
    glow_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    glow_pipeline: wgpu::RenderPipeline,
    glow_count: u32,
}

impl LightEffects {
    pub fn new(device: &wgpu::Device, camera: &wgpu::Buffer, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("depth-aware glow camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("depth-aware glow camera bind group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("street and vehicle light halos"),
            source: wgpu::ShaderSource::Wgsl(include_str!("lighting.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("light halo pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let glow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("depth-tested additive light halos"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<Glow>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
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
        });
        let initial = vec![Glow::zeroed(); MAX_GLOWS];
        let glow_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("animated street glow instances"),
            contents: bytemuck::cast_slice(&initial),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            glow_buffer,
            bind_group,
            glow_pipeline,
            glow_count: 0,
        }
    }

    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        asset: &Asset,
        tip: Option<glam::Vec3>,
        ember: f32,
    ) {
        let mut glows = vec![
            Glow {
                position_radius: [-5.358, 0.53, -12.153, 1.42],
                color_intensity: [1.0, 0.68, 0.36, 0.55],
            },
            Glow {
                position_radius: [3.042, 0.53, -12.153, 1.42],
                color_intensity: [1.0, 0.68, 0.36, 0.55],
            },
            Glow {
                position_radius: [8.342, 0.53, -12.153, 1.42],
                color_intensity: [1.0, 0.68, 0.36, 0.55],
            },
            Glow {
                position_radius: [5.94, 0.1, -12.14, 1.74],
                color_intensity: [1.0, 0.32, 0.12, 0.44],
            },
        ];
        if let Some(train) = asset
            .nodes
            .iter()
            .find(|node| node.source_name == "海岸通 · 普通" && node.visible)
        {
            let p = train
                .world
                .transform_point3(glam::Vec3::new(2.72, -0.796, 0.69));
            glows.push(Glow {
                position_radius: [p.x, p.y, p.z, 1.89],
                color_intensity: [1.0, 0.73, 0.4, 0.67],
            });
        }
        let car_specs = [
            (1.0, 1.53),
            (1.0, 1.69),
            (1.0, 1.86),
            (1.0, 1.53),
            (-1.0, 1.86),
            (-1.0, 1.53),
            (-1.0, 1.69),
            (-1.0, 1.53),
        ];
        for (car_index, node) in asset
            .nodes
            .iter()
            .filter(|n| matches!(n.source_name.as_str(), "轿车" | "面包车" | "小货车"))
            .enumerate()
        {
            if car_index >= car_specs.len() {
                break;
            }
            if !node.visible {
                continue;
            }
            let (direction, length) = car_specs[car_index];
            let half = length * 0.5;
            for (x, y, z, radius, color, intensity) in [
                (
                    direction * half,
                    0.276,
                    0.337,
                    0.86,
                    [1.0, 0.76, 0.46],
                    0.56,
                ),
                (
                    -direction * half,
                    0.283,
                    0.328,
                    0.46,
                    [1.0, 0.16, 0.09],
                    0.33,
                ),
            ] {
                let p = node.world.transform_point3(glam::Vec3::new(x, y, z));
                glows.push(Glow {
                    position_radius: [p.x, p.y, p.z, radius],
                    color_intensity: [color[0], color[1], color[2], intensity],
                });
            }
        }
        if let Some(ambulance) = asset
            .nodes
            .iter()
            .find(|node| node.source_name == "救护车" && node.visible)
        {
            let p = ambulance
                .world
                .transform_point3(glam::Vec3::new(-1.03, 0.265, 0.345));
            glows.push(Glow {
                position_radius: [p.x, p.y, p.z, 1.16],
                color_intensity: [1.0, 0.89, 0.62, 0.69],
            });
        }
        if let Some(tip) = tip {
            glows.push(Glow {
                position_radius: [tip.x, tip.y, tip.z, 0.056 + 0.025 * ember],
                color_intensity: [1.0, 0.314, 0.055, 0.31 + 0.28 * ember],
            });
        }
        glows.truncate(MAX_GLOWS);
        self.glow_count = glows.len() as u32;
        if !glows.is_empty() {
            queue.write_buffer(&self.glow_buffer, 0, bytemuck::cast_slice(&glows));
        }
    }

    pub fn render<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if self.glow_count == 0 {
            return;
        }
        pass.set_pipeline(&self.glow_pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.glow_buffer.slice(..));
        pass.draw(0..6, 0..self.glow_count);
    }
}
