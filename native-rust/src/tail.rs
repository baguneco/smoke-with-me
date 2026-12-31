use crate::model::{Asset, SceneRole};
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Vec3};
use std::f32::consts::TAU;

const RINGS: usize = 16;
const SIDES: usize = 6;
const COUNT: usize = RINGS * SIDES;

// The painted outfit duplicates UV seams, while the other outfits share rings.
// Both use the same six corners per quad as balconyTail in breath.js.
fn ring_vertex(index: usize, expanded: bool) -> usize {
    if !expanded {
        return index;
    }
    let a = index / 6;
    let b = a / SIDES * SIDES + (a + 1) % SIDES;
    [a, b, a + SIDES, b, b + SIDES, a + SIDES][index % 6]
}

pub fn pose(
    asset: &mut Asset,
    placement: Mat4,
    character: usize,
    phase: f32,
    aspect: f32,
    nap: f32,
) -> Result<usize> {
    let index = asset
        .primitives
        .iter()
        .position(|p| matches!(asset.nodes[p.node].role, SceneRole::Tail))
        .context("outfit lacks a procedural tail, rebuild its GLB")?;
    let primitive = &asset.primitives[index];
    let expanded = primitive.vertices.len() == (RINGS - 1) * SIDES * 6;
    ensure!(
        expanded || primitive.vertices.len() == COUNT,
        "unsupported tail topology"
    );
    let skin = &asset.skins[primitive.skin.context("tail has no skin")?];
    let slot = primitive.vertices[0].joints[0] as usize;
    let bone = &asset.nodes[skin.joints[slot]];
    ensure!(bone.name == "tail", "tail mesh bound to {}", bone.name);
    let joint = placement * bone.world;
    let base = joint.transform_point3(Vec3::ZERO);
    let inverse = (joint * skin.inverse_bind[slot]).inverse();
    let radius = [0.025, 0.026, 0.025, 0.034, 0.037, 0.026][character];
    let length = (0.61 + 0.11 * bone.base.scale.y).clamp(0.70, 0.77);
    let a = phase + [1.4, 3.2, 0.65, 4.6, 2.1, 0.0][character];
    let strength = 1.0 - 0.72 * nap;
    let lean = a.sin() * 0.21 * strength;
    let twitch = (3.4 * a).sin() * 0.12 * strength;
    let narrow = (1.0 - ease(1.33, 1.63, aspect)) * (0.55 + 0.45 * ease(0.68, 1.3, aspect));
    let step = (length - 0.032) / (RINGS - 3) as f32;
    let mut knots = [Vec3::ZERO; RINGS];
    for i in 1..RINGS {
        let u = ((i as f32 - 0.5) * step / length).min(1.0);
        let curl = ease(0.68, 1.0, u);
        let bend = -0.125
            + 1.69 * ease(0.18, 0.74, u)
            + 0.87 * curl
            + 0.226 * narrow
            + 0.13 * nap
            + (0.235 * (a - 1.47 * u).sin() + 0.17 * lean) * ease(0.1, 0.8, u) * strength
            + curl * (0.47 * (1.6 * a - 1.0).sin() + twitch) * strength;
        let z = (-5.117 - base.z + 0.029 * (a - 1.7 * u).sin() * strength) * ease(0.0, 0.48, u);
        let len = match RINGS - i {
            1 => 0.01,
            2 => 0.022,
            _ => step,
        };
        let prev = knots[i - 1];
        let d = (len * len - (z - prev.z).powi(2)).max(0.0).sqrt();
        knots[i] = Vec3::new(prev.x - d * bend.cos(), prev.y + d * bend.sin(), z);
    }
    let mut positions = [Vec3::ZERO; COUNT];
    let mut normals = [Vec3::ZERO; COUNT];
    for i in 0..RINGS {
        let tangent =
            (knots[(i + 1).min(RINGS - 1)] - knots[i.saturating_sub(1)]).normalize_or_zero();
        let cross = Vec3::Z.cross(tangent).normalize_or_zero();
        let depth = tangent.cross(cross);
        let r = radius
            * (0.85 + 0.2 * ease(0.19, 0.67, i as f32 / 15.0))
            * match RINGS - i {
                1 => 0.0,
                2 => 0.74,
                _ => 1.0,
            };
        for k in 0..SIDES {
            let theta = k as f32 * TAU / SIDES as f32;
            let radial = cross * theta.cos() + depth * theta.sin();
            positions[i * SIDES + k] = inverse.transform_point3(base + knots[i] + r * radial);
        }
    }
    for i in (0..(RINGS - 1) * SIDES * 6).step_by(3) {
        let [a, b, c] = [i, i + 1, i + 2].map(|j| ring_vertex(j, true));
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        for j in [a, b, c] {
            normals[j] += normal;
        }
    }
    for (i, vertex) in asset.primitives[index].vertices.iter_mut().enumerate() {
        let j = ring_vertex(i, expanded);
        vertex.position = positions[j].to_array();
        vertex.normal = normals[j].normalize_or_zero().to_array();
    }
    Ok(index)
}

fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
