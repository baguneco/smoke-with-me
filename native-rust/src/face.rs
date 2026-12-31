use crate::habits::Expression;

// Dimensions on the original 64-pixel face sheets, in character index order.
// Values are eye width and height in percent, spacing and vertical offset.
const EYES: [(i32, i32, i32, i32); 6] = [
    (118, 91, 1, -2),
    (118, 88, 2, -1),
    (113, 106, 1, -1),
    (118, 76, 2, -1),
    (118, 76, 2, 0),
    (118, 112, 2, -2),
];
const SKIN: [u8; 3] = [255, 220, 186];
const INK: [u8; 3] = [87, 46, 56];

struct Canvas(Vec<u8>);
impl Canvas {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3], alpha: f32) {
        for row in y.max(0)..(y + h).min(64) {
            for col in x.max(0)..(x + w).min(64) {
                let i = ((row * 64 + col) * 4) as usize;
                for (dest, src) in self.0[i..i + 3].iter_mut().zip(color) {
                    *dest = (*dest as f32 * (1.0 - alpha) + src as f32 * alpha).round() as u8;
                }
                self.0[i + 3] = 255;
            }
        }
    }
}

impl Expression {
    pub fn modified(self) -> bool {
        (1..=3).contains(&self.lids) || self.blush > 0 || self.smile > 0 || self.mouth > 0
    }

    pub fn paint(self, owner: usize, base: &[u8]) -> Vec<u8> {
        let mut c = Canvas(base.to_vec());
        let (width, height, spacing, dy) = EYES[owner];
        for side in [-1, 1] {
            let mid = if side < 0 { 20 - spacing } else { 43 + spacing };
            let cy = 35 + dy;
            if (1..=3).contains(&self.lids) {
                let w = (8 * width + 50) / 100;
                let top = cy - (5 * height + 50) / 100;
                let line = top + (self.lids as i32 * 2 * height + 50) / 100;
                c.rect(mid - w - 2, top, 2 * w + 4, line - top + 1, SKIN, 1.0);
                c.rect(mid - w + 1, line, 2 * w - 2, 1, INK, 1.0);
                c.rect(mid - w + 3, line + 1, 2 * w - 5, 1, INK, 1.0);
                c.rect(
                    mid + if side < 0 { -w - 1 } else { w - 2 },
                    line - 1,
                    3,
                    1,
                    INK,
                    1.0,
                );
            }
            if self.blush > 0 {
                let a = self.blush as f32 * 0.127;
                for y in -4..4 {
                    let r = (16.0 - (y as f32 + 0.5).powi(2)).sqrt().round() as i32;
                    c.rect(mid + side - r, cy + 8 + y, 2 * r, 1, [255, 119, 126], a);
                }
                c.rect(mid - 6, cy + 7, 13, 3, [237, 114, 122], a);
            }
        }
        let m = 51;
        if self.smile > 0 || self.mouth > 0 {
            c.rect(23, m - 2, 18, 9, SKIN, 1.0);
        }
        if self.smile > 0 {
            let span = self.smile as i32 + 2;
            c.rect(32 - span, m + 1, span * 2, 1, INK, 1.0);
            for x in [31 - span, 31 + span] {
                c.rect(x, m, 2, 1, INK, 1.0);
            }
            if self.smile == 3 {
                c.rect(30, m + 2, 4, 1, [238, 142, 124], 1.0);
            }
        }
        if self.mouth > 0 {
            let round = self.mouth as i32;
            let a = round.min(3);
            c.rect(32 - a, m + 1 - round, 2 * a, 1 + 2 * round, INK, 1.0);
            if round > 1 {
                c.rect(31 - a, m + 2 - round, 2 + 2 * a, round * 2 - 1, INK, 1.0);
                c.rect(31, m + round - 1, 3, 2, [244, 144, 132], 1.0);
            }
        }
        // Outfit UVs run in the opposite direction to the editor's face images.
        c.0.chunks_exact(64 * 4).rev().flatten().copied().collect()
    }
}
