//! Turns results, errors and screens into themed terminal text.

use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed};

use crate::config::{Notation, Settings};
use crate::error::CalcError;
use crate::expr::{BinOp, Expr};
use crate::mode::Mode;
use crate::number::{is_terminating, to_decimal, to_display};
use crate::solution::{Answer, Item, Layout, Op, Solution, Step, Verification};
use crate::terminal::Capabilities;
use crate::theme::{Role, paint};
use crate::value::{Scalar, Value, ratio_to_f64};

/// Longest expression that still gets its note aligned in a column.
const NOTE_COLUMN_CAP: usize = 48;
const RULE_WIDTH: usize = 38;
/// Width of the label column in step layouts.
const LABEL_WIDTH: usize = 10;
/// Significant digits a 64-bit float can honestly show.
const FLOAT_DIGITS: i32 = 15;

#[derive(Debug, Clone, Copy)]
pub struct Renderer {
    pub caps: Capabilities,
    pub precision: u32,
    pub notation: Notation,
    /// Write exact non-integers as fractions. Set per solution.
    fractions: bool,
}

struct Symbols {
    minus: &'static str,
    times: &'static str,
    divide: &'static str,
    approx: &'static str,
    check: &'static str,
    rule: &'static str,
    pi: &'static str,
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
                pi: "π",
            }
        } else {
            Symbols {
                minus: "-",
                times: "*",
                divide: "/",
                approx: "~=",
                check: "OK",
                rule: "-",
                pi: "pi",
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
const SIGNED: Slot = Slot {
    wrap_negative: true,
    wrap_fraction: false,
};

impl Renderer {
    pub fn new(caps: Capabilities, precision: u32) -> Self {
        Self {
            caps,
            precision,
            notation: Notation::Standard,
            fractions: false,
        }
    }

    pub fn with_notation(mut self, notation: Notation) -> Self {
        self.notation = notation;
        self
    }

    /// The same renderer without colors (for plain-text summaries).
    pub fn plain(&self) -> Self {
        Self {
            caps: Capabilities {
                color: crate::terminal::ColorLevel::None,
                ..self.caps
            },
            ..*self
        }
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

    // ----- screens ---------------------------------------------------------

    pub fn banner(&self, settings: &Settings) -> String {
        let mut out = String::new();
        out.push_str(&self.paint(Role::Accent, "CALC-NEXUS"));
        out.push('\n');
        out.push_str(&self.rule());
        out.push('\n');
        out.push_str(&self.settings_block(settings, false));
        out.push_str("\n\n");
        out.push_str(&self.paint(Role::Muted, "Enter an expression or /help."));
        out.push('\n');
        out
    }

    pub fn settings_block(&self, s: &Settings, full: bool) -> String {
        let row = |label: &str, value: String| {
            format!(
                "{}{}",
                self.paint(Role::Muted, &format!("{label:<11}")),
                self.paint(Role::Expression, &value)
            )
        };
        let on_off = |b: bool| if b { "ON" } else { "OFF" }.to_string();
        let unit = if s.precision == 1 {
            "decimal place"
        } else {
            "decimal places"
        };
        let mut rows = vec![
            row("Mode", s.mode.to_string()),
            row("Auto", on_off(s.auto)),
            row("Precision", format!("{} {unit}", s.precision)),
        ];
        if full {
            rows.push(row("Angle", s.angle.name().to_string()));
            rows.push(row("Format", s.notation.name().to_string()));
            rows.push(row("Steps", on_off(s.steps)));
            rows.push(row("Color", format!("{:?}", s.color).to_lowercase()));
            rows.push(row("Unicode", format!("{:?}", s.unicode).to_lowercase()));
        }
        rows.join("\n")
    }

    pub fn help(&self) -> String {
        let cmd = |name: &str, text: &str| {
            format!(
                "  {}{}",
                self.paint(Role::Accent, &format!("{name:<22}")),
                self.paint(Role::Muted, text)
            )
        };
        let mut lines = vec![
            self.paint(Role::Accent, "Commands"),
            cmd("/mode [name]", "show or set the mode"),
            cmd("/auto [on|off]", "show or set Auto interpretation"),
            cmd("/precision [n]", "decimal places for approximations (0-50)"),
            cmd("/angle [deg|rad]", "angle unit for trigonometry"),
            cmd(
                "/format [std|sci]",
                "write approximations normally or in e-notation",
            ),
            cmd("/steps [on|off]", "show or hide the line-by-line working"),
            cmd("/color [auto|on|off]", "color output"),
            cmd("/settings", "show all settings"),
            cmd(
                "/history [n|clear]",
                "list past calculations; re-run entry n",
            ),
            cmd("/vars", "list stored vectors and matrices"),
            cmd("/units", "list supported units"),
            cmd("/formulas", "list physics and geometry formulas"),
            cmd("/clear", "clear the screen"),
            cmd("/help", "show this help"),
            cmd("/exit", "leave Calc-Nexus"),
            String::new(),
            self.paint(Role::Accent, "Modes"),
        ];
        for mode in Mode::ALL {
            lines.push(format!(
                "  {}{}",
                self.paint(Role::Accent, &format!("{:<22}", mode.name())),
                self.paint(Role::Muted, mode.description())
            ));
        }
        lines.push(String::new());
        lines.push(self.paint(Role::Accent, "Examples"));
        let examples: [(&str, &str); 5] = [
            (
                "Simple",
                "125 * 48    15% of 850    3/4 + 2/5    3:4 = x:20",
            ),
            (
                "Scientific",
                "sqrt(144) + 2 * pi    sin(30)    log(100)    5!",
            ),
            (
                "Solver",
                "2(x + 3) = 14    x^2 - 5x + 6 = 0    factor(x^2 - 9)    expand((x + 1)^3)",
            ),
            (
                "",
                "det([[1, 2], [3, 4]])    diff(x^2 sin(x), x)    integrate(x e^x, x)",
            ),
            (
                "",
                "5 km to m    newton2(m = 5 kg, a = 2 m/s^2)    mean(2, 4, 4, 5)",
            ),
        ];
        for (label, text) in examples {
            lines.push(format!(
                "  {}{}",
                self.paint(Role::Muted, &format!("{label:<12}")),
                self.paint(Role::Expression, text)
            ));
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

    pub fn list(&self, title: &str, rows: &[(String, String)]) -> String {
        let width = rows
            .iter()
            .map(|(a, _)| a.chars().count())
            .max()
            .unwrap_or(0)
            .max(4);
        let mut lines = vec![self.paint(Role::Accent, title)];
        for (a, b) in rows {
            lines.push(format!(
                "  {}  {}",
                self.paint(Role::Expression, &format!("{a:<width$}")),
                self.paint(Role::Muted, b)
            ));
        }
        lines.join("\n")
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

    // ----- solutions -------------------------------------------------------

    pub fn solution(&self, s: &Solution, show_steps: bool) -> String {
        let this = Self {
            fractions: s.fractions,
            ..*self
        };
        this.render_solution(s, show_steps)
    }

    fn render_solution(&self, s: &Solution, show_steps: bool) -> String {
        let sym = self.sym();
        let mut lines = match s.layout {
            Layout::Compact => self.compact_working(s, show_steps),
            Layout::Steps => self.step_working(s, show_steps),
        };
        lines.push(if s.layout == Layout::Steps {
            self.rule()
        } else {
            String::new()
        });
        lines.extend(self.answer_lines(&s.answer, &sym));
        lines.push(self.verification_line(&s.verification, &sym));
        for notice in &s.notices {
            lines.push(self.paint(Role::Muted, &self.fancy(notice)));
        }
        if self.uses_floats(s) {
            lines.push(self.paint(
                Role::Muted,
                "Approximations use 64-bit floating point (about 15 significant digits).",
            ));
        }
        lines.join("\n")
    }

    /// A one-line plain-text summary of the answer, for history listings.
    pub fn summary(&self, s: &Solution) -> String {
        let sym = self.sym();
        let lines = self.answer_lines(&s.answer, &sym);
        let text: Vec<String> = lines.iter().map(|l| l.trim().to_string()).collect();
        let joined = text.join(" ");
        let joined = joined
            .strip_prefix("Answer")
            .unwrap_or(&joined)
            .trim()
            .to_string();
        format!(
            "{} {joined}",
            sym.approx.replace("≈", "→").replace("~=", "->")
        )
    }

    fn uses_floats(&self, s: &Solution) -> bool {
        matches!(&s.answer, Answer::Symbolic { .. })
            || matches!(&s.answer, Answer::Value(v) if !v.is_exact())
            || matches!(&s.answer, Answer::Items(items) if items.iter().any(|i| matches!(i, Item::Approx { .. })))
    }

    fn compact_working(&self, s: &Solution, show_steps: bool) -> Vec<String> {
        let first = self.item_lines(&s.input).join(" ");
        let mut rows: Vec<(String, Option<String>)> = vec![(format!("  {first}"), None)];
        if show_steps {
            let mut shown = first.clone();
            for Step { item, op } in &s.steps {
                let text = self.item_lines(item).join(" ");
                // A step that changes nothing visible (such as dropping parentheses that stay) is skipped.
                if text != shown {
                    rows.push((format!("= {text}"), Some(self.note(op))));
                    shown = text;
                }
            }
        }
        let width = rows
            .iter()
            .map(|(e, _)| e.chars().count())
            .filter(|w| *w <= NOTE_COLUMN_CAP)
            .max()
            .unwrap_or(0);
        rows.iter()
            .map(|(text, note)| {
                let pad = width.saturating_sub(text.chars().count());
                let mut line = self.paint(Role::Expression, text);
                if let Some(note) = note {
                    line.push_str(&" ".repeat(pad + 3));
                    line.push_str(&self.paint(Role::Muted, note));
                }
                line
            })
            .collect()
    }

    fn block(
        &self,
        label: &str,
        label_role: Role,
        lines: &[String],
        body_role: Role,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let head = if i == 0 {
                format!("{label:<LABEL_WIDTH$}")
            } else {
                " ".repeat(LABEL_WIDTH)
            };
            out.push(format!(
                "{}{}",
                self.paint(label_role, &head),
                self.paint(body_role, line)
            ));
        }
        if lines.is_empty() {
            out.push(self.paint(label_role, label));
        }
        out
    }

    fn step_working(&self, s: &Solution, show_steps: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut problem = Vec::new();
        if let Some(title) = &s.title {
            problem.push(self.fancy(title));
        }
        problem.extend(self.item_lines(&s.input));
        out.extend(self.block("Problem", Role::Accent, &problem, Role::Expression));
        if !show_steps {
            return out;
        }
        out.push(String::new());
        let mut n = 0;
        for (i, Step { item, op }) in s.steps.iter().enumerate() {
            let body = self.item_lines(item);
            if let Op::Section(title) = op {
                out.extend(self.block(title, Role::Accent, &body, Role::Expression));
                continue;
            }
            n += 1;
            if i > 0 {
                out.push(String::new());
            }
            let note = self.note(op);
            out.extend(self.block(&format!("Step {n}"), Role::Muted, &[note], Role::Muted));
            out.extend(self.block("", Role::Muted, &body, Role::Expression));
        }
        out
    }

    fn answer_lines(&self, answer: &Answer, sym: &Symbols) -> Vec<String> {
        let tag = |t: &str| self.paint(Role::Muted, t);
        match answer {
            Answer::Value(v) => {
                let unit = v
                    .unit
                    .as_ref()
                    .map(|u| format!(" {}", u.display(self.caps.unicode)))
                    .unwrap_or_default();
                match &v.scalar {
                    Scalar::Exact(r) => {
                        let exact = self.exact_text(r);
                        let mut lines = self.block(
                            "Answer",
                            Role::Accent,
                            &[format!("{}{unit}", self.localize(&exact))],
                            Role::Accent,
                        );
                        if exact.contains('/') {
                            let approx = self.decimal_text(r);
                            let (sign, tail) = if is_terminating(r) && self.fits_precision(r) {
                                ("=", String::new())
                            } else {
                                (
                                    sym.approx,
                                    format!(" {}", tag(&format!("({} d.p.)", self.precision))),
                                )
                            };
                            lines.push(format!(
                                "{}{}{tail}",
                                " ".repeat(LABEL_WIDTH),
                                self.paint(Role::Expression, &format!("{sign} {approx}{unit}")),
                            ));
                        }
                        lines
                    }
                    Scalar::Approx(f) => {
                        let text = format!("{} {}{unit}", sym.approx, self.float(*f));
                        let mut lines = self.block("Answer", Role::Accent, &[text], Role::Accent);
                        lines[0].push_str(&format!("  {}", tag("(approximation)")));
                        lines
                    }
                }
            }
            Answer::Symbolic { exact, approx } => {
                let mut lines =
                    self.block("Answer", Role::Accent, &[self.expr(exact)], Role::Accent);
                lines[0].push_str(&format!("  {}", tag("(exact)")));
                lines.push(format!(
                    "{}{}  {}",
                    " ".repeat(LABEL_WIDTH),
                    self.paint(
                        Role::Expression,
                        &format!("{} {}", sym.approx, self.float(*approx))
                    ),
                    tag("(approximation)")
                ));
                lines
            }
            Answer::Ratio(a, b) => self.block(
                "Answer",
                Role::Accent,
                &[format!("{a} : {b}")],
                Role::Accent,
            ),
            Answer::Items(items) => {
                let mut lines: Vec<String> = Vec::new();
                for item in items {
                    let mut text = self.item_lines(item);
                    if let Some(first) = text.first_mut()
                        && matches!(item, Item::Approx { .. })
                    {
                        first.push_str("  (approximation)");
                    }
                    lines.append(&mut text);
                }
                self.block("Answer", Role::Accent, &lines, Role::Accent)
            }
        }
    }

    /// Exact value as an integer, a decimal that fits the precision, or `a/b`.
    fn exact_text(&self, answer: &BigRational) -> String {
        if answer.is_integer()
            || (!self.fractions && is_terminating(answer) && self.fits_precision(answer))
        {
            to_display(answer)
        } else {
            format!("{}/{}", answer.numer(), answer.denom())
        }
    }

    /// True when the exact decimal expansion needs no more than `precision` places.
    fn fits_precision(&self, value: &BigRational) -> bool {
        to_display(value)
            .split_once('.')
            .is_none_or(|(_, frac)| frac.len() <= self.precision as usize)
    }

    fn decimal_text(&self, r: &BigRational) -> String {
        match self.notation {
            Notation::Standard => self.localize(&to_decimal(r, self.precision, false)),
            Notation::Scientific => self.float(ratio_to_f64(r)),
        }
    }

    fn verification_line(&self, v: &Verification, sym: &Symbols) -> String {
        let label = self.paint(Role::Muted, &format!("{:<LABEL_WIDTH$}", "Check"));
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
            Verification::Failed(d) => format!(
                "{label}{}",
                self.paint(Role::Error, &format!("CHECK FAILED: {d}"))
            ),
        }
    }

    // ----- numbers and notes -------------------------------------------------

    /// Replaces ASCII `-` signs in a number string with the theme's minus.
    fn localize(&self, text: &str) -> String {
        text.replace('-', self.sym().minus)
    }

    /// Converts the ASCII operators used in engine-written text to the theme's symbols.
    fn fancy(&self, text: &str) -> String {
        if !self.caps.unicode {
            return text.replace("+/-", "+-").replace('∫', "int ");
        }
        let text = text
            .replace(" * ", " × ")
            .replace(" / ", " ÷ ")
            .replace(" - ", " − ")
            .replace("+/-", "±")
            .replace("->", "→")
            .replace("<=", "≤")
            .replace(">=", "≥")
            .replace("sqrt(", "√(");
        unary_minus(&text)
    }

    /// Writes an approximate number with at most 15 significant digits.
    pub fn float(&self, f: f64) -> String {
        let text = format_float(f, self.precision, self.notation);
        self.localize(&text)
    }

    /// An exact number as a fraction or a decimal, following the solution's style.
    fn rational_text(&self, r: &BigRational) -> String {
        let text = if self.fractions && !r.is_integer() {
            format!("{}/{}", r.numer(), r.denom())
        } else {
            to_display(r)
        };
        self.localize(&text)
    }

    fn scalar_text(&self, s: &Scalar) -> String {
        match s {
            Scalar::Exact(r) => self.rational_text(r),
            Scalar::Approx(f) => self.float(*f),
        }
    }

    fn value_text(&self, v: &Value, wrap_negative: bool) -> String {
        let mut text = self.scalar_text(&v.scalar);
        if let Some(u) = &v.unit {
            text = format!("{text} {}", u.display(self.caps.unicode));
        }
        if wrap_negative && v.scalar.is_negative() {
            format!("({text})")
        } else {
            text
        }
    }

    fn note(&self, op: &Op) -> String {
        let s = self.sym();
        let v = |x: &Value| self.value_text(x, true);
        let res = |x: &Value| self.value_text(x, false);
        match op {
            Op::Binary {
                op,
                lhs,
                rhs,
                result,
            } => {
                let symbol = match op {
                    BinOp::Add => " + ".to_string(),
                    BinOp::Sub => format!(" {} ", s.minus),
                    BinOp::Mul => format!(" {} ", s.times),
                    BinOp::Div => format!(" {} ", s.divide),
                    BinOp::Pow => "^".to_string(),
                };
                let extra = match (op, lhs.as_rational(), rhs.as_rational()) {
                    (BinOp::Add | BinOp::Sub, Some(a), Some(b)) => common_denominator(a, b),
                    _ => String::new(),
                };
                let right = if *op == BinOp::Pow {
                    let text = res(rhs);
                    if text.contains('/') {
                        format!("({text})")
                    } else {
                        text
                    }
                } else {
                    v(rhs)
                };
                let left = if *op == BinOp::Pow && (lhs.unit.is_some() || res(lhs).contains('/')) {
                    format!("({})", res(lhs))
                } else {
                    v(lhs)
                };
                format!("{left}{symbol}{right} = {}{extra}", res(result))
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
            Op::Function {
                name,
                args,
                result,
                why,
            } => {
                let call = Expr::Call {
                    name: name.clone(),
                    args: args.iter().map(Expr::from_value).collect(),
                };
                let why = why.map(|w| format!(" ({w})")).unwrap_or_default();
                format!("{} = {}{why}", self.expr(&call), res(result))
            }
            Op::Approximate { atom, value } => {
                format!("{} {} {}", self.expr(atom), s.approx, self.float(*value))
            }
            Op::Ratio { a, b, factor } => {
                let f = if factor.is_integer() || *factor > BigRational::one() {
                    format!("multiply both terms by {}", to_display(factor))
                } else {
                    format!("divide both terms by {}", to_display(&factor.recip()))
                };
                format!("{f} ({} : {})", to_display(a), to_display(b))
            }
            Op::Convert { from, to } => format!("convert {} = {}", v(from), res(to)),
            Op::Unwrap => "Remove the parentheses".into(),
            Op::Note(text) => self.fancy(text),
            Op::Section(title) => title.clone(),
        }
    }

    // ----- items and expressions --------------------------------------------

    pub fn item_lines(&self, item: &Item) -> Vec<String> {
        match item {
            Item::Expr(e) => vec![self.expr(e)],
            Item::Equation(l, r) => vec![format!("{} = {}", self.expr(l), self.expr(r))],
            Item::Text(t) => t.lines().map(|l| self.fancy(l)).collect(),
            Item::Matrix(rows) => self.matrix_lines(rows),
            Item::Labeled(label, inner) => {
                let lines = self.item_lines(inner);
                let mid = lines.len() / 2;
                let pad = " ".repeat(label.chars().count());
                lines
                    .into_iter()
                    .enumerate()
                    .map(|(i, l)| {
                        if i == mid {
                            format!("{label}{l}")
                        } else {
                            format!("{pad}{l}")
                        }
                    })
                    .collect()
            }
            Item::Approx { label, value, unit } => {
                let unit = unit
                    .as_ref()
                    .map(|u| format!(" {}", u.display(self.caps.unicode)))
                    .unwrap_or_default();
                let head = label.as_ref().map(|l| format!("{l} ")).unwrap_or_default();
                vec![format!(
                    "{head}{} {}{unit}",
                    self.sym().approx,
                    self.float(*value)
                )]
            }
        }
    }

    fn matrix_lines(&self, rows: &[Vec<Expr>]) -> Vec<String> {
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| r.iter().map(|e| self.expr(e)).collect())
            .collect();
        let cols = cells.first().map_or(0, Vec::len);
        let widths: Vec<usize> = (0..cols)
            .map(|c| {
                cells
                    .iter()
                    .map(|r| r[c].chars().count())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let n = cells.len();
        cells
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let body = row
                    .iter()
                    .zip(&widths)
                    .map(|(c, w)| format!("{c:>w$}"))
                    .collect::<Vec<_>>()
                    .join("  ");
                let (open, close) = if !self.caps.unicode || n == 1 {
                    ("[", "]")
                } else if i == 0 {
                    ("┌", "┐")
                } else if i == n - 1 {
                    ("└", "┘")
                } else {
                    ("│", "│")
                };
                format!("{open} {body} {close}")
            })
            .collect()
    }

    pub fn expr(&self, expr: &Expr) -> String {
        self.fmt(expr, PLAIN)
    }

    fn wrap_if(&self, text: String, wrap: bool) -> String {
        if wrap { format!("({text})") } else { text }
    }

    fn fmt(&self, expr: &Expr, slot: Slot) -> String {
        let s = self.sym();
        match expr {
            Expr::Num(n) => {
                let text = self.rational_text(n);
                let wrap = (slot.wrap_negative && n.is_negative())
                    || (slot.wrap_fraction && text.contains('/'));
                self.wrap_if(text, wrap)
            }
            Expr::Approx(f) => self.wrap_if(self.float(*f), slot.wrap_negative && *f < 0.0),
            Expr::Qty(scalar, unit) => {
                let text = format!(
                    "{} {}",
                    self.scalar_text(scalar),
                    unit.display(self.caps.unicode)
                );
                self.wrap_if(
                    text,
                    slot.wrap_fraction || (slot.wrap_negative && scalar.is_negative()),
                )
            }
            Expr::Ident(name) => {
                if name == "pi" {
                    s.pi.to_string()
                } else {
                    name.clone()
                }
            }
            Expr::Call { name, args } => {
                if self.caps.unicode && name == "sqrt" && args.len() == 1 {
                    let inner = self.fmt(&args[0], PLAIN);
                    let atomic = matches!(&args[0], Expr::Ident(_))
                        || matches!(&args[0], Expr::Num(n) if n.is_integer() && !n.is_negative());
                    return if atomic {
                        format!("√{inner}")
                    } else {
                        format!("√({inner})")
                    };
                }
                let args: Vec<_> = args.iter().map(|a| self.fmt(a, PLAIN)).collect();
                format!("{name}({})", args.join(", "))
            }
            Expr::Group(inner) => format!("({})", self.fmt(inner, PLAIN)),
            Expr::Neg(inner) => format!("{}{}", s.minus, self.fmt(inner, SIGNED)),
            Expr::Percent(inner) => format!("{}%", self.fmt(inner, TIGHT)),
            Expr::Factorial(inner) => format!("{}!", self.fmt(inner, TIGHT)),
            Expr::Ratio(a, b) => format!("{} : {}", self.fmt(a, PLAIN), self.fmt(b, PLAIN)),
            Expr::Eq(a, b) => format!("{} = {}", self.fmt(a, PLAIN), self.fmt(b, PLAIN)),
            Expr::Convert(inner, unit) => {
                format!(
                    "{} to {}",
                    self.fmt(inner, PLAIN),
                    unit.display(self.caps.unicode)
                )
            }
            Expr::Vector(items) => {
                format!(
                    "[{}]",
                    items
                        .iter()
                        .map(|e| self.fmt(e, PLAIN))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
            Expr::Matrix(rows) => {
                let rows: Vec<_> = rows
                    .iter()
                    .map(|r| {
                        format!(
                            "[{}]",
                            r.iter()
                                .map(|e| self.fmt(e, PLAIN))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    })
                    .collect();
                format!("[{}]", rows.join(", "))
            }
            Expr::Deriv(body, var) => format!("d/d{var} ({})", self.fmt(body, PLAIN)),
            Expr::Integral(body, var) => {
                let int = if self.caps.unicode { "∫" } else { "int" };
                format!("{int} ({}) d{var}", self.fmt(body, PLAIN))
            }
            Expr::Binary { op, lhs, rhs } => {
                if *op == BinOp::Div
                    && self.fractions
                    && let (Expr::Num(a), Expr::Num(b)) = (&**lhs, &**rhs)
                    && a.is_integer()
                    && b.is_integer()
                    && b.numer() > &1.into()
                    && a.numer().gcd(b.numer()).is_one()
                {
                    return self.wrap_if(
                        self.localize(&format!("{}/{}", a.numer(), b.numer())),
                        slot.wrap_fraction,
                    );
                }
                if *op == BinOp::Mul && juxtaposable(lhs, rhs) {
                    let left = self.fmt(
                        lhs,
                        Slot {
                            wrap_negative: false,
                            wrap_fraction: true,
                        },
                    );
                    return format!("{left}{}", self.fmt(rhs, PLAIN));
                }
                let (left, right, text) = match op {
                    BinOp::Add => (PLAIN, SIGNED, " + ".to_string()),
                    BinOp::Sub => (PLAIN, SIGNED, format!(" {} ", s.minus)),
                    BinOp::Mul => (PLAIN, TIGHT, format!(" {} ", s.times)),
                    BinOp::Div => (
                        Slot {
                            wrap_negative: false,
                            wrap_fraction: true,
                        },
                        TIGHT,
                        format!(" {} ", s.divide),
                    ),
                    BinOp::Pow => (TIGHT, TIGHT, "^".to_string()),
                };
                let mut right_text = self.fmt(rhs, right);
                if *op == BinOp::Div
                    && matches!(
                        &**rhs,
                        Expr::Binary {
                            op: BinOp::Mul | BinOp::Div,
                            ..
                        }
                    )
                {
                    right_text = format!("({right_text})");
                }
                format!("{}{}{}", self.fmt(lhs, left), text, right_text)
            }
        }
    }
}

/// `2x`, `3(x + 1)`, `xy` and `2π` are written without a multiplication sign.
fn juxtaposable(lhs: &Expr, rhs: &Expr) -> bool {
    let single = |name: &str| name.chars().count() == 1 || name == "pi";
    // A product on the right is judged by its first factor, on the left by its last.
    fn head(e: &Expr) -> &Expr {
        match e {
            Expr::Binary {
                op: BinOp::Mul,
                lhs,
                ..
            } => head(lhs),
            other => other,
        }
    }
    fn tail(e: &Expr) -> &Expr {
        match e {
            Expr::Binary {
                op: BinOp::Mul,
                rhs,
                ..
            } => tail(rhs),
            other => other,
        }
    }
    let (lhs, rhs) = (tail(lhs), head(rhs));
    let rhs_ok = match rhs {
        Expr::Ident(n) => single(n),
        Expr::Call { .. } | Expr::Group(_) => true,
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            ..
        } => matches!(&**lhs, Expr::Ident(n) if single(n)) || matches!(&**lhs, Expr::Group(_)),
        _ => false,
    };
    let lhs_ok = match lhs {
        Expr::Num(n) => !n.is_negative() || rhs_ok,
        Expr::Ident(n) => {
            single(n) && matches!(rhs, Expr::Ident(m) if m != n && m != "e")
                || (single(n) && matches!(rhs, Expr::Group(_)))
        }
        Expr::Group(_) => {
            matches!(rhs, Expr::Group(_) | Expr::Ident(_))
                || matches!(rhs, Expr::Binary { op: BinOp::Pow, lhs, .. } if matches!(&**lhs, Expr::Group(_) | Expr::Ident(_)))
        }
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            ..
        } => {
            (matches!(&**lhs, Expr::Ident(n) if single(n)) || matches!(&**lhs, Expr::Group(_)))
                && matches!(rhs, Expr::Ident(_) | Expr::Group(_))
        }
        _ => false,
    };
    lhs_ok && rhs_ok
}

/// Turns a minus sign that starts a number or group (not a hyphen in a word) into `−`.
fn unary_minus(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|j| chars[j]);
        let after = chars.get(i + 1).copied();
        let unary = *c == '-'
            && before.is_none_or(|b| matches!(b, ' ' | '(' | '[' | ',' | '='))
            && after.is_some_and(|a| a.is_alphanumeric() || a == '(');
        out.push(if unary { '−' } else { *c });
    }
    out
}

/// Extra context for adding fractions whose denominators differ.
fn common_denominator(a: &BigRational, b: &BigRational) -> String {
    if a.denom().is_one() || b.denom().is_one() || a.denom() == b.denom() {
        return String::new();
    }
    format!(" (common denominator {})", a.denom().lcm(b.denom()))
}

/// Formats `f` with at most `precision` decimals and 15 significant digits.
pub fn format_float(f: f64, precision: u32, notation: Notation) -> String {
    if f == 0.0 {
        return "0".into();
    }
    if !f.is_finite() {
        return f.to_string();
    }
    let magnitude = f.abs().log10().floor() as i32;
    let decimals = (precision as i32)
        .min((FLOAT_DIGITS - 1 - magnitude).max(0))
        .max(0) as usize;
    let rounds_to_zero = f.abs() < 0.5 * 10f64.powi(-(decimals as i32));
    if notation == Notation::Standard && magnitude < FLOAT_DIGITS && !rounds_to_zero {
        let text = format!("{f:.decimals$}");
        return if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            text
        };
    }
    let digits = (precision as usize).min(FLOAT_DIGITS as usize - 1);
    let text = format!("{f:.digits$e}");
    let (mantissa, exp) = text
        .split_once('e')
        .expect("scientific format has an exponent");
    let mantissa = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    format!("{mantissa}e{exp}")
}

/// An expression as plain ASCII text, for notes written by the engines.
pub fn expr_text(expr: &Expr, fractions: bool) -> String {
    Renderer {
        fractions,
        ..Renderer::new(Capabilities::PLAIN, 10)
    }
    .expr(expr)
}

/// A rational as plain text: an integer, a fraction or a decimal.
pub fn rational_text(r: &BigRational, fractions: bool) -> String {
    Renderer {
        fractions,
        ..Renderer::new(Capabilities::PLAIN, 10)
    }
    .rational_text(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Context, solve};

    fn plain() -> Renderer {
        Renderer::new(Capabilities::PLAIN, 10)
    }

    fn render(input: &str) -> String {
        let s = solve(input, Context::new(Mode::Solver, true)).unwrap();
        plain().solution(&s, true)
    }

    #[test]
    fn working_is_vertical_with_a_distinct_answer() {
        let text = render("2 + 3 * 4");
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].trim_end().ends_with("2 + 3 * 4"));
        assert!(lines[1].starts_with("= 2 + 12"));
        assert!(lines[1].contains("3 * 4 = 12"));
        assert!(lines[2].starts_with("= 14"));
        assert!(text.contains("Answer    14"));
        assert!(text.contains("OK verified"));
    }

    #[test]
    fn non_terminating_fractions_show_exact_and_approximate() {
        let text = render("1/3");
        assert!(text.contains("Answer    1/3"));
        assert!(text.contains("~= 0.3333333333 (10 d.p.)"));
    }

    #[test]
    fn fraction_input_stays_fractional_and_decimal_input_stays_decimal() {
        let text = render("3/4 + 2/5");
        assert!(text.contains("  3/4 + 2/5"));
        assert!(text.contains("= 23/20"));
        assert!(text.contains("Answer    23/20"));
        assert!(text.contains("= 1.15"));
        assert!(render("0.5 + 0.25").contains("Answer    0.75"));
        assert!(render("200 + 10%").contains("Answer    220"));
    }

    #[test]
    fn exact_and_approximate_results_are_distinguished() {
        let text = render("sqrt(144) + 2 * pi");
        assert!(text.contains("(exact)"));
        assert!(text.contains("~= 18.2831853072"));
        assert!(text.contains("(approximation)"));
        assert!(text.contains("approximately checked"));
        assert!(text.contains("64-bit"));
    }

    #[test]
    fn negatives_and_fractions_get_parentheses_where_needed() {
        let r = plain();
        let sol = solve("5 - (0 - 3)", Context::new(Mode::Simple, true)).unwrap();
        assert!(r.solution(&sol, true).contains("= 5 - (-3)"));
        let sol = solve("(1/3)^2", Context::new(Mode::Simple, true)).unwrap();
        let text = r.solution(&sol, true);
        assert!(
            text.contains("(1/3)^2") && text.contains("Answer    1/9"),
            "{text}"
        );
        // Dropping parentheses that stay on screen is not shown as a separate row.
        assert_eq!(text.matches("(1/3)^2").count(), 2, "{text}");
    }

    #[test]
    fn unicode_symbols_when_supported() {
        let caps = Capabilities {
            unicode: true,
            ..Capabilities::PLAIN
        };
        let s = solve("6 / 4 - 3 * 2", Context::new(Mode::Simple, true)).unwrap();
        let text = Renderer::new(caps, 10).solution(&s, true);
        assert!(text.contains("6 ÷ 4 − 3 × 2"));
        assert!(text.contains("−4.5"));
    }

    #[test]
    fn steps_can_be_hidden() {
        let s = solve("2 + 3 * 4", Context::new(Mode::Simple, true)).unwrap();
        let text = plain().solution(&s, false);
        assert!(!text.contains("3 * 4 = 12"));
        assert!(text.contains("Answer    14"));
    }

    #[test]
    fn parse_errors_point_at_the_problem() {
        let input = "2 + * 3";
        let err = solve(input, Context::new(Mode::Simple, true)).unwrap_err();
        let text = plain().calc_error(input, &err, None);
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].starts_with("error:"));
        assert_eq!(lines[2].find('^'), Some(2 + 4));
    }

    #[test]
    fn float_formatting() {
        let f = |x, p, n| format_float(x, p, n);
        assert_eq!(f(0.5, 10, Notation::Standard), "0.5");
        assert_eq!(
            f(18.283185307179586, 10, Notation::Standard),
            "18.2831853072"
        );
        assert_eq!(f(1e20, 10, Notation::Standard), "1e20");
        assert_eq!(f(1.5e-12, 10, Notation::Standard), "1.5e-12");
        assert_eq!(f(12345.678, 2, Notation::Scientific), "1.23e4");
        assert_eq!(f(2.0, 10, Notation::Standard), "2");
        // Digits beyond what a float can hold are never invented.
        assert_eq!(
            f(123_456_789.123_456_79, 50, Notation::Standard),
            "123456789.123457"
        );
    }

    #[test]
    fn juxtaposition_for_algebraic_products() {
        let r = plain();
        assert_eq!(r.expr(&Expr::times(Expr::int(2), Expr::var("x"))), "2x");
        assert_eq!(r.expr(&Expr::times(Expr::int(2), Expr::int(3))), "2 * 3");
        assert_eq!(
            r.expr(&Expr::times(
                Expr::int(3),
                Expr::group(Expr::plus(Expr::var("x"), Expr::int(1)))
            )),
            "3(x + 1)"
        );
        assert_eq!(r.expr(&Expr::times(Expr::var("x"), Expr::var("y"))), "xy");
    }
}
