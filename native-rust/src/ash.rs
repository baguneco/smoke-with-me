use glam::Vec3;
const BIRTHS: [f32; 3] = [1.31, 1.79, 1.815];
#[derive(Default)]
pub struct Ash {
    origins: [Option<Vec3>; 3],
    last_age: Option<f32>,
}
#[derive(Clone, Copy, Default)]
pub struct Piece {
    pub position: Vec3,
    pub radius: f32,
    pub angle: f32,
}
impl Ash {
    pub fn update(&mut self, action: Option<(f32, f32)>, tip: Option<Vec3>) -> [Piece; 3] {
        let Some(((age, weight), tip)) = action.zip(tip) else {
            *self = Self::default();
            return [Piece::default(); 3];
        };
        if self.last_age.is_some_and(|last| last > age) {
            self.origins = [None; 3];
        }
        self.last_age = Some(age);
        std::array::from_fn(|i| {
            let a = age - BIRTHS[i];
            if !(0.0..0.61).contains(&a) || weight <= 0.35 {
                self.origins[i] = None;
                return Piece::default();
            }
            let origin = *self.origins[i].get_or_insert(tip);
            let fade = 1.0 - crate::logic::smooth_range(0.18, 0.59, a);
            Piece {
                position: origin
                    + Vec3::new(
                        a * (0.107 + 0.036 * i as f32),
                        -a * (0.066 + 1.74 * a),
                        -a * 0.15,
                    ),
                radius: [0.005, 0.0035, 0.003][i] * fade,
                angle: a * 11.0,
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn falling_ash_keeps_its_birth_position_and_resets_after_interruption() {
        let mut ash = Ash::default();
        let birth = Vec3::new(1.0, 2.0, 3.0);
        let first = ash.update(Some((1.31, 1.0)), Some(birth));
        assert_eq!(first[0].position, birth);
        let fall = ash.update(Some((1.51, 1.0)), Some(Vec3::splat(100.0)));
        assert!(fall[0].position.distance(birth) < 0.12 && fall[0].position.y < birth.y);
        assert!(fall[1].radius == 0.0);
        let stopped = ash.update(Some((1.6, 0.2)), Some(birth));
        assert!(stopped.iter().all(|p| p.radius == 0.0));
        ash.update(None, None);
        let next = ash.update(Some((1.31, 1.0)), Some(Vec3::ZERO));
        assert_eq!(next[0].position, Vec3::ZERO);
    }
}
