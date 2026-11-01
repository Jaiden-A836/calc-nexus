//! Turns results, errors and screens into themed terminal text.

use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed};

use crate::config::Settings;
use crate::error::CalcError;
use crate::expr::{BinOp, Expr};
use crate::mode::Mode;
use crate::number::{is_terminating, to_decimal, to_display};
use crate::solution::{Op, Solution, Step, Verification};
use crate::terminal::Capabilities;
use crate::theme::{Role, paint};

/// Longest expression that still gets its note aligned in a column.
const NOTE_COLUMN_CAP: usize = 48;
const RULE_WIDTH: usize = 38;

#[derive(Debug, Clone, Copy)]
pub struct Renderer {
    pub caps: Capabilities,
    pub precision: u32,
}

struct Symbols {
    minus: &'static str,
    times: &'static str,
    divide: &'static str,
    approx: &'static str,
    check: &'static str,
    rule: &'static str,
}

impl Symbols {
    fn for_caps(caps: Capabilities) -> Self {
        if caps.unicode {
            Symbols {
                minus: "−",
                times: "×",
                divide: "÷",
                approx: "≈",
                check: "✓",
                rule: "─",
            }
        } else {
            Symbols {
                minus: "-",
                times: "*",
                divide: "/",
                approx: "~=",
                check: "OK",
                rule: "-",
            }
        }
    }
}

/// How an operand is placed, which decides whether it needs parentheses.
#[derive(Clone, Copy)]
struct Slot {
    wrap_negative: bool,
    wrap_fraction: bool,
}

const PLAIN: Slot = Slot {
    wrap_negative: false,
    wrap_fraction: false,
};
const TIGHT: Slot = Slot {
    wrap_negative: true,
    wrap_fraction: true,
};

impl Renderer {
    pub fn new(caps: Capabilities, precision: u32) -> Self {
        Self { caps, precision }
    }

    fn paint(&self, role: Role, text: &str) -> String {
        paint(self.caps.color, role, text)
    }

    fn sym(&self) -> Symbols {
        Symbols::for_caps(self.caps)
    }

    fn rule(&self) -> String {
        self.paint(Role::Rule, &self.sym().rule.repeat(RULE_WIDTH))
    }

    pub fn banner(&self, settings: &Settings) -> String {
        let mut out = String::new();
        out.push_str(&self.paint(Role::Accent, "CALC-NEXUS"));
        out.push('\n');
        out.push_str(&self.rule());
        out.push('\n');
        out.push_str(&self.settings_block(settings));
        out.push_str("\n\n");
        out.push_str(&self.paint(Role::Muted, "Enter an expression or /help."));
        out.push('\n');
        out
    }

    pub fn settings_block(&self, s: &Settings) -> String {
        let row = |label: &str, value: String| {
            format!(
                "{}{}",
                self.paint(Role::Muted, &format!("{label:<11}")),
                self.paint(Role::Expression, &value)
            )
        };
        let auto = if s.auto { "ON" } else { "OFF" };
        let unit = if s.precision == 1 {
            "decimal place"
        } else {
            "decimal places"
        };
        [
            row("Mode", s.mode.to_string()),
            row("Auto", auto.into()),
            row("Precision", format!("{} {unit}", s.precision)),
        ]
        .join("\n")
    }

    pub fn help(&self) -> String {
        let cmd = |name: &str, text: &str| {
            format!(
                "  {}{}",
                self.paint(Role::Accent, &format!("{name:<20}")),
                self.paint(Role::Muted, text)
            )
        };
        let mut lines = vec![
            self.paint(Role::Accent, "Commands"),
            cmd("/mode [name]", "show or set the mode"),
            cmd("/auto [on|off]", "show or set Auto interpretation"),
            cmd("/precision [n]", "show or set decimal places (0-50)"),
            cmd("/settings", "show current settings"),
            cmd("/help", "show this help"),
            cmd("/quit", "leave Calc-Nexus"),
            String::new(),
            self.paint(Role::Accent, "Modes"),
        ];
        for mode in Mode::ALL {
            lines.push(format!(
                "  {}{}",
                self.paint(Role::Accent, &format!("{:<20}", mode.name())),
                self.paint(Role::Muted, mode.description())
            ));
        }
        lines.push(String::new());
        lines.push(self.paint(Role::Accent, "Examples"));
        for example in ["(1 + 2) * 3 / 4", "2^10 - 1", "20% of 50", "200 + 10%"] {
            lines.push(format!("  {}", self.paint(Role::Expression, example)));
        }
        lines.join("\n")
    }

    pub fn modes_list(&self, current: Mode) -> String {
        Mode::ALL
            .iter()
            .map(|m| {
                let marker = if *m == current { ">" } else { " " };
                format!(
                    "{} {}{}",
                    self.paint(Role::Accent, marker),
                    self.paint(Role::Expression, &format!("{:<12}", m.name())),
                    self.paint(Role::Muted, m.description())
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn notice(&self, text: &str) -> String {
        self.paint(Role::Muted, text)
    }

    pub fn error_line(&self, text: &str) -> String {
        format!("{} {}", self.paint(Role::Error, "error:"), text)
    }

    /// Renders a calculation failure, with a caret for syntax errors.
    pub fn calc_error(&self, input: &str, error: &CalcError, suggestion: Option<Mode>) -> String {
        let mut out = self.error_line(&error.to_string());
        if let CalcError::Parse(p) = error {
            let col = input[..p.offset.min(input.len())].chars().count();
            out.push_str(&format!(
                "\n  {}\n  {}{}",
                self.paint(Role::Expression, input.trim_end()),
                " ".repeat(col),
                self.paint(Role::Error, "^")
            ));
        }
        if let Some(mode) = suggestion {
            out.push('\n');
            out.push_str(&self.paint(
                Role::Muted,
                &format!("Auto: try /mode {}", mode.name().to_lowercase()),
            ));
        }
        out
    }

    pub fn solution(&self, solution: &Solution) -> String {
        let sym = self.sym();
        let mut rows: Vec<(String, Option<String>)> =
            vec![(format!("  {}", self.expr(&solution.input)), None)];
        for Step { expr, op } in &solution.steps {
            rows.push((format!("= {}", self.expr(expr)), Some(self.note(op))));
        }

        let width = rows
            .iter()
            .map(|(e, _)| e.chars().count())
            .filter(|w| *w <= NOTE_COLUMN_CAP)
            .max()
            .unwrap_or(0);
        let mut lines = Vec::new();
        for (text, note) in &rows {
            let pad = width.saturating_sub(text.chars().count());
            let mut line = self.paint(Role::Expression, text);
            if let Some(note) = note {
                line.push_str(&" ".repeat(pad + 3));
                line.push_str(&self.paint(Role::Muted, note));
            }
            lines.push(line);
        }

        lines.push(String::new());
        lines.push(self.answer_lines(&solution.answer, &sym));
        lines.push(self.verification_line(&solution.verification, &sym));
        lines.join("\n")
    }

    fn answer_lines(&self, answer: &BigRational, sym: &Symbols) -> String {
        let label = |text: &str| self.paint(Role::Accent, &format!("{text:<8}"));
        let value = |text: String| self.paint(Role::Accent, &self.localize(&text));
        let exact =
            if answer.is_integer() || (is_terminating(answer) && self.fits_precision(answer)) {
                to_display(answer)
            } else {
                format!("{}/{}", answer.numer(), answer.denom())
            };
        let mut out = format!("{}{}", label("Answer"), value(exact.clone()));
        if exact.contains('/') {
            let approx = to_decimal(answer, self.precision, false);
            out.push_str(&format!(
                "\n{}{} {}",
                label(""),
                self.paint(
                    Role::Expression,
                    &format!("{} {}", sym.approx, self.localize(&approx))
                ),
                self.paint(Role::Muted, &format!("({} d.p.)", self.precision))
            ));
        }
        out
    }

    /// True when the exact decimal expansion needs no more than `precision` places.
    fn fits_precision(&self, value: &BigRational) -> bool {
        to_display(value)
            .split_once('.')
            .is_none_or(|(_, frac)| frac.len() <= self.precision as usize)
    }

    fn verification_line(&self, v: &Verification, sym: &Symbols) -> String {
        let label = self.paint(Role::Muted, &format!("{:<8}", "Check"));
        match v {
            Verification::Verified(d) => format!(
                "{label}{} {}",
                self.paint(Role::Accent, &format!("{} verified", sym.check)),
                self.paint(Role::Muted, &format!("({d})"))
            ),
            Verification::ApproximatelyChecked(d) => {
                format!(
                    "{label}{}",
                    self.paint(Role::Muted, &format!("approximately checked ({d})"))
                )
            }
            Verification::Unverified(d) => {
                format!(
                    "{label}{}",
                    self.paint(Role::Muted, &format!("not independently verified ({d})"))
                )
            }
            Verification::Failed(d) => {
                format!(
                    "{label}{}",
                    self.paint(Role::Error, &format!("CHECK FAILED: {d}"))
                )
            }
        }
    }

    /// Replaces ASCII `-` signs in a number string with the theme's minus.
    fn localize(&self, text: &str) -> String {
        text.replace('-', self.sym().minus)
    }

    fn note(&self, op: &Op) -> String {
        let s = self.sym();
        let v = |x: &BigRational| self.value_text(x, true);
        let res = |x: &BigRational| self.value_text(x, false);
        match op {
            Op::Add { lhs, rhs, result } => {
                format!(
                    "{} + {} = {}{}",
                    v(lhs),
                    v(rhs),
                    res(result),
                    common_denominator(lhs, rhs)
                )
            }
            Op::Sub { lhs, rhs, result } => format!(
                "{} {} {} = {}{}",
                v(lhs),
                s.minus,
                v(rhs),
                res(result),
                common_denominator(lhs, rhs)
            ),
            Op::Mul { lhs, rhs, result } => {
                format!("{} {} {} = {}", v(lhs), s.times, v(rhs), res(result))
            }
            Op::Div { lhs, rhs, result } => {
                format!("{} {} {} = {}", v(lhs), s.divide, v(rhs), res(result))
            }
            Op::Pow {
                base,
                exponent,
                result,
            } => {
                format!(
                    "{}^{} = {}",
                    v(base),
                    self.localize(&exponent.to_string()),
                    res(result)
                )
            }
            Op::Neg { value, result } => format!("negate {} = {}", v(value), res(result)),
            Op::Percent { value, result } => {
                format!("{}% = {}/100 = {}", v(value), v(value), res(result))
            }
            Op::PercentAdjust {
                base,
                percent,
                delta,
                ..
            } => {
                format!("Auto: {}% of {} = {}", v(percent), v(base), res(delta))
            }
            Op::Unwrap => "remove parentheses".into(),
        }
    }

    fn value_text(&self, value: &BigRational, wrap_negative: bool) -> String {
        let text = self.localize(&to_display(value));
        if wrap_negative && value.is_negative() {
            format!("({text})")
        } else {
            text
        }
    }

    pub fn expr(&self, expr: &Expr) -> String {
        self.fmt(expr, PLAIN)
    }

    fn fmt(&self, expr: &Expr, slot: Slot) -> String {
        let s = self.sym();
        match expr {
            Expr::Num(n) => {
                let text = self.localize(&to_display(n));
                let wrap = (slot.wrap_negative && n.is_negative())
                    || (slot.wrap_fraction && text.contains('/'));
                if wrap { format!("({text})") } else { text }
            }
            Expr::Ident(name) => name.clone(),
            Expr::Call { name, args } => {
                let args: Vec<_> = args.iter().map(|a| self.fmt(a, PLAIN)).collect();
                format!("{name}({})", args.join(", "))
            }
            Expr::Group(inner) => format!("({})", self.fmt(inner, PLAIN)),
            Expr::Neg(inner) => format!(
                "{}{}",
                s.minus,
                self.fmt(
                    inner,
                    Slot {
                        wrap_negative: true,
                        wrap_fraction: false
                    }
                )
            ),
            Expr::Percent(inner) => format!("{}%", self.fmt(inner, TIGHT)),
            Expr::Binary { op, lhs, rhs } => {
                let (left, right, text) = match op {
                    BinOp::Add => (
                        PLAIN,
                        Slot {
                            wrap_negative: true,
                            wrap_fraction: false,
                        },
                        " + ".to_string(),
                    ),
                    BinOp::Sub => (
                        PLAIN,
                        Slot {
                            wrap_negative: true,
                            wrap_fraction: false,
                        },
                        format!(" {} ", s.minus),
                    ),
                    BinOp::Mul => (PLAIN, TIGHT, format!(" {} ", s.times)),
                    BinOp::Div => (TIGHT, TIGHT, format!(" {} ", s.divide)),
                    BinOp::Pow => (TIGHT, TIGHT, "^".to_string()),
                };
                format!("{}{}{}", self.fmt(lhs, left), text, self.fmt(rhs, right))
            }
        }
    }
}

/// Extra context for adding fractions whose denominators differ.
fn common_denominator(a: &BigRational, b: &BigRational) -> String {
    if a.denom().is_one() || b.denom().is_one() || a.denom() == b.denom() {
        return String::new();
    }
    format!(" (common denominator {})", a.denom().lcm(b.denom()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Context, solve};

    fn plain() -> Renderer {
        Renderer::new(Capabilities::PLAIN, 10)
    }

    fn render(input: &str) -> String {
        let ctx = Context {
            mode: Mode::Simple,
            auto: true,
        };
        plain().solution(&solve(input, ctx).unwrap())
    }

    #[test]
    fn working_is_vertical_with_a_distinct_answer() {
        let text = render("2 + 3 * 4");
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].trim_end().ends_with("2 + 3 * 4"));
        assert!(lines[1].starts_with("= 2 + 12"));
        assert!(lines[1].contains("3 * 4 = 12"));
        assert!(lines[2].starts_with("= 14"));
        assert!(text.contains("Answer  14"));
        assert!(text.contains("OK verified"));
    }

    #[test]
    fn non_terminating_fractions_show_exact_and_approximate() {
        let text = render("1/3");
        assert!(text.contains("Answer  1/3"));
        assert!(text.contains("~= 0.3333333333 (10 d.p.)"));
    }

    #[test]
    fn terminating_decimals_are_exact() {
        assert!(render("1/8").contains("Answer  0.125"));
    }

    #[test]
    fn negatives_and_fractions_get_parentheses_where_needed() {
        let ctx = Context {
            mode: Mode::Simple,
            auto: true,
        };
        let r = plain();
        let sol = solve("5 - (0 - 3)", ctx).unwrap();
        assert!(r.solution(&sol).contains("= 5 - (-3)"));
        let sol = solve("(1/3)^2", ctx).unwrap();
        assert!(r.solution(&sol).contains("= (1/3)^2"));
    }

    #[test]
    fn unicode_symbols_when_supported() {
        let caps = Capabilities {
            unicode: true,
            ..Capabilities::PLAIN
        };
        let ctx = Context {
            mode: Mode::Simple,
            auto: true,
        };
        let text = Renderer::new(caps, 10).solution(&solve("6 / 4 - 3 * 2", ctx).unwrap());
        assert!(text.contains("6 ÷ 4 − 3 × 2"));
        assert!(text.contains("−4.5"));
    }

    #[test]
    fn parse_errors_point_at_the_problem() {
        let input = "2 + * 3";
        let err = solve(
            input,
            Context {
                mode: Mode::Simple,
                auto: true,
            },
        )
        .unwrap_err();
        let text = plain().calc_error(input, &err, None);
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].starts_with("error:"));
        assert_eq!(lines[2].find('^'), Some(2 + 4));
    }
}
