//! Config file (PLAN §6): `%APPDATA%\DS4Tray\config.toml`.
//!
//! A broken or missing file never stops the app: [`Config::load_or_default`]
//! returns the defaults together with a warning the UI can show (FR-09).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use ds4_map::Profile;
use ds4_proto::Rgb;
use serde::{Deserialize, Serialize};

/// Name of the profile that always exists.
pub const DEFAULT_PROFILE: &str = "default";
/// Name of the folder under `%APPDATA%` and `%LOCALAPPDATA%`.
const APP_DIR: &str = "DS4Tray";

/// Why the config could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file could not be read or written.
    #[error("config file I/O failed: {0}")]
    Io(#[from] io::Error),
    /// The file is not valid TOML or has wrong values.
    #[error("config file is not valid: {0}")]
    Parse(#[from] toml::de::Error),
    /// The config could not be turned into TOML.
    #[error("config could not be written: {0}")]
    Serialize(#[from] toml::ser::Error),
}

/// What the lightbar shows (FR-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lightbar {
    /// Follows the battery level: green, yellow, red.
    #[default]
    Battery,
    /// A fixed colour (`#RRGGBB`).
    Color(Rgb),
    /// Dark.
    Off,
}

/// Colour shown while the battery level is unknown (the controller's own idle blue).
const UNKNOWN_BATTERY: Rgb = Rgb { r: 0, g: 0, b: 64 };

impl Lightbar {
    /// The colour to send to the controller. `battery_percent` only matters for
    /// [`Lightbar::Battery`]: green above 50 %, yellow above 20 %, red below,
    /// blue while unknown. Kept dim (about half brightness) on purpose.
    #[must_use]
    pub fn color(self, battery_percent: Option<u8>) -> Rgb {
        match self {
            Self::Off => Rgb::default(),
            Self::Color(c) => c,
            Self::Battery => match battery_percent {
                None => UNKNOWN_BATTERY,
                Some(p) if p > 50 => Rgb { r: 0, g: 128, b: 0 },
                Some(p) if p > 20 => Rgb {
                    r: 128,
                    g: 96,
                    b: 0,
                },
                Some(_) => Rgb { r: 160, g: 0, b: 0 },
            },
        }
    }
}

impl fmt::Display for Lightbar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Battery => f.write_str("battery"),
            Self::Color(c) => write!(f, "#{:02X}{:02X}{:02X}", c.r, c.g, c.b),
            Self::Off => f.write_str("off"),
        }
    }
}

/// The text is not `battery`, `off` or a `#RRGGBB` colour.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not \"battery\", \"off\" or a colour like \"#RRGGBB\"")]
pub struct LightbarParseError(String);

impl FromStr for Lightbar {
    type Err = LightbarParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let trimmed = text.trim();
        if trimmed.eq_ignore_ascii_case("battery") {
            Ok(Self::Battery)
        } else if trimmed.eq_ignore_ascii_case("off") {
            Ok(Self::Off)
        } else if trimmed.starts_with('#') {
            // A colour needs the `#` here, so "ffffff" stays an error in a config file.
            Rgb::from_hex(trimmed)
                .map(Self::Color)
                .ok_or_else(|| LightbarParseError(text.to_owned()))
        } else {
            Err(LightbarParseError(text.to_owned()))
        }
    }
}

impl Serialize for Lightbar {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Lightbar {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// The `[general]` table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `"vigem"` or `"null"` (tests); `"viiper"` arrives in v0.2.
    pub backend: String,
    /// Hide the physical controller with `HidHide` when it is installed (M6).
    pub hide_physical: bool,
    /// Start with Windows (M7).
    pub start_with_windows: bool,
    /// Name of the profile in use.
    pub active_profile: String,
    /// Battery notification threshold, percent.
    pub low_battery_percent: u8,
    /// Seconds to keep the virtual pad after the controller disappears.
    pub disconnect_grace_secs: u32,
}

impl Default for General {
    fn default() -> Self {
        Self {
            backend: "vigem".to_owned(),
            hide_physical: true,
            start_with_windows: false,
            active_profile: DEFAULT_PROFILE.to_owned(),
            low_battery_percent: 20,
            disconnect_grace_secs: 0,
        }
    }
}

/// One extra `VID:PID` pair to treat as a DS4 (clone controllers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowedDevice {
    /// USB vendor ID.
    pub vid: u16,
    /// USB product ID.
    pub pid: u16,
}

/// The `[devices]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Devices {
    /// `[[devices.allow]]` entries.
    pub allow: Vec<AllowedDevice>,
}

/// One `[[profiles]]` entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    /// Name shown in the menu.
    pub name: String,
    /// Left stick radial deadzone, `0.0..=1.0`.
    pub left_deadzone: f32,
    /// Right stick radial deadzone, `0.0..=1.0`.
    pub right_deadzone: f32,
    /// Trigger deadzone, `0.0..=1.0`.
    pub trigger_deadzone: f32,
    /// Rumble multiplier, `0.0..=1.0`.
    pub rumble_strength: f32,
    /// Lightbar setting.
    pub lightbar: Lightbar,
    /// `ds4_button = "xbox_button"`. Kept and saved as written; applied in M7.
    pub remap: BTreeMap<String, String>,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        let p = Profile::default();
        Self {
            name: DEFAULT_PROFILE.to_owned(),
            left_deadzone: p.left_deadzone,
            right_deadzone: p.right_deadzone,
            trigger_deadzone: p.trigger_deadzone,
            rumble_strength: p.rumble_strength,
            lightbar: Lightbar::Battery,
            remap: BTreeMap::new(),
        }
    }
}

impl ProfileConfig {
    /// The mapping settings the session uses. Out-of-range values are clamped.
    #[must_use]
    pub fn to_profile(&self) -> Profile {
        let unit = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
        Profile {
            left_deadzone: unit(self.left_deadzone),
            right_deadzone: unit(self.right_deadzone),
            trigger_deadzone: unit(self.trigger_deadzone),
            rumble_strength: unit(self.rumble_strength),
            ..Profile::default()
        }
    }
}

/// The whole config file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `[general]`.
    pub general: General,
    /// `[devices]`.
    pub devices: Devices,
    /// `[[profiles]]`; never empty after [`Config::sanitize`].
    pub profiles: Vec<ProfileConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: General::default(),
            devices: Devices::default(),
            profiles: vec![ProfileConfig::default()],
        }
    }
}

/// A config together with what went wrong while loading it.
#[derive(Debug)]
pub struct Loaded {
    /// The config to use (defaults when the file was unusable).
    pub config: Config,
    /// Set when the file existed but could not be used; show it to the user.
    pub warning: Option<String>,
}

impl Config {
    /// Parses a config from TOML text and repairs it with [`Config::sanitize`].
    ///
    /// # Errors
    ///
    /// [`ConfigError::Parse`] when the text is not valid.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        // Some editors save UTF-8 with a byte order mark; TOML itself does not allow one.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut config: Self = toml::from_str(text)?;
        config.sanitize();
        Ok(config)
    }

    /// The config as TOML text.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Serialize`] if a value cannot be represented.
    pub fn to_toml(&self) -> Result<String, ConfigError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Makes sure there is at least one profile, that names are unique and
    /// that the active profile exists.
    pub fn sanitize(&mut self) {
        let mut seen: Vec<String> = Vec::new();
        self.profiles.retain(|p| {
            if seen.contains(&p.name) {
                false
            } else {
                seen.push(p.name.clone());
                true
            }
        });
        if self.profiles.is_empty() {
            self.profiles.push(ProfileConfig::default());
        }
        if self.profile(&self.general.active_profile).is_none() {
            self.general.active_profile = self.profiles[0].name.clone();
        }
    }

    /// The profile with this name.
    #[must_use]
    pub fn profile(&self, name: &str) -> Option<&ProfileConfig> {
        self.profiles.iter().find(|p| p.name == name)
    }

    /// The profile in use. After [`Config::sanitize`] this always exists.
    #[must_use]
    pub fn active_profile(&self) -> &ProfileConfig {
        self.profile(&self.general.active_profile)
            // Invariant: `sanitize` keeps `profiles` non-empty, so index 0 exists.
            .unwrap_or(&self.profiles[0])
    }

    /// Mutable access to the profile in use.
    pub fn active_profile_mut(&mut self) -> &mut ProfileConfig {
        let name = self.general.active_profile.clone();
        let at = self
            .profiles
            .iter()
            .position(|p| p.name == name)
            .unwrap_or(0);
        &mut self.profiles[at]
    }

    /// Reads the file. A missing file gives the defaults without a warning
    /// (first run); an unreadable or invalid file gives the defaults and a warning.
    #[must_use]
    pub fn load_or_default(path: &Path) -> Loaded {
        match fs::read_to_string(path) {
            Ok(text) => match Self::parse(&text) {
                Ok(config) => Loaded {
                    config,
                    warning: None,
                },
                Err(err) => Loaded {
                    config: Self::default(),
                    warning: Some(err.to_string()),
                },
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => Loaded {
                config: Self::default(),
                warning: None,
            },
            Err(err) => Loaded {
                config: Self::default(),
                warning: Some(ConfigError::Io(err).to_string()),
            },
        }
    }

    /// Writes the file: to a temporary file next to it first, then renamed
    /// over it, so a crash never leaves a half-written config.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Io`] or [`ConfigError::Serialize`].
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let text = self.to_toml()?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

/// `%APPDATA%\DS4Tray\config.toml`, or `None` when `%APPDATA%` is not set.
#[must_use]
pub fn config_path() -> Option<PathBuf> {
    config_path_in(std::env::var_os("APPDATA"))
}

/// `%LOCALAPPDATA%\DS4Tray\logs`, or `None` when `%LOCALAPPDATA%` is not set.
#[must_use]
pub fn log_dir() -> Option<PathBuf> {
    log_dir_in(std::env::var_os("LOCALAPPDATA"))
}

fn config_path_in(appdata: Option<OsString>) -> Option<PathBuf> {
    let base = appdata.filter(|v| !v.is_empty())?;
    Some(PathBuf::from(base).join(APP_DIR).join("config.toml"))
}

fn log_dir_in(local: Option<OsString>) -> Option<PathBuf> {
    let base = local.filter(|v| !v.is_empty())?;
    Some(PathBuf::from(base).join(APP_DIR).join("logs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightbar_parses_the_three_forms() {
        assert_eq!("battery".parse(), Ok(Lightbar::Battery));
        assert_eq!("Battery".parse(), Ok(Lightbar::Battery));
        assert_eq!(" OFF ".parse(), Ok(Lightbar::Off));
        assert_eq!(
            "#0a1B2c".parse(),
            Ok(Lightbar::Color(Rgb {
                r: 0x0A,
                g: 0x1B,
                b: 0x2C
            }))
        );
    }

    #[test]
    fn lightbar_rejects_bad_text() {
        for bad in [
            "", "#12345", "#1234567", "#GGGGGG", "ffffff", "red", "#+12345",
        ] {
            assert!(bad.parse::<Lightbar>().is_err(), "{bad:?} must be rejected");
        }
    }

    #[test]
    fn lightbar_colour_follows_the_setting() {
        let custom = Lightbar::Color(Rgb { r: 9, g: 8, b: 7 });
        assert_eq!(custom.color(Some(5)), Rgb { r: 9, g: 8, b: 7 });
        assert_eq!(Lightbar::Off.color(Some(100)), Rgb::default());
        assert_eq!(Lightbar::Battery.color(None), UNKNOWN_BATTERY);
        let green = Lightbar::Battery.color(Some(100));
        let yellow = Lightbar::Battery.color(Some(50));
        let red = Lightbar::Battery.color(Some(20));
        assert!(green.g > 0 && green.r == 0);
        assert!(yellow.r > 0 && yellow.g > 0);
        assert!(red.r > 0 && red.g == 0);
        assert_eq!(Lightbar::Battery.color(Some(51)), green);
        assert_eq!(Lightbar::Battery.color(Some(21)), yellow);
    }

    #[test]
    fn lightbar_round_trips_through_text() {
        for value in [
            Lightbar::Battery,
            Lightbar::Off,
            Lightbar::Color(Rgb {
                r: 255,
                g: 0,
                b: 128,
            }),
        ] {
            assert_eq!(value.to_string().parse(), Ok(value));
        }
    }

    #[test]
    fn plan_example_parses() {
        let text = r##"
[general]
backend = "vigem"
hide_physical = true
active_profile = "fps"
low_battery_percent = 15

[[devices.allow]]
vid = 0x1234
pid = 0x5678

[[profiles]]
name = "default"
left_deadzone = 0.08

[[profiles]]
name = "fps"
lightbar = "#FF0000"
rumble_strength = 0.5

[profiles.remap]
touchpad_click = "back"
"##;
        let config = Config::parse(text).unwrap();
        assert_eq!(config.general.low_battery_percent, 15);
        assert_eq!(
            config.devices.allow,
            [AllowedDevice {
                vid: 0x1234,
                pid: 0x5678
            }]
        );
        assert_eq!(config.profiles.len(), 2);
        let fps = config.active_profile();
        assert_eq!(fps.name, "fps");
        assert_eq!(fps.lightbar, Lightbar::Color(Rgb { r: 255, g: 0, b: 0 }));
        assert_eq!(
            fps.remap.get("touchpad_click").map(String::as_str),
            Some("back")
        );
        // Fields left out fall back to the defaults.
        assert!((fps.left_deadzone - 0.08).abs() < f32::EPSILON);
    }

    #[test]
    fn a_byte_order_mark_is_ignored() {
        let config = Config::parse("\u{feff}[general]\nlow_battery_percent = 33\n").unwrap();
        assert_eq!(config.general.low_battery_percent, 33);
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(Config::parse("[general\nbackend =").is_err());
        assert!(Config::parse("[[profiles]]\nlightbar = \"purple\"").is_err());
    }

    #[test]
    fn sanitize_repairs_profiles() {
        let mut config = Config {
            profiles: Vec::new(),
            ..Config::default()
        };
        config.general.active_profile = "gone".to_owned();
        config.sanitize();
        assert_eq!(config.profiles.len(), 1);
        assert_eq!(config.general.active_profile, DEFAULT_PROFILE);

        let mut dup = Config::default();
        dup.profiles.push(ProfileConfig::default());
        dup.general.active_profile = "missing".to_owned();
        dup.sanitize();
        assert_eq!(dup.profiles.len(), 1);
        assert_eq!(dup.general.active_profile, DEFAULT_PROFILE);
    }

    #[test]
    fn to_profile_clamps_values() {
        let p = ProfileConfig {
            left_deadzone: -1.0,
            right_deadzone: 7.0,
            trigger_deadzone: f32::NAN,
            rumble_strength: 2.0,
            ..ProfileConfig::default()
        };
        let profile = p.to_profile();
        assert!(profile.left_deadzone.abs() < f32::EPSILON);
        assert!((profile.right_deadzone - 1.0).abs() < f32::EPSILON);
        assert!(profile.trigger_deadzone.abs() < f32::EPSILON);
        assert!((profile.rumble_strength - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("ds4tray-config-test-{}", std::process::id()));
        let path = dir.join("sub").join("config.toml");
        let mut config = Config::default();
        config.active_profile_mut().lightbar = Lightbar::Color(Rgb { r: 1, g: 2, b: 3 });
        config.devices.allow.push(AllowedDevice {
            vid: 0x054C,
            pid: 0x1234,
        });
        config.save(&path).unwrap();

        let loaded = Config::load_or_default(&path);
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.config, config);
        assert!(!path.with_extension("toml.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_silent_and_broken_file_warns() {
        let dir = std::env::temp_dir().join(format!("ds4tray-config-bad-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let missing = Config::load_or_default(&dir.join("nope.toml"));
        assert!(missing.warning.is_none());
        assert_eq!(missing.config, Config::default());

        let broken = dir.join("broken.toml");
        fs::write(&broken, "[general\n").unwrap();
        let loaded = Config::load_or_default(&broken);
        assert!(loaded.warning.is_some());
        assert_eq!(loaded.config, Config::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_come_from_the_environment_values() {
        assert_eq!(
            config_path_in(Some(OsString::from(r"C:\Users\a\AppData\Roaming"))),
            Some(
                PathBuf::from(r"C:\Users\a\AppData\Roaming")
                    .join("DS4Tray")
                    .join("config.toml")
            )
        );
        assert_eq!(config_path_in(None), None);
        assert_eq!(log_dir_in(Some(OsString::new())), None);
        assert!(
            log_dir_in(Some(OsString::from("x")))
                .unwrap()
                .ends_with("logs")
        );
    }
}
