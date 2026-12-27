//! Player settings shared by the game and the TUI launcher.
//!
//! Stored next to the keybinds config as a hand-editable `name = value` file.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::keybinds::config_dir;
use crate::planes;

/// How the game locates War Thunder unpacked asset files (`aces.vromfs.bin`, `.grp`, `.dxp.bin`, audio).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WtResourceMode {
    /// First launch: detect local War Thunder installations and prompt to extract required
    /// aviation assets into an isolated directory or play with built-in default models.
    #[default]
    Unset,
    /// Isolated standalone directory extracted from a local War Thunder client (zero runtime
    /// access to the official War Thunder installation).
    Extracted,
    /// Automatically detected and confirmed a local War Thunder installation.
    Auto,
    /// User manually chose a specific War Thunder directory.
    Custom,
    /// User explicitly chose to play using built-in default procedural models.
    DefaultModels,
}

impl WtResourceMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "extracted" => Self::Extracted,
            "auto" => Self::Auto,
            "custom" => Self::Custom,
            "default" | "default_models" | "builtin" => Self::DefaultModels,
            _ => Self::Unset,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unset => "unset",
            Self::Extracted => "extracted",
            Self::Auto => "auto",
            Self::Custom => "custom",
            Self::DefaultModels => "default_models",
        }
    }
}

/// Persistent player settings.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Aircraft id (see [`planes::PLANES`]).
    pub plane: String,
    /// Start the game fullscreen (borderless) instead of in a window.
    pub fullscreen: bool,
    /// Local music is independent of the temporary master mute.
    pub bgm_enabled: bool,
    pub bgm_volume: u8,
    /// Server address (`host:port`) to join, or empty for single-player.
    pub server: String,
    /// Name shown to other players.
    pub player_name: String,
    /// War Thunder resource path selection mode.
    pub wt_resource_mode: WtResourceMode,
    /// Saved War Thunder client directory path (empty if unset or using built-in default models).
    pub wt_game_dir: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            plane: planes::default_plane().to_string(),
            fullscreen: true,
            bgm_enabled: true,
            bgm_volume: 30,
            server: String::new(),
            player_name: "Pilot".to_string(),
            wt_resource_mode: WtResourceMode::Unset,
            wt_game_dir: String::new(),
        }
    }
}

impl Settings {
    /// True when the game should connect to a server.
    pub fn multiplayer(&self) -> bool {
        !self.server.trim().is_empty()
    }
}

impl Settings {
    /// Load the settings, creating them with defaults if the file is missing.
    pub fn load_or_create() -> Self {
        match Self::load() {
            Ok(settings) => settings,
            Err(_) => {
                let settings = Self::default();
                let _ = settings.save();
                settings
            }
        }
    }

    pub fn load() -> io::Result<Self> {
        let text = fs::read_to_string(settings_path())?;
        Ok(Self::parse(&text))
    }

    /// Parse the `name = value` format; unknown planes fall back to the default.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            if name.trim() == "plane" {
                let value = value.trim();
                if planes::find(value).is_some() {
                    settings.plane = value.to_string();
                }
            } else if name.trim() == "fullscreen" {
                settings.fullscreen = matches!(value.trim(), "true" | "1" | "yes" | "on");
            } else if name.trim() == "bgm_enabled" {
                settings.bgm_enabled = !matches!(value.trim(), "false" | "0" | "no" | "off");
            } else if name.trim() == "bgm_volume" {
                if let Ok(volume) = value.trim().parse::<i32>() {
                    settings.bgm_volume = volume.clamp(0, 100) as u8;
                }
            } else if name.trim() == "server" {
                settings.server = value.trim().to_string();
            } else if name.trim() == "player_name" {
                let value = value.trim();
                if !value.is_empty() {
                    settings.player_name = value.to_string();
                }
            } else if name.trim() == "wt_resource_mode" {
                settings.wt_resource_mode = WtResourceMode::parse(value);
            } else if name.trim() == "wt_game_dir" {
                settings.wt_game_dir = value.trim().to_string();
            }
        }
        settings
    }

    pub fn to_config_string(&self) -> String {
        format!(
            "# OpenThunder settings\n# Aircraft: one of {}\nplane = {}\nfullscreen = {}\nbgm_enabled = {}\nbgm_volume = {}\n# server: host:port, or blank for single-player\nserver = {}\nplayer_name = {}\n# War Thunder resource mode: unset | extracted | auto | custom | default_models\nwt_resource_mode = {}\n# Saved extracted or War Thunder root directory (contains aces.vromfs.bin and content/)\nwt_game_dir = {}\n",
            planes::PLANES
                .iter()
                .map(|plane| plane.id)
                .collect::<Vec<_>>()
                .join(", "),
            self.plane,
            self.fullscreen,
            self.bgm_enabled,
            self.bgm_volume,
            self.server,
            self.player_name,
            self.wt_resource_mode.as_str(),
            self.wt_game_dir,
        )
    }

    pub fn save(&self) -> io::Result<()> {
        let path = settings_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, self.to_config_string())
    }
}

/// Full path to the settings file.
pub fn settings_path() -> PathBuf {
    config_dir().join("settings.conf")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_defaults_on() {
        assert!(Settings::default().fullscreen);
    }

    #[test]
    fn parses_fullscreen_values() {
        assert!(!Settings::parse("fullscreen = false\n").fullscreen);
        assert!(Settings::parse("fullscreen = true\n").fullscreen);
        assert!(Settings::parse("fullscreen = yes\n").fullscreen);
        // Missing line -> default (on).
        assert!(Settings::parse("plane = Bf 109 G-6\n").fullscreen);
    }

    #[test]
    fn bgm_defaults_and_limits() {
        assert!(Settings::parse("fullscreen = false").bgm_enabled);
        assert_eq!(Settings::parse("bgm_volume = invalid").bgm_volume, 30);
        assert_eq!(Settings::parse("bgm_volume = -2").bgm_volume, 0);
        assert_eq!(Settings::parse("bgm_volume = 125").bgm_volume, 100);
    }

    #[test]
    fn round_trips_through_config() {
        let settings = Settings {
            plane: "Spitfire F Mk IXc".to_string(),
            fullscreen: false,
            bgm_enabled: false,
            bgm_volume: 45,
            server: "127.0.0.1:7777".to_string(),
            player_name: "Wyn".to_string(),
            wt_resource_mode: WtResourceMode::Extracted,
            wt_game_dir: r"D:\FlightRoguelikeAssets\wt_extracted".to_string(),
        };
        let parsed = Settings::parse(&settings.to_config_string());
        assert_eq!(parsed.plane, "Spitfire F Mk IXc");
        assert!(!parsed.fullscreen);
        assert!(!parsed.bgm_enabled);
        assert_eq!(parsed.bgm_volume, 45);
        assert_eq!(parsed.server, "127.0.0.1:7777");
        assert_eq!(parsed.player_name, "Wyn");
        assert_eq!(parsed.wt_resource_mode, WtResourceMode::Extracted);
        assert_eq!(
            parsed.wt_game_dir,
            r"D:\FlightRoguelikeAssets\wt_extracted"
        );
        assert!(parsed.multiplayer());
    }

    #[test]
    fn blank_server_means_singleplayer() {
        let settings = Settings::parse("plane = F4U-4 Corsair\nserver = \n");
        assert!(!settings.multiplayer());
    }
}
