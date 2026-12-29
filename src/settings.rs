//! User preferences (currently the colour theme), persisted as JSON.

use eframe::egui;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub fn label(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
        }
    }

    pub fn visuals(self) -> egui::Visuals {
        match self {
            Theme::Dark => {
                let mut visuals = egui::Visuals::dark();
                visuals.selection.bg_fill = egui::Color32::from_rgb(38, 92, 178);
                visuals
            }
            Theme::Light => {
                let mut visuals = egui::Visuals::light();
                visuals.selection.bg_fill = egui::Color32::from_rgb(52, 120, 220);
                visuals.selection.stroke.color = egui::Color32::WHITE;
                visuals
            }
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    #[serde(default)]
    pub theme: Theme,
}

pub fn default_settings_path() -> PathBuf {
    if let Some(dirs) = directories::ProjectDirs::from("com", "dbatool", "dba") {
        dirs.config_dir().join("settings.json")
    } else {
        PathBuf::from("settings.json")
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Could not create config directory: {e}"))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Could not serialize settings: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Could not save settings: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("dba-settings-{tag}-{nanos}.json"))
    }

    #[test]
    fn defaults_to_dark_theme() {
        let missing = temp_path("missing");
        assert_eq!(Settings::load(&missing), Settings::default());
        assert_eq!(Settings::default().theme, Theme::Dark);
    }

    #[test]
    fn saves_and_loads_light_theme() {
        let file = temp_path("light");
        let settings = Settings {
            theme: Theme::Light,
        };
        settings.save(&file).unwrap();
        let loaded = Settings::load(&file);
        assert_eq!(loaded.theme, Theme::Light);
        let raw = fs::read_to_string(&file).unwrap();
        assert!(raw.contains("\"light\""), "raw: {raw}");
        let _ = fs::remove_file(&file);
    }

    #[test]
    fn light_visuals_are_light() {
        assert!(Theme::Light.visuals().dark_mode == false);
        assert!(Theme::Dark.visuals().dark_mode);
    }
}
