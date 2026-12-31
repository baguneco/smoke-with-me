use crate::logic::smooth_range as smooth;
use glam::Vec3;
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleepMode {
    #[default]
    Off,
    On,
    Auto,
}

impl SleepMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Auto,
            Self::Auto => Self::Off,
        }
    }

    pub fn active(self, hour: f32) -> bool {
        self == Self::On || (self == Self::Auto && hour < 6.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Doze,
    Sleep,
    Peek,
    Fringe,
    Ear,
    Message,
    Music,
    Closer,
    Blush,
    Daydream,
    Yawn,
    Rub,
    Gust,
    Chin,
    Stretch,
    Ash,
    Pod,
    Rings,
}

use Action::*;

impl Action {
    fn duration(self) -> f32 {
        match self {
            Doze => 12.4,
            Sleep => 28.0,
            Peek => 4.7,
            Fringe => 4.19,
            Ear => 4.52,
            Message => 4.5,
            Music => 7.1,
            Closer => 4.3,
            Blush => 5.4,
            Daydream => 7.5,
            Yawn => 4.3,
            Rub => 3.9,
            Gust => 4.08,
            Chin => 6.8,
            Stretch => 5.55,
            Ash => 3.4,
            Pod => 3.8,
            Rings => 5.6,
        }
    }

    fn night(self) -> bool {
        matches!(self, Sleep | Doze)
    }
    fn needs_free_hand(self) -> bool {
        matches!(self, Fringe | Rub | Gust | Chin | Stretch)
    }
}

const POOLS: [&[Action]; 6] = [
    &[Chin, Peek],
    &[Fringe, Stretch, Ear],
    &[Pod, Message, Rings],
    &[Music, Closer],
    &[Blush],
    &[Daydream, Yawn, Rub, Ash],
];

#[derive(Default)]
pub struct Habits {
    owner: Option<usize>,
    action: Option<Action>,
    recent: [[Option<(Action, f32)>; 3]; 6],
    bag: Vec<Action>,
    rain_deck: bool,
    age: f32,
    duration: f32,
    fade: f32,
    wait: f32,
    resting: bool,
    last_gust: Option<f32>,
    rng: u32,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expression {
    pub gaze: [i32; 2],
    pub lids: u8,
    pub smile: u8,
    pub mouth: u8,
    pub blush: u8,
}

#[derive(Default)]
pub struct Pose {
    pub head: Vec3,
    pub body: Vec3,
    pub height: f32,
    pub shoulder: f32,
    pub ear: Vec3,
    pub touch: Option<(Vec3, f32)>,
    pub right_touch: Option<(Vec3, f32)>,
    pub stretch: [Vec3; 3],
}

impl Habits {
    fn random(&mut self, a: f32, b: f32) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        a + (b - a) * (self.rng >> 8) as f32 / 16777216.0
    }

    #[cfg(test)]
    pub(crate) fn sample_gesture(&mut self, stretch: bool, age: f32) {
        self.start(if stretch { Stretch } else { Chin });
        self.age = age;
    }

    fn start(&mut self, kind: Action) {
        self.action = Some(kind);
        self.age = 0.0;
        self.fade = 1.0;
        self.duration = if kind == Sleep {
            self.random(20.0, 36.0)
        } else {
            kind.duration()
        };
    }

    pub fn advance(
        &mut self,
        dt: f32,
        time: f32,
        owner: usize,
        sleep: bool,
        busy: bool,
        rain: bool,
        gust: f32,
    ) {
        if self.owner != Some(owner) {
            self.owner = Some(owner);
            self.action = None;
            self.bag.clear();
            self.rng = 0x85e2_3041 ^ owner as u32;
            self.wait = self.random(7.0, 13.0);
            self.resting = false;
        }
        if sleep != self.resting {
            self.resting = sleep;
            self.wait = if sleep { 2.6 } else { self.random(7.0, 13.0) };
        }
        if let Some(kind) = self.action {
            self.age += dt;
            if self.fade < 1.0 || sleep != kind.night() || busy || (rain && kind.needs_free_hand())
            {
                self.fade = (self.fade - dt / if kind == Sleep { 0.69 } else { 0.41 }).max(0.0);
            }
            if self.age >= self.duration || self.fade == 0.0 {
                self.action = None;
                if sleep && kind == Doze && !busy && self.fade == 1.0 {
                    self.start(Sleep);
                } else {
                    self.wait = if sleep { 2.6 } else { self.random(11.0, 22.0) };
                }
            }
            return;
        }
        if busy {
            return;
        }
        self.wait -= dt;
        if sleep {
            if self.wait <= 0.0 {
                self.start(Doze);
            }
        } else if !rain && gust > 0.12 && self.last_gust.is_none_or(|t| time - t > 10.0) {
            self.last_gust = Some(time);
            self.start(Gust);
        } else if self.wait <= 0.0 {
            if let Some(kind) = self.choose(owner, time, rain) {
                self.start(kind);
            } else {
                self.wait = self.random(12.0, 21.0);
            }
        }
    }

    fn choose(&mut self, owner: usize, time: f32, rain: bool) -> Option<Action> {
        if self.bag.is_empty() || rain != self.rain_deck {
            self.rain_deck = rain;
            self.bag = POOLS[owner]
                .iter()
                .copied()
                .filter(|k| !(rain && k.needs_free_hand()))
                .collect();
        }
        let history = self.recent[owner];
        let last = history[0];
        let chosen = if self.bag.len() == 1 {
            let kind = self.bag[0];
            if last.is_some_and(|(prev, t)| prev == kind && time - t < 55.0) {
                return None;
            }
            kind
        } else {
            let picks: Vec<_> = self
                .bag
                .iter()
                .copied()
                .filter(|k| !last.is_some_and(|(prev, _)| prev == *k))
                .collect();
            let fresh: Vec<_> = picks
                .iter()
                .copied()
                .filter(|k| !history.iter().flatten().any(|(prev, _)| prev == k))
                .collect();
            let older: Vec<_> = picks
                .iter()
                .copied()
                .filter(|k| !history[1].is_some_and(|(prev, _)| prev == *k))
                .collect();
            let choices = if !fresh.is_empty() {
                &fresh
            } else if !older.is_empty() && self.random(0.0, 1.0) < 0.85 {
                &older
            } else {
                &picks
            };
            if choices.is_empty() {
                return None;
            }
            choices[self.random(0.0, choices.len() as f32) as usize]
        };
        self.bag.retain(|k| *k != chosen);
        self.recent[owner] = [Some((chosen, time)), history[0], history[1]];
        Some(chosen)
    }

    pub fn weight(&self) -> f32 {
        let Some(k) = self.action else { return 0.0 };
        let (enter, exit) = if k == Sleep {
            (2.45, 1.8)
        } else {
            (0.74, 0.85)
        };
        smooth(0.0, 1.0, self.fade) * self.span(0.0, enter, self.duration - exit, self.duration)
    }
    fn span(&self, a: f32, b: f32, c: f32, d: f32) -> f32 {
        smooth(a, b, self.age) - smooth(c, d, self.age)
    }
    fn peek(&self) -> f32 {
        self.span(3.13, 3.76, 5.54, 6.63) + self.span(8.79, 9.72, 10.66, 11.81)
    }
    pub fn ash(&self) -> Option<(f32, f32)> {
        (self.action == Some(Ash)).then(|| (self.age, self.weight()))
    }
    pub fn pod(&self) -> Option<(f32, f32)> {
        (self.action == Some(Pod)).then(|| (self.age, self.weight()))
    }
    pub fn rings(&self) -> Option<(f32, f32)> {
        (self.action == Some(Rings)).then(|| (self.age, self.weight()))
    }
    pub fn ring_lift(&self) -> f32 {
        self.rings().map_or(0.0, |(age, w)| {
            w * (smooth(0.36, 1.3, age) - smooth(1.97, 2.85, age))
        })
    }
    pub fn cigarette_axis(&self, axis: Vec3) -> Vec3 {
        if let Some((u, w)) = self.pod() {
            return axis
                .lerp(Vec3::new(0.42 + 0.31 * (4.0 * u).sin(), 0.89, 0.36), w)
                .normalize();
        }
        let Some((u, w)) = self.ash() else {
            return axis;
        };
        axis.lerp(Vec3::new(0.93, -0.17 - 0.51 * ash_flick(u), -0.25), w)
            .normalize()
    }
    #[cfg(test)]
    pub(crate) fn sample_ash(&mut self, age: f32) {
        self.start(Ash);
        self.age = age;
    }
    #[cfg(test)]
    pub(crate) fn sample_pod(&mut self, age: f32) {
        self.start(Pod);
        self.age = age;
    }
    #[cfg(test)]
    pub(crate) fn sample_rings(&mut self, age: f32) {
        self.start(Rings);
        self.age = age;
    }

    pub fn fingers(&self, rain: bool) -> [f32; 2] {
        let pose = self.pose(rain);
        let curl = match self.action {
            Some(Chin) => 0.65,
            Some(Yawn) => 0.62,
            Some(Rub) => 0.94,
            Some(Gust) => 0.28,
            Some(Fringe) => 0.16 + 0.22 * self.span(2.33, 2.91, 2.96, 3.54),
            Some(Ear) => {
                let stroke = |a, b| (PI * smooth(a, b, self.age)).sin();
                0.26 + 0.17
                    * (stroke(1.26, 1.96) - 0.6 * stroke(1.96, 2.26) + 0.88 * stroke(2.26, 2.86)
                        - 0.33 * stroke(2.86, 3.16))
            }
            _ => 0.44,
        };
        let mut fingers = [
            pose.touch.map_or(0.0, |(_, w)| curl * w),
            pose.right_touch.map_or(0.0, |(_, w)| curl * w),
        ];
        if self.action == Some(Stretch) {
            fingers[0] = 0.53
                * (self.span(0.08, 0.96, 1.01, 2.12) + 0.68 * self.span(3.34, 4.21, 4.33, 5.32))
                * smooth(0.0, 1.0, self.fade);
        }
        fingers
    }

    pub fn notification(&self) -> Option<f32> {
        (self.action == Some(Message))
            .then(|| {
                let weight = self.weight();
                1.0 + weight * (1.25 + 0.25 * (8.0 * self.age).sin())
            })
            .filter(|_| self.weight() > 0.17)
    }

    pub fn nap(&self) -> f32 {
        if self.action == Some(Sleep) {
            self.weight()
        } else {
            0.0
        }
    }
    pub fn tail_speed(&self, owner: usize) -> f32 {
        let speed = 1.04
            + 0.08 * owner as f32
            + self.weight()
                * if matches!(self.action, Some(Music | Closer | Stretch)) {
                    0.85
                } else {
                    -0.32
                };
        speed + (0.32 - speed) * self.nap()
    }
    pub fn pose(&self, rain: bool) -> Pose {
        let Some(k) = self.action else {
            return Pose::default();
        };
        let u = self.age;
        let wave = (u * 2.4).sin();
        let sway = (u * 1.56).sin();
        let mut p = Pose::default();
        let hand = |delay: f32, length: f32| {
            smooth(0.0, 1.0, self.fade)
                * self.span(
                    delay,
                    delay + length,
                    self.duration - length - delay,
                    self.duration - delay,
                )
        };
        let arc = |a, b| (PI * smooth(a, b, u)).sin();
        let stroke = |t: f32| {
            let part = |a, b| (PI * smooth(a, b, t)).sin();
            part(1.26, 1.96) - 0.6 * part(1.96, 2.26) + 0.88 * part(2.26, 2.86)
                - 0.33 * part(2.86, 3.16)
        };
        let (pitch, yaw, roll, lean, twist) = match k {
            Doze => {
                let peek = self.peek();
                let drop = self.span(0.29, 2.33, 3.39, 4.14) + self.span(6.03, 8.19, 9.07, 9.76);
                p.height = -0.014 - 0.031 * drop;
                p.body.z = -0.076 * drop;
                (
                    0.233 + 0.255 * drop - 0.147 * peek + 0.018 * sway,
                    0.19 - 0.11 * peek,
                    -0.17 - 0.088 * drop + 0.096 * peek,
                    -0.048 * drop,
                    0.0,
                )
            }
            Sleep => {
                p.height = -0.075 - 0.009 * sway;
                p.body.z = -0.224;
                (
                    0.45 + 0.026 * sway,
                    0.27,
                    -0.36 + 0.019 * wave,
                    -0.144,
                    -0.045,
                )
            }
            Peek => {
                let away = smooth(2.8, 3.32, u);
                (
                    0.125 + 0.113 * away,
                    -0.14 - 0.49 * away,
                    0.091 - 0.151 * away,
                    0.052,
                    -0.11 * away,
                )
            }
            Daydream => {
                p.body.z = -0.152;
                p.height = -0.052;
                (
                    0.172 + 0.024 * sway,
                    0.72 + 0.055 * wave,
                    -0.16,
                    -0.103,
                    0.21,
                )
            }
            Chin => {
                p.height = -0.029;
                p.touch = Some((Vec3::new(-0.069, -0.106, 0.12), hand(0.035, 1.06)));
                p.right_touch = Some((Vec3::new(0.069, -0.106, 0.12), hand(0.22, 1.06)));
                (
                    0.142 + 0.095 * smooth(0.69, 1.41, u) + 0.019 * sway,
                    0.108,
                    -0.062 + 0.076 * sway,
                    0.128,
                    0.0,
                )
            }
            Stretch => {
                let rise = self.span(0.42, 2.02, 3.35, 5.07);
                let inhale = arc(0.17, 4.94);
                let settle = arc(4.02, 5.47);
                p.body.z = -0.152 * rise + 0.035 * settle;
                p.height = 0.042 * inhale - 0.027 * settle;
                p.shoulder = 0.048 * rise + 0.008 * inhale;
                let span = |a, b, c, d| self.span(a, b, c, d) * smooth(0.0, 1.0, self.fade);
                let reach = span(0.26, 1.99, 3.48, 5.33);
                let extend = span(0.84, 2.37, 3.28, 4.91);
                let fold = span(0.08, 0.96, 1.01, 2.12) + 0.68 * span(3.34, 4.21, 4.33, 5.32);
                let unroll = span(1.23, 2.55, 3.15, 4.61);
                p.stretch = [
                    Vec3::new(
                        -0.36 * reach - 0.095 * fold,
                        0.14 * extend,
                        -reach * (2.31 + 0.062 * (2.34 * u).sin()),
                    ),
                    Vec3::new(
                        0.32 * extend - 0.64 * fold,
                        0.0,
                        -0.36 * extend - 0.81 * fold,
                    ),
                    Vec3::new(0.22 * unroll, -0.52 * unroll, 0.38 * fold - 0.44 * unroll),
                ];
                (
                    0.19 - 0.333 * rise + 0.053 * settle,
                    0.11 - 0.29 * inhale,
                    -0.032 - 0.156 * rise + 0.053 * settle,
                    -0.105 * inhale,
                    0.085 * rise,
                )
            }
            Yawn => {
                p.shoulder = 0.032;
                if !rain {
                    p.touch = Some((Vec3::new(-0.009, -0.119, 0.181), hand(0.16, 1.09)));
                }
                (
                    0.124 - 0.27 * arc(0.18, 3.27) + 0.054 * smooth(2.67, 3.6, u),
                    -0.095,
                    0.098,
                    -0.105,
                    0.0,
                )
            }
            Rub => {
                let rub = (9.0 * u + 0.26 * (3.0 * u).sin()).sin();
                p.touch = Some((
                    Vec3::new(
                        -0.039 + 0.013 * rub,
                        -0.042 + 0.009 * (9.0 * u).cos(),
                        0.151,
                    ),
                    hand(0.11, 0.96),
                ));
                (0.285 + 0.016 * (9.0 * u).sin(), -0.096, 0.182, 0.086, 0.0)
            }
            Gust => {
                let hold = self.span(0.08, 1.15, 2.59, 3.94);
                let press = smooth(0.69, 1.41, u);
                p.shoulder = 0.032 * hold;
                p.body.z = 0.06 * hold;
                p.touch = Some((
                    Vec3::new(
                        -0.102 - 0.038 * press,
                        0.076 + 0.032 * press + 0.006 * (u * 4.0).sin(),
                        0.171 - 0.039 * press,
                    ),
                    hand(0.06, 0.98),
                ));
                (
                    0.17 + 0.125 * hold,
                    0.09 + 0.18 * hold,
                    0.04 + 0.137 * hold,
                    0.056 * hold,
                    -0.064 * hold,
                )
            }
            Fringe => {
                let sweep = smooth(1.19, 2.56, u);
                let dip = arc(0.14, 2.53);
                let tuck = self.span(2.33, 2.91, 2.96, 3.54);
                p.touch = Some((
                    Vec3::new(
                        -0.033 - 0.114 * sweep - 0.01 * tuck,
                        0.056 + 0.037 * (PI * sweep).sin() - 0.021 * tuck,
                        0.174 - 0.077 * sweep - 0.018 * tuck,
                    ),
                    hand(0.085, 1.13),
                ));
                p.shoulder = 0.023 * (0.32 + 0.68 * dip);
                p.body.z = 0.052 * dip;
                (
                    0.143 + 0.103 * dip,
                    0.049 + 0.258 * sweep,
                    0.042 + 0.128 * dip,
                    0.048 * dip,
                    -0.068 * dip,
                )
            }
            Ear => {
                let tilt = self.span(0.65, 1.65, 2.96, 3.91);
                let rub = stroke(u);
                p.ear = Vec3::new(
                    -0.125 * tilt,
                    0.0,
                    0.18 * tilt + 0.103 * stroke(u - 0.077) - 0.147 * arc(3.12, 3.48),
                );
                p.body.z = 0.062 * tilt;
                p.shoulder = 0.026 * tilt + 0.004 * rub;
                if !rain {
                    p.touch = Some((
                        Vec3::new(
                            -0.157 + 0.012 * rub,
                            0.128 + 0.021 * rub,
                            0.061 - 0.018 * rub,
                        ),
                        hand(0.12, 1.22),
                    ));
                }
                (
                    0.112 + 0.091 * tilt - 0.025 * rub,
                    0.15 + 0.15 * tilt,
                    0.014 + 0.226 * tilt + 0.024 * rub,
                    0.034 * tilt,
                    0.0,
                )
            }
            Ash | Pod => (0.44 + 0.025 * wave, 0.59, -0.103, 0.036, 0.155),
            Rings => (
                0.112 - 0.107 * smooth(2.0, 3.0, u),
                0.16,
                -0.026,
                -0.01,
                0.075,
            ),
            Message => {
                p.body.z = -0.083;
                (0.528 + 0.022 * wave, 0.88, -0.095, 0.023, 0.355)
            }
            Music => {
                let rhythm = (u * 3.84 + 0.16 * (1.53 * u).sin()).sin();
                p.body.z = 0.056 * (u * 3.84 - 0.45).sin();
                p.shoulder = 0.013 * rhythm;
                (
                    0.155 + 0.056 * (u * 7.68).sin(),
                    0.125 + 0.147 * rhythm,
                    0.122 * rhythm - 0.047,
                    0.0,
                    0.0,
                )
            }
            Closer => {
                let lean = self.span(0.18, 1.24, 2.7, 4.15);
                p.body.z = -0.052;
                p.height = -0.032 * lean;
                (0.079, 0.076, 0.157 + 0.03 * wave, 0.34 * lean, 0.0)
            }
            Blush => {
                p.body.z = 0.076 * (1.58 * u - 0.38).sin();
                (
                    0.141 + 0.061 * wave,
                    0.11 + 0.13 * sway,
                    -0.129 + 0.088 * sway,
                    -0.04,
                    0.0,
                )
            }
        };
        p.head = Vec3::new(pitch, yaw, roll);
        p.body.x = lean;
        p.body.y = twist;
        p
    }
}

impl Habits {
    pub fn expression(&self, gaze: [i32; 2], blink: bool) -> Expression {
        let w = self.weight();
        let base = Expression {
            gaze,
            lids: if blink { 4 } else { 0 },
            ..Expression::default()
        };
        let Some(k) = self.action.filter(|_| w >= 0.035) else {
            return base;
        };
        let s = |a, b, c, d| self.span(a, b, c, d);
        let mut eyes = [0.0, 0.0];
        let (lids, smile, mouth, rose) = match k {
            Doze => {
                let peek = self.peek();
                eyes = [-peek, -peek];
                (
                    (0.47 + 0.53 * (s(0.5, 1.53, 3.1, 3.7) + s(6.0, 7.2, 8.7, 9.69)))
                        * (1.0 - peek),
                    0.39 * peek,
                    0.0,
                    0.0,
                )
            }
            Sleep => (
                smooth(0.11, 0.83, w) + 0.35 * s(0.48, 0.83, 1.01, 1.32),
                0.0,
                0.0,
                0.0,
            ),
            Peek => {
                eyes[0] = 2.0 - 4.0 * smooth(2.67, 2.81, self.age);
                (
                    s(2.78, 2.88, 2.93, 3.03),
                    0.0,
                    0.0,
                    0.49 * smooth(2.8, 3.44, self.age),
                )
            }
            Daydream => {
                eyes[0] = 2.0;
                (0.42 * s(1.74, 2.55, 5.52, 6.53), 0.0, 0.0, 0.0)
            }
            Chin => (
                0.37 * s(1.14, 1.55, 2.72, 3.25) + s(3.42, 3.95, 4.31, 4.77),
                0.67 * s(2.9, 3.67, 4.93, 5.66),
                0.0,
                0.0,
            ),
            Stretch => (
                s(0.75, 1.51, 3.77, 4.61),
                s(1.63, 2.43, 3.55, 4.54),
                0.0,
                0.0,
            ),
            Yawn => (
                s(0.24, 0.79, 3.08, 3.85),
                0.0,
                s(0.71, 1.59, 2.44, 3.31),
                0.0,
            ),
            Rub => (s(0.41, 0.8, 3.06, 3.51), 0.0, 0.0, 0.0),
            Fringe => {
                eyes[0] = -s(0.25, 0.61, 1.67, 2.37);
                (
                    0.8 * s(1.01, 1.27, 1.43, 1.78),
                    0.42 * s(2.1, 2.76, 3.21, 3.89),
                    0.0,
                    0.0,
                )
            }
            Ear => (
                s(1.29, 1.69, 2.58, 3.22),
                0.73 * s(1.41, 2.13, 3.06, 3.85),
                0.0,
                0.0,
            ),
            Gust => {
                eyes[0] = 1.0;
                (0.81 * s(0.36, 1.02, 1.57, 2.46), 0.0, 0.0, 0.0)
            }
            Message | Ash | Pod => {
                eyes = [2.0, 1.0];
                (0.0, 0.0, 0.0, 0.0)
            }
            Rings => (
                0.43 * s(1.15, 1.53, 2.05, 2.38),
                0.0,
                0.31 * (s(2.46, 2.63, 2.84, 3.02) + s(3.17, 3.35, 3.61, 3.81)),
                0.0,
            ),
            Music => (
                s(1.13, 1.75, 4.67, 5.18),
                s(0.87, 1.71, 5.71, 6.53),
                0.0,
                0.0,
            ),
            Closer => (
                s(2.18, 2.54, 3.08, 3.5),
                s(1.95, 2.69, 3.24, 3.99),
                0.29 * s(0.45, 0.72, 1.6, 1.96),
                0.0,
            ),
            Blush => {
                let r = s(0.15, 1.52, 4.06, 5.15);
                (0.57 * r, 0.72 * s(0.95, 1.76, 3.84, 4.72), 0.0, r)
            }
        };
        let lead = smooth(0.02, 0.37, w);
        Expression {
            gaze: std::array::from_fn(|i| {
                (gaze[i] as f32 * (1.0 - lead) + eyes[i] * lead).round() as i32
            }),
            lids: if blink {
                4
            } else {
                (4.0 * lids.min(1.0) * smooth(0.0, 0.48, w)).round() as u8
            },
            smile: (3.0 * smile * w).round() as u8,
            mouth: (4.0 * mouth * w).round() as u8,
            blush: (4.0 * rose * w).round() as u8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vape_ring_action_lifts_the_device_then_shapes_the_exhale() {
        let mut h = Habits::default();
        h.sample_rings(0.0);
        assert_eq!(h.ring_lift(), 0.0);
        h.age = 1.5;
        assert!(h.ring_lift() > 0.95);
        h.age = 2.7;
        assert!(h.expression([0, 0], false).mouth > 0);
        h.age = 3.2;
        assert_eq!(h.ring_lift(), 0.0);
    }
    #[test]
    fn sleep_follows_local_time_and_wakes_smoothly() {
        assert!(SleepMode::Auto.active(0.0) && SleepMode::Auto.active(5.99));
        assert!(!SleepMode::Auto.active(6.0) && !SleepMode::Off.active(3.0));
        let mut h = Habits::default();
        for i in 0..600 {
            h.advance(1.0 / 30.0, i as f32 / 30.0, 5, true, false, false, 0.0);
        }
        assert_eq!(h.nap(), 1.0);
        assert_eq!(h.expression([0, 0], false).lids, 4);
        h.advance(0.05, 20.05, 5, false, false, false, 0.0);
        assert!(h.nap() > 0.0 && h.nap() < 1.0);
        for i in 2..18 {
            h.advance(0.05, 20.0 + i as f32 * 0.05, 5, false, false, false, 0.0);
        }
        assert_eq!(h.nap(), 0.0);
    }
    #[test]
    fn gesture_deck_visits_every_action_before_refilling_and_respects_rain() {
        let mut h = Habits::default();
        for owner in 0..6 {
            h.bag.clear();
            let mut used = Vec::new();
            for i in 0..POOLS[owner].len() {
                let choice = h.choose(owner, 100.0 * i as f32, false).unwrap();
                assert!(!used.contains(&choice));
                used.push(choice);
            }
            assert_eq!(used.len(), POOLS[owner].len());
        }
        h.bag.clear();
        for i in 0..12 {
            if let Some(choice) = h.choose(1, i as f32 * 60.0, true) {
                assert!(!choice.needs_free_hand());
            }
        }
        assert_eq!(h.recent[1][0].unwrap().0, Ear);
    }

    #[test]
    fn ash_fades_when_an_action_reserves_the_hands() {
        let mut h = Habits::default();
        h.advance(0.0, 0.0, 5, false, false, false, 0.0);
        h.sample_ash(1.4);
        let mut prev = h.weight();
        for i in 0..15 {
            h.advance(
                1.0 / 30.0,
                1.4 + i as f32 / 30.0,
                5,
                false,
                true,
                false,
                0.0,
            );
            let weight = h.weight();
            assert!(weight <= prev);
            assert!(prev - weight < 0.13);
            prev = weight;
        }
        assert!(h.ash().is_none());
    }

    #[test]
    fn all_habits_blend_out_and_use_valid_face_textures() {
        let mut h = Habits::default();
        for kind in POOLS
            .into_iter()
            .flatten()
            .copied()
            .chain([Doze, Sleep, Gust])
        {
            h.start(kind);
            for i in 0..=180 {
                h.age = h.duration * (i as f32 / 180.0);
                let pose = h.pose(false);
                assert!(pose.body.is_finite() && pose.head.is_finite());
                let f = h.expression([-2, 1], false);
                assert!(f.gaze[0].abs() <= 2 && f.gaze[1].abs() <= 1 && f.lids <= 4);
                assert!((0.0..=1.0).contains(&h.weight()));
            }
            assert!(h.weight() < 0.0001);
        }
    }
}

pub(crate) fn ash_flick(age: f32) -> f32 {
    (PI * smooth(1.14, 1.46, age)).sin() + 0.78 * (PI * smooth(1.66, 1.94, age)).sin()
}
