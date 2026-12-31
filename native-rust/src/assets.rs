use crate::{
    model::{Asset, SceneRole},
    street::Street,
    tail,
};
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Vec3};
use std::path::Path;

pub const OUTFITS: [&str; 3] = ["casual", "winter", "summer"];

pub fn load(path: &Path) -> Result<Asset> {
    let asset = Asset::load(path)
        .with_context(|| format!("cannot read native asset {}", path.display()))?;
    ensure!(
        !asset.primitives.is_empty(),
        "{} has no geometry",
        path.display()
    );
    if let Some(name) = path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("character-"))
    {
        if name.contains('-') {
            ensure!(
                asset.primitives.iter().all(|p| p.skin.is_some())
                    && asset.primitives.iter().any(|p| p.face),
                "{} needs a skinned outfit and a face surface",
                path.display()
            );
        } else {
            check_actor(&asset)
                .with_context(|| format!("incompatible character {}", path.display()))?;
        }
    }
    Ok(asset)
}

fn check_actor(asset: &Asset) -> Result<()> {
    for name in ["Idle", "Hello"] {
        let clip = asset
            .clip(name)
            .with_context(|| format!("missing {name} clip"))?;
        ensure!(asset.clips[clip].duration > 0.0, "empty {name} clip");
    }
    let skin = asset.skins.first().context("missing skeleton")?;
    for name in [
        "body", "Spine", "Chest", "Neck", "head", "arm1", "elbow1", "wrist1", "arm-1", "elbow-1",
        "wrist-1", "tail",
    ] {
        ensure!(
            skin.joints.iter().any(|&i| asset.nodes[i].name == name),
            "missing joint {name}"
        );
    }
    let face = |name: &str| -> Result<()> {
        let image = asset
            .images
            .iter()
            .find(|i| i.name == name)
            .with_context(|| format!("missing {name} texture"))?;
        ensure!(
            (image.width, image.height) == (64, 64),
            "{name} must be 64x64"
        );
        Ok(())
    };
    face("face-grin")?;
    face("face-blink")?;
    for x in -2..=2 {
        for y in -1..=1 {
            face(&format!("face-look{x}_{y}"))?;
        }
    }
    Ok(())
}

pub fn phone(scene: &Asset) -> Result<(usize, usize, usize)> {
    ensure!(
        scene
            .nodes
            .iter()
            .filter(|node| matches!(node.role, SceneRole::PhoneShade))
            .count()
            == 1,
        "scene.glb needs one balcony phone shade"
    );
    let phone_node = scene
        .nodes
        .iter()
        .position(|node| node.source_name == "手机")
        .context("missing balcony phone")?;
    scene
        .primitives
        .iter()
        .find_map(|p| {
            let image = p.image?;
            let tex = &scene.images[image];
            let shell = scene.nodes[p.node].parent?;
            (scene.nodes[shell].parent == Some(phone_node) && (tex.width, tex.height) == (48, 86))
                .then_some((phone_node, p.node, image))
        })
        .context("missing 48x86 wallpaper on balcony phone")
}

pub fn pack(scene: &Asset) -> Result<(usize, usize)> {
    let root = scene
        .nodes
        .iter()
        .position(|node| matches!(node.role, SceneRole::Pack))
        .context("missing cigarette pack in scene.glb")?;
    let lid = scene
        .nodes
        .iter()
        .position(|node| matches!(node.role, SceneRole::PackLid))
        .context("missing cigarette pack lid in scene.glb")?;
    ensure!(
        scene.nodes[lid].parent == Some(root) && !scene.nodes[root].visible,
        "scene.glb has an incompatible cigarette pack"
    );
    Ok((root, lid))
}

/// Check the native runtime set, including outfits normally loaded on demand.
/// The two optional studio GLBs are independent of this player.
pub fn check(root: &Path) -> Result<()> {
    let dir = root.join("export/glb");
    let scene = load(&dir.join("scene.glb"))?;
    Street::new(&scene).context("incompatible street in scene.glb")?;
    phone(&scene).context("incompatible phone in scene.glb")?;
    pack(&scene).context("incompatible cigarette pack in scene.glb")?;
    let cars = scene
        .nodes
        .iter()
        .filter(|n| matches!(n.source_name.as_str(), "轿车" | "面包车" | "小货车"))
        .count();
    ensure!(cars == 8, "scene.glb needs eight cars, found {cars}");
    let cigarette = load(&dir.join("cigarette.glb"))?;
    ensure!(
        cigarette
            .nodes
            .iter()
            .filter(|node| matches!(node.role, SceneRole::CigaretteTip))
            .count()
            == 1,
        "cigarette.glb needs one lit tip"
    );
    let vape = load(&dir.join("vape.glb"))?;
    ensure!(
        vape.primitives.len() == 8
            && vape
                .nodes
                .iter()
                .filter(|node| matches!(node.role, SceneRole::VapeLed))
                .count()
                == 1,
        "vape.glb needs eight parts and one LED"
    );
    for i in 0..6 {
        let mut actor = load(&dir.join(format!("character-{i}.glb")))?;
        actor.animate(actor.clip("Idle"), 1.0);
        for variant in OUTFITS {
            let path = dir.join(format!("character-{i}-{variant}.glb"));
            let mut outfit = load(&path)?;
            let context = || format!("incompatible skeleton or tail in {}", path.display());
            outfit.apply_pose_from(&actor).with_context(context)?;
            crate::hands::Hands::new(&outfit)
                .with_context(|| format!("incompatible hands in {}", path.display()))?;
            tail::pose(
                &mut outfit,
                Mat4::from_translation(Vec3::new(-0.34, 0.0, -4.979)),
                i,
                0.0,
                1.6,
                0.0,
            )
            .with_context(context)?;
        }
    }
    println!("Verified 27 native GLBs in {}", dir.display());
    Ok(())
}
