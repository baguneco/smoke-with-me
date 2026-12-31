use crate::habits::{Habits, SleepMode};
use jiff::{tz::TimeZone, Timestamp};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    Snow,
    Clear,
    Rain,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SavedSettings {
    pub character: usize,
    pub outfit: Option<usize>,
    pub night: bool,
    pub day: bool,
    pub weather: Weather,
    pub season: u8,
    pub look: u8,
    pub real_time: bool,
    pub automatic: bool,
    pub sleep_mode: SleepMode,
    pub camera_zoom: u8,
    pub camera_x: i8,
    pub camera_y: i8,
}

impl Weather {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Snow => Self::Clear,
            Self::Clear => Self::Rain,
            Self::Rain => Self::Snow,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Snow => "snow",
            Self::Clear => "clear",
            Self::Rain => "rain",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    Phone,
    Actor,
    Background,
}

/// Scene state and input are independent of GLB parsing and GPU rendering.
pub struct Logic {
    pub time: f32,
    pub character: usize,
    pub outfit: Option<usize>,
    pub night: bool,
    pub day: bool,
    pub dark: f32,
    pub daylight: f32,
    pub weather: Weather,
    pub frost: f32,
    pub wet: f32,
    rainbow: f32,
    powder: f32,
    pub puddles: f32,
    pub late: f32,
    pub season: u8,
    pub seasons: [f32; 4],
    pub habits: Habits,
    pub tail_phase: f32,
    tail_speed: f32,
    pub chime_angle: f32,
    chime_velocity: f32,
    pub look: u8,
    look_from: [f32; 5],
    pub look_mix: f32,
    pub real_time: bool,
    pub automatic: bool,
    pub sleep_mode: SleepMode,
    pub camera_zoom: u8,
    pub camera_x: i8,
    pub camera_y: i8,
    clock_hour: f32,
    clock_time: u16,
    clock_minute: i64,
    clock_initialized: bool,
    weather_slot: i64,
    pub wind_speed: f32,
    pub wind_travel: f32,
    wind_peak: f32,
    next_gust: f32,
    pub paused: bool,
    pub cursor: [f32; 2],
    pub cursor_active: bool,
    pub cursor_goal: [f32; 2],
    pub phone_open: bool,
    pub phone_progress: f32,
    cursor_last_motion: f32,
    pub hello_until: f32,
    smoke_started: f32,
    next_smoke: f32,
    pending_smoke: bool,
}

impl Default for Logic {
    fn default() -> Self {
        Self {
            time: 0.0,
            character: 5,
            outfit: None,
            night: false,
            day: false,
            dark: 0.0,
            daylight: 0.0,
            weather: Weather::Snow,
            frost: 1.0,
            wet: 0.0,
            rainbow: 0.0,
            powder: 1.0,
            puddles: 0.0,
            late: 0.0,
            season: 3,
            seasons: [0.0, 0.0, 0.0, 1.0],
            habits: Habits::default(),
            tail_phase: 0.0,
            tail_speed: 1.0,
            chime_angle: 0.0,
            chime_velocity: 0.0,
            look: 0,
            look_from: [0.0; 5],
            look_mix: 1.0,
            real_time: false,
            automatic: false,
            sleep_mode: SleepMode::Off,
            camera_zoom: 50,
            camera_x: -40,
            camera_y: 15,
            clock_hour: 0.0,
            clock_time: 0,
            clock_minute: -1,
            clock_initialized: false,
            weather_slot: -1,
            wind_speed: 0.67,
            wind_travel: 0.0,
            wind_peak: 0.0,
            next_gust: 24.0,
            paused: false,
            cursor: [0.0, 0.0],
            cursor_active: false,
            cursor_goal: [0.0, 0.0],
            phone_open: false,
            phone_progress: 0.0,
            cursor_last_motion: -100.0,
            hello_until: -1.0,
            smoke_started: -100.0,
            next_smoke: 16.0,
            pending_smoke: false,
        }
    }
}

impl Logic {
    fn sync_clock(&mut self) {
        let now = Timestamp::now();
        let minute = now.as_second().div_euclid(60);
        if minute == self.clock_minute {
            return;
        }
        let local = now.to_zoned_datetime(TimeZone::system());
        self.sync_clock_at(
            local.month() as u8,
            local.hour() as u8,
            local.minute() as u8,
            minute.div_euclid(30),
        );
        self.clock_minute = minute;
    }

    fn sync_clock_at(&mut self, month: u8, hour: u8, minute: u8, slot: i64) {
        let first = !self.clock_initialized;
        self.clock_time = hour as u16 * 60 + minute as u16;
        self.clock_hour = hour as f32 + minute as f32 / 60.0;
        if self.real_time {
            self.night = hour < 6 || hour >= 18;
            self.day = false;
            if first {
                self.dark = if self.night { 1.0 } else { 0.0 };
                self.daylight = smooth_range(6.0, 8.0, self.clock_hour)
                    * (1.0 - smooth_range(16.0, 18.0, self.clock_hour));
            }
        }
        if self.automatic {
            let season = match month {
                3..=5 => 0,
                6..=8 => 1,
                9..=11 => 2,
                _ => 3,
            };
            if season != self.season {
                self.season = season;
            }
            if slot != self.weather_slot {
                let random =
                    ((slot as u32 ^ 0x5a43).wrapping_mul(1_640_531_527) as f64) / 4_294_967_296.0;
                let threshold = [0.66, 0.72, 0.74, 0.8][season as usize];
                self.weather = if season == 3 && random < 0.36 {
                    Weather::Snow
                } else if random > threshold {
                    Weather::Rain
                } else {
                    Weather::Clear
                };
                if first {
                    self.frost = if self.weather == Weather::Snow {
                        1.0
                    } else {
                        0.0
                    };
                    self.wet = if self.weather == Weather::Rain {
                        1.0
                    } else {
                        0.0
                    };
                }
                self.weather_slot = slot;
            }
        }
        if first {
            self.seasons = [0.0; 4];
            self.seasons[self.season as usize] = 1.0;
            self.powder = self.frost;
            self.puddles = self.wet;
            self.late = self.quiet_hours();
        }
        self.clock_initialized = true;
    }

    pub fn clock_label(&self) -> String {
        format!("{:02}:{:02}", self.clock_time / 60, self.clock_time % 60)
    }

    pub fn saved_settings(&self) -> SavedSettings {
        SavedSettings {
            character: self.character,
            outfit: self.outfit,
            night: self.night,
            day: self.day,
            weather: self.weather,
            season: self.season,
            look: self.look,
            real_time: self.real_time,
            automatic: self.automatic,
            sleep_mode: self.sleep_mode,
            camera_zoom: self.camera_zoom,
            camera_x: self.camera_x,
            camera_y: self.camera_y,
        }
    }

    pub fn apply_settings(&mut self, saved: SavedSettings) {
        self.character = saved.character;
        self.outfit = saved.outfit;
        self.night = saved.night;
        self.day = saved.day;
        self.weather = saved.weather;
        self.season = saved.season;
        self.seasons = [0.0; 4];
        self.seasons[self.season as usize] = 1.0;
        self.look = saved.look;
        self.look_from = [0.0; 5];
        self.look_mix = 1.0;
        self.real_time = saved.real_time;
        self.automatic = saved.automatic;
        self.sleep_mode = saved.sleep_mode;
        self.camera_zoom = saved.camera_zoom;
        self.camera_x = saved.camera_x;
        self.camera_y = saved.camera_y;
        self.clock_minute = -1;
        self.clock_initialized = false;
        self.weather_slot = -1;
        self.dark = if saved.night { 1.0 } else { 0.0 };
        self.daylight = if saved.day { 1.0 } else { 0.0 };
        self.frost = if saved.weather == Weather::Snow {
            1.0
        } else {
            0.0
        };
        self.wet = if saved.weather == Weather::Rain {
            1.0
        } else {
            0.0
        };
        self.rainbow = 0.0;
    }

    pub fn advance(&mut self, dt: f32) {
        if self.paused {
            return;
        }
        let dt = dt.min(0.077);
        self.time += dt;
        let phone_goal = self.phone_open && !self.pending_smoke && self.smoking_phase().is_none();
        let rate = if phone_goal { 0.90 } else { 1.10 };
        self.phone_progress = (self.phone_progress
            + (if phone_goal { 1.0 } else { -1.0 }) * dt * rate)
            .clamp(0.0, 1.0);
        if self.pending_smoke && self.phone_progress == 0.0 && self.habits.weight() < 0.001 {
            self.start_smoking();
            self.pending_smoke = false;
        }
        self.sync_clock();
        let sleeping = self.sleeping();
        if sleeping || self.phone_progress > 0.0 || self.phone_open || self.greeting() {
            self.next_smoke = self.next_smoke.max(self.time + 4.0);
        }
        if self.habits.weight() > 0.001 {
            self.next_smoke = self.next_smoke.max(self.time + 0.6);
        }
        if self.time >= self.next_smoke && self.habits.weight() < 0.001 {
            self.start_smoking();
        }
        self.look_mix = (self.look_mix + dt / 0.42).min(1.0);
        let blend = 1.0 - (-3.6 * dt).exp();
        for (i, weight) in self.seasons.iter_mut().enumerate() {
            let goal = if i == self.season as usize { 1.0 } else { 0.0 };
            *weight += (goal - *weight) * blend;
        }
        let busy = self.phone_progress > 0.0
            || self.phone_open
            || self.pending_smoke
            || self.greeting()
            || self.smoking_phase().is_some()
            || self.next_smoke - self.time < 0.5;
        self.habits.advance(
            dt,
            self.time,
            self.character,
            sleeping,
            busy,
            self.weather == Weather::Rain,
            self.wind_peak,
        );
        let target_speed = self.habits.tail_speed(self.character);
        self.tail_speed += (target_speed - self.tail_speed) * (1.0 - (-3.0 * dt).exp());
        self.tail_phase += self.tail_speed * dt;
        let target_dark = if self.day {
            0.0
        } else if self.night {
            1.0
        } else {
            0.0
        };
        self.dark += (target_dark - self.dark) * (1.0 - (-dt / 1.72).exp());
        let target_daylight = if self.real_time {
            smooth_range(6.0, 8.0, self.clock_hour)
                * (1.0 - smooth_range(16.0, 18.0, self.clock_hour))
        } else if self.day {
            1.0
        } else {
            0.0
        };
        self.daylight += (target_daylight - self.daylight) * (1.0 - (-dt / 1.72).exp());
        self.late += (self.quiet_hours() - self.late) * (1.0 - (-dt * 0.95).exp());
        let weather_step = dt / if self.automatic { 38.0 } else { 5.0 };
        let snowing = self.weather == Weather::Snow;
        let raining = self.weather == Weather::Rain;
        self.frost =
            (self.frost + if snowing { weather_step } else { -weather_step }).clamp(0.0, 1.0);
        self.wet = (self.wet + if raining { weather_step } else { -weather_step }).clamp(0.0, 1.0);
        // Accumulation and drying continue independently of falling precipitation.
        let step = if self.automatic { dt / 3.0 } else { dt };
        let snow_rate = if snowing {
            self.frost / 14.0
        } else if raining {
            -1.0 / 8.0
        } else {
            -1.0 / 26.0
        };
        self.powder = (self.powder + step * snow_rate).clamp(0.0, 1.0);
        let water_rate = if raining {
            self.wet / 3.3
        } else if self.powder > 0.05 && !snowing {
            0.06
        } else {
            -1.0 / 22.0
        };
        self.puddles = (self.puddles + step * water_rate).clamp(0.0, 1.0);
        if self.weather == Weather::Rain && self.wet > 0.55 {
            self.rainbow = 30.0;
        } else if self.weather != Weather::Rain {
            self.rainbow = (self.rainbow - dt).max(0.0);
        }
        if self.time >= self.next_gust {
            self.next_gust = self.time + 58.0;
        }
        let gust_age = self.time - self.next_gust + 58.0;
        self.wind_peak = smooth_range(0.0, 1.35, gust_age) - smooth_range(2.56, 4.6, gust_age);
        let flutter = 0.16 * (self.time * 2.31).sin()
            + 0.09 * (self.time * 4.07 + 0.9).sin()
            + 0.065 * (self.time * 6.7).cos();
        self.wind_speed = 0.56
            + 0.17 * (self.time * 0.56).sin()
            + flutter
            + 0.16 * self.rain()
            + self.wind_peak * (1.04 + 0.12 * (self.time * 5.0).sin());
        self.wind_travel += self.wind_speed * dt;
        if self.chime_strength() > 0.006 {
            let force = (-self.wind_speed * (0.46 + 0.12 * self.flutter())).clamp(-1.05, 0.04);
            self.chime_velocity += (force - self.chime_angle) * dt * 34.0;
            self.chime_velocity *= (-dt * 4.1).exp();
            self.chime_angle += self.chime_velocity * dt;
        }
        let ease = 1.0 - (-5.25 * dt).exp();
        for i in 0..2 {
            let target = if self.phone_open {
                0.0
            } else {
                self.cursor_goal[i]
            };
            self.cursor[i] += (target - self.cursor[i]) * ease;
        }
    }

    pub fn select_light(&mut self, day: bool, night: bool, real_time: bool) {
        self.day = day;
        self.night = night;
        self.real_time = real_time;
        if real_time {
            self.clock_minute = -1;
        }
    }

    pub fn set_look(&mut self, look: u8) {
        self.look_from = self.look_weights();
        self.look = look;
        self.look_mix = 0.0;
    }

    pub fn key(&mut self, key: KeyCode) -> bool {
        match key {
            KeyCode::Digit1 => self.character = 0,
            KeyCode::Digit2 => self.character = 1,
            KeyCode::Digit3 => self.character = 2,
            KeyCode::Digit4 => self.character = 3,
            KeyCode::Digit5 => self.character = 4,
            KeyCode::Digit6 => self.character = 5,
            KeyCode::KeyZ => self.sleep_mode = self.sleep_mode.next(),
            KeyCode::KeyO => {
                self.outfit = match self.outfit {
                    None => Some(0),
                    Some(0) => Some(1),
                    Some(1) => Some(2),
                    _ => None,
                };
            }
            KeyCode::Space => self.hello_until = self.time + 3.0,
            KeyCode::KeyC => {
                if self.smoking_phase().is_some() {
                    return false;
                }
                self.phone_open = false;
                if self.phone_progress > 0.0 || self.habits.weight() > 0.001 {
                    self.pending_smoke = true;
                } else {
                    self.start_smoking();
                }
            }
            KeyCode::KeyN => self.select_light(false, !self.night, false),
            KeyCode::KeyD => self.select_light(!self.day, false, false),
            KeyCode::KeyT => self.select_light(self.day, self.night, !self.real_time),
            KeyCode::KeyA => {
                self.automatic = !self.automatic;
                self.clock_minute = -1;
            }
            KeyCode::KeyW => {
                self.automatic = false;
                self.weather = self.weather.next();
            }
            KeyCode::KeyS => {
                self.automatic = false;
                self.season = (self.season + 1) % 4;
            }
            KeyCode::KeyL => {
                self.set_look((self.look + 1) % 6);
            }
            KeyCode::KeyV => {
                if self.camera_zoom == 50 && self.camera_x == -40 && self.camera_y == 15 {
                    (self.camera_zoom, self.camera_x, self.camera_y) = (100, 0, 0);
                } else {
                    (self.camera_zoom, self.camera_x, self.camera_y) = (50, -40, 15);
                }
            }
            KeyCode::Equal | KeyCode::NumpadAdd => {
                self.camera_zoom = self.camera_zoom.saturating_add(5).min(165);
            }
            KeyCode::Minus | KeyCode::NumpadSubtract => {
                self.camera_zoom = self.camera_zoom.saturating_sub(5).max(40);
            }
            KeyCode::ArrowLeft => self.camera_x = self.camera_x.saturating_sub(10).max(-100),
            KeyCode::ArrowRight => self.camera_x = self.camera_x.saturating_add(10).min(100),
            KeyCode::ArrowUp => self.camera_y = self.camera_y.saturating_add(10).min(100),
            KeyCode::ArrowDown => self.camera_y = self.camera_y.saturating_sub(10).max(-100),
            KeyCode::KeyP => self.paused = !self.paused,
            KeyCode::Tab => self.phone_open = !self.phone_open,
            KeyCode::Escape if self.phone_open => self.phone_open = false,
            KeyCode::Escape => return true,
            _ => {}
        }
        false
    }

    pub fn event(
        &mut self,
        event: &WindowEvent,
        width: f32,
        height: f32,
        pick: impl FnOnce([f32; 2]) -> Pick,
    ) -> bool {
        match event {
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(key) = event.physical_key {
                    return self.key(key);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_active = true;
                let goal = [
                    ((position.x as f32 / width.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0),
                    (1.0 - (position.y as f32 / height.max(1.0)) * 2.0).clamp(-1.0, 1.0),
                ];
                if (goal[0] - self.cursor_goal[0]).abs() > 0.001
                    || (goal[1] - self.cursor_goal[1]).abs() > 0.001
                {
                    self.cursor_last_motion = self.time;
                }
                self.cursor_goal = goal;
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.cursor_active = false;
                self.cursor_goal = [0.0, 0.0];
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if self.cursor_active {
                    if self.phone_open {
                        crate::phone::click(
                            self,
                            crate::phone::hit(self.cursor_goal, width, height),
                        );
                    } else {
                        match pick(self.cursor_goal) {
                            Pick::Phone => self.phone_open = true,
                            Pick::Actor => self.hello_until = self.time + 3.0,
                            Pick::Background => {}
                        }
                    }
                }
            }
            _ => {}
        }
        false
    }

    pub fn greeting(&self) -> bool {
        self.time < self.hello_until
    }

    /// Pointer attention fades after the pointer rests, as in the wallpaper.
    pub fn cursor_focus(&self) -> f32 {
        if !self.cursor_active || self.phone_open {
            return 0.0;
        }
        let focus = 1.0 - 0.91 * smooth_range(1.25, 4.4, self.time - self.cursor_last_motion);
        if self.sleeping() {
            0.34 * focus
        } else {
            focus
        }
    }

    /// A short, repeatable eye movement during an otherwise quiet idle.
    pub fn idle_glance(&self) -> [f32; 2] {
        if self.time < 12.0 || self.greeting() || self.smoking_age().is_some() {
            return [0.0, 0.0];
        }
        let cycle = (self.time - 12.0) / 5.3;
        let phase = (cycle.fract() * 5.3).max(0.0);
        let strength = smooth_range(0.0, 0.08, phase) * (1.0 - smooth_range(0.52, 0.82, phase));
        let index = cycle.floor() as u32;
        let side = if index.is_multiple_of(2) { -1.0 } else { 1.0 };
        let vertical = if index.is_multiple_of(3) { -0.45 } else { 0.0 };
        [side * 0.4 * strength, vertical * strength]
    }

    pub fn outfit(&self) -> usize {
        self.outfit
            .unwrap_or(if self.season == 3 || self.frost >= 0.5 {
                1
            } else {
                0
            })
    }

    pub fn smoking_age(&self) -> Option<f32> {
        let age = self.time - self.smoke_started;
        (0.0..12.0).contains(&age).then_some(age)
    }

    pub fn smoking_phase(&self) -> Option<f32> {
        let age = self.time - self.smoke_started;
        (-2.25..12.0).contains(&age).then_some(age)
    }

    pub fn cigarette_tip_visible(&self) -> bool {
        self.smoking_phase()
            .is_none_or(|phase| phase < -1.98 || phase > 2.15)
    }

    fn start_smoking(&mut self) {
        self.smoke_started = self.time + 2.25;
        self.next_smoke = self.time + 46.0;
    }

    pub fn smoking_exhale(&self) -> f32 {
        let Some(age) = self.smoking_age() else {
            return 0.0;
        };
        let inhale = if age < 5.5 { age - 1.21 } else { age - 6.19 };
        smooth_range(1.86, 2.22, inhale) - smooth_range(2.53, 3.15, inhale)
    }
    pub fn snow(&self) -> f32 {
        smooth(self.frost)
    }
    pub fn rain(&self) -> f32 {
        smooth(self.wet)
    }
    pub fn powder(&self) -> f32 {
        self.powder
    }

    pub fn sleeping(&self) -> bool {
        self.sleep_mode.active(self.clock_hour)
    }

    fn quiet_hours(&self) -> f32 {
        if self.sleeping() {
            return 1.0;
        }
        if self.night {
            smooth_range(1.72, 2.0, self.clock_hour)
                * (1.0 - smooth_range(3.92, 4.32, self.clock_hour))
        } else {
            0.0
        }
    }

    pub fn look_weights(&self) -> [f32; 5] {
        let t = smooth(self.look_mix);
        std::array::from_fn(|i| {
            let target = if self.look as usize == i + 1 {
                1.0
            } else {
                0.0
            };
            self.look_from[i] * (1.0 - t) + target * t
        })
    }

    pub fn look_label(&self) -> &'static str {
        ["original", "warm", "cool", "gold", "superia", "acros"][self.look as usize]
    }
    pub fn flutter(&self) -> f32 {
        (self.time * 4.07).sin() + 0.36 * (self.time * 6.91).sin()
    }

    pub fn chime_strength(&self) -> f32 {
        self.seasons[1] * (1.0 - self.snow())
    }

    pub fn blink(&self) -> bool {
        let t = self.time.rem_euclid(6.8);
        t > 6.64 || (2.88..3.01).contains(&t) || self.ember() > 0.84
    }

    pub fn ember(&self) -> f32 {
        let Some(age) = self.smoking_age() else {
            return 0.0;
        };
        let inhale = if age < 5.5 { age - 1.21 } else { age - 6.19 };
        smooth_range(0.8, 1.13, inhale) - smooth_range(1.49, 1.98, inhale)
    }

    pub fn prism(&self) -> f32 {
        smooth_range(0.0, 11.0, self.rainbow)
            * (1.0 - smooth_range(0.04, 0.68, self.wet))
            * (1.0 - self.frost)
    }
}

fn smooth(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

pub(crate) fn smooth_range(a: f32, b: f32, x: f32) -> f32 {
    smooth(((x - a) / (b - a)).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_and_time_ease_toward_the_selected_state() {
        let mut logic = Logic::default();
        logic.weather = Weather::Clear;
        logic.night = true;
        for _ in 0..65 {
            logic.advance(0.077);
        }
        assert!(logic.snow() < 0.001);
        assert!(logic.dark > 0.94 && logic.dark < 1.0);
        logic.weather = logic.weather.next();
        for _ in 0..65 {
            logic.advance(0.077);
        }
        assert!(logic.rain() > 0.999);
        logic.paused = true;
        let before = logic.time;
        logic.advance(0.077);
        assert_eq!(logic.time, before);
        assert_eq!(logic.outfit(), 1);
        logic.season = 0;
        logic.frost = 0.0;
        assert_eq!(logic.outfit(), 0);
        logic.outfit = Some(2);
        assert_eq!(logic.outfit(), 2);
    }

    #[test]
    fn phone_lift_reverses_and_pauses_with_the_scene() {
        let mut logic = Logic::default();
        logic.phone_open = true;
        for _ in 0..45 {
            logic.advance(1.0 / 30.0);
        }
        assert_eq!(logic.phone_progress, 1.0);
        logic.paused = true;
        logic.phone_open = false;
        logic.advance(1.0);
        assert_eq!(logic.phone_progress, 1.0);
        logic.paused = false;
        for _ in 0..36 {
            logic.advance(1.0 / 30.0);
        }
        assert_eq!(logic.phone_progress, 0.0);
    }

    #[test]
    fn smoking_waits_for_the_phone_to_return_and_phone_waits_for_smoking() {
        let mut logic = Logic::default();
        logic.phone_open = true;
        for _ in 0..45 {
            logic.advance(1.0 / 30.0);
        }
        assert_eq!(logic.phone_progress, 1.0);
        logic.key(KeyCode::KeyC);
        assert!(!logic.phone_open);
        while logic.phone_progress > 0.0 {
            logic.advance(1.0 / 30.0);
            if logic.phone_progress > 0.0 {
                assert!(logic.smoking_phase().is_none());
            }
        }
        assert!(logic.smoking_phase().is_some());
        assert!(logic.smoking_age().is_none());
        logic.phone_open = true;
        for _ in 0..300 {
            logic.advance(1.0 / 30.0);
            assert_eq!(logic.phone_progress, 0.0);
        }
        for _ in 0..160 {
            logic.advance(1.0 / 30.0);
        }
        assert!(logic.phone_progress > 0.0);
    }

    #[test]
    fn cigarette_tip_stays_dark_while_the_filter_leaves_the_pack() {
        let mut logic = Logic::default();
        assert!(logic.cigarette_tip_visible());
        logic.start_smoking();
        for (phase, visible) in [
            (-2.2, true),
            (-1.9, false),
            (-0.9, false),
            (2.1, false),
            (2.2, true),
        ] {
            logic.time = logic.smoke_started + phase;
            assert_eq!(logic.cigarette_tip_visible(), visible, "phase {phase}");
        }
    }

    #[test]
    fn manual_smoking_waits_for_the_vape_ring_gesture_to_release_the_hand() {
        let mut logic = Logic::default();
        logic.character = 2;
        logic.advance(0.0);
        logic.habits.sample_rings(1.5);
        assert!(logic.habits.weight() > 0.95);
        logic.key(KeyCode::KeyC);
        assert!(logic.smoking_age().is_none());
        for _ in 0..10 {
            logic.advance(1.0 / 30.0);
            assert!(logic.smoking_age().is_none());
        }
        for _ in 0..20 {
            logic.advance(1.0 / 30.0);
        }
        assert!(logic.smoking_phase().is_some());
        assert!(logic.smoking_age().is_none());
        assert!(logic.habits.weight() < 0.001);
        for _ in 0..70 {
            logic.advance(1.0 / 30.0);
        }
        assert!(logic.smoking_age().is_some());
    }

    #[test]
    fn idle_attention_releases_stale_pointer_and_pauses_glances_for_actions() {
        let mut logic = Logic::default();
        logic.cursor_active = true;
        logic.cursor_last_motion = 12.0;
        logic.time = 12.0;
        assert_eq!(logic.cursor_focus(), 1.0);
        assert_eq!(logic.idle_glance(), [0.0, 0.0]);
        logic.time = 12.4;
        assert!(logic.idle_glance()[0].abs() > 0.3);
        logic.hello_until = 15.0;
        assert_eq!(logic.idle_glance(), [0.0, 0.0]);
        logic.hello_until = -1.0;
        logic.time = 16.5;
        assert!((logic.cursor_focus() - 0.09).abs() < 0.001);
    }

    #[test]
    fn snow_melts_into_puddles_and_the_road_dries_after_rain() {
        let mut logic = Logic::default();
        logic.advance(0.0);
        logic.weather = Weather::Clear;
        let run = |state: &mut Logic, seconds: usize| {
            for _ in 0..seconds * 30 {
                state.advance(1.0 / 30.0);
            }
        };
        run(&mut logic, 6);
        assert!(logic.snow() < 0.001 && logic.powder() > 0.7 && logic.puddles > 0.3);
        logic.weather = Weather::Rain;
        run(&mut logic, 10);
        assert!(logic.powder() == 0.0 && logic.puddles == 1.0);
        logic.weather = Weather::Clear;
        run(&mut logic, 6);
        assert!(logic.rain() < 0.001 && logic.puddles > 0.65);
        run(&mut logic, 17);
        assert_eq!(logic.puddles, 0.0);
    }

    #[test]
    fn interrupted_color_transition_keeps_the_current_mix() {
        let mut logic = Logic::default();
        logic.set_look(1);
        logic.advance(0.075);
        let before = logic.look_weights();
        logic.set_look(5);
        assert_eq!(before, logic.look_weights());
        for _ in 0..7 {
            logic.advance(0.075);
        }
        assert_eq!(logic.look_weights(), [0.0, 0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn local_clock_selects_season_and_time_without_changing_manual_mode() {
        let mut logic = Logic::default();
        logic.real_time = true;
        logic.automatic = true;
        logic.sync_clock_at(12, 5, 30, 10);
        assert_eq!(logic.season, 3);
        assert!(logic.weather == Weather::Clear);
        assert!(logic.night);
        assert_eq!(logic.dark, 1.0);
        assert_eq!(logic.clock_label(), "05:30");
        logic.clock_minute = 10 * 30;
        logic.sync_clock_at(7, 12, 15, 11);
        assert_eq!(logic.season, 1);
        assert!(logic.weather == Weather::Rain);
        assert!(!logic.night);
        assert_eq!(logic.clock_label(), "12:15");
        logic.automatic = false;
        logic.real_time = false;
        logic.sync_clock_at(1, 23, 0, 12);
        assert_eq!(logic.season, 1);
        assert!(!logic.night);
    }
}
