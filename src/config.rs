//! Persistent user settings.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::mode::Mode;

pub const MAX_PRECISION: u32 = 50;
pub const CONFIG_ENV: &str = "CALC_NEXUS_CONFIG";

/// Tri-state for terminal features that can be detected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Detect {
    #[default]
    Auto,
    Always,
    Never,
}

/// Unit used for the argument of trigonometric functions and the result of inverse ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Angle {
    #[default]
    Degrees,
    Radians,
}

impl Angle {
    pub fn name(self) -> &'static str {
        match self {
            Angle::Degrees => "degrees",
            Angle::Radians => "radians",
        }
    }
}

impl std::str::FromStr for Angle {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "degrees" | "degree" | "deg" | "d" => Ok(Angle::Degrees),
            "radians" | "radian" | "rad" | "r" => Ok(Angle::Radians),
            other => Err(format!(
                "unknown angle unit `{other}` (expected degrees or radians)"
            )),
        }
    }
}

/// How approximate numbers are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Notation {
    /// Decimal, switching to scientific only for very large or small values.
    #[default]
    Standard,
    Scientific,
}

impl Notation {
    pub fn name(self) -> &'static str {
        match self {
            Notation::Standard => "standard",
            Notation::Scientific => "scientific",
        }
    }
}

impl std::str::FromStr for Notation {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "standard" | "std" | "decimal" => Ok(Notation::Standard),
            "scientific" | "sci" => Ok(Notation::Scientific),
            other => Err(format!(
                "unknown format `{other}` (expected standard or scientific)"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub auto: bool,
    /// Decimal places used when showing approximations.
    pub precision: u32,
    pub angle: Angle,
    pub notation: Notation,
    /// Show the line-by-line working (otherwise only the answer and check).
    pub steps: bool,
    pub color: Detect,
    pub unicode: Detect,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Simple,
            auto: true,
            precision: 10,
            angle: Angle::Degrees,
            notation: Notation::Standard,
            steps: true,
            color: Detect::Auto,
            unicode: Detect::Auto,
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot access {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("invalid config {path}: {message}")]
    Parse { path: PathBuf, message: String },
}

impl Settings {
    /// Loads settings; a missing file yields defaults.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => {
                return Err(ConfigError::Io {
                    path: path.into(),
                    source,
                });
            }
        };
        let mut settings: Settings = toml::from_str(&text).map_err(|e| ConfigError::Parse {
            path: path.into(),
            message: e.message().to_string(),
        })?;
        settings.precision = settings.precision.min(MAX_PRECISION);
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let io_err = |source| ConfigError::Io {
            path: path.into(),
            source,
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io_err)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| io_err(io::Error::new(io::ErrorKind::InvalidData, e.to_string())))?;
        // Keep a file that would not load, so saving never destroys the user's edits.
        if let Ok(existing) = fs::read_to_string(path)
            && toml::from_str::<Settings>(&existing).is_err()
        {
            let mut backup = path.as_os_str().to_owned();
            backup.push(".invalid");
            let _ = fs::copy(path, backup);
        }
        // Write beside the file and rename, so an interruption cannot leave half a config.
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        let temp = PathBuf::from(temp);
        fs::write(&temp, text).map_err(io_err)?;
        fs::rename(&temp, path).map_err(|source| {
            let _ = fs::remove_file(&temp);
            io_err(source)
        })
    }
}

/// `$CALC_NEXUS_CONFIG`, else the platform config directory.
pub fn default_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(CONFIG_ENV).filter(|p| !p.is_empty()) {
        return Some(path.into());
    }
    ProjectDirs::from("", "", "calc-nexus").map(|d| d.config_dir().join("config.toml"))
}

/// Most entries kept in the history file.
pub const HISTORY_FILE_LIMIT: usize = 1000;

/// Calculation inputs saved by a previous session (commands are skipped).
pub fn load_history(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('/'))
        .map(str::to_string)
        .collect()
}

/// Command history lives beside the config file.
pub fn history_path(config: &Path) -> PathBuf {
    config.with_file_name("history.txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::load(&dir.path().join("none.toml")).unwrap();
        assert_eq!(s, Settings::default());
        assert!(s.auto);
    }

    #[test]
    fn round_trips_and_fills_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/config.toml");
        let settings = Settings {
            mode: Mode::Solver,
            auto: false,
            precision: 4,
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), settings);

        fs::write(&path, "mode = \"scientific\"\n").unwrap();
        let partial = Settings::load(&path).unwrap();
        assert_eq!(partial.mode, Mode::Scientific);
        assert!(partial.auto);
    }

    #[test]
    fn saving_keeps_a_copy_of_a_config_that_would_not_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "mode = \"bogus\"\n").unwrap();
        Settings::default().save(&path).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml.invalid")).unwrap(),
            "mode = \"bogus\"\n"
        );
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        assert!(!dir.path().join("config.toml.tmp").exists());
    }

    #[test]
    fn precision_in_the_file_is_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "precision = 9999\n").unwrap();
        assert_eq!(Settings::load(&path).unwrap().precision, MAX_PRECISION);
    }

    #[test]
    fn rejects_invalid_and_clamps_precision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        fs::write(&path, "mode = \"turbo\"").unwrap();
        assert!(matches!(
            Settings::load(&path),
            Err(ConfigError::Parse { .. })
        ));
        fs::write(&path, "precision = 9999").unwrap();
        assert_eq!(Settings::load(&path).unwrap().precision, MAX_PRECISION);
    }
}
