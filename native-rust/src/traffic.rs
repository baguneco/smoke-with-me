use std::f32::consts::TAU;

const ORIGINS: [f32; 8] = [1.25, -1.28, -6.57, -14.82, 4.45, 7.29, 13.92, -9.21];
const OFFSETS: [(f32, f32); 8] = [
    (-0.38, 0.1),
    (-1.45, -0.08),
    (-2.1, 1.14),
    (-0.86, 2.0),
    (-0.06, 0.42),
    (0.05, 2.0),
    (-0.68, 0.5),
    (-0.45, 1.3),
];

pub struct Traffic {
    road_start: f32,
    road_cycle: i32,
    go: f32,
    stop: f32,
    density: f32,
    laps: [i32; 8],
    shifts: [f32; 8],
    visible: [bool; 8],
    train_depart: f32,
    train_origin: f32,
    train_speed: f32,
    train_arrival: f32,
    train_active: Option<bool>,
    rescue_cycle: i32,
    rescue_pass: i32,
    rng: u32,
}

pub struct TrafficFrame {
    pub cars: [f32; 8],
    pub car_visible: [bool; 8],
    pub signal: usize,
    pub train_x: f32,
    pub train_visible: bool,
    pub ambulance_x: f32,
    pub ambulance_visible: bool,
    pub flash: [f32; 2],
    pub beacon: f32,
}

impl Default for Traffic {
    fn default() -> Self {
        Self {
            road_start: 0.0,
            road_cycle: 0,
            go: 12.0,
            stop: 8.0,
            density: 0.86,
            laps: [i32::MIN; 8],
            shifts: [0.0; 8],
            visible: [true; 8],
            train_depart: 0.0,
            train_origin: -9.35,
            train_speed: 3.46,
            train_arrival: 0.0,
            train_active: None,
            rescue_cycle: 2,
            rescue_pass: -1,
            rng: 0x5eed_1234,
        }
    }
}

impl Traffic {
    fn random(&mut self, low: f32, high: f32) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + (high - low) * (self.rng as f32 / 4_294_967_296.0)
    }

    pub fn advance(
        &mut self,
        time: f32,
        aspect: f32,
        dark: f32,
        rain: f32,
        late: f32,
        sleeping: bool,
    ) -> TrafficFrame {
        while time >= self.road_start + self.go + self.stop {
            self.road_start += self.go + self.stop;
            self.road_cycle += 1;
            self.go = self.random(10.6, 14.6);
            self.stop = self.random(5.6, 9.8);
            self.density = self.random(0.64, 1.0);
        }
        let age = time - self.road_start;
        let u = (age / self.go).clamp(0.0, 1.0);
        let phase = if age < self.go {
            12.0 * u
        } else {
            12.0 + 8.0 * (age - self.go) / self.stop
        };
        let distance = 36.0 * (u - (TAU * u).sin() / TAU);
        let signal = if age < self.go - 2.0 {
            0
        } else if age < self.go {
            1
        } else {
            2
        };
        if self.road_cycle > self.rescue_cycle {
            self.rescue_cycle = self.road_cycle + 4 + self.random(0.0, 5.0).floor() as i32;
        }
        if self.road_cycle == self.rescue_cycle && phase <= 1.0 && !sleeping {
            self.rescue_pass = self.road_cycle;
        }
        let ambulance_visible = self.road_cycle == self.rescue_pass && (1.0..12.0).contains(&phase);
        let rescue_u = phase / 12.0;
        let gap = 20.35 - 36.0 * (rescue_u - (TAU * rescue_u).sin() / TAU);
        let ambulance_x = ((6.42 - phase) * 3.56).clamp(gap - 3.35, gap + 3.35);
        let mut cars = [0.0; 8];
        for i in 0..8 {
            let dir = if i < 4 { 1.0 } else { -1.0 };
            let travel = dir * ORIGINS[i] + distance;
            let lap = self.road_cycle + ((travel + 18.0) / 36.0).floor() as i32;
            if lap != self.laps[i] {
                self.laps[i] = lap;
                let (low, high) = OFFSETS[i];
                self.shifts[i] = self.random(low, high);
                let chance = self.density * (1.0 - 0.25 * dark) * (1.0 - 0.12 * rain);
                self.visible[i] = if late > 0.72 {
                    i == 0 || i == 5
                } else {
                    i == 0 || i == 4 || self.random(0.0, 1.0) < chance
                };
            }
            cars[i] = dir * (travel - 36.0 * (lap - self.road_cycle) as f32) + self.shifts[i];
        }
        let train_x = if *self.train_active.get_or_insert(late < 0.74) {
            let x = self.train_origin + (time - self.train_depart) * self.train_speed;
            if x > (19.0 + 12.0 * aspect).max(42.0) {
                self.train_active = Some(false);
                self.train_arrival = time + self.random(2.2, 12.6) + dark * self.random(2.0, 8.0);
            }
            x
        } else if time >= self.train_arrival && late < 0.74 {
            self.train_depart = time;
            self.train_origin = -(12.0 * aspect).max(24.0);
            self.train_speed = self.random(3.16, 3.83);
            self.train_active = Some(true);
            self.train_origin
        } else {
            self.train_origin
        };
        let pulse = 0.5 + 0.5 * ((phase - 6.42) * TAU * 1.36).cos();
        let flash = [
            0.25 + 0.75 * pulse.powi(2),
            0.22 + 0.78 * (1.0 - pulse).powi(2),
        ];
        let x = ((ambulance_x.abs() - 6.0) / 5.0).clamp(0.0, 1.0);
        let beacon = if ambulance_visible {
            flash[0] * (1.0 - x * x * (3.0 - 2.0 * x))
        } else {
            0.0
        };
        TrafficFrame {
            flash,
            beacon,
            cars,
            car_visible: self.visible,
            signal,
            train_x,
            train_visible: self.train_active == Some(true),
            ambulance_x,
            ambulance_visible,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_train_finishes_its_trip_and_service_resumes_at_dawn() {
        let mut traffic = Traffic::default();
        assert!(
            traffic
                .advance(0.0, 1.6, 1.0, 0.0, 0.0, false)
                .train_visible
        );
        assert!(
            traffic
                .advance(4.0, 1.6, 1.0, 0.0, 1.0, false)
                .train_visible
        );
        let late = traffic.advance(40.0, 1.6, 1.0, 0.0, 1.0, false);
        assert!(!late.train_visible);
        assert_eq!(
            late.car_visible,
            [true, false, false, false, false, true, false, false]
        );
        assert!(
            !traffic
                .advance(80.0, 1.6, 1.0, 0.0, 1.0, false)
                .train_visible
        );
        let dawn = traffic.advance(81.0, 1.6, 0.0, 0.0, 0.0, false);
        assert!(dawn.train_visible && dawn.train_x <= -24.0);
    }
}
