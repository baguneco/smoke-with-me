use crate::logic::Logic;
use bytemuck::Zeroable;
use glam::{Mat4, Vec3};
use std::mem::size_of;
use wgpu::util::DeviceExt;

pub const MOUTH: Vec3 = Vec3::new(0.003, -0.101, 0.15);
const CAPACITY: usize = 52;
const SMOKE_CAPACITY: usize = 360;
const STEP: f32 = 1.0 / 32.0;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Wisp {
    origin_birth: [f32; 4],
    velocity_life: [f32; 4],
    appearance: [f32; 4],
}

/// A small world-space ring buffer: a moving head does not drag old breath.
pub struct BreathParticles {
    buffer: wgpu::Buffer,
    smoke_buffer: wgpu::Buffer,
    ash_buffer: wgpu::Buffer,
    ash: crate::ash::Ash,
    ash_visible: bool,
    bind: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    cursor: usize,
    smoke_cursor: usize,
    last_time: f32,
    accumulator: f32,
    smoke_accumulator: f32,
    last_ring_age: Option<f32>,
    owner: usize,
    random: u32,
    enabled: bool,
    smoke_enabled: bool,
}

impl BreathParticles {
    pub fn new(device: &wgpu::Device, camera: &wgpu::Buffer, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("breath camera"),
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
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("breath camera bind group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("breath pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cold breath"),
            source: wgpu::ShaderSource::Wgsl(include_str!("breath.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("depth-tested cold breath"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<Wisp>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cold breath wisps"),
            contents: bytemuck::cast_slice(&vec![Wisp::zeroed(); CAPACITY]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let smoke_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cigarette smoke wisps"),
            contents: bytemuck::cast_slice(&vec![Wisp::zeroed(); SMOKE_CAPACITY]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let ash_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("falling ash"),
            contents: bytemuck::cast_slice(&[Wisp::zeroed(); 3]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            buffer,
            smoke_buffer,
            ash_buffer,
            ash: crate::ash::Ash::default(),
            ash_visible: false,
            bind,
            pipeline,
            cursor: 0,
            smoke_cursor: 0,
            last_time: 0.0,
            accumulator: 0.0,
            smoke_accumulator: 0.0,
            last_ring_age: None,
            owner: usize::MAX,
            random: 461,
            enabled: false,
            smoke_enabled: false,
        }
    }

    pub fn update(&mut self, queue: &wgpu::Queue, logic: &Logic, head: Mat4, tip: Option<Vec3>) {
        if self.owner != logic.character {
            self.owner = logic.character;
            self.ash = crate::ash::Ash::default();
            self.cursor = 0;
            self.smoke_cursor = 0;
            self.accumulator = 0.0;
            self.smoke_accumulator = 0.0;
            self.last_ring_age = None;
            let empty = vec![Wisp::zeroed(); CAPACITY];
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&empty));
            let empty = vec![Wisp::zeroed(); SMOKE_CAPACITY];
            queue.write_buffer(&self.smoke_buffer, 0, bytemuck::cast_slice(&empty));
        }
        let dt = (logic.time - self.last_time).clamp(0.0, 0.077);
        self.last_time = logic.time;
        self.update_smoke(queue, logic, dt, tip, head);
        let pieces = self.ash.update(logic.habits.ash(), tip);
        let visible = pieces.iter().any(|p| p.radius > 0.0);
        if visible || self.ash_visible {
            let instances: [Wisp; 3] = std::array::from_fn(|i| {
                let piece = pieces[i];
                Wisp {
                    origin_birth: piece.position.extend(0.0).to_array(),
                    velocity_life: [0.0; 4],
                    appearance: [
                        if piece.radius > 0.0 { 1.0 } else { 0.0 },
                        piece.angle,
                        piece.radius,
                        2.0 + i as f32,
                    ],
                }
            });
            queue.write_buffer(&self.ash_buffer, 0, bytemuck::cast_slice(&instances));
        }
        self.ash_visible = visible;
        let cold = logic.frost.max(if logic.season == 3 { 0.56 } else { 0.0 });
        if logic.outfit() != 1 || cold < 0.01 {
            if self.enabled {
                let empty = vec![Wisp::zeroed(); CAPACITY];
                queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&empty));
                self.cursor = 0;
            }
            self.enabled = false;
            self.accumulator = 0.0;
            return;
        }
        self.enabled = true;
        let mouth = head.transform_point3(MOUTH);
        let forward = head.transform_vector3(Vec3::Z).normalize_or_zero();
        let aim = Vec3::new(forward.x, -0.15, forward.z).normalize_or_zero();
        let tempo = [1.52, 1.72, 1.44, 1.6, 1.26, 1.41][logic.character];
        let phase = [1.1, 2.76, 0.15, 4.5, 3.3, 0.0][logic.character];
        self.accumulator += dt;
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            let birth = logic.time - self.accumulator;
            let cycle = birth * tempo + phase;
            let angle = (cycle - std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU);
            let flow = smooth_range(0.025, 0.59, angle) * (1.0 - smooth_range(0.74, 2.52, angle));
            if flow < 0.015 {
                continue;
            }
            let seed = self.next_random();
            let side = self.next_random() - 0.5;
            let lift = self.next_random() - 0.5;
            let life = 1.12 + 0.33 * self.next_random();
            let velocity = aim * (0.22 + 0.125 * flow + 0.067 * self.next_random())
                + Vec3::new(side * 0.12 - 0.028, lift * 0.071, 0.0);
            let wisp = Wisp {
                origin_birth: [mouth.x, mouth.y, mouth.z, birth],
                velocity_life: [velocity.x, velocity.y, velocity.z, life],
                appearance: [
                    cold * flow * (0.22 + 0.10 * seed),
                    seed,
                    0.81 + 0.35 * lift.abs(),
                    0.0,
                ],
            };
            queue.write_buffer(
                &self.buffer,
                (self.cursor * size_of::<Wisp>()) as u64,
                bytemuck::bytes_of(&wisp),
            );
            self.cursor = (self.cursor + 1) % CAPACITY;
        }
    }

    fn update_smoke(
        &mut self,
        queue: &wgpu::Queue,
        logic: &Logic,
        dt: f32,
        tip: Option<Vec3>,
        head: Mat4,
    ) {
        let Some(tip) = tip else {
            self.smoke_enabled = false;
            self.smoke_accumulator = 0.0;
            self.last_ring_age = None;
            return;
        };
        if !self.smoke_enabled {
            let empty = vec![Wisp::zeroed(); SMOKE_CAPACITY];
            queue.write_buffer(&self.smoke_buffer, 0, bytemuck::cast_slice(&empty));
            self.smoke_cursor = 0;
        }
        self.smoke_enabled = true;
        self.smoke_accumulator += dt;
        while self.smoke_accumulator >= 0.033 {
            self.smoke_accumulator -= 0.033;
            let birth = logic.time - self.smoke_accumulator;
            if logic.character != 2 && logic.cigarette_tip_visible() {
                let seed = self.next_random();
                let wisp = Wisp {
                    origin_birth: [tip.x, tip.y, tip.z, birth],
                    velocity_life: [0.036, 0.132, -0.012, 1.64],
                    appearance: [0.145, seed, 0.012, 1.0],
                };
                self.push_smoke(queue, wisp);
            }
            let exhale = logic.smoking_exhale();
            if exhale > 0.01 {
                let forward = head
                    .transform_vector3(Vec3::new(-0.21, 0.07, 1.0))
                    .normalize_or_zero();
                let mouth = head.transform_point3(MOUTH);
                let velocity = forward * 0.42;
                let seed = self.next_random();
                self.push_smoke(
                    queue,
                    Wisp {
                        origin_birth: [mouth.x, mouth.y, mouth.z, birth],
                        velocity_life: [velocity.x, velocity.y, velocity.z, 1.73],
                        appearance: [0.15 * exhale, seed, 0.038, 1.0],
                    },
                );
            }
        }
        if let Some((age, weight)) = logic.habits.rings() {
            let previous = self.last_ring_age.unwrap_or(0.0);
            if weight > 0.35 {
                for event in [2.68, 3.36] {
                    if previous < event && age >= event {
                        let forward = head
                            .transform_vector3(Vec3::new(0.58, 0.04, 1.0))
                            .normalize_or_zero();
                        let side = Vec3::Y.cross(forward).normalize_or_zero();
                        let mouth = head.transform_point3(MOUTH);
                        for n in 0..32 {
                            let angle = n as f32 * std::f32::consts::TAU / 32.0;
                            let out = side * angle.cos() + Vec3::Y * angle.sin();
                            let start = mouth + forward * 0.023 + out * 0.016;
                            let velocity =
                                forward * (0.49 + 0.012 * (3.0 * angle).sin()) + out * 0.155;
                            let seed = self.next_random();
                            self.push_smoke(
                                queue,
                                Wisp {
                                    origin_birth: start.extend(logic.time).to_array(),
                                    velocity_life: velocity.extend(1.75).to_array(),
                                    appearance: [0.54, seed, 0.014, 1.0],
                                },
                            );
                        }
                    }
                }
            }
            self.last_ring_age = Some(age);
        } else {
            self.last_ring_age = None;
        }
    }

    fn push_smoke(&mut self, queue: &wgpu::Queue, wisp: Wisp) {
        queue.write_buffer(
            &self.smoke_buffer,
            (self.smoke_cursor * size_of::<Wisp>()) as u64,
            bytemuck::bytes_of(&wisp),
        );
        self.smoke_cursor = (self.smoke_cursor + 1) % SMOKE_CAPACITY;
    }

    fn next_random(&mut self) -> f32 {
        self.random = self
            .random
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.random as f32 / u32::MAX as f32
    }

    pub fn render<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if !self.enabled && !self.smoke_enabled && !self.ash_visible {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        if self.ash_visible {
            pass.set_vertex_buffer(0, self.ash_buffer.slice(..));
            pass.draw(0..24, 0..3);
        }
        if self.enabled {
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            pass.draw(0..6, 0..CAPACITY as u32);
        }
        if self.smoke_enabled {
            pass.set_vertex_buffer(0, self.smoke_buffer.slice(..));
            pass.draw(0..6, 0..SMOKE_CAPACITY as u32);
        }
    }
}

fn smooth_range(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
