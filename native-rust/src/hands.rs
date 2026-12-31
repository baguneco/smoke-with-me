use crate::model::{Asset, Vertex};
use anyhow::{ensure, Result};
use glam::{Mat4, Quat, Vec3};

struct Hand {
    primitive: usize,
    side: usize,
    bind: Mat4,
    local: Vec<Vec3>,
    rest: Vec<Vertex>,
}
pub struct Hands(Vec<Hand>);
impl Hands {
    pub fn new(asset: &Asset) -> Result<Self> {
        let mut hands = Vec::new();
        for (i, p) in asset.primitives.iter().enumerate() {
            let Some(skin) = p.skin.map(|s| &asset.skins[s]) else {
                continue;
            };
            let Some(v) = p.vertices.first() else {
                continue;
            };
            let joint = v.joints[0] as usize;
            let name = &asset.nodes[skin.joints[joint]].name;
            let side = match name.as_str() {
                "wrist-1" => 0,
                "wrist1" => 1,
                _ => continue,
            };
            if !p
                .vertices
                .iter()
                .all(|v| v.joints[0] as usize == joint && v.weights[0] > 0.999)
            {
                continue;
            }
            // Outfit vertices are baked in bind space. Finger shaping runs
            // in the original wrist coordinates before the GPU skinning.
            let inverse = skin.inverse_bind[joint];
            let local = p
                .vertices
                .iter()
                .map(|v| inverse.transform_point3(Vec3::from_array(v.position)))
                .collect();
            hands.push(Hand {
                primitive: i,
                side,
                bind: inverse.inverse(),
                local,
                rest: p.vertices.clone(),
            });
        }
        ensure!(
            hands.len() == 2
                && hands.iter().any(|h| h.side == 0)
                && hands.iter().any(|h| h.side == 1),
            "expected one rigid hand mesh per wrist, found {}",
            hands.len()
        );
        Ok(Self(hands))
    }

    pub fn contains(&self, id: usize) -> bool {
        self.0.iter().any(|h| h.primitive == id)
    }

    pub fn pose(&self, asset: &mut Asset, amount: [f32; 2]) -> [usize; 2] {
        let mut changed = [0; 2];
        for (k, h) in self.0.iter().enumerate() {
            changed[k] = h.primitive;
            let mesh = &mut asset.primitives[h.primitive];
            mesh.vertices.clone_from(&h.rest);
            let weight = amount[h.side].clamp(0.0, 1.0);
            if weight == 0.0 {
                continue;
            }
            let side = if h.side == 0 { -1.0 } else { 1.0 };
            for (v, p) in mesh.vertices.iter_mut().zip(&h.local) {
                // Source handMesh groups four six-point finger rings and
                // two thumb rings. UV seams may duplicate these vertices.
                let (dx, dy, dz) = if p.z > 0.039 {
                    if p.y < -0.055 {
                        (0.006, -0.017, -0.006)
                    } else {
                        (0.003, -0.007, 0.0)
                    }
                } else if p.y > -0.075 {
                    continue;
                } else if p.y > -0.11 {
                    (-0.004, 0.009, 0.0)
                } else {
                    (-0.012, 0.016, 0.003)
                };
                v.position = h
                    .bind
                    .transform_point3(*p + weight * Vec3::new(side * dx, dy, dz))
                    .to_array();
            }
            recompute_normals(mesh);
        }
        changed
    }

    pub fn hold_phone(
        &self,
        asset: &mut Asset,
        placement: Mat4,
        center: Vec3,
        rotation: Quat,
        weight: f32,
        progress: f32,
    ) -> Option<usize> {
        let hand = self.0.iter().find(|h| h.side == 1)?;
        let weight = weight.clamp(0.0, 1.0);
        let mesh = &mut asset.primitives[hand.primitive];
        let skin = &asset.skins[mesh.skin?];
        let joint = skin.joints[mesh.vertices.first()?.joints[0] as usize];
        let wrist_world = placement * asset.nodes[joint].world;
        let wrist_inverse = wrist_world.inverse();
        let frame = rotation * Quat::from_rotation_y(std::f32::consts::PI);
        let mut targets = Vec::with_capacity(32);
        for (x, y, z, thick, width, slope) in [
            (0.076, -0.093, 0.036, 0.022, 0.020, 0.7),
            (0.053, -0.04536, 0.032, 0.017, 0.035, 0.57),
            (0.013, -0.03192, 0.027, 0.013, 0.0322, 0.25),
            (-0.017, -0.02856, 0.022, 0.008, 0.0266, 0.15),
        ] {
            for (t, u) in [
                (-0.64, 1.0),
                (0.64, 1.0),
                (1.0, 0.0),
                (0.64, -1.0),
                (-0.64, -1.0),
                (-1.0, 0.0),
            ] {
                targets.push(Vec3::new(
                    x + width * u * slope,
                    y + width * u,
                    z + t * thick,
                ));
            }
        }
        for (x, y, z) in [
            (0.060, -0.02192, -0.021),
            (0.056, -0.04092, -0.019),
            (0.076, -0.04392, -0.013),
            (0.078, -0.02392, -0.017),
            (0.035, -0.00492, -0.019),
            (0.033, -0.02592, -0.017),
            (0.041, -0.04092, -0.035),
            (0.042, -0.01592, -0.034),
        ] {
            targets.push(Vec3::new(x, y, z));
        }
        let mut changed = weight > 0.0;
        for ((vertex, local), rest) in mesh.vertices.iter_mut().zip(&hand.local).zip(&hand.rest) {
            let p = *local;
            let index = grip_index(p, 1.0);
            let target = wrist_inverse.transform_point3(center + frame * targets[index]);
            let mut local = p.lerp(target, weight);
            if progress > 0.0 && progress < 0.54 {
                let mut device =
                    rotation.inverse() * (wrist_world.transform_point3(local) - center);
                let x = device.x.abs();
                let y = device.y.abs();
                if x <= 0.08 && y <= 0.121 && device.z.abs() <= 0.075 {
                    let mut moved = false;
                    if progress <= 0.27 {
                        let above = 0.015
                            - 0.058 * crate::logic::smooth_range(0.052, 0.08, x)
                            - 0.058 * crate::logic::smooth_range(0.093, 0.121, y);
                        if device.z <= above {
                            device.z = above;
                            moved = true;
                        }
                    } else if index >= 24 && device.z > 0.0 {
                        device.z = device.z.max(
                            0.015
                                - 0.05 * crate::logic::smooth_range(0.053, 0.079, x)
                                - 0.05 * crate::logic::smooth_range(0.093, 0.121, y),
                        );
                        moved = true;
                    } else {
                        let around = (1.0
                            - crate::logic::smooth_range(0.012, 0.055, device.z.abs()))
                            * (1.0 - crate::logic::smooth_range(0.092, 0.12, y));
                        let edge = 0.056 * around;
                        if x < edge {
                            device.x = -edge;
                            moved = true;
                        }
                    }
                    if moved {
                        local = wrist_inverse.transform_point3(center + rotation * device);
                        changed = true;
                    }
                }
            }
            vertex.position = if local == p {
                rest.position
            } else {
                hand.bind.transform_point3(local).to_array()
            };
            vertex.normal = rest.normal;
        }
        if changed {
            recompute_normals(mesh);
        }
        Some(hand.primitive)
    }

    pub fn hold_pack(
        &self,
        asset: &mut Asset,
        placement: Mat4,
        center: Vec3,
        rotation: Quat,
        weight: f32,
    ) -> Option<usize> {
        let hand = self.0.iter().find(|h| h.side == 0)?;
        let weight = weight.clamp(0.0, 1.0);
        if weight == 0.0 {
            return Some(hand.primitive);
        }
        let mesh = &mut asset.primitives[hand.primitive];
        let skin = &asset.skins[mesh.skin?];
        let joint = skin.joints[mesh.vertices.first()?.joints[0] as usize];
        let wrist_inverse = (placement * asset.nodes[joint].world).inverse();
        let mut targets = Vec::with_capacity(32);
        for (x, y, z, thick, width, slope) in [
            (0.058, -0.058, 0.043, 0.022, 0.020, 0.7),
            (0.035, -0.02646, 0.039, 0.017, 0.027, 0.57),
            (-0.005, -0.01862, 0.034, 0.013, 0.02484, 0.25),
            (-0.020, -0.01666, 0.029, 0.008, 0.02052, 0.15),
        ] {
            for (t, u) in [
                (-0.64, 1.0),
                (0.64, 1.0),
                (1.0, 0.0),
                (0.64, -1.0),
                (-0.64, -1.0),
                (-1.0, 0.0),
            ] {
                targets.push(Vec3::new(
                    -(x + width * u * slope),
                    y + width * u,
                    z + t * thick,
                ));
            }
        }
        let y = -0.049 * 0.38;
        for (x, v, z) in [
            (0.008, 0.01, -0.028),
            (0.004, -0.009, -0.026),
            (0.024, -0.012, -0.020),
            (0.026, 0.008, -0.024),
            (-0.017, 0.027, -0.026),
            (-0.019, 0.006, -0.024),
            (-0.011, 0.004, -0.042),
            (-0.009, 0.023, -0.041),
        ] {
            targets.push(Vec3::new(-(0.034 + x), y + v, z));
        }
        for (vertex, p) in mesh.vertices.iter_mut().zip(&hand.local) {
            let index = grip_index(*p, -1.0);
            let target = wrist_inverse.transform_point3(center + rotation * targets[index]);
            vertex.position = hand
                .bind
                .transform_point3(p.lerp(target, weight))
                .to_array();
        }
        recompute_normals(mesh);
        Some(hand.primitive)
    }
}

fn grip_index(p: Vec3, side: f32) -> usize {
    let x = p.x * side;
    if p.z > 0.039 {
        let tip = p.y < -0.055;
        let outside = x < if tip { -0.03 } else { -0.019 };
        let deep = p.z > 0.047 + if tip { 0.007 } else { 0.0 };
        (if tip { 28 } else { 24 })
            + if outside {
                if deep {
                    0
                } else {
                    1
                }
            } else if deep {
                3
            } else {
                2
            }
    } else {
        let ring = if p.y > 0.0 {
            0
        } else if p.y > -0.075 {
            1
        } else if p.y > -0.11 {
            2
        } else {
            3
        };
        let right = x > [0.0, 0.0, -0.006, -0.013][ring];
        6 * ring
            + if p.z > 0.01 {
                if right {
                    1
                } else {
                    0
                }
            } else if p.z < -0.01 {
                if right {
                    3
                } else {
                    4
                }
            } else if right {
                2
            } else {
                5
            }
    }
}

fn recompute_normals(mesh: &mut crate::model::Primitive) {
    let mut normals = vec![Vec3::ZERO; mesh.vertices.len()];
    for triangle in mesh.indices.chunks_exact(3) {
        let [a, b, c] =
            [0, 1, 2].map(|i| Vec3::from_array(mesh.vertices[triangle[i] as usize].position));
        let n = (b - a).cross(c - a);
        for i in triangle {
            normals[*i as usize] += n;
        }
    }
    for (v, n) in mesh.vertices.iter_mut().zip(normals) {
        v.normal = n.normalize_or_zero().to_array();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_grip_wraps_left_hand_in_every_outfit_and_resets() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let placement = Mat4::from_translation(Vec3::new(-0.34, 0.0, -4.979));
        let rotation = Quat::from_rotation_y(0.35);
        for character in 0..6 {
            for variant in crate::assets::OUTFITS {
                let mut asset =
                    Asset::load(&root.join(format!("character-{character}-{variant}.glb")))
                        .unwrap();
                let hands = Hands::new(&asset).unwrap();
                let hand = hands.0.iter().find(|h| h.side == 0).unwrap();
                let mesh = &asset.primitives[hand.primitive];
                let skin = &asset.skins[mesh.skin.unwrap()];
                let joint_index = mesh.vertices[0].joints[0] as usize;
                let wrist_world = placement * asset.nodes[skin.joints[joint_index]].world;
                let inverse_bind = skin.inverse_bind[joint_index];
                let center = wrist_world.transform_point3(Vec3::ZERO)
                    - rotation * Vec3::new(-0.05, -0.049, 0.043);
                let rest = mesh.vertices.clone();
                hands.pose(&mut asset, [0.0; 2]);
                hands.hold_pack(&mut asset, placement, center, rotation, 1.0);
                let posed = &asset.primitives[hand.primitive].vertices;
                assert!(posed
                    .iter()
                    .zip(&rest)
                    .any(|(a, b)| a.position != b.position));
                for vertex in posed {
                    let local = inverse_bind.transform_point3(Vec3::from_array(vertex.position));
                    let pack_local =
                        rotation.inverse() * (wrist_world.transform_point3(local) - center);
                    assert!((-0.08..=0.04).contains(&pack_local.x));
                    assert!((-0.09..=0.03).contains(&pack_local.y));
                    assert!((-0.05..=0.07).contains(&pack_local.z));
                    assert!(vertex.normal.iter().all(|v| v.is_finite()));
                }
                hands.pose(&mut asset, [0.0; 2]);
                assert!(asset.primitives[hand.primitive]
                    .vertices
                    .iter()
                    .zip(&rest)
                    .all(|(a, b)| a.position == b.position && a.normal == b.normal));
            }
        }
    }

    #[test]
    fn phone_grip_wraps_all_outfit_hands_and_releases_without_drift() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        let placement = Mat4::from_translation(Vec3::new(-0.34, 0.0, -4.979));
        let rotation = Quat::from_rotation_y(0.35);
        let frame = rotation * Quat::from_rotation_y(std::f32::consts::PI);
        for character in 0..6 {
            for variant in crate::assets::OUTFITS {
                let mut asset =
                    Asset::load(&root.join(format!("character-{character}-{variant}.glb")))
                        .unwrap();
                let hands = Hands::new(&asset).unwrap();
                let hand = hands.0.iter().find(|h| h.side == 1).unwrap();
                let mesh = &asset.primitives[hand.primitive];
                let skin = &asset.skins[mesh.skin.unwrap()];
                let joint_index = mesh.vertices[0].joints[0] as usize;
                let joint = skin.joints[joint_index];
                let inverse_bind = skin.inverse_bind[joint_index];
                let wrist_world = placement * asset.nodes[joint].world;
                let center = wrist_world.transform_point3(Vec3::ZERO)
                    - frame * Vec3::new(0.068, -0.084, 0.036);
                let rest = mesh.vertices.clone();
                hands.pose(&mut asset, [0.0; 2]);
                hands.hold_phone(&mut asset, placement, center, rotation, 1.0, 1.0);
                let posed = &asset.primitives[hand.primitive].vertices;
                assert!(posed
                    .iter()
                    .zip(&rest)
                    .any(|(a, b)| a.position != b.position));
                for vertex in posed {
                    let local = inverse_bind.transform_point3(Vec3::from_array(vertex.position));
                    let phone_local =
                        frame.inverse() * (wrist_world.transform_point3(local) - center);
                    assert!((-0.04..=0.11).contains(&phone_local.x));
                    assert!((-0.12..=0.02).contains(&phone_local.y));
                    assert!((-0.05..=0.07).contains(&phone_local.z));
                    assert!(vertex.normal.iter().all(|v| v.is_finite()));
                }
                hands.pose(&mut asset, [0.0; 2]);
                assert!(asset.primitives[hand.primitive]
                    .vertices
                    .iter()
                    .zip(&rest)
                    .all(|(a, b)| a.position == b.position && a.normal == b.normal));
                hands.hold_phone(&mut asset, placement, center, rotation, 0.0, 0.15);
                let mut checked = 0;
                for vertex in &asset.primitives[hand.primitive].vertices {
                    let local = inverse_bind.transform_point3(Vec3::from_array(vertex.position));
                    let device =
                        rotation.inverse() * (wrist_world.transform_point3(local) - center);
                    let x = device.x.abs();
                    let y = device.y.abs();
                    if x <= 0.08 && y <= 0.121 && device.z.abs() <= 0.075 {
                        let above = 0.015
                            - 0.058 * crate::logic::smooth_range(0.052, 0.08, x)
                            - 0.058 * crate::logic::smooth_range(0.093, 0.121, y);
                        assert!(device.z >= above - 0.0001);
                        checked += 1;
                    }
                }
                assert!(checked > 0);
                hands.pose(&mut asset, [0.0; 2]);
                assert!(asset.primitives[hand.primitive]
                    .vertices
                    .iter()
                    .zip(&rest)
                    .all(|(a, b)| a.position == b.position && a.normal == b.normal));
            }
        }
    }

    #[test]
    fn all_outfits_curl_both_hands_without_accumulating_deformation() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../export/glb");
        for i in 0..6 {
            for variant in crate::assets::OUTFITS {
                let mut asset =
                    Asset::load(&root.join(format!("character-{i}-{variant}.glb"))).unwrap();
                let hands = Hands::new(&asset).unwrap();
                let ids = hands.pose(&mut asset, [1.0; 2]);
                for hand in &hands.0 {
                    let vertices = &asset.primitives[hand.primitive].vertices;
                    assert!(vertices
                        .iter()
                        .zip(&hand.rest)
                        .any(|(a, b)| a.position != b.position));
                    for ((v, rest), local) in vertices.iter().zip(&hand.rest).zip(&hand.local) {
                        if local.y > -0.075 && local.z <= 0.039 {
                            assert_eq!(v.position, rest.position);
                        }
                        assert!(v
                            .position
                            .iter()
                            .chain(v.normal.iter())
                            .all(|x| x.is_finite()));
                    }
                }
                let posed = ids.map(|id| {
                    asset.primitives[id]
                        .vertices
                        .iter()
                        .map(|v| v.position)
                        .collect::<Vec<_>>()
                });
                hands.pose(&mut asset, [1.0; 2]);
                for (id, positions) in ids.into_iter().zip(posed) {
                    assert!(asset.primitives[id]
                        .vertices
                        .iter()
                        .zip(positions)
                        .all(|(v, p)| v.position == p));
                }
                hands.pose(&mut asset, [0.0; 2]);
                for hand in &hands.0 {
                    assert!(asset.primitives[hand.primitive]
                        .vertices
                        .iter()
                        .zip(&hand.rest)
                        .all(|(v, r)| v.position == r.position && v.normal == r.normal));
                }
            }
        }
    }
}
