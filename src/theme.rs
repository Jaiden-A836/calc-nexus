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
    /// Numbers in an expression.
    Number,
    /// Operators: `+ - × ÷ ^ =` and the like.
    Operator,
    /// Function names such as `sin` or `sqrt`.
    Function,
    /// Variables such as `x` or `y`.
    Variable,
    /// Named constants such as `pi` and `e`.
    Constant,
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
            Role::Number => (198, 120, 221),
            Role::Operator => (86, 182, 194),
            Role::Function => (97, 175, 239),
            Role::Variable => (229, 192, 123),
            Role::Constant => (224, 140, 150),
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
            Role::Number => 35,
            Role::Operator => 36,
            Role::Function => 34,
            Role::Variable => 33,
            Role::Constant => 91,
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

/// Colors an expression the way an editor colors code: numbers, operators, function
/// names, variables and constants each get their own color. `bold` is used for answers.
pub fn paint_math(level: ColorLevel, text: &str, bold: bool) -> String {
    if level == ColorLevel::None {
        return text.to_string();
    }
    let base = if bold { Role::Answer } else { Role::Expression };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut push = |role: Role, run: &str| {
        if run.trim().is_empty() {
            out.push_str(run);
        } else {
            out.push_str(&paint_with(level, role, run, bold));
        }
    };
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        let role = if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            // 0x / 0b / 0o prefixes keep their letters; plain numbers take digits and dots.
            let prefixed = c == '0' && matches!(chars.get(i + 1), Some('x' | 'b' | 'o'));
            i += if prefixed { 2 } else { 1 };
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || (chars[i] == '_' && prefixed)
                    || (prefixed && chars[i].is_ascii_hexdigit()))
            {
                i += 1;
            }
            Role::Number
        } else if c.is_alphabetic() || c == '_' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let len = word.chars().count();
            if chars.get(i) == Some(&'(') {
                Role::Function
            } else if matches!(word.as_str(), "pi" | "π" | "e" | "tau" | "inf") {
                Role::Constant
            } else if len == 1
                || (len == 2 && word.chars().nth(1).is_some_and(|d| d.is_ascii_digit()))
            {
                Role::Variable
            } else {
                base
            }
        } else if "+-−×÷*/^=<>≤≥≠≈±√∫!%".contains(c) {
            i += 1;
            Role::Operator
        } else if "()[]{}|,;".contains(c) {
            i += 1;
            Role::Muted
        } else {
            while i < chars.len()
                && !chars[i].is_alphanumeric()
                && !"+-−×÷*/^=<>≤≥≠≈±√∫!%()[]{}|,;._".contains(chars[i])
            {
                i += 1;
            }
            if i == start {
                i += 1;
            }
            base
        };
        let run: String = chars[start..i].iter().collect();
        push(role, &run);
    }
    out
}

/// `paint`, with bold forced on for answers.
fn paint_with(level: ColorLevel, role: Role, text: &str, bold: bool) -> String {
    let painted = paint(level, role, text);
    if bold && !role.bold() {
        // Insert the bold attribute into the existing escape.
        painted.replacen("\x1b[", "\x1b[1;", 1)
    } else {
        painted
    }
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
    fn math_gets_a_color_per_kind_and_plain_text_is_unchanged() {
        assert_eq!(
            paint_math(ColorLevel::None, "2x + sin(3)", false),
            "2x + sin(3)"
        );
        let out = paint_math(ColorLevel::TrueColor, "2x+sin(pi)", false);
        for role in [
            Role::Number,
            Role::Variable,
            Role::Operator,
            Role::Function,
            Role::Constant,
        ] {
            let Rgb(r, g, b) = role.rgb();
            assert!(
                out.contains(&format!("38;2;{r};{g};{b}")),
                "{role:?} missing"
            );
        }
        // Stripping the escapes gives back the text.
        let mut plain = String::new();
        let mut in_escape = false;
        for c in out.chars() {
            match (in_escape, c) {
                (false, '\x1b') => in_escape = true,
                (true, 'm') => in_escape = false,
                (false, _) => plain.push(c),
                _ => {}
            }
        }
        assert_eq!(plain, "2x+sin(pi)");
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
