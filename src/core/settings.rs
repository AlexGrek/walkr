//! User options from `settings.toml`, which lies next to the `assets` folder.

use std::{fs, io::ErrorKind};

use bevy::{asset::io::file::FileAssetReader, prelude::*};
use serde::Deserialize;

const FILE: &str = "settings.toml";

/// Must be added before the plugins that fall back to default [`Settings`].
pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(load());
    }
}

#[derive(Resource, Deserialize, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub sprint: SprintMode,
    pub difficulty: Difficulty,
}

/// How the sprint key works.
#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SprintMode {
    #[default]
    Hold,
    Toggle,
}

/// How hard falls hurt and how fast enemies start a chase.
#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Junior,
    #[default]
    Middle,
    Senior,
}

impl Difficulty {
    pub fn fall_damage_factor(self) -> f32 {
        match self {
            Self::Junior => 0.75,
            Self::Middle => 1.0,
            Self::Senior => 1.25,
        }
    }

    /// Seconds of full exposure before an enemy starts a chase.
    pub fn chase_time(self) -> f32 {
        match self {
            Self::Junior => 2.5,
            Self::Middle => 2.0,
            Self::Senior => 1.5,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Junior => Self::Middle,
            Self::Middle => Self::Senior,
            Self::Senior => Self::Junior,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Junior => "Difficulty: Junior",
            Self::Middle => "Difficulty: Middle",
            Self::Senior => "Difficulty: Senior",
        }
    }
}

fn load() -> Settings {
    let path = FileAssetReader::get_base_path().join(FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Settings::default(),
        Err(error) => {
            error!("Using default settings: {}: {error}", path.display());
            return Settings::default();
        }
    };
    toml::from_str(&text).unwrap_or_else(|error| {
        error!("Using default settings: {}: {error}", path.display());
        Settings::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_holds_the_defaults() {
        let shipped = include_str!("../../settings.toml");
        assert_eq!(toml::from_str(shipped), Ok(Settings::default()));
        assert_eq!(toml::from_str(""), Ok(Settings::default()));
    }

    #[test]
    fn reads_the_sprint_mode_and_rejects_mistakes() {
        let settings: Settings = toml::from_str("sprint = \"toggle\"").unwrap();
        assert_eq!(settings.sprint, SprintMode::Toggle);
        for wrong in ["sprint = \"walk\"", "sprnt = \"hold\"", "sprint ="] {
            assert!(toml::from_str::<Settings>(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn reads_the_difficulty_and_rejects_mistakes() {
        let settings: Settings = toml::from_str("difficulty = \"senior\"").unwrap();
        assert_eq!(settings.difficulty, Difficulty::Senior);
        assert!(toml::from_str::<Settings>("difficulty = \"brutal\"").is_err());
    }
}
