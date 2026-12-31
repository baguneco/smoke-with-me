use std::{env, fs, path::PathBuf};

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::logic::{SavedSettings, Weather};

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn discover() -> Option<Self> {
        let directory = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(Self {
            path: directory.join("smoke-with-me").join("native.json"),
        })
    }

    pub fn load(&self, mut defaults: SavedSettings) -> SavedSettings {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return defaults,
            Err(error) => {
                eprintln!("Settings {}: {error}", self.path.display());
                return defaults;
            }
        };
        let value: Value = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("Settings {}: {error}", self.path.display());
                return defaults;
            }
        };
        if value.get("version").and_then(Value::as_u64) != Some(1) {
            eprintln!("Settings {}: unsupported version", self.path.display());
            return defaults;
        }
        if let Some(value) = bounded(&value, "character", 5) {
            defaults.character = value as usize;
        }
        if let Some(outfit) = value.get("outfit") {
            if outfit.is_null() {
                defaults.outfit = None;
            } else if let Some(index) = outfit.as_u64().filter(|index| *index <= 2) {
                defaults.outfit = Some(index as usize);
            }
        }
        if let Some(mode) = value.get("time_of_day").and_then(Value::as_str) {
            match mode {
                "day" => {
                    defaults.day = true;
                    defaults.night = false;
                }
                "night" => {
                    defaults.day = false;
                    defaults.night = true;
                }
                "dusk" => {
                    defaults.day = false;
                    defaults.night = false;
                }
                _ => {}
            }
        }
        if let Some(weather) = value.get("weather").and_then(Value::as_str) {
            defaults.weather = match weather {
                "snow" => Weather::Snow,
                "clear" => Weather::Clear,
                "rain" => Weather::Rain,
                _ => defaults.weather,
            };
        }
        if let Some(value) = bounded(&value, "season", 3) {
            defaults.season = value as u8;
        }
        if let Some(value) = bounded(&value, "look", 5) {
            defaults.look = value as u8;
        }
        if let Some(value) = value.get("real_time").and_then(Value::as_bool) {
            defaults.real_time = value;
        }
        if let Some(value) = value.get("automatic").and_then(Value::as_bool) {
            defaults.automatic = value;
        }
        if let Some(mode) = value
            .get("sleep_mode")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
        {
            defaults.sleep_mode = mode;
        }
        if let Some(zoom) = value
            .get("camera_zoom")
            .and_then(Value::as_u64)
            .filter(|zoom| (40..=165).contains(zoom))
        {
            defaults.camera_zoom = zoom as u8;
        }
        if let Some(x) = value
            .get("camera_x")
            .and_then(Value::as_i64)
            .filter(|x| (-100..=100).contains(x))
        {
            defaults.camera_x = x as i8;
        }
        if let Some(y) = value
            .get("camera_y")
            .and_then(Value::as_i64)
            .filter(|y| (-100..=100).contains(y))
        {
            defaults.camera_y = y as i8;
        }
        defaults
    }

    pub fn save(&self, settings: SavedSettings) -> Result<()> {
        let directory = self.path.parent().context("settings path has no parent")?;
        fs::create_dir_all(directory).with_context(|| format!("create {}", directory.display()))?;
        let mode = if settings.day {
            "day"
        } else if settings.night {
            "night"
        } else {
            "dusk"
        };
        let data = serde_json::to_vec_pretty(&json!({
            "version": 1,
            "character": settings.character,
            "outfit": settings.outfit,
            "time_of_day": mode,
            "weather": settings.weather.label(),
            "season": settings.season,
            "look": settings.look,
            "real_time": settings.real_time,
            "automatic": settings.automatic,
            "sleep_mode": settings.sleep_mode,
            "camera_zoom": settings.camera_zoom,
            "camera_x": settings.camera_x,
            "camera_y": settings.camera_y,
        }))?;
        let temporary = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, data).with_context(|| format!("write {}", temporary.display()))?;
        if let Err(error) = fs::rename(&temporary, &self.path) {
            let _ = fs::remove_file(&temporary);
            return Err(error).with_context(|| format!("replace {}", self.path.display()));
        }
        Ok(())
    }
}

fn bounded(value: &Value, key: &str, max: u64) -> Option<u64> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .filter(|number| *number <= max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::Logic;

    #[test]
    fn persists_valid_settings_and_rejects_out_of_range_fields() {
        let path = env::temp_dir().join(format!("smoke-settings-{}.json", std::process::id()));
        let store = SettingsStore { path: path.clone() };
        let mut settings = Logic::default().saved_settings();
        settings.character = 2;
        settings.outfit = Some(1);
        settings.weather = Weather::Rain;
        settings.day = true;
        settings.night = false;
        settings.automatic = true;
        settings.real_time = true;
        settings.sleep_mode = crate::habits::SleepMode::Auto;
        settings.camera_zoom = 75;
        settings.camera_x = -40;
        settings.camera_y = 10;
        store.save(settings).unwrap();
        let loaded = store.load(Logic::default().saved_settings());
        assert!(loaded == settings);
        let mut logic = Logic::default();
        logic.apply_settings(loaded);
        assert!(logic.saved_settings() == settings);
        fs::write(&path, br#"{"version":1,"character":99,"season":9,"weather":"rain","camera_zoom":39,"camera_x":-110,"camera_y":101}"#).unwrap();
        let loaded = store.load(Logic::default().saved_settings());
        assert_eq!(loaded.character, 5);
        assert_eq!(loaded.season, 3);
        assert!(loaded.weather == Weather::Rain);
        assert_eq!(loaded.camera_zoom, 50);
        assert_eq!(loaded.camera_x, -40);
        assert_eq!(loaded.camera_y, 15);
        fs::remove_file(path).unwrap();
    }
}
