use crate::{
    breath::BreathParticles,
    lighting::LightEffects,
    logic::{Logic, Pick},
    model::{Asset, SceneRole, Transform, Vertex},
    particles::WeatherParticles,
    phone,
    picking::Picking,
    street::Street,
    traffic::Traffic,
};
use anyhow::{Context, Result};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::{mem::size_of, path::Path, sync::Arc};
use wgpu::util::DeviceExt;
use winit::window::Window;

const MAX_DRAWS: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    viewport: [f32; 4],
    state: [f32; 4],
    position: [f32; 4],
    environment: [f32; 4],
    scene: [f32; 4],
    climate: [f32; 4],
    walker: [f32; 4],
    styles: [f32; 4],
    seasons: [f32; 4],
    levels: [[f32; 4]; 256],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ObjectUniform {
    model: [[f32; 4]; 4],
    joints: [[[f32; 4]; 4]; 32],
    color: [f32; 4],
}

struct GpuTexture {
    _texture: wgpu::Texture,
    _view: wgpu::TextureView,
    bind: wgpu::BindGroup,
}
struct FrameTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}
struct DepthTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}
struct GpuPrimitive {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    count: u32,
}
struct Loaded {
    asset: Asset,
    primitives: Vec<GpuPrimitive>,
    textures: Vec<GpuTexture>,
    hands: Option<crate::hands::Hands>,
}
struct Draw {
    asset: usize,
    primitive: usize,
    offset: u32,
    transparent: bool,
    view_depth: f32,
    render_order: i32,
    casts_shadow: bool,
}

pub struct Renderer {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    scene: SceneRenderer,
}

struct ActorFrame {
    actor_placement: Mat4,
    gaze_index: [i32; 2],
    cigarette: Option<Mat4>,
    held_phone: Option<(Vec3, Quat)>,
    pack: Option<PackFrame>,
}

#[derive(Clone, Copy)]
struct PackFrame {
    position: Vec3,
    rotation: Quat,
    scale: f32,
    lid_pitch: f32,
    grip: f32,
}

struct SceneRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: DepthTarget,
    shadow_depth: wgpu::TextureView,
    shadow_bind: wgpu::BindGroup,
    scene_target: FrameTarget,
    camera_buffer: wgpu::Buffer,
    object_buffer: wgpu::Buffer,
    object_bytes: Vec<u8>,
    object_bind: wgpu::BindGroup,
    stride: u64,
    opaque: wgpu::RenderPipeline,
    blended: wgpu::RenderPipeline,
    additive: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,
    post_bind: wgpu::BindGroup,
    white: GpuTexture,
    expression: GpuTexture,
    last_expression: Option<(usize, crate::habits::Expression)>,
    scene: Loaded,
    cigarette: Loaded,
    vape: Loaded,
    characters: Vec<Loaded>,
    outfits: Vec<[Option<Loaded>; 3]>,
    asset_root: std::path::PathBuf,
    texture_layout: wgpu::BindGroupLayout,
    particles: WeatherParticles,
    breath: BreathParticles,
    lighting: LightEffects,
    traffic: Traffic,
    street: Street,
    phone_node: usize,
    pack_node: usize,
    pack_lid_node: usize,
    display_node: usize,
    display_image: usize,
    notification: bool,
    phone_texture: GpuTexture,
    phone_pipeline: wgpu::RenderPipeline,
    phone_screen: Option<phone::Screen>,
    picking: Option<Picking>,
}

impl Renderer {
    pub async fn new(window: Arc<Window>, root: &Path) -> Result<Self> {
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone())?;
        let size = window.inner_size();
        let scene = SceneRenderer::new(
            root,
            instance,
            Some(&surface),
            size.width.max(1),
            size.height.max(1),
        )
        .await?;
        Ok(Self {
            window,
            surface,
            scene,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.scene.resize(width, height);
        self.surface
            .configure(&self.scene.device, &self.scene.config);
    }

    pub fn pick(&self, cursor: [f32; 2]) -> Pick {
        let Some(frame) = &self.scene.picking else {
            return Pick::Background;
        };
        let Some(outfit) = &self.scene.outfits[frame.selected][frame.outfit] else {
            return Pick::Background;
        };
        frame.pick(cursor, &outfit.asset)
    }

    pub fn render(&mut self, logic: &Logic) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface
                    .configure(&self.scene.device, &self.scene.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let view = frame.texture.create_view(&Default::default());
        self.scene.render_to(logic, &view)?;
        frame.present();
        Ok(())
    }
}

impl SceneRenderer {
    async fn new(
        root: &Path,
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .context("no compatible Vulkan/graphics adapter")?;
        eprintln!(
            "GPU: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Smoke with Me"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::Performance,
                    ..Default::default()
                },
                None,
            )
            .await?;
        let limit = device.limits().max_texture_dimension_2d;
        anyhow::ensure!(
            width > 0 && height > 0 && width <= limit && height <= limit,
            "invalid output {width}x{height}, GPU limit is {limit}"
        );
        let (format, alpha_mode) = if let Some(surface) = surface {
            let capabilities = surface.get_capabilities(&adapter);
            let format = capabilities
                .formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .unwrap_or(capabilities.formats[0]);
            (format, capabilities.alpha_modes[0])
        } else {
            (
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::CompositeAlphaMode::Opaque,
            )
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        if let Some(surface) = surface {
            surface.configure(&device, &config);
        }
        let (render_width, render_height) = render_size(config.width, config.height);
        let scene_target = frame_target(&device, format, render_width, render_height);
        let depth = depth_target(&device, render_width, render_height);
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera and object"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("base color texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow comparison"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Depth,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadow_depth = shadow_texture(&device);
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow PCF sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow map bind group"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_depth),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let stride = (size_of::<ObjectUniform>() as u64 + 255) & !255;
        let object_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("per draw transforms and bones"),
            size: stride * MAX_DRAWS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let object_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera and objects"),
            layout: &camera_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &object_buffer,
                        offset: 0,
                        size: std::num::NonZeroU64::new(size_of::<ObjectUniform>() as u64),
                    }),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("low-poly scene"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene pipeline"),
            bind_group_layouts: &[&camera_layout, &texture_layout, &shadow_layout],
            push_constant_ranges: &[],
        });
        let opaque = pipeline(&device, &layout, &shader, format, None);
        let blended = pipeline(
            &device,
            &layout,
            &shader,
            format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let additive = pipeline(
            &device,
            &layout,
            &shader,
            format,
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            }),
        );
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("directional shadow caster"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let shadow_layout_pipeline =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow pipeline layout"),
                bind_group_layouts: &[&camera_layout],
                push_constant_ranges: &[],
            });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("directional shadow map"),
            layout: Some(&shadow_layout_pipeline),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vertex_main"),
                buffers: &[vertex_layout()],
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 4,
                    slope_scale: 3.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene postprocess"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("postprocess input"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("postprocess pipeline layout"),
            bind_group_layouts: &[&post_layout],
            push_constant_ranges: &[],
        });
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glow, vignette and exposure"),
            layout: Some(&post_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vertex_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fragment_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let phone_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("phone display"),
            source: wgpu::ShaderSource::Wgsl(include_str!("phone.wgsl").into()),
        });
        let phone_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("phone display"),
                bind_group_layouts: &[&texture_layout],
                push_constant_ranges: &[],
            });
        let phone_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("phone display"),
            layout: Some(&phone_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &phone_shader,
                entry_point: Some("vertex_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &phone_shader,
                entry_point: Some("fragment_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let phone_texture = gpu_texture(
            &device,
            &queue,
            &texture_layout,
            phone::WIDTH,
            phone::HEIGHT,
            &vec![0; (phone::WIDTH * phone::HEIGHT * 4) as usize],
        );
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("postprocess linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let post_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("postprocess input bind group"),
            layout: &post_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&scene_target.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&post_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: camera_buffer.as_entire_binding(),
                },
            ],
        });
        let white = gpu_texture(
            &device,
            &queue,
            &texture_layout,
            1,
            1,
            &[255, 255, 255, 255],
        );
        let expression = gpu_texture(&device, &queue, &texture_layout, 64, 64, &[0; 64 * 64 * 4]);
        let particles = WeatherParticles::new(&device, &layout, format);
        let breath = BreathParticles::new(&device, &camera_buffer, format);
        let lighting = LightEffects::new(&device, &camera_buffer, format);
        let asset_root = root.join("export/glb");
        let scene = Loaded::load(
            &device,
            &queue,
            &texture_layout,
            &asset_root.join("scene.glb"),
            false,
        )?;
        let street = Street::new(&scene.asset)?;
        let cigarette = Loaded::load(
            &device,
            &queue,
            &texture_layout,
            &asset_root.join("cigarette.glb"),
            false,
        )?;
        let vape = Loaded::load(
            &device,
            &queue,
            &texture_layout,
            &asset_root.join("vape.glb"),
            false,
        )?;
        let mut characters = Vec::new();
        for i in 0..6 {
            characters.push(Loaded::load(
                &device,
                &queue,
                &texture_layout,
                &asset_root.join(format!("character-{i}.glb")),
                true,
            )?);
        }
        eprintln!(
            "Loaded {} environment primitives and six skinned characters",
            scene.primitives.len()
        );
        let (phone_node, display_node, display_image) =
            crate::assets::phone(&scene.asset).context("incompatible phone in scene.glb")?;
        let (pack_node, pack_lid_node) =
            crate::assets::pack(&scene.asset).context("incompatible pack in scene.glb")?;
        let outfits = (0..6).map(|_| std::array::from_fn(|_| None)).collect();
        Ok(Self {
            device,
            queue,
            config,
            depth,
            shadow_depth,
            shadow_bind,
            scene_target,
            camera_buffer,
            object_buffer,
            object_bytes: vec![0; (stride * MAX_DRAWS as u64) as usize],
            object_bind,
            stride,
            opaque,
            blended,
            additive,
            shadow_pipeline,
            phone_node,
            pack_node,
            pack_lid_node,
            display_node,
            display_image,
            notification: false,
            phone_pipeline,
            phone_texture,
            phone_screen: None,
            picking: None,
            post_pipeline,
            post_bind,
            white,
            expression,
            last_expression: None,
            scene,
            cigarette,
            vape,
            characters,
            outfits,
            asset_root,
            texture_layout,
            particles,
            breath,
            lighting,
            traffic: Traffic::default(),
            street,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        let (render_width, render_height) = render_size(width, height);
        self.scene_target = frame_target(
            &self.device,
            self.config.format,
            render_width,
            render_height,
        );
        self.depth = depth_target(&self.device, render_width, render_height);
        self.post_bind = post_bind(
            &self.device,
            &self.post_pipeline.get_bind_group_layout(0),
            &self.scene_target.view,
            &self.camera_buffer,
        );
    }

    fn pose_actor(&mut self, logic: &Logic, aspect: f32, view_proj: Mat4) -> ActorFrame {
        let selected = logic.character;
        let actor = &mut self.characters[selected].asset;
        let idle = actor.clip("Idle");
        if logic.greeting() {
            let hello = actor.clip("Hello");
            let elapsed = logic.time - (logic.hello_until - 3.0);
            actor.animate(idle, logic.time);
            let idle_pose: Vec<Transform> = actor.nodes.iter().map(|node| node.local).collect();
            actor.animate(hello, elapsed);
            let hello_pose: Vec<Transform> = actor.nodes.iter().map(|node| node.local).collect();
            let fade_in = smooth((elapsed / 0.18).clamp(0.0, 1.0));
            let fade_out = smooth(((3.0 - elapsed) / 0.42).clamp(0.0, 1.0));
            let weight = fade_in.min(fade_out);
            for ((node, idle), hello) in actor.nodes.iter_mut().zip(idle_pose).zip(hello_pose) {
                node.local = Transform {
                    translation: idle.translation.lerp(hello.translation, weight),
                    rotation: idle.rotation.slerp(hello.rotation, weight),
                    scale: idle.scale.lerp(hello.scale, weight),
                };
            }
            actor.update_world();
        } else {
            actor.animate(idle, logic.time);
        }
        // The GLB is exported from the model editor at the origin. The
        // wallpaper places the active actor at the balcony rail each frame.
        let actor_x = actor_rest_x(aspect);
        let turn = logic.smoking_age().map(smoking_turn).unwrap_or(0.0);
        let actor_z = -4.979 + 0.076 * turn;
        let facing = (0.02 - actor_x).atan2(-3.956 - actor_z) - 0.109
            + (std::f32::consts::FRAC_PI_4 + 0.109) * turn;
        let actor_placement = Mat4::from_rotation_translation(
            Quat::from_rotation_y(facing),
            Vec3::new(actor_x, 0.0, actor_z),
        );
        let mut gaze = [0.0; 2];
        if let Some(head) = actor.nodes.iter().find(|node| node.name == "head") {
            let face = (view_proj * actor_placement * head.world).project_point3(Vec3::ZERO);
            let focus = logic.cursor_focus() * (1.0 - turn);
            gaze = [
                ((logic.cursor[0] - face.x) * 1.44).clamp(-1.0, 1.0) * focus,
                ((logic.cursor[1] - face.y) * 1.39).clamp(-1.0, 1.0) * focus,
            ];
        }
        apply_balcony_pose(actor, logic, turn, gaze);
        apply_balcony_rest_pose(actor, actor_placement, selected);
        apply_habit_hands(actor, logic);
        let (pack, pack_cigarette) = if selected != 2 {
            logic
                .smoking_phase()
                .and_then(|phase| pack_in_hands(actor, actor_placement, phase, logic.time))
                .map_or((None, None), |(frame, cigarette)| (Some(frame), cigarette))
        } else {
            (None, None)
        };
        if selected == 2 && logic.smoking_age().is_none() {
            let ring = logic.habits.ring_lift();
            apply_inhale_pose(actor, ring, smooth_range(0.0, 0.32, ring));
        }
        let held_phone = phone_in_hand(
            actor,
            actor_placement,
            logic.phone_progress,
            logic.time,
            selected,
        );
        if let Some(age) = logic.smoking_age() {
            apply_smoking_pose(actor, age);
        }
        let head_world = actor
            .nodes
            .iter()
            .find(|node| node.name == "head")
            .map(|head| actor_placement * head.world);
        let glance = logic.idle_glance();
        let gaze_index = [
            ((gaze[0] + glance[0]).clamp(-1.0, 1.0) * 2.0).round() as i32,
            (-(gaze[1] + glance[1]).clamp(-1.0, 1.0)).round() as i32,
        ];
        let smoke_size = if let Some(phase) = logic.smoking_phase() {
            if selected == 2 {
                1.0
            } else if selected == 0 || selected == 4 {
                smooth_range(-0.99, -0.82, phase) * (1.0 - smooth_range(11.27, 11.58, phase))
            } else {
                (1.0 - smooth_range(-2.25, -1.98, phase) + smooth_range(-0.99, -0.82, phase))
                    .clamp(0.0, 1.0)
            }
        } else if selected != 0 && selected != 4 {
            1.0
        } else {
            0.0
        };
        let mut cigarette = None;
        if smoke_size > 0.001 && logic.phone_progress < 0.08 {
            if let Some(wrist) = actor.nodes.iter().position(|node| node.name == "wrist1") {
                let hand = actor_placement * actor.nodes[wrist].world;
                let contact = hand.transform_point3(Vec3::new(-0.019, -0.066, 0.041));
                let mut axis =
                    Vec3::new(0.81, 0.54 + 0.041 * (logic.time * 1.2).sin(), 0.31).normalize();
                if let (Some(age), Some(head)) = (logic.smoking_age(), head_world) {
                    let lift = smoking_lift(age);
                    let reach =
                        smooth_range(0.0, 0.66, age) * (1.0 - smooth_range(10.75, 11.95, age));
                    if let Some(body) = actor.nodes.iter().position(|node| node.name == "body") {
                        let prep_axis = (actor_placement * actor.nodes[body].world)
                            .transform_vector3(Vec3::new(0.31, 0.34, 0.89))
                            .normalize_or_zero();
                        axis = axis.lerp(prep_axis, reach).normalize();
                    }
                    let toward_mouth = head
                        .transform_vector3(Vec3::new(0.21, -0.18, 1.0))
                        .normalize_or_zero();
                    axis = axis.lerp(toward_mouth, lift).normalize();
                }
                axis = logic.habits.cigarette_axis(axis);
                if selected == 2 && logic.smoking_age().is_none() {
                    if let Some(head) = head_world {
                        axis = axis
                            .lerp(
                                head.transform_vector3(Vec3::new(0.21, -0.18, 1.0))
                                    .normalize_or_zero(),
                                logic.habits.ring_lift(),
                            )
                            .normalize_or_zero();
                    }
                }
                let mut filter = contact - axis * 0.033;
                if let (Some(age), Some(head)) = (logic.smoking_age(), head_world) {
                    filter = filter.lerp(
                        head.transform_point3(crate::breath::MOUTH),
                        smooth_range(0.93, 1.0, smoking_lift(age)),
                    );
                } else if selected == 2 {
                    if let Some(head) = head_world {
                        filter = filter.lerp(
                            head.transform_point3(crate::breath::MOUTH),
                            smooth_range(0.93, 1.0, logic.habits.ring_lift()),
                        );
                    }
                }
                let placement =
                    Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, axis), filter);
                cigarette = Some(
                    pack_cigarette.unwrap_or(placement) * Mat4::from_scale(Vec3::splat(smoke_size)),
                );
            }
        }
        if let Some(head) = head_world {
            let tip = cigarette.map(|placement| placement.transform_point3(Vec3::Z * 0.104));
            self.breath.update(&self.queue, logic, head, tip);
        }
        ActorFrame {
            actor_placement,
            gaze_index,
            cigarette,
            held_phone,
            pack,
        }
    }

    fn render_to(&mut self, logic: &Logic, output: &wgpu::TextureView) -> Result<()> {
        // Rust drives every channel of Street_42s. Reset the authored local
        // transforms before the controllers run, then propagate them once.
        for node in &mut self.scene.asset.nodes {
            node.local = node.base;
        }
        let aspect = self.config.width as f32 / self.config.height as f32;
        let traffic = self.traffic.advance(
            logic.time,
            aspect,
            logic.dark,
            logic.rain(),
            logic.late,
            logic.sleeping(),
        );
        let mut car_index = 0;
        for node in &mut self.scene.asset.nodes {
            if matches!(node.role, crate::model::SceneRole::PhoneShade) {
                node.visible = logic.phone_progress < 0.48;
                node.tint = Some([
                    1.0,
                    1.0,
                    1.0,
                    0.943 * (1.0 - smooth_range(0.25, 0.46, logic.phone_progress)),
                ]);
            } else if matches!(node.source_name.as_str(), "轿车" | "面包车" | "小货车") {
                if car_index < traffic.cars.len() {
                    node.visible = traffic.car_visible[car_index];
                    node.local.translation.x = traffic.cars[car_index];
                    car_index += 1;
                }
            } else if node.source_name == "海岸通 · 普通" {
                node.visible = traffic.train_visible;
                node.local.translation.x = traffic.train_x;
            } else if (node.base.translation.z + 12.059).abs() < 0.001
                && (node.base.translation.y - 0.292).abs() < 0.001
                && (2.245..=2.565).contains(&node.base.translation.x)
            {
                let signal_index = ((node.base.translation.x - 2.245) / 0.16).round() as usize;
                node.visible = signal_index == traffic.signal;
            } else if node.source_name == "救护车" {
                node.visible = traffic.ambulance_visible;
                node.local.translation.x = traffic.ambulance_x;
            }
        }
        anyhow::ensure!(
            car_index == 8,
            "expected eight exported traffic car nodes, found {car_index}"
        );
        let selected = logic.character;
        let outfit = logic.outfit();
        let (camera_pos, view, projection) = camera_matrices(logic, aspect);
        let walker = self.street.update_windows(logic, projection * view);
        self.street
            .update_lights(&mut self.scene.asset, logic, &traffic);
        self.street
            .update_chime(&mut self.scene.asset, logic, projection, camera_yaw(aspect));
        for node in &mut self.scene.asset.nodes {
            if matches!(node.role, SceneRole::Sky) {
                node.local.translation = camera_pos;
            }
        }
        let notice = logic.habits.notification();
        self.scene.asset.nodes[self.display_node].tint = notice.map(|k| [k, k, k, 1.0]);
        if self.notification != notice.is_some() {
            let image = &self.scene.asset.images[self.display_image];
            let texture = &self.scene.textures[self.display_image]._texture;
            let pixels = if notice.is_some() {
                phone::notification(&image.rgba)
            } else {
                image.rgba.clone()
            };
            self.queue.write_texture(
                texture.as_image_copy(),
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(48 * 4),
                    rows_per_image: Some(86),
                },
                texture.size(),
            );
            self.notification = notice.is_some();
        }
        self.scene.asset.update_world();
        let [warm, cool, gold, superia, acros] = logic.look_weights();
        let light_view = Mat4::look_at_rh(
            Vec3::new(-24.0, 30.0, -34.0),
            Vec3::new(0.0, -0.5, -12.0),
            Vec3::Y,
        );
        let light_projection = Mat4::orthographic_rh(-28.0, 28.0, -34.0, 34.0, 0.1, 100.0);
        let camera = CameraUniform {
            view_proj: (projection * view).to_cols_array_2d(),
            light_view_proj: (light_projection * light_view).to_cols_array_2d(),
            viewport: [
                self.scene_target.width as f32,
                self.scene_target.height as f32,
                warm,
                cool,
            ],
            state: [logic.time, logic.dark, logic.snow(), logic.rain()],
            position: [camera_pos.x, camera_pos.y, camera_pos.z, 0.0],
            environment: [
                logic.wind_speed,
                logic.wind_travel,
                0.0,
                projection.x_axis.x,
            ],
            scene: [logic.daylight, logic.prism(), projection.y_axis.y, 0.0],
            climate: [
                logic.powder(),
                logic.puddles,
                traffic.ambulance_x,
                traffic.beacon,
            ],
            walker,
            styles: [gold, superia, acros, 0.0],
            seasons: logic.seasons,
            levels: self.street.levels,
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera));

        let mut draws = Vec::new();
        let ActorFrame {
            actor_placement,
            gaze_index,
            cigarette,
            held_phone,
            pack,
        } = self.pose_actor(logic, aspect, projection * view);
        if let Some((position, rotation)) = held_phone {
            let node = &mut self.scene.asset.nodes[self.phone_node];
            node.local.translation = position;
            node.local.rotation = rotation;
            self.scene.asset.update_world();
        }
        let pack_node = &mut self.scene.asset.nodes[self.pack_node];
        pack_node.visible = pack.is_some_and(|frame| frame.scale > 0.001);
        if let Some(frame) = pack {
            pack_node.local.translation = frame.position;
            pack_node.local.rotation = frame.rotation;
            pack_node.local.scale = Vec3::splat(frame.scale);
            self.scene.asset.nodes[self.pack_lid_node].local.rotation =
                Quat::from_rotation_x(frame.lid_pitch);
            self.scene.asset.update_world();
        }
        collect_draws(
            &self.scene.asset,
            0,
            Mat4::IDENTITY,
            logic.powder(),
            &mut self.object_bytes,
            &mut draws,
            self.stride,
            view,
        )?;
        let phone_pos = self.scene.asset.nodes[self.phone_node]
            .world
            .transform_point3(Vec3::ZERO);
        self.picking = Some(Picking::new(
            self.config.width,
            self.config.height,
            camera_pos,
            projection,
            view,
            phone_pos,
            actor_placement,
            selected,
            outfit,
        ));
        if logic.phone_open {
            let screen = phone::Screen::new(logic, self.config.width, self.config.height);
            if self.phone_screen.as_ref() != Some(&screen) {
                self.queue.write_texture(
                    self.phone_texture._texture.as_image_copy(),
                    &screen.draw(logic),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * phone::WIDTH),
                        rows_per_image: Some(phone::HEIGHT),
                    },
                    self.phone_texture._texture.size(),
                );
                self.phone_screen = Some(screen);
            }
        }
        if self.outfits[selected][outfit].is_none() {
            let variant = crate::assets::OUTFITS[outfit];
            let path = self
                .asset_root
                .join(format!("character-{selected}-{variant}.glb"));
            let loaded = Loaded::load(
                &self.device,
                &self.queue,
                &self.texture_layout,
                &path,
                false,
            )?;
            self.outfits[selected][outfit] = Some(loaded);
        }
        let dressed = self.outfits[selected][outfit]
            .as_mut()
            .expect("outfit loaded above");
        dressed
            .asset
            .apply_pose_from(&self.characters[selected].asset)?;
        let tail = crate::tail::pose(
            &mut dressed.asset,
            actor_placement,
            selected,
            logic.tail_phase,
            aspect,
            logic.habits.nap(),
        )?;
        self.queue.write_buffer(
            &dressed.primitives[tail].vertex,
            0,
            bytemuck::cast_slice(&dressed.asset.primitives[tail].vertices),
        );
        if let Some(hands) = &dressed.hands {
            let fingers = logic
                .habits
                .fingers(logic.weather == crate::logic::Weather::Rain);
            let ids = hands.pose(&mut dressed.asset, fingers);
            if let Some(frame) = pack {
                let center =
                    frame.position - frame.rotation * Vec3::new(0.0, -0.05 * frame.scale, 0.0);
                hands.hold_pack(
                    &mut dressed.asset,
                    actor_placement,
                    center,
                    frame.rotation,
                    frame.grip,
                );
            }
            if let Some((center, rotation)) = held_phone {
                hands.hold_phone(
                    &mut dressed.asset,
                    actor_placement,
                    center,
                    rotation,
                    smooth_range(0.29, 0.53, logic.phone_progress),
                    logic.phone_progress,
                );
            }
            for id in ids {
                self.queue.write_buffer(
                    &dressed.primitives[id].vertex,
                    0,
                    bytemuck::cast_slice(&dressed.asset.primitives[id].vertices),
                );
            }
        }
        collect_draws(
            &dressed.asset,
            selected + 1,
            actor_placement,
            logic.powder(),
            &mut self.object_bytes,
            &mut draws,
            self.stride,
            view,
        )?;
        let smoke_tip = cigarette.map(|placement| placement.transform_point3(Vec3::Z * 0.104));
        if let Some(placement) = cigarette {
            if selected == 2 {
                let glow = logic.ember().max(logic.habits.ring_lift());
                for node in &mut self.vape.asset.nodes {
                    if matches!(node.role, SceneRole::VapeLed) {
                        node.tint = Some([
                            0.035 + 0.19 * glow,
                            0.12 + 0.86 * glow,
                            0.21 + 0.79 * glow,
                            1.0,
                        ]);
                    }
                }
            } else {
                for node in &mut self.cigarette.asset.nodes {
                    if matches!(node.role, SceneRole::CigaretteTip) {
                        node.visible = logic.cigarette_tip_visible();
                    }
                }
            }
            collect_draws(
                if selected == 2 {
                    &self.vape.asset
                } else {
                    &self.cigarette.asset
                },
                if selected == 2 { 8 } else { 7 },
                placement,
                logic.powder(),
                &mut self.object_bytes,
                &mut draws,
                self.stride,
                view,
            )?;
        }
        self.lighting
            .update(&self.queue, &self.scene.asset, smoke_tip, logic.ember());
        let hello_age = logic.time - logic.hello_until + 3.0;
        let hello_face = logic.greeting() && (0.11..2.49).contains(&hello_age);
        let expression = logic.habits.expression(gaze_index, logic.blink());
        let gaze_name = format!("face-look{}_{}", expression.gaze[0], expression.gaze[1]);
        let face_name = if hello_face {
            "face-grin"
        } else if expression.lids == 4 {
            "face-blink"
        } else {
            &gaze_name
        };
        let base = &self.characters[selected];
        let index = base
            .asset
            .images
            .iter()
            .position(|image| image.name == face_name)
            .with_context(|| format!("character {selected} lacks {face_name}"))?;
        let active_face = if !hello_face && expression.modified() {
            if self.last_expression != Some((selected, expression)) {
                let image = &base.asset.images[index];
                anyhow::ensure!(
                    (image.width, image.height) == (64, 64),
                    "expected 64x64 face texture"
                );
                let pixels = expression.paint(selected, &image.rgba);
                self.queue.write_texture(
                    self.expression._texture.as_image_copy(),
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: Some(64),
                    },
                    self.expression._texture.size(),
                );
                self.last_expression = Some((selected, expression));
            }
            &self.expression
        } else {
            &base.textures[index]
        };
        draws.sort_by(|a, b| match (a.transparent, b.transparent) {
            (true, true) => a
                .render_order
                .cmp(&b.render_order)
                .then_with(|| a.view_depth.total_cmp(&b.view_depth)),
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (false, false) => std::cmp::Ordering::Equal,
        });
        self.queue.write_buffer(
            &self.object_buffer,
            0,
            &self.object_bytes[..draws.len() * self.stride as usize],
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("scene frame"),
            });
        let snow = logic.snow() as f64;
        let dark = logic.dark as f64;
        let sky = wgpu::Color {
            r: (0.35 + 0.09 * snow) * (1.0 - dark) + 0.035 * dark,
            g: (0.32 + 0.10 * snow) * (1.0 - dark) + 0.049 * dark,
            b: (0.52 + 0.06 * snow) * (1.0 - dark) + 0.158 * dark,
            a: 1.0,
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("directional shadow pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            for draw in draws.iter().filter(|d| d.casts_shadow) {
                let loaded = if draw.asset == 0 {
                    &self.scene
                } else if draw.asset == 7 {
                    &self.cigarette
                } else if draw.asset == 8 {
                    &self.vape
                } else {
                    self.outfits[draw.asset - 1][outfit]
                        .as_ref()
                        .expect("active outfit loaded")
                };
                let gpu = &loaded.primitives[draw.primitive];
                pass.set_bind_group(0, &self.object_bind, &[draw.offset]);
                pass.set_vertex_buffer(0, gpu.vertex.slice(..));
                pass.set_index_buffer(gpu.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..gpu.count, 0, 0..1);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.scene_target.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(sky),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            for draw in &draws {
                let loaded = if draw.asset == 0 {
                    &self.scene
                } else if draw.asset == 7 {
                    &self.cigarette
                } else if draw.asset == 8 {
                    &self.vape
                } else {
                    self.outfits[draw.asset - 1][outfit]
                        .as_ref()
                        .expect("active outfit loaded")
                };
                let cpu = &loaded.asset.primitives[draw.primitive];
                let gpu = &loaded.primitives[draw.primitive];
                let pipeline = if loaded.asset.nodes[cpu.node].additive {
                    &self.additive
                } else if draw.transparent {
                    &self.blended
                } else {
                    &self.opaque
                };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.object_bind, &[draw.offset]);
                pass.set_bind_group(2, &self.shadow_bind, &[]);
                let face_texture = if draw.asset == selected + 1 && cpu.face {
                    Some(active_face)
                } else {
                    None
                };
                let texture = face_texture
                    .or_else(|| cpu.image.and_then(|i| loaded.textures.get(i)))
                    .unwrap_or(&self.white);
                pass.set_bind_group(1, &texture.bind, &[]);
                pass.set_vertex_buffer(0, gpu.vertex.slice(..));
                pass.set_index_buffer(gpu.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..gpu.count, 0, 0..1);
            }
            self.lighting.render(&mut pass);
            self.particles
                .render(&mut pass, &self.object_bind, logic.snow(), logic.rain());
            self.breath.render(&mut pass);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("postprocess pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.post_pipeline);
            pass.set_bind_group(0, &self.post_bind, &[]);
            pass.draw(0..3, 0..1);
            if logic.phone_open {
                let [x, y, w, h] =
                    phone::bounds(self.config.width as f32, self.config.height as f32);
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
                pass.set_pipeline(&self.phone_pipeline);
                pass.set_bind_group(0, &self.phone_texture.bind, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        Ok(())
    }
}

fn camera_matrices(logic: &Logic, aspect: f32) -> (Vec3, Mat4, Mat4) {
    let [cx, cy] = logic.cursor;
    let x = cx * 0.042;
    let y = cy * 0.023;
    let camera_pos = Vec3::new(0.02 + x, 1.418 + y, -3.956);
    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        camera_yaw(aspect) + x / 1.36,
        -0.062 - y / 1.36,
        0.0,
    );
    let forward = rotation * Vec3::NEG_Z;
    let view = Mat4::look_to_rh(camera_pos, forward, Vec3::Y);
    let fov = 2.0 * (0.603 / aspect).max(0.449).atan();
    let projection = framed_projection(
        view,
        fov,
        aspect,
        logic.camera_zoom,
        logic.camera_x,
        logic.camera_y,
        logic.character,
    );
    (camera_pos, view, projection)
}

pub async fn snapshot(
    root: &Path,
    path: &Path,
    width: u32,
    height: u32,
    seconds: f32,
    mut logic: Logic,
) -> Result<()> {
    anyhow::ensure!(
        (0.0..=3600.0).contains(&seconds),
        "snapshot time must be between 0 and 3600 seconds"
    );
    let mut scene =
        SceneRenderer::new(root, wgpu::Instance::default(), None, width, height).await?;
    let aspect = width as f32 / height as f32;
    let (_, view, projection) = camera_matrices(&logic, aspect);
    // Visit scheduling boundaries without submitting the intervening frames.
    let ticks = (seconds * 30.0).ceil() as u32;
    for tick in 0..ticks {
        scene.traffic.advance(
            logic.time,
            aspect,
            logic.dark,
            logic.rain(),
            logic.late,
            logic.sleeping(),
        );
        scene.street.update_windows(&logic, projection * view);
        // Only particles younger than two seconds can survive into the PNG.
        // Sample their moving emitters without rendering intermediate frames.
        if seconds - logic.time <= 2.0 {
            scene.pose_actor(&logic, aspect, projection * view);
        }
        logic.advance(((tick + 1) as f32 / 30.0).min(seconds) - logic.time);
    }
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = scene.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snapshot"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: scene.config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    scene.render_to(&logic, &texture.create_view(&Default::default()))?;
    let pitch = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = scene.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot readback"),
        size: u64::from(pitch) * u64::from(height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = scene.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pitch),
                rows_per_image: None,
            },
        },
        size,
    );
    scene.queue.submit(Some(encoder.finish()));
    let (sender, receiver) = std::sync::mpsc::channel();
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    scene.device.poll(wgpu::Maintain::Wait);
    receiver.recv()??;
    let data = readback.slice(..).get_mapped_range();
    let rgba: Vec<u8> = data
        .chunks_exact(pitch as usize)
        .flat_map(|row| row[..width as usize * 4].iter().copied())
        .collect();
    image::save_buffer_with_format(
        path,
        &rgba,
        width,
        height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .with_context(|| format!("saving snapshot to {}", path.display()))?;
    Ok(())
}

fn camera_yaw(aspect: f32) -> f32 {
    0.014 - 0.103 * (1.0 - smooth_range(1.32, 1.68, aspect))
}

fn actor_rest_x(aspect: f32) -> f32 {
    -0.212 - 0.128 * smooth_range(0.52, 1.48, aspect)
}

fn framed_projection(
    view: Mat4,
    fov: f32,
    aspect: f32,
    requested_zoom: u8,
    camera_x: i8,
    camera_y: i8,
    character: usize,
) -> Mat4 {
    let base = Mat4::perspective_rh(fov, aspect, 0.035, 105.0);
    if requested_zoom == 100 && camera_x == 0 && camera_y == 0 {
        return base;
    }
    let focal = 1.0 / (fov * 0.5).tan();
    let project = |point: Vec3| {
        let point = view.transform_point3(point);
        Vec3::new(
            point.x * focal / -point.z / aspect,
            point.y * focal / -point.z,
            0.0,
        )
    };
    let cx = actor_rest_x(aspect);
    let left_edge = project(Vec3::new(cx - 0.212, 1.42, -4.93)).x;
    let right_edge = project(Vec3::new(cx + 0.214, 1.42, -4.93))
        .x
        .max(project(Vec3::new(0.255 + 0.111, 1.077, -5.283)).x);
    let ear_height = [1.651, 1.644, 1.603, 1.731, 1.54, 1.645][character];
    let top = project(Vec3::new(cx, ear_height + 0.018, -4.95)).y;
    let bottom = project(Vec3::new(0.255, 1.077 - 0.053, -5.283 + 0.054)).y;
    let zoom = (requested_zoom as f32 * 0.01)
        .min(1.92 / (right_edge - left_edge).max(0.01))
        .min((2.0 - 0.055) / (top - bottom).max(0.01));
    let x_min = (-0.96 - zoom * left_edge).min(0.0);
    let x_max = (0.96 - zoom * right_edge).max(0.0);
    let center_x = (0.4 * (zoom - 1.0).max(0.0)).clamp(x_min, x_max);
    let x_target = if camera_x < 0 { x_min } else { x_max };
    let dx = (center_x + (x_target - center_x) * (camera_x as f32).abs() * 0.01).clamp(
        -0.96 - zoom * left_edge,
        (0.96 - zoom * right_edge).max(-0.96 - zoom * left_edge),
    );
    let y_min = -1.0 + 0.028 - zoom * bottom;
    let y_max = (1.0 - 0.027 - zoom * top).max(y_min);
    let center_y = (-0.19 * (zoom - 1.0).max(0.0)).clamp(y_min, y_max);
    let y_target = if camera_y < 0 { y_min } else { y_max };
    let dy = center_y + (y_target - center_y) * (camera_y as f32).abs() * 0.01;
    Mat4::from_translation(Vec3::new(dx, dy, 0.0))
        * Mat4::from_scale(Vec3::new(zoom, zoom, 1.0))
        * base
}

fn smoking_turn(age: f32) -> f32 {
    smooth_range(0.66, 1.34, age) - smooth_range(10.65, 11.33, age)
}

// The editor clips animate a standing model. The balcony controller replaces
// its torso and head angles each frame before solving the resting hand.
fn apply_balcony_pose(actor: &mut Asset, logic: &Logic, turn: f32, gaze: [f32; 2]) {
    let find = |name| actor.nodes.iter().position(|node| node.name == name);
    let (Some(hips), Some(spine), Some(chest), Some(neck), Some(head)) = (
        find("body"),
        find("Spine"),
        find("Chest"),
        find("Neck"),
        find("head"),
    ) else {
        return;
    };
    let t = logic.time;
    let phase = [1.1, 2.76, 0.15, 4.5, 3.3, 0.0][logic.character];
    let cycle = t * [1.52, 1.72, 1.44, 1.6, 1.26, 1.41][logic.character] + phase;
    let sway = (t * 0.89 + phase).sin() + 0.45 * (t * 1.49 + phase).sin();
    let breathe = (t * 1.85).sin();
    let lift = logic.smoking_age().map(smoking_lift).unwrap_or(0.0);
    let pulling = if logic.character == 2 {
        0.0
    } else {
        logic.smoking_phase().map_or(0.0, |phase| {
            smooth_range(-2.25, -1.53, phase) * (1.0 - smooth_range(-0.37, 0.88, phase))
        })
    };
    let habit = logic
        .habits
        .pose(logic.weather == crate::logic::Weather::Rain);
    let weight = logic.habits.weight();
    actor.nodes[hips].local.translation.y += weight * habit.height;
    for node in &mut actor.nodes {
        match node.name.as_str() {
            "arm-1" => node.local.translation.y += weight * habit.shoulder + 0.016 * pulling,
            "arm1" => node.local.translation.y += logic.habits.nap() * 0.036,
            "ear-1" | "ear1" => {
                let left = node.name == "ear-1";
                let e = if left { habit.ear * weight } else { Vec3::ZERO };
                let nap = logic.habits.nap();
                node.local.rotation *= Quat::from_euler(
                    EulerRot::YXZ,
                    e.y,
                    e.x + 0.12 * nap,
                    e.z + if left { 0.22 * nap } else { -0.22 * nap },
                );
            }
            _ => {}
        }
    }
    let reading = smooth_range(0.24, 0.94, logic.phone_progress);
    let reach = (std::f32::consts::PI * smooth_range(0.01, 0.7, logic.phone_progress)).sin();
    let torso = Quat::from_euler(
        EulerRot::YXZ,
        0.026 * sway + 0.065 * gaze[0] + habit.body.y * weight + 0.11 * reach - 0.071 * pulling,
        -0.131 * (1.0 - turn) + 0.008 * breathe - 0.022 * cycle.sin()
            + 0.037 * lift
            + habit.body.x * weight
            + 0.067 * pulling,
        (-0.071 + 0.014 * (t * 1.16).sin()) * (1.0 - turn) + 0.01 + 0.024 * sway
            - 0.018 * (cycle - 0.52).sin()
            + habit.body.z * weight
            - 0.051 * pulling,
    );
    let hip_rotation = Quat::IDENTITY.slerp(torso, 0.17) * Quat::from_rotation_y(-0.105 * turn);
    let spine_rotation = Quat::IDENTITY.slerp(torso, 0.42) * Quat::from_rotation_y(0.045 * turn);
    actor.nodes[hips].local.rotation = hip_rotation;
    actor.nodes[spine].local.rotation = spine_rotation;
    actor.nodes[chest].local.rotation = (hip_rotation * spine_rotation).inverse() * torso;
    let idle_yaw = 0.109 + gaze[0] * 0.268 + 0.01 * (t * 0.8).sin();
    let turned_yaw = 0.025 * (t * 0.64).sin()
        - if matches!(logic.character, 2 | 4) {
            0.105
        } else {
            0.045
        };
    let pitch = (0.174 - gaze[1] * 0.143 + 0.012 * breathe) * (1.0 - turn)
        + (0.04 + lift * 0.075 - 0.09 * logic.smoking_exhale()) * turn;
    let roll = (-0.068 + 0.017 * (t * 1.64).sin()) * (1.0 - turn) + 0.037 * turn;
    let target = Quat::from_euler(
        EulerRot::YXZ,
        idle_yaw * (1.0 - turn) + turned_yaw * turn - 0.038 * gaze[0]
            + 0.28 * reading
            + 0.43 * reach
            - 0.17 * pulling,
        pitch + 0.013 * (cycle - 0.9).sin() + 0.18 * reading + 0.19 * reach + 0.23 * pulling,
        roll - 0.014 * sway,
    );
    let target = target.slerp(
        Quat::from_euler(EulerRot::YXZ, habit.head.y, habit.head.x, habit.head.z),
        weight,
    );
    let greeting = if logic.greeting() {
        let age = t - logic.hello_until + 3.0;
        smooth_range(0.0, 0.25, age) * (1.0 - smooth_range(2.4, 3.0, age))
    } else {
        0.0
    };
    let head_rotation = target.slerp(
        actor.nodes[neck].local.rotation * actor.nodes[head].local.rotation,
        greeting,
    );
    let neck_rotation = Quat::IDENTITY.slerp(head_rotation, 0.29);
    actor.nodes[neck].local.rotation = neck_rotation;
    actor.nodes[head].local.rotation = neck_rotation.inverse() * head_rotation;
    actor.update_world();
}

fn phone_in_hand(
    actor: &mut Asset,
    placement: Mat4,
    u: f32,
    time: f32,
    character: usize,
) -> Option<(Vec3, Quat)> {
    if u <= 0.0 {
        return None;
    }
    let find = |name| actor.nodes.iter().position(|n| n.name == name);
    let (Some(body), Some(head), Some(arm), Some(elbow), Some(wrist)) = (
        find("body"),
        find("head"),
        find("arm1"),
        find("elbow1"),
        find("wrist1"),
    ) else {
        return None;
    };
    let body_world = placement * actor.nodes[body].world;
    let rest = Vec3::new(0.255, 1.077, -5.283);
    let sway = 0.012 * (time * 1.63 + character as f32 * 0.51).sin();
    let shoulder =
        (actor.nodes[body].world.inverse() * actor.nodes[arm].world).transform_point3(Vec3::ZERO);
    let end = body_world.transform_point3(Vec3::new(
        0.166 + sway * 0.62,
        shoulder.y + 0.008 + sway * 0.65,
        0.294 + sway,
    ));
    let hold = smooth_range(0.24, 1.0, u);
    let mut goal = rest.lerp(end, hold);
    goal.y += 0.092 * (std::f32::consts::PI * hold).sin()
        + 0.048 * smooth_range(0.225, 0.385, u) * (1.0 - hold);
    goal.x += 0.038 * (2.0 * std::f32::consts::PI * hold).sin();
    let eye = (placement * actor.nodes[head].world).transform_point3(Vec3::new(0.0, -0.01, 0.15));
    let away = end - eye;
    let yaw = away.x.atan2(away.z);
    let pitch = -away.y.atan2((away.x * away.x + away.z * away.z).sqrt());
    let flat = Quat::from_euler(EulerRot::YXZ, 0.0, -std::f32::consts::FRAC_PI_2, -1.30);
    let look = Quat::from_euler(
        EulerRot::YXZ,
        yaw,
        pitch,
        -0.075 + 0.035 * (time * 1.36).sin(),
    );
    let reverse = Quat::from_rotation_y(std::f32::consts::PI);
    let rotation = (flat * reverse).slerp(look, smooth_range(0.23, 1.0, u)) * reverse;
    let approach = smooth_range(0.0, 0.43, u);
    let reach = smooth_range(0.26, 0.43, u);
    let frame = rotation * reverse;
    let palm_basis =
        glam::Mat3::from_cols(Vec3::Z, Vec3::new(0.8, -0.6, 0.0), Vec3::new(0.6, 0.8, 0.0));
    let palm = frame * Quat::from_mat3(&palm_basis);
    let wrist_world = placement * actor.nodes[wrist].world;
    let rest_hand = wrist_world.transform_point3(Vec3::ZERO);
    let wanted = goal + frame * Vec3::new(0.068, -0.084, 0.036);
    let hand_target = rest_hand.lerp(wanted, approach);
    let Some(parent) = actor.nodes[arm].parent else {
        return None;
    };
    let inverse = (placement * actor.nodes[parent].world).inverse();
    let target = inverse.transform_point3(hand_target) - actor.nodes[arm].local.translation;
    let orient = (placement * actor.nodes[parent].world)
        .to_scale_rotation_translation()
        .1
        .inverse()
        * palm;
    let phone_pole = Vec3::new(-0.41, -0.8, -1.16)
        .lerp(Vec3::new(0.81, -1.0, 0.13), smooth_range(0.40, 0.98, u));
    let pole = (actor.nodes[parent].world.inverse() * actor.nodes[body].world)
        .transform_vector3(phone_pole);
    solve_hand(
        actor,
        [arm, elbow, wrist],
        target,
        orient,
        pole,
        reach,
        false,
    );
    Some((goal, rotation))
}

fn pack_in_hands(
    actor: &mut Asset,
    placement: Mat4,
    phase: f32,
    time: f32,
) -> Option<(PackFrame, Option<Mat4>)> {
    if !(-2.25..0.23).contains(&phase) {
        return None;
    }
    let find = |name| actor.nodes.iter().position(|node| node.name == name);
    let (
        Some(body),
        Some(left_arm),
        Some(left_elbow),
        Some(left_wrist),
        Some(right_arm),
        Some(right_elbow),
        Some(right_wrist),
    ) = (
        find("body"),
        find("arm-1"),
        find("elbow-1"),
        find("wrist-1"),
        find("arm1"),
        find("elbow1"),
        find("wrist1"),
    )
    else {
        return None;
    };
    let body_world = placement * actor.nodes[body].world;
    let (_, facing, _) = body_world.to_scale_rotation_translation();
    let shoulder = (actor.nodes[body].world.inverse() * actor.nodes[right_arm].world)
        .transform_point3(Vec3::ZERO);
    let at = |x: f32, y: f32, z: f32| body_world.transform_point3(Vec3::new(x, shoulder.y + y, z));
    let pocket = at(-0.177, -0.326, 0.151);
    let draw = smooth_range(-2.25, -1.84, phase);
    let up = smooth_range(-1.86, -1.14, phase);
    let opening = smooth_range(-1.55, -1.12, phase);
    let stow = smooth_range(-0.51, 0.23, phase);
    let mut center = pocket
        .lerp(at(-0.041, -0.121, 0.258), up)
        .lerp(pocket, stow);
    center.x -= 0.032 * (std::f32::consts::PI * (up + stow)).sin();
    center.z += 0.045 * (std::f32::consts::PI * (up + stow)).sin();
    let down = 1.0 - up + stow;
    let mut q = facing
        * Quat::from_euler(
            EulerRot::YXZ,
            -0.37 + 0.12 * up,
            0.14 * opening * (1.0 - stow),
            -0.24 + 0.14 * up + 0.23 * stow,
        );
    q *= Quat::from_euler(EulerRot::YXZ, -0.91 * down, 0.0, -1.28 * down);

    let left_parent = actor.nodes[left_arm].parent?;
    let parent_world = placement * actor.nodes[left_parent].world;
    let offset = q * Vec3::new(-0.05, -0.049, 0.043);
    let goal = parent_world.inverse().transform_point3(center + offset)
        - actor.nodes[left_arm].local.translation;
    let palm_basis = glam::Mat3::from_cols(
        Vec3::NEG_Z,
        Vec3::new(-0.8, -0.6, 0.0),
        Vec3::new(-0.6, 0.8, 0.0),
    );
    let orient = parent_world.to_scale_rotation_translation().1.inverse()
        * (q * Quat::from_mat3(&palm_basis));
    let pole = (actor.nodes[left_parent].world.inverse() * actor.nodes[body].world)
        .transform_vector3(Vec3::new(-0.87, -1.0, 0.13));
    solve_hand(
        actor,
        [left_arm, left_elbow, left_wrist],
        goal,
        orient,
        pole,
        draw,
        false,
    );
    let actual = (placement * actor.nodes[left_wrist].world).transform_point3(Vec3::ZERO);
    center = center.lerp(actual - offset, draw);
    let scale = 0.85 * smooth_range(-1.87, -1.68, phase) * (1.0 - smooth_range(0.04, 0.23, phase));
    let frame = PackFrame {
        position: center + q * Vec3::new(0.0, -0.05 * scale, 0.0),
        rotation: q,
        scale,
        lid_pitch: -1.83 * opening * (1.0 - smooth_range(-0.54, -0.23, phase)),
        grip: draw,
    };

    let take = smooth_range(-1.74, -0.96, phase) * (1.0 - smooth_range(-0.41, 0.20, phase));
    if take <= 0.0 {
        return Some((frame, None));
    }
    let pull = smooth_range(-0.94, -0.42, phase);
    let settle = smooth_range(-1.22, -0.96, phase);
    let pick_basis = glam::Mat3::from_cols(Vec3::NEG_Z, Vec3::X, Vec3::NEG_Y);
    let pick_rotation = q * Quat::from_mat3(&pick_basis);
    let point = center
        + q * Vec3::new(
            0.005 + 0.041 * (1.0 - settle) + 0.03 * pull.powi(4),
            0.075 + 0.048 * (1.0 - settle) + 0.103 * pull,
            0.008 + 0.012 * pull,
        );
    let pinch = Vec3::new(-0.019, -0.066, 0.041);
    let right_parent = actor.nodes[right_arm].parent?;
    let right_parent_world = placement * actor.nodes[right_parent].world;
    let target = right_parent_world
        .inverse()
        .transform_point3(point - pick_rotation * pinch)
        - actor.nodes[right_arm].local.translation;
    let pose = right_parent_world
        .to_scale_rotation_translation()
        .1
        .inverse()
        * pick_rotation;
    let pole = (actor.nodes[right_parent].world.inverse() * actor.nodes[body].world)
        .transform_vector3(Vec3::new(0.87, -1.0, 0.13));
    solve_hand(
        actor,
        [right_arm, right_elbow, right_wrist],
        target,
        pose,
        pole,
        take,
        false,
    );
    let contact = (placement * actor.nodes[right_wrist].world).transform_point3(pinch);
    let down_axis = q * Vec3::NEG_Y;
    let rest_axis = Vec3::new(0.81, 0.54 + 0.041 * (time * 1.2).sin(), 0.31).normalize();
    let rotation = Quat::from_rotation_arc(Vec3::Z, rest_axis)
        .slerp(Quat::from_rotation_arc(Vec3::Z, down_axis), take);
    let direction = rotation * Vec3::Z;
    let extraction = smooth_range(-0.99, -0.85, phase);
    let filter = point.lerp(contact, extraction) - direction * (0.033 + (0.012 - 0.033) * take);
    Some((
        frame,
        Some(Mat4::from_rotation_translation(rotation, filter)),
    ))
}

fn apply_habit_hands(actor: &mut Asset, logic: &Logic) {
    let pose = logic
        .habits
        .pose(logic.weather == crate::logic::Weather::Rain);
    if let Some((point, w)) = pose.touch {
        touch_face(actor, point, w, logic.character == 1, -1);
    }
    if let Some((point, w)) = pose.right_touch {
        touch_face(actor, point, w, false, 1);
    }
    for (name, offset) in ["arm-1", "elbow-1", "wrist-1"]
        .into_iter()
        .zip(pose.stretch)
    {
        if offset == Vec3::ZERO {
            continue;
        }
        if let Some(node) = actor.nodes.iter_mut().find(|n| n.name == name) {
            // The source changes its XYZ Euler angles before rig.solve().
            let (x, y, z) = node.local.rotation.to_euler(EulerRot::XYZ);
            node.local.rotation =
                Quat::from_euler(EulerRot::XYZ, x + offset.x, y + offset.y, z + offset.z);
        }
    }
    let prop = logic
        .habits
        .ash()
        .map(|(u, w)| (u, w, false))
        .or_else(|| logic.habits.pod().map(|(u, w)| (u, w, true)));
    if let Some((u, w, pod)) = prop {
        let find = |name| actor.nodes.iter().position(|node| node.name == name);
        if let (Some(arm), Some(elbow), Some(wrist), Some(body)) =
            (find("arm1"), find("elbow1"), find("wrist1"), find("body"))
        {
            if let Some(parent) = actor.nodes[arm].parent {
                let body_to_parent = actor.nodes[parent].world.inverse() * actor.nodes[body].world;
                let tap = if pod {
                    0.0
                } else {
                    crate::habits::ash_flick(u)
                };
                let mut goal = (actor.nodes[parent].world.inverse() * actor.nodes[wrist].world)
                    .transform_point3(Vec3::ZERO);
                goal += body_to_parent.transform_vector3(Vec3::new(
                    -0.044 * w,
                    w * if pod {
                        0.156 + 0.019 * (4.0 * u).sin()
                    } else {
                        0.077 - 0.027 * tap
                    },
                    w * if pod { 0.147 } else { 0.015 },
                ));
                goal -= actor.nodes[arm].local.translation;
                let q = actor.nodes[arm].local.rotation
                    * actor.nodes[elbow].local.rotation
                    * actor.nodes[wrist].local.rotation;
                let pose = q * Quat::from_euler(
                    EulerRot::YXZ,
                    0.13 * w,
                    -0.28 * tap,
                    if pod {
                        0.34 * (4.0 * u).sin() * w
                    } else {
                        -0.38 * w * tap
                    },
                );
                solve_hand(
                    actor,
                    [arm, elbow, wrist],
                    goal,
                    pose,
                    body_to_parent.transform_vector3(Vec3::new(0.76, -0.86, -0.52)),
                    w,
                    false,
                );
            }
        }
    }
    actor.update_world();
}

// Follow a point on the moving head in the shoulder parent's frame.
fn touch_face(actor: &mut Asset, target: Vec3, weight: f32, comb: bool, side: i32) {
    if weight <= 0.0 {
        return;
    }
    let find = |name| actor.nodes.iter().position(|node| node.name == name);
    let (Some(head), Some(arm), Some(elbow), Some(wrist)) = (
        find("head"),
        find(&format!("arm{side}")),
        find(&format!("elbow{side}")),
        find(&format!("wrist{side}")),
    ) else {
        return;
    };
    let Some(parent) = actor.nodes[arm].parent else {
        return;
    };
    let inverse = actor.nodes[parent].world.inverse();
    let point = (inverse * actor.nodes[head].world).transform_point3(target);
    let axis = Vec3::new(-side as f32 * 0.29, 0.945, -0.154).normalize();
    let right = axis.cross(Vec3::NEG_Z).normalize();
    let palm = Quat::from_mat3(&glam::Mat3::from_cols(right, -axis, -right.cross(axis)));
    let start = (inverse * actor.nodes[wrist].world).transform_point3(Vec3::ZERO);
    let arc = (std::f32::consts::PI * weight).sin();
    let offset = if comb {
        Vec3::new(-0.034, 0.0, 0.181)
    } else {
        Vec3::new(side as f32 * 0.052, 0.0, 0.093)
    };
    let goal = start.lerp(point - axis * 0.105, weight) + arc * offset
        - actor.nodes[arm].local.translation;
    let initial = actor.nodes[arm].local.rotation
        * actor.nodes[elbow].local.rotation
        * actor.nodes[wrist].local.rotation;
    let via = if comb {
        Quat::from_euler(EulerRot::YXZ, 0.52, -1.48, 0.08)
    } else {
        Quat::from_euler(EulerRot::YXZ, 0.0, -1.48, side as f32 * 0.36)
    };
    let pose = initial
        .slerp(via, smooth_range(0.0, 0.63, weight))
        .slerp(palm, smooth_range(0.37, 1.0, weight));
    let pole = if comb {
        Vec3::new(-0.34, -1.0, -0.365).lerp(
            Vec3::new(-0.81, -0.92, 0.67),
            smooth_range(0.32, 0.97, weight),
        )
    } else {
        Vec3::new(side as f32 * 0.72, -1.0, 0.65)
    };
    solve_hand(
        actor,
        [arm, elbow, wrist],
        goal,
        pose,
        pole,
        smooth_range(0.0, if comb { 0.29 } else { 0.54 }, weight),
        true,
    );
}

fn solve_hand(
    actor: &mut Asset,
    joints: [usize; 3],
    goal: Vec3,
    pose: Quat,
    pole: Vec3,
    reach: f32,
    clamp_palm: bool,
) {
    let [arm, elbow, wrist] = joints;
    let scale = actor.nodes[arm].local.scale;
    let a = actor.nodes[elbow].local.translation.length() * scale.y;
    let b = actor.nodes[wrist].local.translation.length() * actor.nodes[elbow].local.scale.y;
    let d = goal
        .length()
        .clamp((a - b * scale.y).abs() + 0.001, a + b * scale.y - 0.001);
    let dir = goal.normalize_or_zero();
    let bend = (pole - dir * pole.dot(dir)).normalize_or_zero();
    let mut axial = (d * d + a * a - (b * scale.y).powi(2)) / (2.0 * a);
    for _ in 0..4 {
        let error = d * d - axial * axial + ((axial - a) / scale.y).powi(2) - b * b;
        let divisor = 2.0 * (axial - (axial - a) / scale.y.powi(2));
        if divisor.abs() < 1e-6 {
            break;
        }
        axial += error / divisor;
    }
    let x = (axial / d).clamp(-1.0, 1.0);
    let upper = dir * x + bend * (1.0 - x * x).max(0.0).sqrt();
    let q = Quat::from_rotation_arc(Vec3::NEG_Y, upper.normalize());
    let lower = (q.inverse() * (dir * d - upper * a)) / scale;
    let e = Quat::from_rotation_arc(Vec3::NEG_Y, lower.normalize());
    actor.nodes[arm].local.rotation = actor.nodes[arm].local.rotation.slerp(q, reach);
    actor.nodes[elbow].local.rotation = actor.nodes[elbow].local.rotation.slerp(e, reach);
    let mut hand =
        (actor.nodes[arm].local.rotation * actor.nodes[elbow].local.rotation).inverse() * pose;
    let down = hand * Vec3::NEG_Y;
    let angle = (-down.y).clamp(-1.0, 1.0).acos();
    let soft = 0.94 * 0.68;
    if clamp_palm && angle > soft {
        let axis = Vec3::new(down.z, 0.0, -down.x)
            .try_normalize()
            .unwrap_or(Vec3::X);
        let limit = soft + (0.94 - soft) * ((angle - soft) / (0.94 - soft)).tanh();
        hand = Quat::from_axis_angle(axis, angle - limit) * hand;
    }
    actor.nodes[wrist].local.rotation = hand;
    actor.update_world();
}

fn smoking_lift(age: f32) -> f32 {
    let inhale = if age < 5.5 { age - 1.21 } else { age - 6.19 };
    smooth_range(0.0, 0.86, inhale) - smooth_range(1.6, 2.52, inhale)
}

fn apply_balcony_rest_pose(actor: &mut Asset, placement: Mat4, character: usize) {
    let find = |name| actor.nodes.iter().position(|node| node.name == name);
    let (Some(arm), Some(elbow), Some(wrist)) = (find("arm1"), find("elbow1"), find("wrist1"))
    else {
        return;
    };
    let Some(parent) = actor.nodes[arm].parent else {
        return;
    };
    let parent_world = placement * actor.nodes[parent].world;
    let rail_x = if character == 0 || character == 4 {
        0.059
    } else {
        0.023
    };
    let target = Vec3::new(rail_x, 1.064 + 0.037, -5.225);
    let goal = parent_world.inverse().transform_point3(target) - actor.nodes[arm].local.translation;
    let a = actor.nodes[elbow].local.translation.length() * actor.nodes[arm].local.scale.y;
    let b = actor.nodes[wrist].local.translation.length()
        * actor.nodes[arm].local.scale.y
        * actor.nodes[elbow].local.scale.y;
    if goal.length_squared() < 1e-6 || a <= 0.0 || b <= 0.0 {
        return;
    }
    let d = goal.length().clamp((a - b).abs() + 0.0001, a + b - 0.0001);
    let direction = goal.normalize();
    let along = (d * d + a * a - b * b) / (2.0 * d);
    let radius = (a * a - along * along).max(0.0).sqrt();
    let center = direction * along;
    let up = parent_world
        .inverse()
        .transform_vector3(Vec3::Y)
        .normalize_or_zero();
    let across = direction.cross(up).normalize_or_zero();
    let rise = across.cross(direction).normalize_or_zero();
    if rise.length_squared() < 1e-6 {
        return;
    }
    let elbow_height = 1.064 + [0.05, 0.044, 0.055, 0.055, 0.065, 0.045][character];
    let center_height = parent_world
        .transform_point3(actor.nodes[arm].local.translation + center)
        .y;
    let rise_height = parent_world.transform_vector3(rise).y;
    let offset = ((elbow_height - center_height) / rise_height.abs().max(0.001)
        * rise_height.signum())
    .clamp(-radius, radius);
    let upper =
        center + rise * offset - across * (radius * radius - offset * offset).max(0.0).sqrt();
    let lower = direction * d - upper;
    let upper_rotation = Quat::from_rotation_arc(Vec3::NEG_Y, upper.normalize());
    let lower_rotation =
        Quat::from_rotation_arc(Vec3::NEG_Y, upper_rotation.inverse() * lower.normalize());
    actor.nodes[arm].local.rotation = upper_rotation;
    actor.nodes[elbow].local.rotation = lower_rotation;
    let hand_direction = Vec3::new(0.96, -0.22, 0.34).normalize();
    actor.nodes[wrist].local.rotation = (upper_rotation * lower_rotation).inverse()
        * Quat::from_rotation_arc(Vec3::NEG_Y, hand_direction)
        * Quat::from_rotation_y(if character == 0 || character == 4 {
            0.0
        } else {
            0.79
        });
    actor.update_world();
}

fn apply_smoking_pose(actor: &mut Asset, age: f32) {
    let lift = smoking_lift(age);
    let reach = smooth_range(0.0, 0.66, age) * (1.0 - smooth_range(10.75, 11.95, age));
    apply_inhale_pose(actor, lift, reach);
}

fn apply_inhale_pose(actor: &mut Asset, lift: f32, reach: f32) {
    if reach <= 0.001 {
        return;
    }
    let find = |name| actor.nodes.iter().position(|node| node.name == name);
    let (Some(head), Some(arm), Some(elbow), Some(wrist)) =
        (find("head"), find("arm1"), find("elbow1"), find("wrist1"))
    else {
        return;
    };
    let Some(parent) = actor.nodes[arm].parent else {
        return;
    };
    let head_world = actor.nodes[head].world;
    let mouth = head_world.transform_point3(crate::breath::MOUTH);
    let mouth_axis = head_world
        .transform_vector3(Vec3::new(0.21, -0.18, 1.0))
        .normalize_or_zero();
    let body = find("body").unwrap_or(head);
    // arm1 is parented to the clavicle in GLB. Its local Y is zero.
    let shoulder = actor.nodes[body]
        .world
        .inverse()
        .transform_point3(actor.nodes[arm].world.transform_point3(Vec3::ZERO));
    let swing = (std::f32::consts::PI * lift).sin();
    let prep_contact = actor.nodes[body].world.transform_point3(Vec3::new(
        0.201 + 0.043 * swing,
        shoulder.y - 0.088 + 0.021 * swing,
        0.278 + 0.046 * swing,
    ));
    let prep_axis = actor.nodes[body]
        .world
        .transform_vector3(Vec3::new(0.31, 0.34, 0.89))
        .normalize_or_zero();
    let axis = prep_axis.lerp(mouth_axis, lift).normalize_or_zero();
    let up = actor.nodes[body]
        .world
        .transform_vector3(Vec3::new(0.56, -0.79, 0.23))
        .normalize_or_zero();
    let z_axis = axis.cross(up).normalize_or_zero();
    let y_axis = z_axis.cross(axis).normalize_or_zero();
    if z_axis.length_squared() < 1e-6 {
        return;
    }
    let raised = Quat::from_mat3(&glam::Mat3::from_cols(axis, y_axis, z_axis));
    let wrist_orientation = actor.nodes[wrist]
        .world
        .to_scale_rotation_translation()
        .1
        .normalize()
        .slerp(raised, reach);
    // The source holds the filter just in front of the lips. The lit tip is
    // another 7.1 cm beyond the finger contact point along the cigarette.
    let raised_contact = prep_contact.lerp(mouth + mouth_axis * 0.033, lift);
    let pinch = Vec3::new(-0.019, -0.066, 0.041);
    // Blend the contact in a single coordinate system. Independent local
    // rotations can swing the palm far outside the path between the two poses.
    let desired_contact = actor.nodes[wrist]
        .world
        .transform_point3(pinch)
        .lerp(raised_contact, reach);
    let mut wrist_goal = desired_contact - wrist_orientation * pinch;
    let a = actor.nodes[elbow].local.translation.length() * actor.nodes[arm].local.scale.y;
    let b = actor.nodes[wrist].local.translation.length()
        * actor.nodes[arm].local.scale.y
        * actor.nodes[elbow].local.scale.y;
    if a <= 0.0 || b <= 0.0 {
        return;
    }
    let resting_upper = actor.nodes[arm].local.rotation * Vec3::NEG_Y;
    let bend = resting_upper.lerp(Vec3::new(0.74, -1.0, 0.82), reach);
    for _ in 0..6 {
        let goal = actor.nodes[parent]
            .world
            .inverse()
            .transform_point3(wrist_goal)
            - actor.nodes[arm].local.translation;
        if goal.length_squared() < 1e-6 {
            break;
        }
        let distance = goal.length().clamp((a - b).abs() + 0.001, a + b - 0.001);
        let direction = goal.normalize();
        let along = (distance * distance + a * a - b * b) / (2.0 * distance);
        let bend = (bend - direction * bend.dot(direction)).normalize_or_zero();
        let upper = direction * along + bend * (a * a - along * along).max(0.0).sqrt();
        let lower = direction * distance - upper;
        let upper_rotation = Quat::from_rotation_arc(Vec3::NEG_Y, upper.normalize());
        let lower_rotation =
            Quat::from_rotation_arc(Vec3::NEG_Y, upper_rotation.inverse() * lower.normalize());
        actor.nodes[arm].local.rotation = upper_rotation;
        actor.nodes[elbow].local.rotation = lower_rotation;
        actor.update_world();
        let elbow_rotation = actor.nodes[elbow].world.to_scale_rotation_translation().1;
        actor.nodes[wrist].local.rotation = elbow_rotation.inverse() * wrist_orientation;
        actor.update_world();
        let contact = actor.nodes[wrist].world.transform_point3(pinch);
        wrist_goal += desired_contact - contact;
    }
}

#[cfg(test)]
mod pose_tests {
    use super::*;

    #[test]
    fn apartment_walker_selects_an_exposed_window_and_finishes_crossing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let scene = Asset::load(&root.join("scene.glb")).unwrap();
        let aspect = 1920.0 / 1200.0;
        let camera_pos = Vec3::new(0.02, 1.418, -3.956);
        let rotation = Quat::from_euler(EulerRot::YXZ, camera_yaw(aspect), -0.062, 0.0);
        let view = Mat4::look_to_rh(camera_pos, rotation * Vec3::NEG_Z, Vec3::Y);
        let fov = 2.0 * 0.449_f32.atan();
        let projection = framed_projection(view, fov, aspect, 50, -40, 15, 5);
        let mut street = Street::new(&scene).unwrap();
        let mut logic = Logic::default();
        assert_eq!(street.update_windows(&logic, projection * view)[0], -1.0);
        let mut crossing = None;
        for tick in 1..=600 {
            logic.time = tick as f32 / 30.0;
            let walker = street.update_windows(&logic, projection * view);
            if walker[0] >= 0.0 {
                let room = walker[0] as usize;
                assert!(street.levels[room / 4][room % 4] >= 0.94);
                crossing = Some(walker);
                break;
            }
        }
        let start = crossing.expect("no lit apartment in the visible upper floors");
        logic.time += 1.0;
        let middle = street.update_windows(&logic, projection * view);
        assert_eq!(middle[0], start[0]);
        assert!((middle[1] - start[1]).abs() > 0.45);
        logic.time += 3.0;
        assert_eq!(street.update_windows(&logic, projection * view)[0], -1.0);
    }

    #[test]
    fn smoking_pose_brings_the_hand_toward_the_face() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        for character in 0..6 {
            let mut actor = Asset::load(&root.join(format!("character-{character}.glb"))).unwrap();
            actor.animate(actor.clip("Idle"), 2.0);
            let placement = Mat4::from_rotation_translation(
                Quat::from_rotation_y(0.22937195),
                Vec3::new(-0.34, 0.0, -4.979),
            );
            apply_balcony_rest_pose(&mut actor, placement, character);
            let wrist = actor
                .nodes
                .iter()
                .position(|node| node.name == "wrist1")
                .unwrap();
            let head = actor
                .nodes
                .iter()
                .position(|node| node.name == "head")
                .unwrap();
            let before = actor.nodes[wrist].world.transform_point3(Vec3::ZERO);
            apply_smoking_pose(&mut actor, 2.0);
            let after = actor.nodes[wrist].world.transform_point3(Vec3::ZERO);
            let mouth = actor.nodes[head]
                .world
                .transform_point3(Vec3::new(0.003, -0.096, 0.15));
            let axis = actor.nodes[head]
                .world
                .transform_vector3(Vec3::new(0.21, -0.18, 1.0))
                .normalize_or_zero();
            let contact = actor.nodes[wrist]
                .world
                .transform_point3(Vec3::new(-0.019, -0.066, 0.041));
            assert!(actor.nodes.iter().all(|node| node.world.is_finite()));
            assert!(after.distance(mouth) < before.distance(mouth));
            assert!(
                contact.distance(mouth + axis * 0.033) < 0.03,
                "character {character}: cigarette grip misses the mouth pose"
            );
        }
    }

    #[test]
    fn pack_opens_extracts_and_returns_with_both_hands_attached() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let placement = Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.22937195),
            Vec3::new(-0.34, 0.0, -4.979),
        );
        for character in [0, 1, 3, 4, 5] {
            for variant in crate::assets::OUTFITS {
                let mut actor =
                    Asset::load(&root.join(format!("character-{character}-{variant}.glb")))
                        .unwrap();
                let left = actor
                    .nodes
                    .iter()
                    .position(|n| n.name == "wrist-1")
                    .unwrap();
                let right = actor.nodes.iter().position(|n| n.name == "wrist1").unwrap();
                let mut logic = Logic::default();
                logic.character = character;
                logic.key(winit::keyboard::KeyCode::KeyC);
                let mut previous = None;
                let mut open = false;
                let mut extracted = false;
                for step in 0..=73 {
                    let phase = -2.24 + step as f32 * (2.46 / 73.0);
                    logic.time = phase + 2.25;
                    actor.animate(actor.clip("Idle"), logic.time);
                    apply_balcony_pose(&mut actor, &logic, 0.0, [0.0; 2]);
                    apply_balcony_rest_pose(&mut actor, placement, character);
                    let (frame, cigarette) =
                        pack_in_hands(&mut actor, placement, phase, logic.time).unwrap();
                    assert!(frame.position.is_finite() && frame.rotation.is_finite());
                    open |= frame.lid_pitch < -1.7;
                    let center =
                        frame.position - frame.rotation * Vec3::new(0.0, -0.05 * frame.scale, 0.0);
                    if frame.grip > 0.99 {
                        let contact =
                            (placement * actor.nodes[left].world).transform_point3(Vec3::ZERO);
                        let grip = center + frame.rotation * Vec3::new(-0.05, -0.049, 0.043);
                        assert!(
                            contact.distance(grip) < 0.002,
                            "{character} {variant} {phase}: left grip"
                        );
                    }
                    if let Some(cigarette) = cigarette {
                        if phase > -0.87 && phase < -0.55 {
                            let contact = (placement * actor.nodes[right].world)
                                .transform_point3(Vec3::new(-0.019, -0.066, 0.041));
                            let filter = cigarette.transform_point3(Vec3::ZERO);
                            assert!(
                                contact.distance(filter) < 0.014,
                                "{character} {variant} {phase}: right grip"
                            );
                            extracted = true;
                        }
                    }
                    if let Some((last_position, last_rotation)) = previous {
                        assert!(
                            frame.position.distance(last_position) < 0.045,
                            "{character} {variant} {phase}: pack jump"
                        );
                        assert!(
                            frame.rotation.angle_between(last_rotation) < 0.20,
                            "{character} {variant} {phase}: pack turn jump"
                        );
                    }
                    previous = Some((frame.position, frame.rotation));
                }
                assert!(
                    open && extracted,
                    "{character} {variant}: incomplete pack action"
                );
                assert!(pack_in_hands(&mut actor, placement, 0.23, logic.time).is_none());
            }
        }
    }

    #[test]
    fn camera_and_resting_cigarette_match_source_landmarks() {
        assert!((camera_yaw(1.6) - 0.00100137).abs() < 1e-5);
        assert!((camera_yaw(0.8) + 0.089).abs() < 1e-5);
        let camera_pos = Vec3::new(0.02, 1.418, -3.956);
        let rotation = Quat::from_euler(EulerRot::YXZ, camera_yaw(1.6), -0.062, 0.0);
        let view = Mat4::look_to_rh(camera_pos, rotation * Vec3::NEG_Z, Vec3::Y);
        let fov = 2.0 * 0.449_f32.atan();
        let wide = framed_projection(view, fov, 1.6, 65, -60, 0, 5);
        assert!((wide.x_axis.x - 0.9047884).abs() < 0.0001);
        assert!((wide.y_axis.y - 1.4476615).abs() < 0.0001);
        assert!((wide.z_axis.x - 0.2572652).abs() < 0.0001);
        let window_aspect = 1280.0 / 720.0;
        let window_view = Mat4::look_to_rh(
            camera_pos,
            Quat::from_euler(EulerRot::YXZ, camera_yaw(window_aspect), -0.062, 0.0) * Vec3::NEG_Z,
            Vec3::Y,
        );
        let window = framed_projection(window_view, fov, window_aspect, 65, -60, 0, 5);
        assert!((window.x_axis.x - 0.8143096).abs() < 0.0001);
        assert!((window.z_axis.x - 0.2976236).abs() < 0.0001);
        let tall_aspect: f32 = 900.0 / 1600.0;
        let tall_fov = 2.0 * (0.603 / tall_aspect).atan();
        let tall_view = Mat4::look_to_rh(
            camera_pos,
            Quat::from_euler(EulerRot::YXZ, camera_yaw(tall_aspect), -0.062, 0.0) * Vec3::NEG_Z,
            Vec3::Y,
        );
        let tall = framed_projection(tall_view, tall_fov, tall_aspect, 65, -60, 0, 5);
        assert!((tall.x_axis.x - 1.0779436).abs() < 0.0001);
        assert!((tall.y_axis.y - 0.6063433).abs() < 0.0001);
        assert!((tall.z_axis.x - 0.2072177).abs() < 0.0001);
        assert_eq!(render_size(1280, 720), (732, 412));
        assert_eq!(render_size(900, 1600), (506, 900));
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let mut actor = Asset::load(&root.join("character-5.glb")).unwrap();
        actor.animate(actor.clip("Idle"), 3.0);
        let pose = Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.22937195),
            Vec3::new(-0.34, 0.0, -4.979),
        );
        apply_balcony_rest_pose(&mut actor, pose, 5);
        let wrist = actor
            .nodes
            .iter()
            .position(|node| node.name == "wrist1")
            .unwrap();
        let wrist_position = (pose * actor.nodes[wrist].world).transform_point3(Vec3::ZERO);
        assert!(wrist_position.distance(Vec3::new(0.0019, 1.1022, -5.23)) < 0.015);
        let contact =
            (pose * actor.nodes[wrist].world).transform_point3(Vec3::new(-0.019, -0.066, 0.041));
        let axis = Vec3::new(0.81, 0.54 + 0.041 * (3.0_f32 * 1.2).sin(), 0.31).normalize();
        let tip = contact + axis * 0.071;
        assert!(tip.distance(Vec3::new(0.1202, 1.1614, -5.1689)) < 0.02);
    }

    #[test]
    #[ignore = "requires a GPU adapter and writes PNGs to the system temporary directory"]
    fn gesture_snapshots() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (character, stretch, name) in [
            (0, false, "chin"),
            (1, true, "stretch"),
            (5, false, "ash"),
            (5, false, "phone"),
            (5, false, "phone-reach"),
            (2, false, "vape"),
            (2, false, "pod"),
            (2, false, "rings"),
            (5, false, "pack-opening"),
            (5, false, "pack"),
            (0, false, "pack-new"),
            (5, false, "pack-stow"),
        ] {
            let mut logic = Logic::default();
            let mut settings = logic.saved_settings();
            settings.character = character;
            settings.weather = crate::logic::Weather::Clear;
            settings.season = 2;
            settings.night = true;
            logic.apply_settings(settings);
            logic.advance(0.0);
            logic.time = if name == "rings" || name.starts_with("pack") {
                0.0
            } else {
                2.4
            };
            if name == "phone" {
                logic.phone_progress = 1.0;
            } else if name == "phone-reach" {
                logic.phone_progress = 0.35;
            }
            if name == "pod" {
                logic.habits.sample_pod(1.7);
            } else if name.starts_with("pack") {
                logic.key(winit::keyboard::KeyCode::KeyC);
                let steps = match name {
                    "pack-opening" => 27,
                    "pack" | "pack-new" => 40,
                    _ => 63,
                };
                for _ in 0..steps {
                    logic.advance(1.0 / 30.0);
                }
                logic.camera_zoom = 100;
                logic.camera_x = 0;
                logic.camera_y = 0;
            } else if name == "rings" {
                logic.habits.sample_rings(2.4);
                logic.camera_zoom = 100;
            } else if name == "ash" {
                logic.habits.sample_ash(1.88);
            } else if !name.starts_with("phone") && name != "vape" {
                logic.habits.sample_gesture(stretch, 2.4);
            }
            logic.paused = name != "rings";
            let file = std::env::temp_dir().join(format!("swm-{name}.png"));
            let seconds = if name == "rings" { 1.15 } else { 0.0 };
            pollster::block_on(snapshot(&root, &file, 960, 600, seconds, logic)).unwrap();
            eprintln!("Wrote {}", file.display());
        }
    }

    #[test]
    fn idle_prop_and_hand_gestures_are_continuous_and_restore_the_rest_pose() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        for (character, stretch, duration) in [
            (0, false, 6.8),
            (1, true, 5.55),
            (2, false, 3.8),
            (5, false, 3.4),
        ] {
            let mut actor = Asset::load(&root.join(format!("character-{character}.glb"))).unwrap();
            let placement = Mat4::from_rotation_translation(
                Quat::from_rotation_y(0.22937195),
                Vec3::new(-0.34, 0.0, -4.979),
            );
            let wrists = ["wrist-1", "wrist1"]
                .map(|name| actor.nodes.iter().position(|n| n.name == name).unwrap());
            let mut logic = Logic::default();
            logic.character = character;
            let mut first = None;
            let mut last = None;
            for step in 0..=240 {
                let age = duration * step as f32 / 240.0;
                if character == 5 {
                    logic.habits.sample_ash(age);
                } else if character == 2 {
                    logic.habits.sample_pod(age);
                } else {
                    logic.habits.sample_gesture(stretch, age);
                }
                actor.animate(actor.clip("Idle"), 0.0);
                apply_balcony_pose(&mut actor, &logic, 0.0, [0.0; 2]);
                apply_balcony_rest_pose(&mut actor, placement, character);
                apply_habit_hands(&mut actor, &logic);
                assert!(actor.nodes.iter().all(|n| n.world.is_finite()));
                let hands = wrists
                    .map(|id| (placement * actor.nodes[id].world).transform_point3(Vec3::ZERO));
                if let Some(previous) = last {
                    let previous: [Vec3; 2] = previous;
                    for k in 0..2 {
                        assert!(
                            hands[k].distance(previous[k]) < 0.035,
                            "gesture {stretch}, step {step}, hand {k}"
                        );
                    }
                } else {
                    first = Some(hands);
                }
                last = Some(hands);
            }
            for (a, b) in first.unwrap().into_iter().zip(last.unwrap()) {
                assert!(
                    a.distance(b) < 0.0001,
                    "gesture failed to restore the rail pose"
                );
            }
        }
    }

    #[test]
    fn vape_ring_lift_brings_the_filter_to_the_mouth() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let mut actor = Asset::load(&root.join("character-2.glb")).unwrap();
        let placement = Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.23),
            Vec3::new(-0.34, 0.0, -4.979),
        );
        let mut logic = Logic::default();
        logic.character = 2;
        logic.habits.sample_rings(1.5);
        actor.animate(actor.clip("Idle"), 1.5);
        apply_balcony_pose(&mut actor, &logic, 0.0, [0.0; 2]);
        apply_balcony_rest_pose(&mut actor, placement, 2);
        let lift = logic.habits.ring_lift();
        assert!(lift > 0.95);
        apply_inhale_pose(&mut actor, lift, smooth_range(0.0, 0.32, lift));
        let head = actor.nodes.iter().find(|node| node.name == "head").unwrap();
        let wrist = actor
            .nodes
            .iter()
            .find(|node| node.name == "wrist1")
            .unwrap();
        let mouth_world = placement * head.world;
        let mouth = mouth_world.transform_point3(crate::breath::MOUTH);
        let axis = mouth_world
            .transform_vector3(Vec3::new(0.21, -0.18, 1.0))
            .normalize();
        let contact = (placement * wrist.world).transform_point3(Vec3::new(-0.019, -0.066, 0.041));
        assert!(contact.distance(mouth + axis * 0.033) < 0.03);
    }

    #[test]
    fn phone_lift_moves_prop_and_hand_together_and_reverses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let mut actor = Asset::load(&root.join("character-5.glb")).unwrap();
        let placement = Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.23),
            Vec3::new(-0.34, 0.0, -4.979),
        );
        let wrist = actor.nodes.iter().position(|n| n.name == "wrist1").unwrap();
        let rest = Vec3::new(0.255, 1.077, -5.283);
        let mut previous = None;
        let mut held = None;
        let mut initial_hand = None;
        for i in (0..=100).chain((0..100).rev()) {
            let u = i as f32 / 100.0;
            actor.animate(actor.clip("Idle"), 1.0);
            let logic = Logic::default();
            apply_balcony_pose(&mut actor, &logic, 0.0, [0.0; 2]);
            apply_balcony_rest_pose(&mut actor, placement, 5);
            let (phone, orientation) =
                phone_in_hand(&mut actor, placement, u, 1.0, 5).unwrap_or((rest, Quat::IDENTITY));
            assert!(phone.is_finite() && orientation.is_finite());
            let hand = (placement * actor.nodes[wrist].world).transform_point3(Vec3::ZERO);
            if initial_hand.is_none() {
                initial_hand = Some(hand);
            }
            if i == 100 {
                let frame = orientation * Quat::from_rotation_y(std::f32::consts::PI);
                let grip = phone + frame * Vec3::new(0.068, -0.084, 0.036);
                assert!(hand.distance(grip) < 0.001, "hand missed the phone grip");
            }
            if let Some((before, arm)) = previous {
                let before: Vec3 = before;
                let arm: Vec3 = arm;
                assert!(phone.distance(before) < 0.02);
                assert!(hand.distance(arm) < 0.05);
            }
            previous = Some((phone, hand));
            if i == 100 {
                held = Some(phone);
            }
        }
        assert!(held.unwrap().distance(rest) > 0.20);
        assert!(previous.unwrap().0.distance(rest) < 0.0001);
        assert!(previous.unwrap().1.distance(initial_hand.unwrap()) < 0.0001);
    }

    #[test]
    fn click_uses_the_rendered_pose_and_camera() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let mut actor = Asset::load(&root.join("character-5.glb")).unwrap();
        let mut outfit = Asset::load(&root.join("character-5-casual.glb")).unwrap();
        let mut logic = Logic::default();
        for (width, height, zoom) in [(1280, 720, 50), (1920, 1200, 100), (450, 800, 65)] {
            logic.camera_zoom = zoom;
            let aspect = width as f32 / height as f32;
            let (eye, view, projection) = camera_matrices(&logic, aspect);
            let x = actor_rest_x(aspect);
            let placement = Mat4::from_rotation_translation(
                Quat::from_rotation_y((0.02 - x).atan2(1.023) - 0.109),
                Vec3::new(x, 0.0, -4.979),
            );
            actor.animate(actor.clip("Idle"), 1.0);
            apply_balcony_pose(&mut actor, &logic, 0.0, [0.0; 2]);
            apply_balcony_rest_pose(&mut actor, placement, 5);
            outfit.apply_pose_from(&actor).unwrap();
            let phone = Vec3::new(0.255, 1.077, -5.283);
            let picking =
                Picking::new(width, height, eye, projection, view, phone, placement, 5, 0);
            let project = |p| (projection * view).project_point3(p).truncate().to_array();
            let head = actor.nodes.iter().find(|n| n.name == "head").unwrap();
            let face = (placement * head.world).transform_point3(Vec3::new(0.0, -0.032, 0.122));
            assert_eq!(picking.pick(project(phone), &outfit), Pick::Phone);
            assert_eq!(picking.pick(project(face), &outfit), Pick::Actor);
            assert_eq!(picking.pick([0.96, 0.96], &outfit), Pick::Background);
        }
    }

    #[test]
    fn both_inhales_follow_the_animated_head_for_every_character() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        for character in 0..6 {
            let mut actor = Asset::load(&root.join(format!("character-{character}.glb"))).unwrap();
            let wrist = actor
                .nodes
                .iter()
                .position(|node| node.name == "wrist1")
                .unwrap();
            let head = actor
                .nodes
                .iter()
                .position(|node| node.name == "head")
                .unwrap();
            let mut logic = Logic::default();
            logic.character = character;
            logic.key(winit::keyboard::KeyCode::KeyC);
            let mut last = None;
            let mut samples = [0; 2];
            for frame in 0..=360 {
                let age = frame as f32 / 30.0;
                logic.time = age;
                let turn = smoking_turn(age);
                let z = -4.979 + 0.076 * turn;
                let yaw = 0.36_f32.atan2(-3.956 - z) - 0.109
                    + (std::f32::consts::FRAC_PI_4 + 0.109) * turn;
                let placement = Mat4::from_rotation_translation(
                    Quat::from_rotation_y(yaw),
                    Vec3::new(-0.34, 0.0, z),
                );
                actor.animate(actor.clip("Idle"), age);
                apply_balcony_pose(&mut actor, &logic, turn, [0.0; 2]);
                apply_balcony_rest_pose(&mut actor, placement, character);
                apply_smoking_pose(&mut actor, age);
                let contact = (placement * actor.nodes[wrist].world)
                    .transform_point3(Vec3::new(-0.019, -0.066, 0.041));
                if let Some(prev) = last {
                    let step = contact.distance(prev);
                    assert!(
                        step < 0.06,
                        "character {character}, frame {frame}: hand moved {step} m"
                    );
                }
                last = Some(contact);
                if smoking_lift(age) > 0.999 {
                    let world = placement * actor.nodes[head].world;
                    let mouth = world.transform_point3(crate::breath::MOUTH);
                    let axis = world
                        .transform_vector3(Vec3::new(0.21, -0.18, 1.0))
                        .normalize();
                    let error = contact.distance(mouth + axis * 0.033);
                    assert!(
                        error < 0.03,
                        "character {character}, frame {frame}: grip error {error} m"
                    );
                    samples[usize::from(age > 5.5)] += 1;
                }
            }
            assert!(samples.iter().all(|n| *n > 18));
        }
    }

    #[test]
    fn smoking_arm_moves_continuously_and_returns_to_the_rail() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let mut actor = Asset::load(&root.join("character-5.glb")).unwrap();
        let placement = Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.22937195),
            Vec3::new(-0.34, 0.0, -4.979),
        );
        let wrist = actor
            .nodes
            .iter()
            .position(|node| node.name == "wrist1")
            .unwrap();
        let pinch = Vec3::new(-0.019, -0.066, 0.041);
        let mut first = None;
        let mut previous = None;
        for step in 0..=120 {
            actor.animate(actor.clip("Idle"), 2.0);
            apply_balcony_rest_pose(&mut actor, placement, 5);
            apply_smoking_pose(&mut actor, step as f32 * 0.1);
            let contact = actor.nodes[wrist].world.transform_point3(pinch);
            assert!(contact.is_finite());
            if let Some(previous) = previous {
                assert!(
                    contact.distance(previous) < 0.12,
                    "smoking arm jumped at step {step}: {previous:?} -> {contact:?}"
                );
            } else {
                first = Some(contact);
            }
            previous = Some(contact);
        }
        assert!(first.unwrap().distance(previous.unwrap()) < 0.001);
    }
}

fn smooth_range(a: f32, b: f32, value: f32) -> f32 {
    smooth(((value - a) / (b - a)).clamp(0.0, 1.0))
}

fn smooth(value: f32) -> f32 {
    value * value * (3.0 - 2.0 * value)
}

fn render_size(width: u32, height: u32) -> (u32, u32) {
    let aspect = width.max(1) as f32 / height.max(1) as f32;
    let h = (540.0 / aspect).clamp(412.0, 900.0).round() as u32;
    let w = (aspect * h as f32).min(1152.0).round() as u32;
    (w.max(1), h.max(1))
}

fn frame_target(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> FrameTarget {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("low resolution scene frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    FrameTarget {
        _texture: texture,
        view,
        width,
        height,
    }
}

fn post_bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    camera: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("postprocess linear sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("postprocess input bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: camera.as_entire_binding(),
            },
        ],
    })
}

fn collect_draws(
    asset: &Asset,
    model_index: usize,
    placement: Mat4,
    snow: f32,
    bytes: &mut [u8],
    draws: &mut Vec<Draw>,
    stride: u64,
    view: Mat4,
) -> Result<()> {
    let (_, camera_rotation, _) = view.inverse().to_scale_rotation_translation();
    for (i, primitive) in asset.primitives.iter().enumerate() {
        if !asset.visible(primitive.node, snow)
            || asset.nodes[primitive.node].replaced_glow
            || primitive.points
        {
            continue;
        }
        let offset = draws.len() as u64 * stride;
        anyhow::ensure!(
            offset + size_of::<ObjectUniform>() as u64 <= bytes.len() as u64,
            "scene exceeds {MAX_DRAWS} draw calls"
        );
        let matrices = asset.joint_matrices(primitive.node, primitive.skin);
        let model = placement * asset.nodes[primitive.node].world;
        let model = if asset.nodes[primitive.node].billboard {
            let (scale, _, position) = model.to_scale_rotation_translation();
            Mat4::from_scale_rotation_translation(scale, camera_rotation, position)
        } else {
            model
        };
        let uniform = ObjectUniform {
            model: model.to_cols_array_2d(),
            joints: matrices.map(|m| m.to_cols_array_2d()),
            color: match asset.nodes[primitive.node].tint {
                Some(tint)
                    if matches!(
                        asset.nodes[primitive.node].role,
                        SceneRole::BeaconLamp | SceneRole::VapeLed
                    ) =>
                {
                    tint
                }
                Some(tint) => std::array::from_fn(|i| tint[i] * primitive.color[i]),
                None => primitive.color,
            },
        };
        bytes[offset as usize..offset as usize + size_of::<ObjectUniform>()]
            .copy_from_slice(bytemuck::bytes_of(&uniform));
        draws.push(Draw {
            asset: model_index,
            primitive: i,
            offset: offset as u32,
            transparent: primitive.transparent,
            render_order: asset.nodes[primitive.node].render_order,
            view_depth: view.transform_point3(model.transform_point3(Vec3::ZERO)).z,
            casts_shadow: !primitive.transparent
                && primitive
                    .vertices
                    .first()
                    .is_some_and(|vertex| vertex.ink_mode > -100.0 && vertex.ink_mode < 99.0),
        });
    }
    Ok(())
}

impl Loaded {
    fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture_layout: &wgpu::BindGroupLayout,
        path: &Path,
        flip_faces: bool,
    ) -> Result<Self> {
        let asset = crate::assets::load(path)?;
        let textures = asset
            .images
            .iter()
            .map(|img| {
                // The editor's hand-written GLB and GLTFExporter use opposite
                // UV conventions. Outfit meshes need vertically flipped
                // expression images from the editor GLB.
                let flipped =
                    if flip_faces && (img.name == "awake" || img.name.starts_with("face-")) {
                        let row = img.width as usize * 4;
                        img.rgba
                            .chunks_exact(row)
                            .rev()
                            .flat_map(|pixels| pixels.iter().copied())
                            .collect::<Vec<_>>()
                    } else {
                        Vec::new()
                    };
                gpu_texture(
                    device,
                    queue,
                    texture_layout,
                    img.width,
                    img.height,
                    if flipped.is_empty() {
                        &img.rgba
                    } else {
                        &flipped
                    },
                )
            })
            .collect();
        let hands = if path
            .file_stem()
            .and_then(|v| v.to_str())
            .is_some_and(|s| s.starts_with("character-") && s.matches('-').count() == 2)
        {
            Some(
                crate::hands::Hands::new(&asset)
                    .with_context(|| format!("hands in {}", path.display()))?,
            )
        } else {
            None
        };
        let primitives = asset
            .primitives
            .iter()
            .enumerate()
            .map(|(id, p)| {
                let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("mesh vertices"),
                    contents: bytemuck::cast_slice(&p.vertices),
                    usage: if matches!(asset.nodes[p.node].role, SceneRole::Tail)
                        || hands.as_ref().is_some_and(|h| h.contains(id))
                    {
                        wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST
                    } else {
                        wgpu::BufferUsages::VERTEX
                    },
                });
                let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("mesh indices"),
                    contents: bytemuck::cast_slice(&p.indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
                GpuPrimitive {
                    vertex,
                    index,
                    count: p.indices.len() as u32,
                }
            })
            .collect();
        Ok(Self {
            hands,
            asset,
            textures,
            primitives,
        })
    }
}

fn gpu_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> GpuTexture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("GLB base color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // The wallpaper samples CanvasTexture and painted atlas bytes directly.
        // Its lighting and grade operate on these values before UNORM output.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("nearest repeated"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("texture bind"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    GpuTexture {
        _texture: texture,
        _view: view,
        bind,
    }
}

fn depth_target(device: &wgpu::Device, width: u32, height: u32) -> DepthTarget {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    DepthTarget {
        _texture: texture,
        view,
    }
}

fn shadow_texture(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("directional shadow depth"),
            size: wgpu::Extent3d {
                width: 2048,
                height: 2048,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x2,
        3 => Float32x4, 4 => Uint32x4, 5 => Float32x4, 6 => Float32
    ];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let transparent = blend.is_some();
    let additive = blend.is_some_and(|b| b.color.dst_factor == wgpu::BlendFactor::One);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if additive {
            "additive lights"
        } else if transparent {
            "transparent"
        } else {
            "opaque"
        }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex_main"),
            buffers: &[vertex_layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if additive {
                "additive_main"
            } else {
                "fragment_main"
            }),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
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
            depth_write_enabled: !transparent,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}
