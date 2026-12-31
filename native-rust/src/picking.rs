use crate::{logic::Pick, model::Asset};
use glam::{Mat4, Vec2, Vec3};

// The event can arrive between ticks. Use exactly the camera, outfit and
// animated pose that were visible when the pointer went down.
pub struct Picking {
    pub selected: usize,
    pub outfit: usize,
    phone: Vec2,
    tolerance: Vec2,
    actor_projection: Mat4,
}

impl Picking {
    pub fn new(
        width: u32,
        height: u32,
        eye: Vec3,
        projection: Mat4,
        view: Mat4,
        phone: Vec3,
        placement: Mat4,
        selected: usize,
        outfit: usize,
    ) -> Self {
        let half = Vec2::new(width as f32, height as f32) * 0.5;
        let scale = projection.x_axis.x * half.x / eye.distance(phone);
        Self {
            selected,
            outfit,
            phone: (projection * view).project_point3(phone).truncate(),
            tolerance: (scale * Vec2::new(0.107, 0.039)).max(Vec2::new(22.0, 20.0)) / half,
            actor_projection: projection * view * placement,
        }
    }

    pub fn pick(&self, cursor: [f32; 2], outfit: &Asset) -> Pick {
        let point = Vec2::from_array(cursor);
        if (point - self.phone).abs().cmple(self.tolerance).all() {
            return Pick::Phone;
        }
        let mut vertices = Vec::new();
        for p in &outfit.primitives {
            if p.points || !outfit.visible(p.node, 0.0) {
                continue;
            }
            let world = self.actor_projection * outfit.nodes[p.node].world;
            let skin = outfit.joint_matrices(p.node, p.skin);
            vertices.clear();
            vertices.extend(p.vertices.iter().map(|v| {
                let position = Vec3::from_array(v.position).extend(1.0);
                let mut pos = glam::Vec4::ZERO;
                for (id, w) in v.joints.into_iter().zip(v.weights) {
                    if w > 0.0 {
                        pos += w * (skin[id as usize] * position);
                    }
                }
                let clip = world * pos;
                clip.truncate().truncate() / clip.w - point
            }));
            for triangle in p.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| vertices[triangle[i] as usize]);
                let sides = [a.perp_dot(b), b.perp_dot(c), c.perp_dot(a)];
                if sides.iter().sum::<f32>().abs() > 1e-10
                    && (sides.iter().all(|&x| x >= 0.0) || sides.iter().all(|&x| x <= 0.0))
                {
                    return Pick::Actor;
                }
            }
        }
        Pick::Background
    }
}
