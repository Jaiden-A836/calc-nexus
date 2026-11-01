//! Terminal capability detection (color depth and Unicode).

use std::env;
use std::io::{IsTerminal, stdout};

use crate::config::{Detect, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ColorLevel {
    None,
    Ansi16,
    Ansi256,
    TrueColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub color: ColorLevel,
    pub unicode: bool,
}

impl Capabilities {
    /// No color, ASCII only. Used for pipes and tests.
    pub const PLAIN: Capabilities = Capabilities {
        color: ColorLevel::None,
        unicode: false,
    };

    pub fn detect(settings: &Settings) -> Self {
        let color = match settings.color {
            Detect::Never => ColorLevel::None,
            Detect::Always => detect_color_level().max(ColorLevel::Ansi16),
            Detect::Auto => {
                if stdout().is_terminal() && !env_set("NO_COLOR") {
                    detect_color_level()
                } else {
                    ColorLevel::None
                }
            }
        };
        let unicode = match settings.unicode {
            Detect::Always => true,
            Detect::Never => false,
            Detect::Auto => locale_is_utf8(),
        };
        Self { color, unicode }
    }
}

/// Columns available for output, clamped to a readable range. Falls back to
/// `$COLUMNS` and then to 100 when output is not a terminal. Queried for every
/// result, so resizing the window takes effect immediately.
pub fn width() -> usize {
    terminal_size::terminal_size()
        .map(|(w, _)| usize::from(w.0))
        .or_else(|| env::var("COLUMNS").ok().and_then(|c| c.trim().parse().ok()))
        .unwrap_or(100)
        .clamp(40, 120)
}

fn env_set(name: &str) -> bool {
    env::var_os(name).is_some_and(|v| !v.is_empty())
}

fn detect_color_level() -> ColorLevel {
    let term = env::var("TERM").unwrap_or_default();
    if term == "dumb" {
        return ColorLevel::None;
    }
    let colorterm = env::var("COLORTERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if colorterm.contains("truecolor") || colorterm.contains("24bit") || env_set("WT_SESSION") {
        ColorLevel::TrueColor
    } else if term.contains("256color") {
        ColorLevel::Ansi256
    } else {
        ColorLevel::Ansi16
    }
}

fn locale_is_utf8() -> bool {
    if cfg!(windows) {
        return true;
    }
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|v| env::var(v).ok())
        .find(|v| !v.is_empty())
        .is_some_and(|v| {
            let v = v.to_ascii_lowercase();
            v.contains("utf-8") || v.contains("utf8")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_settings_override_detection() {
        let never = Settings {
            color: Detect::Never,
            unicode: Detect::Never,
            ..Settings::default()
        };
        assert_eq!(Capabilities::detect(&never), Capabilities::PLAIN);
        let always = Settings {
            color: Detect::Always,
            unicode: Detect::Always,
            ..Settings::default()
        };
        let caps = Capabilities::detect(&always);
        assert!(caps.color >= ColorLevel::Ansi16 && caps.unicode);
    }
}
