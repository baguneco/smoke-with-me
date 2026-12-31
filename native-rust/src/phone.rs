use crate::{
    habits::SleepMode,
    logic::{Logic, SavedSettings},
};
use winit::keyboard::KeyCode;
pub const WIDTH: u32 = 180;
pub const HEIGHT: u32 = 350;
const FIRST: i32 = 58;
const ROW: i32 = 20;
const LABELS: [&str; 13] = [
    "RESIDENT", "OUTFIT", "SEASON", "WEATHER", "LIGHT", "LOOK", "CALENDAR", "SLEEP", "ZOOM",
    "PAN X", "PAN Y", "MOTION", "GREETING",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Row(usize, bool),
    Panel,
}

pub fn bounds(width: f32, height: f32) -> [f32; 4] {
    let factor = (height * 0.9 / HEIGHT as f32).min(width * 0.91 / WIDTH as f32);
    let scale = if factor >= 2.0 {
        factor.floor()
    } else {
        factor
    };
    let w = scale * WIDTH as f32;
    let h = scale * HEIGHT as f32;
    [
        (width - w - width * 0.045).round().clamp(0.0, width - w),
        ((height - h) * 0.5).round().clamp(0.0, height - h),
        w,
        h,
    ]
}

pub fn hit(cursor: [f32; 2], width: f32, height: f32) -> Hit {
    let [x, y, w, h] = bounds(width, height);
    let u = ((cursor[0] + 1.0) * width * 0.5 - x) / w * WIDTH as f32;
    let v = ((1.0 - cursor[1]) * height * 0.5 - y) / h * HEIGHT as f32;
    if !(0.0..WIDTH as f32).contains(&u)
        || !(0.0..HEIGHT as f32).contains(&v)
        || (v < 43.0 && u >= 140.0)
        || v >= 322.0
    {
        return Hit::Close;
    }
    if v >= FIRST as f32 && v < (FIRST + ROW * LABELS.len() as i32) as f32 {
        return Hit::Row(((v as i32 - FIRST) / ROW) as usize, u >= 90.0);
    }
    Hit::Panel
}

pub fn click(logic: &mut Logic, hit: Hit) {
    use KeyCode::*;
    let Hit::Row(row, forward) = hit else {
        if hit == Hit::Close {
            logic.phone_open = false;
        }
        return;
    };
    let step = |i: usize, n: usize| (i + if forward { 1 } else { n - 1 }) % n;
    let key = match row {
        0 => {
            logic.character = step(logic.character, 6);
            return;
        }
        1 => {
            logic.outfit = step(logic.outfit.map_or(0, |v| v + 1), 4).checked_sub(1);
            return;
        }
        2 => {
            logic.automatic = false;
            logic.season = step(logic.season as usize, 4) as u8;
            return;
        }
        3 => {
            logic.automatic = false;
            logic.weather = if forward {
                logic.weather.next()
            } else {
                logic.weather.next().next()
            };
            return;
        }
        4 => {
            let current = if logic.real_time {
                3
            } else if logic.day {
                0
            } else if logic.night {
                2
            } else {
                1
            };
            let mode = step(current, 4);
            logic.select_light(mode == 0, mode == 2, mode == 3);
            return;
        }
        5 => {
            logic.set_look(step(logic.look as usize, 6) as u8);
            return;
        }
        6 => KeyA,
        7 => {
            logic.sleep_mode = if forward {
                logic.sleep_mode.next()
            } else {
                logic.sleep_mode.next().next()
            };
            return;
        }
        8 => {
            if forward {
                Equal
            } else {
                Minus
            }
        }
        9 => {
            if forward {
                ArrowRight
            } else {
                ArrowLeft
            }
        }
        10 => {
            if forward {
                ArrowUp
            } else {
                ArrowDown
            }
        }
        11 => KeyP,
        12 => {
            logic.phone_open = false;
            KeyCode::Space
        }
        _ => return,
    };
    logic.key(key);
}

#[derive(PartialEq, Eq)]
pub struct Screen {
    saved: SavedSettings,
    clock: String,
    paused: bool,
    hover: Option<Hit>,
    actual_outfit: usize,
}
impl Screen {
    pub fn new(logic: &Logic, width: u32, height: u32) -> Self {
        Self {
            saved: logic.saved_settings(),
            clock: logic.clock_label(),
            paused: logic.paused,
            hover: logic
                .cursor_active
                .then(|| hit(logic.cursor_goal, width as f32, height as f32)),
            actual_outfit: logic.outfit(),
        }
    }

    pub fn draw(&self, logic: &Logic) -> Vec<u8> {
        let mut canvas = Canvas(vec![0; (WIDTH * HEIGHT * 4) as usize]);
        let cream = [255, 233, 212];
        let quiet = [206, 187, 215];
        let peach = [255, 172, 140];
        let edge = [29, 24, 46];
        let frame = [90, 70, 102];
        for (inset, color) in [(0, frame), (1, edge), (5, [57, 43, 78])] {
            let w = WIDTH as i32 - 2 * inset;
            let h = HEIGHT as i32 - 2 * inset;
            for y in 0..h {
                let trim = match y.min(h - y - 1) {
                    0 => 8,
                    1 => 5,
                    2 => 3,
                    3..=4 => 2,
                    5..=7 => 1,
                    _ => 0,
                };
                canvas.rect(inset + trim, inset + y, w - 2 * trim, 1, color);
            }
        }
        for y in 9..55 {
            let t = (y - 9) as u8;
            canvas.rect(8, y, 164, 1, [75 + 2 * t, 62 + t, 129 + t]);
        }
        for (x, y) in [(74, 21), (101, 29), (60, 44), (138, 15), (85, 40)] {
            canvas.rect(x - 1, y, 3, 1, cream);
            canvas.rect(x, y - 1, 1, 3, cream);
        }
        for y in -10..=10 {
            for x in -10..=10 {
                if x * x + y * y <= 100 && (x + 4) * (x + 4) + (y + 3) * (y + 3) > 81 {
                    canvas.rect(123 + x, 29 + y, 1, 1, [255, 224, 166]);
                }
            }
        }
        canvas.rect(72, 5, 36, 6, edge);
        canvas.text(16, 19, &self.clock, 2, cream);
        canvas.text(16, 40, "BALCONY", 1, cream);
        canvas.text(151, 19, "X", 2, cream);
        let s = self.saved;
        let outfit = ["CASUAL", "WINTER", "SUMMER"][self.actual_outfit];
        let light = if s.real_time {
            "CLOCK"
        } else if s.day {
            "DAY"
        } else if s.night {
            "NIGHT"
        } else {
            "DUSK"
        };
        let values = [
            format!("{} / 6", s.character + 1),
            if s.outfit.is_none() {
                format!("AUTO {outfit}")
            } else {
                outfit.to_owned()
            },
            ["SPRING", "SUMMER", "AUTUMN", "WINTER"][s.season as usize].to_owned(),
            s.weather.label().to_uppercase(),
            light.to_owned(),
            logic.look_label().to_uppercase(),
            if s.automatic { "AUTO" } else { "MANUAL" }.to_owned(),
            match s.sleep_mode {
                SleepMode::Off => "OFF",
                SleepMode::On => "ON",
                SleepMode::Auto => "AUTO",
            }
            .to_owned(),
            format!("{}%", s.camera_zoom),
            s.camera_x.to_string(),
            s.camera_y.to_string(),
            if self.paused { "PAUSED" } else { "PLAYING" }.to_owned(),
            "HELLO".to_owned(),
        ];
        for (i, (label, value)) in LABELS.iter().zip(values).enumerate() {
            let y = FIRST + i as i32 * ROW;
            let active = matches!(self.hover,Some(Hit::Row(j,_)) if j==i);
            let fill = if active {
                [112, 70, 104]
            } else if i % 2 == 0 {
                [46, 36, 66]
            } else {
                [52, 40, 73]
            };
            canvas.rect(8, y, 164, ROW - 1, fill);
            canvas.text(14, y + 6, "<", 1, peach);
            canvas.text(25, y + 6, label, 1, if active { cream } else { quiet });
            canvas.text(153 - value.len() as i32 * 6, y + 6, &value, 1, cream);
            canvas.text(160, y + 6, ">", 1, peach);
        }
        canvas.text(76, 324, "CLOSE", 1, quiet);
        canvas.rect(72, 338, 36, 2, cream);
        canvas.0
    }
}

// Source notification card drawn over the embedded wallpaper, in texels.
pub fn notification(base: &[u8]) -> Vec<u8> {
    let mut image = base.to_vec();
    for y in 7i32..28 {
        for x in 2i32..46 {
            let color = if (x - 11).pow(2) + (y - 17).pow(2) <= 36 {
                [222, 112, 156]
            } else if (16..20).contains(&y) && (21..41).contains(&x) && (x - 21) % 8 < 4 {
                [98, 71, 124]
            } else {
                [255, 237, 206]
            };
            let offset = (48 * y + x) as usize * 4;
            image[offset..offset + 3].copy_from_slice(&color);
        }
    }
    for y in 28..32 {
        let start = (y * 48 + 7) * 4;
        for pixel in image[start..start + 24].chunks_exact_mut(4) {
            pixel.copy_from_slice(&[255, 237, 206, 255]);
        }
    }
    image
}

struct Canvas(Vec<u8>);
impl Canvas {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: [u8; 3]) {
        for r in y..y + h {
            for c in x..x + w {
                let i = ((r * WIDTH as i32 + c) * 4) as usize;
                self.0[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    fn text(&mut self, mut x: i32, y: i32, text: &str, scale: i32, color: [u8; 3]) {
        for ch in text.bytes() {
            for (col, bits) in glyph(ch).into_iter().enumerate() {
                for row in 0..7 {
                    if bits & (1 << row) != 0 {
                        self.rect(x + col as i32 * scale, y + row * scale, scale, scale, color);
                    }
                }
            }
            x += 6 * scale;
        }
    }
}

// Five columns per glyph, low bit at the top.
fn glyph(ch: u8) -> [u8; 5] {
    match ch {
        b'A' => [126, 9, 9, 9, 126],
        b'B' => [127, 73, 73, 73, 54],
        b'C' => [62, 65, 65, 65, 34],
        b'D' => [127, 65, 65, 34, 28],
        b'E' => [127, 73, 73, 73, 65],
        b'F' => [127, 9, 9, 9, 1],
        b'G' => [62, 65, 73, 73, 122],
        b'H' => [127, 8, 8, 8, 127],
        b'I' => [0, 65, 127, 65, 0],
        b'J' => [32, 64, 65, 63, 1],
        b'K' => [127, 8, 20, 34, 65],
        b'L' => [127, 64, 64, 64, 64],
        b'M' => [127, 2, 12, 2, 127],
        b'N' => [127, 4, 8, 16, 127],
        b'O' => [62, 65, 65, 65, 62],
        b'P' => [127, 9, 9, 9, 6],
        b'Q' => [62, 65, 81, 33, 94],
        b'R' => [127, 9, 25, 41, 70],
        b'S' => [38, 73, 73, 73, 50],
        b'T' => [1, 1, 127, 1, 1],
        b'U' => [63, 64, 64, 64, 63],
        b'V' => [31, 32, 64, 32, 31],
        b'W' => [127, 32, 24, 32, 127],
        b'X' => [99, 20, 8, 20, 99],
        b'Y' => [3, 4, 120, 4, 3],
        b'Z' => [97, 81, 73, 69, 67],
        b'0' => [62, 81, 73, 69, 62],
        b'1' => [0, 66, 127, 64, 0],
        b'2' => [98, 81, 73, 73, 70],
        b'3' => [34, 65, 73, 73, 54],
        b'4' => [24, 20, 18, 127, 16],
        b'5' => [39, 69, 69, 69, 57],
        b'6' => [62, 73, 73, 73, 50],
        b'7' => [1, 1, 113, 9, 7],
        b'8' => [54, 73, 73, 73, 54],
        b'9' => [38, 73, 73, 73, 62],
        b'<' => [8, 20, 34, 0, 0],
        b'>' => [0, 0, 34, 20, 8],
        b'-' => [8; 5],
        b':' => [0, 0, 36, 0, 0],
        b'/' => [32, 16, 8, 4, 2],
        b'%' => [35, 19, 8, 100, 98],
        _ => [0; 5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_and_click_targets_match_after_resize() {
        for (width, height) in [(1280.0, 720.0), (450.0, 800.0), (512.0, 300.0)] {
            let [x, y, w, h] = bounds(width, height);
            for row in 0..LABELS.len() {
                let cy = y + (FIRST as f32 + (row as f32 + 0.5) * ROW as f32) * h / HEIGHT as f32;
                for u in [0.1, 0.9] {
                    let cursor = [(x + u * w) * 2.0 / width - 1.0, 1.0 - cy * 2.0 / height];
                    assert!(hit(cursor, width, height) == Hit::Row(row, u > 0.5));
                }
            }
            assert!(hit([-1.0, -1.0], width, height) == Hit::Close);
        }
    }
    #[test]
    fn controls_cycle_both_ways_and_escape_closes_the_panel_first() {
        let mut logic = Logic::default();
        assert!(!logic.key(KeyCode::Tab));
        let start = logic.saved_settings();
        for i in 0..12 {
            click(&mut logic, Hit::Row(i, true));
            click(&mut logic, Hit::Row(i, false));
            assert!(logic.saved_settings() == start && !logic.paused, "row {i}");
        }
        assert!(!logic.key(KeyCode::Escape));
        assert!(!logic.phone_open);
        assert!(logic.key(KeyCode::Escape));
    }
}
