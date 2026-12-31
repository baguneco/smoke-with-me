use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec3};
use gltf::animation::util::ReadOutputs;
use std::path::Path;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub joints: [u32; 4],
    pub weights: [f32; 4],
    pub ink_mode: f32,
}

pub struct Primitive {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub node: usize,
    pub skin: Option<usize>,
    pub image: Option<usize>,
    pub face: bool,
    pub color: [f32; 4],
    pub transparent: bool,
    pub points: bool,
}

#[derive(Clone, Copy)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}
impl Transform {
    fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct NodeExtras {
    source_name: String,
    source_type: String,
    source_visible: Option<bool>,
    replaced_glow: bool,
    additive: bool,
    render_order: i32,
    unlit: bool,
    source_role: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(tag = "sourceRole", rename_all = "camelCase")]
pub enum SceneRole {
    Apartments {
        #[serde(rename = "windowStates")]
        states: Vec<u8>,
    },
    RoadReflection {
        strength: f32,
    },
    CrossLight {
        room: Option<usize>,
        #[serde(default)]
        large: bool,
    },
    BeaconLamp,
    BeaconGlow,
    Snowbanks,
    PhoneShade,
    VapeLed,
    CigaretteTip,
    Pack,
    PackLid,
    Tail,
    Sky,
    #[serde(other)]
    Other,
}

pub struct Node {
    pub name: String,
    pub source_name: String,
    pub parent: Option<usize>,
    pub base: Transform,
    pub local: Transform,
    pub world: Mat4,
    pub visible: bool,
    pub billboard: bool,
    pub replaced_glow: bool,
    pub role: SceneRole,
    pub additive: bool,
    pub render_order: i32,
    pub unlit: bool,
    pub tint: Option<[f32; 4]>,
}

pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Mat4>,
}

pub enum TrackValues {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}
pub struct Track {
    pub node: usize,
    pub times: Vec<f32>,
    pub values: TrackValues,
    pub step: bool,
}
pub struct Clip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<Track>,
}

pub struct Image {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Asset {
    pub nodes: Vec<Node>,
    pub primitives: Vec<Primitive>,
    pub skins: Vec<Skin>,
    pub clips: Vec<Clip>,
    pub images: Vec<Image>,
}

impl Asset {
    pub fn load(path: &Path) -> Result<Self> {
        let (document, buffers, images) =
            gltf::import(path).with_context(|| format!("loading {}", path.display()))?;
        let mut nodes: Vec<Node> = document
            .nodes()
            .map(|n| -> Result<Node> {
                let (t, r, s) = n.transform().decomposed();
                let transform = Transform {
                    translation: Vec3::from_array(t),
                    rotation: Quat::from_array(r).normalize(),
                    scale: Vec3::from_array(s),
                };
                let extras: NodeExtras = n
                    .extras()
                    .as_ref()
                    .map(|raw| serde_json::from_str(raw.get()))
                    .transpose()
                    .with_context(|| {
                        format!("invalid extras on node {} in {}", n.index(), path.display())
                    })?
                    .unwrap_or_default();
                Ok(Node {
                    name: n.name().unwrap_or_default().to_owned(),
                    source_name: extras.source_name,
                    parent: None,
                    base: transform,
                    local: transform,
                    world: Mat4::IDENTITY,
                    visible: extras.source_visible.unwrap_or(true),
                    billboard: extras.source_type == "Sprite",
                    replaced_glow: extras.replaced_glow,
                    role: if extras.source_role.is_some() {
                        serde_json::from_str(n.extras().as_ref().unwrap().get()).with_context(
                            || {
                                format!(
                                    "invalid sourceRole on node {} in {}",
                                    n.index(),
                                    path.display()
                                )
                            },
                        )?
                    } else {
                        SceneRole::Other
                    },
                    additive: extras.additive,
                    render_order: extras.render_order,
                    unlit: extras.unlit,
                    tint: None,
                })
            })
            .collect::<Result<_>>()?;
        for node in document.nodes() {
            for child in node.children() {
                nodes[child.index()].parent = Some(node.index());
            }
        }
        let mut primitives = Vec::new();
        for node in document.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            for p in mesh.primitives() {
                let reader = p.reader(|b| Some(&buffers[b.index()]));
                let material = p.material();
                let positions: Vec<_> = reader
                    .read_positions()
                    .context("missing POSITION")?
                    .collect();
                let normals: Vec<_> = reader
                    .read_normals()
                    .map(|x| x.collect())
                    .unwrap_or_else(|| vec![[0.0, 0.0, 1.0]; positions.len()]);
                let uvs: Vec<_> = reader
                    .read_tex_coords(0)
                    .map(|x| x.into_f32().collect())
                    .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
                let colors: Vec<_> = reader
                    .read_colors(0)
                    .map(|x| x.into_rgba_f32().collect())
                    .unwrap_or_else(|| vec![[1.0; 4]; positions.len()]);
                let joints: Vec<_> = reader
                    .read_joints(0)
                    .map(|x| x.into_u16().collect())
                    .unwrap_or_else(|| vec![[0; 4]; positions.len()]);
                let weights: Vec<_> = reader
                    .read_weights(0)
                    .map(|x| x.into_f32().collect())
                    .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; positions.len()]);
                // The editor's skinned GLBs have no custom ink tag. Recover
                // the source shader branch from the exported material name.
                let default_ink_mode = if nodes[node.index()].unlit {
                    -5.0
                } else if node.skin().is_some() {
                    match material.name() {
                        Some("awake") => -4.0,
                        Some("locks") => -3.25,
                        _ => -3.0,
                    }
                } else {
                    -3.0
                };
                let mut modes: Vec<f32> = p
                    .get(&gltf::mesh::Semantic::Extras("INKMODE".to_owned()))
                    .and_then(|a| {
                        gltf::accessor::Iter::<f32>::new(a, |b| Some(&buffers[b.index()]))
                    })
                    .map(|x| x.collect())
                    .unwrap_or_else(|| vec![default_ink_mode; positions.len()]);
                anyhow::ensure!(
                    normals.len() == positions.len()
                        && uvs.len() == positions.len()
                        && colors.len() == positions.len()
                        && joints.len() == positions.len()
                        && weights.len() == positions.len()
                        && modes.len() == positions.len(),
                    "inconsistent GLB vertex attribute counts in {}",
                    path.display()
                );
                if let SceneRole::Apartments { states } = &nodes[node.index()].role {
                    anyhow::ensure!(
                        positions.len() == states.len() * 4
                            && states.iter().all(|&state| state <= 2),
                        "invalid apartment pane data in {}",
                        path.display()
                    );
                    for (id, quad) in modes.chunks_exact_mut(4).enumerate() {
                        quad.fill(-100.0 - id as f32);
                    }
                }
                let vertices = positions
                    .iter()
                    .enumerate()
                    .map(|(i, pos)| Vertex {
                        position: *pos,
                        normal: normals[i],
                        uv: uvs[i],
                        color: colors[i],
                        joints: joints[i].map(u32::from),
                        weights: weights[i],
                        ink_mode: modes[i],
                    })
                    .collect();
                let indices = reader
                    .read_indices()
                    .map(|x| x.into_u32().collect())
                    .unwrap_or_else(|| (0..positions.len() as u32).collect());
                let pbr = material.pbr_metallic_roughness();
                primitives.push(Primitive {
                    vertices,
                    indices,
                    node: node.index(),
                    skin: node.skin().map(|s| s.index()),
                    image: pbr
                        .base_color_texture()
                        .map(|t| t.texture().source().index()),
                    face: material.name() == Some("awake"),
                    color: pbr.base_color_factor(),
                    transparent: material.alpha_mode() == gltf::material::AlphaMode::Blend,
                    points: p.mode() == gltf::mesh::Mode::Points,
                });
            }
        }
        let skins = document
            .skins()
            .map(|skin| -> Result<Skin> {
                let joints: Vec<_> = skin.joints().map(|j| j.index()).collect();
                anyhow::ensure!(
                    joints.len() <= 32,
                    "skin has {} joints, GPU supports 32",
                    joints.len()
                );
                let reader = skin.reader(|b| Some(&buffers[b.index()]));
                let inverse_bind = reader
                    .read_inverse_bind_matrices()
                    .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                    .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
                anyhow::ensure!(
                    inverse_bind.len() == joints.len(),
                    "mismatched inverse bind matrices in {}",
                    path.display()
                );
                Ok(Skin {
                    joints,
                    inverse_bind,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        for p in &primitives {
            if let Some(skin) = p.skin {
                let count = skins[skin].joints.len();
                anyhow::ensure!(
                    p.vertices
                        .iter()
                        .all(|v| v.joints.iter().all(|&j| (j as usize) < count)),
                    "bad joint reference in {}",
                    path.display()
                );
            }
        }
        let clips = document
            .animations()
            .map(|a| {
                let mut tracks = Vec::new();
                let mut duration = 0.0_f32;
                for channel in a.channels() {
                    let reader = channel.reader(|b| Some(&buffers[b.index()]));
                    let Some(times) = reader.read_inputs() else {
                        continue;
                    };
                    let times: Vec<f32> = times.collect();
                    duration = duration.max(*times.last().unwrap_or(&0.0));
                    let Some(out) = reader.read_outputs() else {
                        continue;
                    };
                    let values = match out {
                        ReadOutputs::Translations(it) => {
                            TrackValues::Translation(it.map(Vec3::from_array).collect())
                        }
                        ReadOutputs::Rotations(it) => TrackValues::Rotation(
                            it.into_f32()
                                .map(|x| Quat::from_array(x).normalize())
                                .collect(),
                        ),
                        ReadOutputs::Scales(it) => {
                            TrackValues::Scale(it.map(Vec3::from_array).collect())
                        }
                        ReadOutputs::MorphTargetWeights(_) => continue,
                    };
                    tracks.push(Track {
                        node: channel.target().node().index(),
                        times,
                        values,
                        step: channel.sampler().interpolation()
                            == gltf::animation::Interpolation::Step,
                    });
                }
                Clip {
                    name: a.name().unwrap_or("animation").to_owned(),
                    duration,
                    tracks,
                }
            })
            .collect();
        let images = document
            .images()
            .zip(images)
            .map(|(source, i)| -> Result<Image> {
                use gltf::image::Format;
                let rgba = match i.format {
                    Format::R8G8B8A8 => i.pixels,
                    Format::R8G8B8 => i
                        .pixels
                        .chunks_exact(3)
                        .flat_map(|p| [p[0], p[1], p[2], 255])
                        .collect(),
                    Format::R8 => i.pixels.into_iter().flat_map(|p| [p, p, p, 255]).collect(),
                    Format::R8G8 => i
                        .pixels
                        .chunks_exact(2)
                        .flat_map(|p| [p[0], p[1], 0, 255])
                        .collect(),
                    other => anyhow::bail!("unsupported GLB image format: {other:?}"),
                };
                Ok(Image {
                    name: source.name().unwrap_or_default().to_owned(),
                    width: i.width,
                    height: i.height,
                    rgba,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut asset = Self {
            nodes,
            primitives,
            skins,
            clips,
            images,
        };
        asset.update_world();
        Ok(asset)
    }

    pub fn clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|c| c.name == name)
    }

    pub fn apply_pose_from(&mut self, actor: &Asset) -> Result<()> {
        let skin = self.skins.first().context("outfit has no skeleton")?;
        let actor_skin = actor.skins.first().context("actor has no skeleton")?;
        for &joint in &skin.joints {
            let name = &self.nodes[joint].name;
            let source = actor_skin
                .joints
                .iter()
                .copied()
                .find(|&index| actor.nodes[index].name == *name)
                .with_context(|| format!("outfit joint {name} has no matching actor joint"))?;
            self.nodes[joint].local = actor.nodes[source].local;
        }
        self.update_world();
        Ok(())
    }

    pub fn animate(&mut self, clip: Option<usize>, time: f32) {
        for node in &mut self.nodes {
            node.local = node.base;
        }
        if let Some(clip) = clip.and_then(|i| self.clips.get(i)) {
            let t = if clip.duration > 0.0 {
                time.rem_euclid(clip.duration)
            } else {
                0.0
            };
            for track in &clip.tracks {
                if track.times.is_empty() {
                    continue;
                }
                let end = track
                    .times
                    .partition_point(|x| *x < t)
                    .min(track.times.len() - 1);
                let start = end.saturating_sub(1);
                let alpha = if track.step || end == start {
                    0.0
                } else {
                    ((t - track.times[start]) / (track.times[end] - track.times[start]).max(1e-6))
                        .clamp(0.0, 1.0)
                };
                let local = &mut self.nodes[track.node].local;
                match &track.values {
                    TrackValues::Translation(v) => local.translation = v[start].lerp(v[end], alpha),
                    TrackValues::Rotation(v) => local.rotation = v[start].slerp(v[end], alpha),
                    TrackValues::Scale(v) => local.scale = v[start].lerp(v[end], alpha),
                }
            }
        }
        self.update_world();
    }

    pub fn update_world(&mut self) {
        // glTF node indices are not guaranteed to be in parent-first order.
        let mut done = vec![false; self.nodes.len()];
        for i in 0..self.nodes.len() {
            self.update_node(i, &mut done);
        }
    }

    fn update_node(&mut self, i: usize, done: &mut [bool]) {
        if done[i] {
            return;
        }
        let parent = self.nodes[i].parent;
        if let Some(p) = parent {
            self.update_node(p, done);
        }
        self.nodes[i].world = parent
            .map(|p| self.nodes[p].world)
            .unwrap_or(Mat4::IDENTITY)
            * self.nodes[i].local.matrix();
        done[i] = true;
    }

    pub fn visible(&self, mut i: usize, snow: f32) -> bool {
        loop {
            if !self.nodes[i].visible
                || matches!(self.nodes[i].role, SceneRole::Snowbanks) && snow <= 0.025
            {
                return false;
            }
            match self.nodes[i].parent {
                Some(parent) => i = parent,
                None => return true,
            }
        }
    }

    pub fn joint_matrices(&self, node: usize, skin: Option<usize>) -> [Mat4; 32] {
        let mut matrices = [Mat4::IDENTITY; 32];
        if let Some(skin) = skin.and_then(|i| self.skins.get(i)) {
            let inverse_mesh = self.nodes[node].world.inverse();
            for (i, (&joint, &bind)) in skin
                .joints
                .iter()
                .zip(&skin.inverse_bind)
                .enumerate()
                .take(32)
            {
                matrices[i] = inverse_mesh * self.nodes[joint].world * bind;
            }
        }
        matrices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_assets_have_expected_geometry_and_clips() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let scene = Asset::load(&root.join("scene.glb")).unwrap();
        assert!(scene.primitives.len() >= 700);
        let street = &scene.clips[scene.clip("Street_42s").unwrap()];
        assert_eq!(street.tracks.len(), 13);
        for track in &street.tracks {
            let node = &scene.nodes[track.node];
            assert!(
                match &track.values {
                    TrackValues::Translation(v) =>
                        matches!(
                            node.source_name.as_str(),
                            "轿车" | "面包车" | "小货车" | "海岸通 · 普通" | "救护车"
                        ) && v
                            .iter()
                            .all(|p| (p.y - node.base.translation.y).abs() < 0.0001
                                && (p.z - node.base.translation.z).abs() < 0.0001),
                    TrackValues::Scale(_) => matches!(node.role, SceneRole::BeaconGlow),
                    _ => false,
                },
                "unhandled street track on {}",
                node.name
            );
        }
        assert!(scene.nodes.iter().any(|n| !n.visible));
        assert!(scene
            .primitives
            .iter()
            .any(|p| p.vertices.iter().any(|v| v.ink_mode > 99.0)));
        assert!(scene
            .primitives
            .iter()
            .any(|p| p.vertices.iter().any(|v| v.ink_mode < -1.5)));
        let windows = scene
            .primitives
            .iter()
            .find(|p| scene.nodes[p.node].source_name == "对面公寓 · 夜灯")
            .unwrap();
        assert_eq!(windows.vertices.len(), 530 * 4);
        assert_eq!(windows.vertices[0].ink_mode, -100.0);
        assert_eq!(windows.vertices.last().unwrap().ink_mode, -629.0);
        let cigarette = Asset::load(&root.join("cigarette.glb")).unwrap();
        assert_eq!(cigarette.primitives.len(), 5);
        for i in 0..6 {
            let mut actor = Asset::load(&root.join(format!("character-{i}.glb"))).unwrap();
            assert!(!actor.skins.is_empty());
            assert!(actor.clip("Idle").is_some());
            assert!(actor.clip("Hello").is_some());
            let gazes = actor
                .images
                .iter()
                .filter(|image| image.name.starts_with("face-look"))
                .collect::<Vec<_>>();
            assert_eq!(gazes.len(), 15, "character {i} is missing gaze textures");
            let distinct = gazes
                .iter()
                .map(|image| image.rgba.as_slice())
                .collect::<std::collections::HashSet<_>>()
                .len();
            assert_eq!(distinct, if i == 4 { 1 } else { 15 });
            actor.animate(actor.clip("Hello"), 1.0);
            assert!(actor.nodes.iter().all(|n| n.world.is_finite()));
            for variant in ["casual", "winter", "summer"] {
                let mut outfit =
                    Asset::load(&root.join(format!("character-{i}-{variant}.glb"))).unwrap();
                assert!(outfit.primitives.iter().all(|p| p.skin.is_some()));
                outfit.apply_pose_from(&actor).unwrap();
                assert!(outfit.nodes.iter().all(|n| n.world.is_finite()));
                assert!(outfit.primitives.iter().any(|p| p.face));
                let placement = Mat4::from_rotation_translation(
                    Quat::from_rotation_y(0.22937195),
                    Vec3::new(-0.34, 0.0, -4.979),
                );
                let tail =
                    crate::tail::pose(&mut outfit, placement, i, 0.0839881, 1.6, 0.0).unwrap();
                let p = &outfit.primitives[tail];
                let v = p.vertices.last().unwrap();
                let transform = placement
                    * outfit.nodes[p.node].world
                    * outfit.joint_matrices(p.node, p.skin)[v.joints[0] as usize];
                let tip = transform.transform_point3(Vec3::from_array(v.position));
                assert!(
                    tip.is_finite() && tip.x < -0.5 && tip.y > 0.9,
                    "{i} {variant}: {tip:?}"
                );
                if i == 5 {
                    let reference = Vec3::new(-0.7640814, 1.222367, -5.14597);
                    assert!(tip.distance(reference) < 0.001, "{variant}: {tip:?}");
                }
                for primitive in &outfit.primitives {
                    let matrices = outfit.joint_matrices(primitive.node, primitive.skin);
                    assert!(matrices.iter().all(|m| m.is_finite()));
                }
            }
        }
    }
}
