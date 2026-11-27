//! Industrial Forge palette and color-depth fallbacks.

use crate::terminal::ColorLevel;

use forge_ui::palette::Roles;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<forge_ui::rgb::Rgb> for Rgb {
    fn from((r, g, b): forge_ui::rgb::Rgb) -> Self {
        Rgb(r, g, b)
    }
}

/// What a piece of text means; the theme decides how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Active prompt and important highlights.
    Accent,
    /// Mathematical expressions.
    Expression,
    /// Supporting information.
    Muted,
    /// The result of a calculation: warm light, set in bold.
    Answer,
    /// Structural lines such as rules.
    Rule,
    Error,
    /// A passed check.
    Ok,
    /// A caution that is not an error.
    Warn,
}

impl Role {
    fn rgb(self) -> Rgb {
        let roles = Roles::default();
        match self {
            Role::Accent => roles.accent,
            Role::Expression | Role::Answer => roles.text_primary,
            Role::Muted => roles.code,
            Role::Rule => roles.border,
            Role::Error => roles.err,
            Role::Ok => roles.ok,
            Role::Warn => roles.warn,
        }
        .into()
    }

    /// Basic 16-color SGR code used when nothing richer is available.
    fn ansi16(self) -> u8 {
        match self {
            Role::Accent => 33,
            Role::Expression => 37,
            Role::Answer => 97,
            Role::Muted => 36,
            Role::Rule => 90,
            Role::Error => 31,
            Role::Ok => 32,
            Role::Warn => 33,
        }
    }

    fn bold(self) -> bool {
        matches!(self, Role::Accent | Role::Answer)
    }
}

/// Wraps `text` in escape codes for `role` at the given color depth.
pub fn paint(level: ColorLevel, role: Role, text: &str) -> String {
    let Rgb(r, g, b) = role.rgb();
    let color = match level {
        ColorLevel::None => return text.to_string(),
        ColorLevel::TrueColor => format!("38;2;{r};{g};{b}"),
        ColorLevel::Ansi256 => format!("38;5;{}", nearest_256(role.rgb())),
        ColorLevel::Ansi16 => role.ansi16().to_string(),
    };
    let bold = if role.bold() { "1;" } else { "" };
    format!("\x1b[{bold}{color}m{text}\x1b[0m")
}

/// Nearest xterm-256 color in the 6x6x6 cube (16..=231).
fn nearest_256(Rgb(r, g, b): Rgb) -> u8 {
    let level = |c: u8| -> u8 { ((u16::from(c) * 5 + 127) / 255) as u8 };
    16 + 36 * level(r) + 6 * level(g) + level(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_level_adds_no_escapes() {
        assert_eq!(paint(ColorLevel::None, Role::Error, "x"), "x");
    }

    #[test]
    fn truecolor_uses_palette_values() {
        assert_eq!(
            paint(ColorLevel::TrueColor, Role::Muted, "x"),
            "\x1b[38;2;143;156;172mx\x1b[0m"
        );
        assert!(paint(ColorLevel::TrueColor, Role::Accent, "x").starts_with("\x1b[1;"));
    }

    #[test]
    fn fallbacks_stay_in_valid_ranges() {
        assert_eq!(nearest_256(Rgb(0, 0, 0)), 16);
        assert_eq!(nearest_256(Rgb(255, 255, 255)), 231);
        assert_eq!(
            paint(ColorLevel::Ansi16, Role::Error, "x"),
            "\x1b[31mx\x1b[0m"
        );
    }
}
