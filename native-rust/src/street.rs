use crate::{
    logic::{Logic, Weather},
    model::{Asset, SceneRole},
    traffic::TrafficFrame,
};
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::TAU;

struct Room {
    position: Vec3,
    on: bool,
    extra: bool,
    ready: f32,
}

struct Crossing {
    room: usize,
    start: f32,
    duration: f32,
    right: bool,
}

pub struct Street {
    rooms: Vec<Room>,
    chime: [usize; 4],
    glass: Vec<usize>,
    pub levels: [[f32; 4]; 256],
    last: f32,
    previous: Option<usize>,
    moving: Option<Crossing>,
    change_at: f32,
    walk_at: f32,
    rng: u32,
}

impl Street {
    pub fn new(asset: &Asset) -> Result<Self> {
        let pane = asset
            .primitives
            .iter()
            .find(|p| matches!(asset.nodes[p.node].role, SceneRole::Apartments { .. }))
            .context(
                "scene.glb lacks apartment data, rebuild with node export/export.mjs --scene-only",
            )?;
        let node = &asset.nodes[pane.node];
        let SceneRole::Apartments { states } = &node.role else {
            unreachable!()
        };
        let mut levels = [[0.0; 4]; 256];
        ensure!(
            states.len() <= levels.len() * 4,
            "too many apartment windows"
        );
        let rooms = pane
            .vertices
            .chunks_exact(4)
            .enumerate()
            .map(|(i, quad)| {
                let center =
                    (Vec3::from_array(quad[0].position) + Vec3::from_array(quad[2].position)) * 0.5;
                let on = states[i] == 1;
                levels[i / 4][i % 4] = if on { 1.0 } else { 0.0 };
                Room {
                    position: node.world.transform_point3(center),
                    on,
                    extra: states[i] == 2,
                    ready: 0.0,
                }
            })
            .collect();
        for n in &asset.nodes {
            if let SceneRole::CrossLight { room: Some(id), .. } = n.role {
                ensure!(
                    id < states.len(),
                    "cross light references missing room {id}"
                );
            }
        }
        let cord = asset
            .nodes
            .iter()
            .position(|n| n.source_name == "夏日风铃")
            .context("missing summer wind chime")?;
        let mut chime = [cord; 4];
        for i in 1..4 {
            chime[i] = asset
                .nodes
                .iter()
                .position(|n| n.parent == Some(chime[i - 1]) && !n.unlit)
                .context("missing wind chime joint")?;
        }
        let glass = asset
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| n.parent.filter(|p| chime.contains(p) && n.unlit).map(|_| i))
            .collect();
        let mut street = Self {
            chime,
            glass,
            rooms,
            levels,
            last: 0.0,
            previous: None,
            moving: None,
            change_at: 0.0,
            walk_at: 0.0,
            rng: 0xa92e_71cd,
        };
        street.change_at = street.range(4.0, 8.0);
        street.walk_at = street.range(9.0, 16.0);
        Ok(street)
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + (high - low) * ((self.rng >> 8) as f32 / 16_777_216.0)
    }

    fn level(&self, id: usize) -> f32 {
        self.levels[id / 4][id % 4]
    }

    fn choose(&mut self, view_proj: Mat4, walking: bool) -> Option<usize> {
        let mut best = None;
        let mut highest = -1.0;
        for i in 0..self.rooms.len() {
            let room = &self.rooms[i];
            if self.previous == Some(i)
                || self.moving.as_ref().is_some_and(|w| w.room == i)
                || room.ready > self.last
                || (walking && self.level(i) < 0.94)
            {
                continue;
            }
            let p = room.position;
            if p.y < 0.63 || (9.4..10.9).contains(&p.x) || (p.x - 3.38).abs() < 0.24 {
                continue;
            }
            let clip = view_proj * p.extend(1.0);
            if clip.w <= 0.0 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            if !(0.016..=0.9).contains(&ndc.x) || !(-0.06..=0.72).contains(&ndc.y) {
                continue;
            }
            let score = self.range(0.0, 1.0);
            if score > highest {
                highest = score;
                best = Some(i);
            }
        }
        best
    }

    pub fn update_windows(&mut self, logic: &Logic, view_proj: Mat4) -> [f32; 4] {
        let time = logic.time;
        let dt = (time - self.last).clamp(0.0, 0.08);
        self.last = time;
        if time >= self.change_at {
            if let Some(i) = self.choose(view_proj, false) {
                self.rooms[i].on = self.level(i) < 0.5;
                self.rooms[i].extra = false;
                self.rooms[i].ready = time + 32.0;
                self.previous = Some(i);
            }
            self.change_at = time + self.range(5.5, 11.0);
        }
        if self.moving.is_none() && time >= self.walk_at {
            if let Some(room) = self.choose(view_proj, true) {
                self.moving = Some(Crossing {
                    room,
                    start: time,
                    duration: self.range(2.15, 3.22),
                    right: self.range(0.0, 1.0) < 0.5,
                });
            } else {
                self.walk_at = time + 3.0;
            }
        }
        let mut walker = [-1.0, 0.0, 0.0, 0.0];
        if let Some(w) = &self.moving {
            let u = (time - w.start) / w.duration;
            if u >= 1.0 {
                self.rooms[w.room].ready = time + 18.0;
                self.previous = Some(w.room);
                self.moving = None;
                self.walk_at = time + self.range(14.0, 32.0);
            } else {
                walker = [
                    w.room as f32,
                    -0.27 + 1.54 * if w.right { u } else { 1.0 - u },
                    4.0 * TAU * u,
                    0.0,
                ];
            }
        }
        let ambient = logic.dark.max(logic.rain() * 0.79);
        for (i, room) in self.rooms.iter().enumerate() {
            let threshold = 0.29 + 0.061 * (i % 7) as f32;
            let level = if room.on || self.moving.as_ref().is_some_and(|w| w.room == i) {
                1.0
            } else if room.extra {
                smooth_range(threshold, threshold + 0.26, ambient)
            } else {
                0.0
            };
            let sleeper = (i * 53 % 101) as f32 / 101.0;
            let fade = smooth_range(0.08 + 0.78 * sleeper, 0.21 + 0.78 * sleeper, logic.late);
            let target = level * (1.0 - fade * if sleeper < 0.16 { 0.25 } else { 1.0 });
            let power = &mut self.levels[i / 4][i % 4];
            *power += (target - *power).clamp(-dt * 2.9, dt * 3.8);
        }
        walker
    }

    pub fn update_chime(&self, asset: &mut Asset, logic: &Logic, projection: Mat4, yaw: f32) {
        let [cord, _, tongue, slip] = self.chime;
        let strength = logic.chime_strength();
        asset.nodes[cord].visible = strength > 0.006;
        if !asset.nodes[cord].visible {
            return;
        }
        asset.nodes[cord].local.translation = Vec3::new(
            0.02 + 1.25 * (0.81 / projection.x_axis.x + yaw),
            1.78 + 0.896 / projection.y_axis.y,
            -5.21,
        );
        let angle = logic.chime_angle;
        asset.nodes[cord].local.rotation = Quat::from_rotation_z(angle * 0.13);
        asset.nodes[tongue].local.rotation = Quat::from_rotation_z(angle * 0.45);
        asset.nodes[slip].local.rotation = Quat::from_rotation_y(-0.31 + logic.flutter() * 0.36)
            * Quat::from_rotation_z(angle * 0.78);
        let value = 1.0 - 0.43 * logic.dark;
        for &mesh in &self.glass {
            asset.nodes[mesh].tint = Some([value, value, value, strength]);
        }
    }

    pub fn update_lights(&self, asset: &mut Asset, logic: &Logic, traffic: &TrafficFrame) {
        let [warm, cool, ..] = logic.look_weights();
        let strength = warm + cool;
        let blue = if strength > 0.0 { cool / strength } else { 0.0 };
        let mut star = 0;
        let mut runoff = None;
        let mut drop = 0;
        for (id, node) in asset.nodes.iter_mut().enumerate() {
            if node.source_name == "Runoff" {
                runoff = Some(id);
                node.visible = logic.puddles > 0.02 && logic.weather != Weather::Snow;
            } else if runoff.is_some() && node.parent == runoff {
                let f = (logic.time * 0.67 + drop as f32 * 0.378).fract();
                node.visible = (drop as f32) < 35.0 * logic.puddles;
                node.local.translation = Vec3::new(
                    -1.12 + 2.24 * ((drop * 17) % 35) as f32 / 35.0,
                    1.067 - 0.32 * ((f - 0.61).max(0.0) * 2.57).powi(2),
                    -5.218,
                );
                node.local.scale.y = 0.003 + 0.009 * f;
                drop += 1;
            }
            match node.role {
                SceneRole::RoadReflection { strength } => {
                    node.visible = logic.puddles > 0.001;
                    node.tint = Some([
                        1.0,
                        1.0,
                        1.0,
                        strength * logic.puddles * (0.78 + 0.22 * logic.dark),
                    ]);
                }
                SceneRole::CrossLight { room, large } => {
                    let power = room.map_or(1.0, |i| self.level(i));
                    node.visible = strength > 0.0 && power > 0.02;
                    let pulse = 0.55
                        + 0.45
                            * (0.5 + 0.5 * (logic.time * 1.88 + star as f32 * 5.17).sin()).powi(5);
                    star += 1;
                    let (span, level) = if large {
                        (0.98, 1.0)
                    } else if room.is_some() {
                        (0.78, 0.66)
                    } else {
                        (0.53, 0.73)
                    };
                    let length = span * (0.84 + 0.36 * pulse);
                    node.local.scale = Vec3::new(
                        length * (1.0 + blue * 1.77),
                        length * (1.0 - blue * 0.79),
                        1.0,
                    );
                    let rgb = Vec3::new(1.0, 0.875, 0.71).lerp(Vec3::new(0.576, 0.871, 1.0), blue);
                    node.tint = Some(
                        rgb.extend(strength * level * pulse * (1.0 - 0.31 * blue) * power)
                            .to_array(),
                    );
                }
                SceneRole::BeaconGlow | SceneRole::BeaconLamp => {
                    let k = traffic.flash[usize::from(node.base.translation.x > 0.0)];
                    if matches!(node.role, SceneRole::BeaconGlow) {
                        node.local.scale = Vec3::splat(0.63 + 0.84 * k);
                        node.tint = Some([1.0, 1.0, 1.0, k * 0.89]);
                    } else {
                        node.tint = Some([1.0, 0.035 + 0.53 * k * k, 0.065 + 0.18 * k, 1.0]);
                    }
                }
                _ => {}
            }
        }
    }
}

fn smooth_range(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
