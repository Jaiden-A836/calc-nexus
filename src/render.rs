//! Turns results, errors and screens into themed terminal text.

use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed};

use crate::config::{Notation, Settings};
use crate::error::CalcError;
use crate::expr::{BinOp, Expr, Rel};
use crate::mode::Mode;
use crate::number::{is_terminating, to_decimal, to_display};
use crate::solution::{Answer, Item, Layout, Op, Solution, Step, Verification};
use crate::terminal::Capabilities;
use crate::theme::{Role, paint};
use crate::value::{Scalar, Value, ratio_to_f64};

/// Longest expression that still gets its note aligned in a column.
const NOTE_COLUMN_CAP: usize = 48;
const RULE_WIDTH: usize = 38;
/// Left margin of all calculation output.
const INDENT: usize = 2;
/// Width of the label column in step layouts.
const LABEL_WIDTH: usize = 9;
/// Columns reserved beside a matrix for a name such as `A^-1 =`, and the least width a
/// matrix is split to.
const MATRIX_LABEL_ROOM: usize = 8;
const MIN_MATRIX_WIDTH: usize = 12;
/// Significant digits a 64-bit float can honestly show.
const FLOAT_DIGITS: i32 = 15;

#[derive(Debug, Clone, Copy)]
pub struct Renderer {
    pub caps: Capabilities,
    pub precision: u32,
    pub notation: Notation,
    /// Write exact non-integers as fractions. Set per solution.
    fractions: bool,
    /// Columns available for output.
    pub width: usize,
    /// Step layout: the answer sits under its own heading.
    stacked: bool,
}

struct Symbols {
    minus: &'static str,
    times: &'static str,
    divide: &'static str,
    approx: &'static str,
    check: &'static str,
    rule: &'static str,
    pointer: &'static str,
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
                pointer: "›",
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
                pointer: ">",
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
            width: 100,
            stacked: false,
        }
    }

    pub fn with_width(mut self, width: usize) -> Self {
        self.width = width;
        self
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

    /// An expression with editor-style coloring (see `theme::paint_math`).
    fn math(&self, text: &str, bold: bool) -> String {
        crate::theme::paint_math(self.caps.color, text, bold)
    }

    fn sym(&self) -> Symbols {
        Symbols::for_caps(self.caps)
    }

    /// A horizontal rule under the left margin, no wider than the terminal.
    fn rule(&self) -> String {
        let len = RULE_WIDTH.min(self.width.saturating_sub(INDENT * 2));
        format!(
            "{}{}",
            self.indent(),
            self.paint(Role::Rule, &self.sym().rule.repeat(len))
        )
    }

    // ----- screens ---------------------------------------------------------

    pub fn banner(&self, settings: &Settings) -> String {
        let ind = self.indent();
        let mut out = String::new();
        out.push_str(&format!(
            "{ind}{}  {}\n",
            self.paint(Role::Accent, "CALC-NEXUS"),
            self.paint(Role::Muted, concat!("v", env!("CARGO_PKG_VERSION")))
        ));
        out.push_str(&self.rule());
        out.push('\n');
        out.push_str(&self.settings_block(settings, false));
        out.push_str("\n\n");
        let hint = |label: &str, text: &str| {
            let lines = wrap(text, self.width.saturating_sub(INDENT + 7));
            let mut out = String::new();
            for (i, line) in lines.iter().enumerate() {
                let head = if i == 0 {
                    format!("{label:<7}")
                } else {
                    " ".repeat(7)
                };
                out.push_str(&format!(
                    "{ind}{}{}\n",
                    self.paint(Role::Accent, &head),
                    self.paint(Role::Expression, line)
                ));
            }
            out
        };
        out.push_str(&hint(
            "Start",
            "type a problem and press Enter:  3x + 5 = 20",
        ));
        out.push_str(&hint("Try", Self::examples(settings.mode)));
        out.push_str(&hint(
            "Help",
            "/examples = problems to copy, /help = everything, Ctrl-Q or Ctrl-D quits",
        ));
        out
    }

    pub fn settings_block(&self, s: &Settings, full: bool) -> String {
        let ind = self.indent();
        let row = |label: &str, value: String, role: Role| {
            format!(
                "{ind}{}{}",
                self.paint(Role::Muted, &format!("{label:<11}")),
                self.paint(role, &value)
            )
        };
        let on_off = |b: bool| if b { "ON" } else { "OFF" }.to_string();
        let unit = if s.precision == 1 {
            "decimal place"
        } else {
            "decimal places"
        };
        let mut rows = vec![
            row("Mode", s.mode.to_string(), Role::Accent),
            row("Auto", on_off(s.auto), Role::Expression),
            row(
                "Precision",
                format!("{} {unit}", s.precision),
                Role::Expression,
            ),
            row("Angle", s.angle.name().to_string(), Role::Expression),
        ];
        if full {
            rows.push(row(
                "Format",
                s.notation.name().to_string(),
                Role::Expression,
            ));
            rows.push(row("Steps", on_off(s.steps), Role::Expression));
            rows.push(row(
                "Color",
                format!("{:?}", s.color).to_lowercase(),
                Role::Expression,
            ));
            rows.push(row(
                "Unicode",
                format!("{:?}", s.unicode).to_lowercase(),
                Role::Expression,
            ));
        }
        rows.join("\n")
    }

    /// Help for a topic (`None` is the overview), or the list of topics on a miss.
    pub fn help(&self, topic: Option<&str>) -> Result<String, String> {
        let ind = self.indent();
        let heading = |t: &str| format!("{ind}{}", self.paint(Role::Accent, t));
        let row = |left: &str, right: &str| {
            format!(
                "{ind}  {}{}",
                self.paint(Role::Expression, &format!("{left:<24}")),
                self.paint(Role::Muted, right)
            )
        };
        let text = |t: &str| format!("{ind}{}", self.paint(Role::Muted, t));
        let blank = String::new();
        let lines: Vec<String> = match topic.map(str::to_ascii_lowercase).as_deref() {
            None | Some("") | Some("commands") => vec![
                heading("CALC-NEXUS HELP"),
                text("Type an expression and press Enter. Commands start with /. Tab completes."),
                blank.clone(),
                heading("Start here"),
                row("/examples", "copy-and-paste problems for every topic"),
                row(
                    "/ref",
                    "what symbols, constants and formulas mean, and how to type them",
                ),
                row(
                    "/examples physics",
                    "or chemistry, algebra, calculus, matrices, units...",
                ),
                row(
                    "let m = 5 kg",
                    "remember a value, then use m in later lines",
                ),
                blank.clone(),
                heading("Shortcuts"),
                row("ans", "the previous answer: ans * 2"),
                row(
                    "10 mod 3   10 % 3",
                    "remainder (also mod(a, b), gcd, lcm, ncr, npr)",
                ),
                row(
                    "0xFF  0b101  1_000",
                    "hex, binary and grouped numbers; ** means ^",
                ),
                row(
                    "Up  Down  Tab",
                    "history, and completion of commands and names",
                ),
                blank.clone(),
                heading("Modes"),
                row(
                    "/mode simple",
                    "everyday arithmetic, fractions, percentages, ratios",
                ),
                row(
                    "/mode scientific",
                    "roots, trigonometry, logarithms, constants, factorials",
                ),
                row(
                    "/mode solver",
                    "algebra, matrices, calculus, physics, units, statistics",
                ),
                blank.clone(),
                heading("Settings"),
                row("/settings", "show every setting"),
                row("/auto on|off", "shorthand such as 20% of 50 and 2x"),
                row("/precision 0-50", "decimal places for approximations"),
                row(
                    "/angle deg|rad",
                    "angle unit for sin, cos, tan and inverses",
                ),
                row(
                    "/format std|sci",
                    "write approximations normally or as 1.5e3",
                ),
                row("/steps on|off", "show or hide the line-by-line working"),
                row("/color auto|on|off", "color output"),
                blank.clone(),
                heading("Session"),
                row("/history [n|clear]", "list calculations; n re-runs entry n"),
                row(
                    "/vars  /vars clear",
                    "stored names (let) and matrices; forget them all",
                ),
                row("/units  /formulas", "supported units and formulas"),
                row("/clear  /exit", "clear the screen; leave"),
                blank.clone(),
                heading("More help"),
                text(
                    "/help modes   simple   scientific   solver   units   auto   settings   history   limits   (and /examples <topic>)",
                ),
            ],
            Some("modes") => vec![
                heading("Modes"),
                text("Each mode includes the one before it. Switch with /mode; it is remembered."),
                blank.clone(),
                row(
                    "Simple",
                    "+ - * / ^, parentheses, decimals, fractions, %, ratios, proportions",
                ),
                row(
                    "Scientific",
                    "adds sqrt, log, sin, pi, e, n!, scientific notation, exact special values",
                ),
                row(
                    "Solver",
                    "adds equations, algebra, matrices, calculus, physics, statistics, units",
                ),
                blank.clone(),
                text("Using something from a higher mode tells you which mode it needs."),
            ],
            Some("simple") => vec![
                heading("Simple mode"),
                row("125 * 48", "arithmetic with the usual order of operations"),
                row("(125 + 75) / 4", "parentheses nest as deeply as you like"),
                row("3/4 + 2/5", "fractions stay exact: 23/20, then = 1.15"),
                row("15% of 850", "percentage of a number (Auto)"),
                row("15% * 850", "the same, written explicitly"),
                row(
                    "200 + 10%",
                    "adds 10% of 200 = 220 (Auto); with Auto off it is 200.1",
                ),
                row("12:8", "ratio in lowest terms: 3 : 2"),
                row("3:4 = x:20", "proportion: x = 15"),
                row("2^10   (-3)^2", "whole-number powers"),
                row("17 mod 5   17 % 5", "remainder: 2"),
                row(
                    "gcd(12, 18)  lcm(4, 6)",
                    "greatest common divisor, least common multiple",
                ),
                row(
                    "abs  round  floor  ceil",
                    "abs(-3)  round(2.567, 2)  floor(2.7)  min  max",
                ),
                row("ans * 2", "reuse the previous answer"),
                row("0xFF  0b101  1_000", "hex, binary, grouped digits"),
            ],
            Some("scientific") => vec![
                heading("Scientific mode"),
                row(
                    "sqrt(144) + 2 * pi",
                    "exact 12 + 2π first, then the approximation",
                ),
                row(
                    "sin(30)  cos(60)  tan(45)",
                    "exact for special angles (see /angle)",
                ),
                row(
                    "(3+4i)(1-2i)  sqrt(-4)  abs(3+4i)",
                    "complex numbers: exact a + bi, conj re im arg",
                ),
                row(
                    "asin  acos  atan  sinh  cosh  tanh",
                    "inverse and hyperbolic functions",
                ),
                row(
                    "log(100)  log(8, 2)  ln(e)  log2",
                    "base 10, any base, natural",
                ),
                row(
                    "cbrt(27)  root(32, 5)  abs  exp",
                    "roots and exponentials; 8^(1/3) also works",
                ),
                row("5!", "factorial of a whole number"),
                row("1.5e3 * 2", "scientific notation"),
                row(
                    "round(2.567, 1)  floor  ceil",
                    "rounding; min(a, b, ...) and max",
                ),
                text(
                    "Exact results are shown exactly; irrational ones are approximated in a labelled step.",
                ),
            ],
            Some("solver") => vec![
                heading("Solver mode"),
                row(
                    "2(x + 3) = 14",
                    "solve an equation (also x^2 - 5x + 6 = 0, cos(x) = x)",
                ),
                row(
                    "x + y = 3; x - y = 1",
                    "linear system; separate equations with ;",
                ),
                row(
                    "x^2 - 5x + 6 > 0",
                    "inequality: answer as x < 2 or x > 3 and as intervals",
                ),
                row("expand((x+1)^3)  simplify  factor", "algebra"),
                row(
                    "det  inv  transpose  rref  rank  eigenvalues",
                    "matrices such as [[1,2],[3,4]]; store with A = [[...]]",
                ),
                row(
                    "dot  cross  mag  angle  proj  unit",
                    "vectors such as [1, 2, 3]",
                ),
                row(
                    "diff(f, x)  integrate(f, x, a, b)",
                    "calculus; limit(f, x, 0), limit(f, x, oo)",
                ),
                row(
                    "mean  median  mode  var  stdev",
                    "statistics: mean(2, 4, 4, 5)",
                ),
                row(
                    "newton2(m = 5 kg, a = 2 m/s^2)",
                    "formulas: leave out the unknown (see /formulas)",
                ),
                row(
                    "circle_area(r = 3 m)",
                    "geometry formulas work the same way",
                ),
                row("solve(eq, x)", "name the unknown when there are several"),
            ],
            Some("units") => vec![
                heading("Units (Solver mode)"),
                row(
                    "5 km to m",
                    "convert (Auto); convert(5 km, m) works with Auto off",
                ),
                row("5 km + 300 m", "units are converted exactly when added"),
                row(
                    "10 N / 5 kg",
                    "results are simplified to m/s^2, N, J, W ...",
                ),
                row("100 degC to degF", "temperature scales convert directly"),
                row(
                    "/unit furlong = 201.168 m",
                    "define your own unit (saved); /unit remove furlong",
                ),
                row("dim(5 km / 2 h)", "dimensional analysis: velocity, L T^-1"),
                row(
                    "5 m + 3 s",
                    "incompatible dimensions are rejected with an explanation",
                ),
                text("/units lists every supported unit."),
            ],
            Some("auto") => vec![
                heading("Auto"),
                text(
                    "A short, fixed list of conveniences. It changes how input is read, never how it is calculated.",
                ),
                blank.clone(),
                row("20% of 50", "x% of y"),
                row("200 + 10%", "percentage of the first number"),
                row("2x + 3x   2(3 + 4)", "implicit multiplication"),
                row("5 km to m   5 km in m", "unit conversion"),
                row(
                    "x + 1 (in Solver)",
                    "an expression with unknowns is simplified",
                ),
                row("sqrt(4) (in Simple)", "suggests the mode you need"),
                blank.clone(),
                text(
                    "With Auto off, write explicit forms: 15% * 850, 2*x, convert(5 km, m), simplify(...).",
                ),
            ],
            Some("settings") => vec![
                heading("Settings"),
                text("Changes are saved to config.toml and restored at the next start."),
                row("/settings", "show everything"),
                row(
                    "--mode  --auto  --precision",
                    "one-run command-line overrides (not saved)",
                ),
                row(
                    "--ascii  --no-color",
                    "plain terminals; NO_COLOR is respected",
                ),
                row(
                    "--config PATH",
                    "use another config file (or set CALC_NEXUS_CONFIG)",
                ),
                blank.clone(),
                text("Calculus always uses radians; the angle setting applies to everything else."),
            ],
            Some("history") => vec![
                heading("History"),
                row(
                    "Up / Down",
                    "step through earlier lines; the grey hint completes with Right",
                ),
                row("/history", "numbered list with each answer"),
                row("/history 3", "re-run entry 3 (with the current settings)"),
                row("/history clear", "forget this session's list"),
                text(
                    "Inputs are kept between sessions beside config.toml; results are not stored.",
                ),
            ],
            Some("limits") => vec![
                heading("Limitations"),
                text("Approximations are 64-bit floats (about 15 digits). No complex numbers."),
                text(
                    "Equations: one unknown, rational coefficients. Factoring finds common factors and rational roots.",
                ),
                text("Matrices: exact numeric entries; no eigenvalues. Systems must be linear."),
                text(
                    "Integration uses a fixed set of rules, else a labelled numerical method; improper integrals are not supported.",
                ),
                text("Units and formulas come from fixed lists."),
            ],
            Some(other) => {
                return Err(format!(
                    "no help topic `{other}`; try /help, or /help modes|simple|scientific|solver|units|auto|settings|history|limits"
                ));
            }
        };
        Ok(lines.join("\n"))
    }

    pub fn modes_list(&self, current: Mode) -> String {
        let ind = self.indent();
        Mode::ALL
            .iter()
            .map(|m| {
                let active = *m == current;
                let marker = if active { self.sym().pointer } else { " " };
                let name = format!("{:<12}", m.name());
                format!(
                    "{ind}{} {}{}",
                    self.paint(Role::Accent, marker),
                    self.paint(
                        if active {
                            Role::Accent
                        } else {
                            Role::Expression
                        },
                        &name
                    ),
                    self.paint(Role::Muted, m.description())
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A short supporting message, such as feedback after changing a setting.
    pub fn notice(&self, text: &str) -> String {
        wrap(text, self.width.saturating_sub(INDENT))
            .iter()
            .map(|l| format!("{}{}", self.indent(), self.paint(Role::Muted, l)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Example inputs for the active mode, offered after a syntax error.
    pub fn examples(mode: Mode) -> &'static str {
        match mode {
            Mode::Simple => "125 * 48    15% of 850    (125 + 75) / 4    3/4 + 2/5",
            Mode::Scientific => "sqrt(144) + 2 * pi    sin(30)    log(100)    5!",
            Mode::Solver => "2x + 3 = 11    x^2 - 5x + 6 = 0    det([[1,2],[3,4]])    diff(x^2, x)",
        }
    }

    pub fn list(&self, title: &str, rows: &[(String, String)]) -> String {
        let ind = self.indent();
        let width = rows
            .iter()
            .map(|(a, _)| a.chars().count())
            .max()
            .unwrap_or(0)
            .max(4);
        let mut lines = vec![format!("{ind}{}", self.paint(Role::Accent, title))];
        let longest_note = rows
            .iter()
            .map(|(_, b)| b.chars().count())
            .max()
            .unwrap_or(0);
        // Side by side when it fits; otherwise the note goes under its line.
        let side_by_side = INDENT + 2 + width + 2 + longest_note <= self.width;
        for (a, b) in rows {
            if side_by_side {
                lines.push(format!(
                    "{ind}  {}  {}",
                    self.paint(Role::Expression, &format!("{a:<width$}")),
                    self.paint(Role::Muted, b)
                ));
            } else {
                lines.push(format!("{ind}  {}", self.paint(Role::Expression, a)));
                for line in wrap(b, self.width.saturating_sub(INDENT + 4)) {
                    lines.push(format!("{ind}    {}", self.paint(Role::Muted, &line)));
                }
            }
        }
        lines.join("\n")
    }

    /// `/examples`: the list of topics.
    pub fn examples_overview(&self) -> String {
        let ind = self.indent();
        let rows: Vec<(String, String)> = crate::examples::TOPICS
            .iter()
            .map(|t| (format!("/examples {}", t.name), t.title.to_string()))
            .collect();
        let mut out = self.list("Examples: pick a topic, then copy any line", &rows);
        out.push_str(&format!(
            "\n\n{ind}{}",
            self.paint(
                Role::Muted,
                "Type a problem the way you would write it and press Enter. Nothing needs special syntax: 3x + 5 = 20, sin 30, 5 km to m."
            )
        ));
        out
    }

    /// `/examples <topic>`: lines to copy, each with a note.
    pub fn examples_page(&self, topic: &crate::examples::Topic) -> String {
        let ind = self.indent();
        let rows: Vec<(String, String)> = topic
            .items
            .iter()
            .map(|e| (e.input.to_string(), e.note.to_string()))
            .collect();
        let mut out = self.list(topic.title, &rows);
        out.push_str(&format!(
            "\n\n{ind}{}",
            self.notice(topic.intro).trim_start()
        ));
        out
    }

    pub fn error_line(&self, text: &str) -> String {
        let ind = self.indent();
        let wrapped = wrap(text, self.width.saturating_sub(INDENT + 7));
        let mut out = Vec::new();
        for (i, line) in wrapped.iter().enumerate() {
            let head = if i == 0 {
                self.paint(Role::Error, "error: ")
            } else {
                "       ".to_string()
            };
            out.push(format!("{ind}{head}{line}"));
        }
        out.join("\n")
    }

    /// Renders a calculation failure, with a caret for syntax errors.
    pub fn calc_error(&self, input: &str, error: &CalcError, suggestion: Option<Mode>) -> String {
        self.calc_error_with(input, error, suggestion, None)
    }

    /// Like [`Renderer::calc_error`], with example inputs offered after a syntax error.
    pub fn calc_error_with(
        &self,
        input: &str,
        error: &CalcError,
        suggestion: Option<Mode>,
        examples: Option<&str>,
    ) -> String {
        let ind = self.indent();
        let mut out = self.error_line(&error.to_string());
        if let CalcError::Parse(p) = error {
            let col = input[..p.offset.min(input.len())].chars().count();
            out.push_str(&format!(
                "\n{ind}  {}\n{ind}  {}{}",
                self.paint(Role::Expression, input.trim_end()),
                " ".repeat(col),
                self.paint(Role::Error, "^")
            ));
            if let Some(examples) = examples {
                out.push_str(&format!(
                    "\n{ind}{}",
                    self.paint(Role::Muted, &format!("Try: {examples}   (/help for more)"))
                ));
            }
        }
        if let Some(mode) = suggestion {
            out.push_str(&format!(
                "\n{ind}{}",
                self.paint(
                    Role::Muted,
                    &format!(
                        "Auto: this needs {mode} mode. Switch with /mode {}",
                        mode.name().to_lowercase()
                    )
                )
            ));
        }
        out
    }

    // ----- framing -----------------------------------------------------------

    /// Sets one reply apart with a bar down the left edge and a labelled top and bottom
    /// line, so the replies stay separate as the screen fills up.
    pub fn frame(&self, label: &str, body: &str, error: bool) -> String {
        let unicode = self.caps.unicode;
        let role = if error { Role::Error } else { Role::Rule };
        let (top, bar, bottom, dash) = if unicode {
            ("╭─", "│", "╰", "─")
        } else {
            ("+-", "|", "+", "-")
        };
        let total = self.width.clamp(20, 100);
        let label_text = format!(" {label} ");
        let fill = total.saturating_sub(top.chars().count() + label_text.chars().count());
        let label_role = if error { Role::Error } else { Role::Accent };
        let mut out = vec![format!(
            "{}{}{}",
            self.paint(role, top),
            self.paint(label_role, &label_text),
            self.paint(role, &dash.repeat(fill))
        )];
        for line in body.lines() {
            out.push(if line.trim().is_empty() {
                self.paint(role, bar)
            } else {
                format!("{}{line}", self.paint(role, bar))
            });
        }
        out.push(format!(
            "{}{}",
            self.paint(role, bottom),
            self.paint(role, &dash.repeat(total.saturating_sub(1)))
        ));
        out.join("\n")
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
        let this = Self {
            stacked: s.layout == Layout::Steps,
            ..*self
        };
        let sym = this.sym();
        let mut lines = match s.layout {
            Layout::Compact => this.compact_working(s, show_steps),
            Layout::Steps => this.step_working(s, show_steps),
        };
        lines.push(String::new());
        if this.stacked {
            lines.push(this.rule());
        }
        lines.extend(this.answer_lines(&s.answer, &sym));
        lines.extend(this.verification_lines(&s.verification, &sym, &s.evidence));
        let mut notes: Vec<String> = s.notices.iter().map(|n| this.fancy(n)).collect();
        if this.uses_floats(s) {
            notes.push(
                "Approximations use 64-bit floating point (about 15 significant digits).".into(),
            );
        }
        if !notes.is_empty() {
            lines.push(String::new());
            for note in notes {
                for line in wrap(&note, this.width.saturating_sub(INDENT)) {
                    lines.push(format!(
                        "{}{}",
                        " ".repeat(INDENT),
                        this.paint(Role::Muted, &line)
                    ));
                }
            }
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
            .or_else(|| joined.strip_prefix("ANSWER"))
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

    fn indent(&self) -> String {
        " ".repeat(INDENT)
    }

    fn compact_working(&self, s: &Solution, show_steps: bool) -> Vec<String> {
        let ind = self.indent();
        let first = self.item_lines(&s.input).join(" ");
        let mut rows: Vec<(String, Option<String>)> = vec![(format!("{ind}  {first}"), None)];
        if show_steps {
            let mut shown = first.clone();
            for Step { item, op } in &s.steps {
                let text = self.item_lines(item).join(" ");
                // A step that changes nothing visible (such as dropping parentheses that stay) is skipped.
                if text != shown {
                    rows.push((format!("{ind}= {text}"), Some(self.note(op))));
                    shown = text;
                }
            }
        }
        let cap = NOTE_COLUMN_CAP.min(self.width / 2);
        let column = rows
            .iter()
            .map(|(e, _)| e.chars().count())
            .filter(|w| *w <= cap)
            .max()
            .unwrap_or(0);
        let mut out = Vec::new();
        for (text, note) in &rows {
            let len = text.chars().count();
            out.push(self.math(text, false));
            let Some(note) = note else { continue };
            let note_len = note.chars().count();
            if len <= cap && column + 3 + note_len <= self.width {
                let last = out.last_mut().expect("just pushed");
                last.push_str(&" ".repeat(column - len + 3));
                last.push_str(&self.paint(Role::Muted, note));
            } else {
                // Too wide to sit beside the expression: put the note underneath.
                for line in wrap(note, self.width.saturating_sub(INDENT + 4)) {
                    out.push(format!("{ind}    {}", self.paint(Role::Muted, &line)));
                }
            }
        }
        out
    }

    /// A labelled block: `label` in the left column, `lines` beside it.
    fn block(
        &self,
        label: &str,
        label_role: Role,
        lines: &[String],
        body_role: Role,
    ) -> Vec<String> {
        let ind = self.indent();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let head = if i == 0 {
                format!("{label:<LABEL_WIDTH$}")
            } else {
                " ".repeat(LABEL_WIDTH)
            };
            let body = if body_role == Role::Expression {
                self.math(line, false)
            } else {
                self.paint(body_role, line)
            };
            out.push(format!("{ind}{}{body}", self.paint(label_role, &head)));
        }
        if lines.is_empty() {
            out.push(format!("{ind}{}", self.paint(label_role, label)));
        }
        out
    }

    fn step_working(&self, s: &Solution, show_steps: bool) -> Vec<String> {
        let ind = self.indent();
        let mut out = Vec::new();
        if let Some(title) = &s.title {
            out.push(format!(
                "{ind}{}",
                self.paint(Role::Accent, &self.fancy(title))
            ));
            out.push(String::new());
        }
        for line in self.item_lines(&s.input) {
            for part in break_math(&line, self.width.saturating_sub(INDENT * 2)) {
                out.push(format!("{ind}{}", self.math(&part, false)));
            }
        }
        if !show_steps {
            return out;
        }
        out.push(String::new());
        let body_width = self.width.saturating_sub(INDENT + LABEL_WIDTH);
        let mut n = 0;
        for (i, Step { item, op }) in s.steps.iter().enumerate() {
            let body = self.item_lines(item);
            if let Op::Section(title) = op {
                if title.chars().count() + 2 > LABEL_WIDTH {
                    out.push(format!("{ind}{}", self.paint(Role::Muted, title)));
                    out.extend(self.block("", Role::Muted, &body, Role::Expression));
                } else {
                    out.extend(self.block(title, Role::Muted, &body, Role::Expression));
                }
                continue;
            }
            n += 1;
            if i > 0 {
                out.push(String::new());
            }
            let note = wrap(&self.note(op), body_width);
            out.extend(self.block(&format!("Step {n}"), Role::Muted, &note, Role::Muted));
            out.extend(self.block("", Role::Muted, &body, Role::Expression));
        }
        out
    }

    /// The answer, set apart: inline after `Answer` in compact layouts, under
    /// an `ANSWER` heading in step layouts. `body` lines are already painted.
    fn answer_block(&self, body: Vec<String>) -> Vec<String> {
        let ind = self.indent();
        if self.stacked {
            let mut out = vec![format!("{ind}{}", self.paint(Role::Accent, "ANSWER"))];
            out.extend(body.into_iter().map(|l| format!("{ind}{l}")));
            out
        } else {
            let pad = " ".repeat(LABEL_WIDTH);
            body.into_iter()
                .enumerate()
                .map(|(i, l)| {
                    let head = if i == 0 {
                        self.paint(Role::Accent, &format!("{:<LABEL_WIDTH$}", "Answer"))
                    } else {
                        pad.clone()
                    };
                    format!("{ind}{head}{l}")
                })
                .collect()
        }
    }

    fn answer_lines(&self, answer: &Answer, sym: &Symbols) -> Vec<String> {
        let tag = |t: &str| self.paint(Role::Muted, t);
        let strong = |t: &str| self.math(t, true);
        let plain = |t: &str| self.math(t, false);
        match answer {
            Answer::Value(v) => {
                let unit = v
                    .unit
                    .as_ref()
                    .map(|u| format!(" {}", u.display(self.caps.unicode)))
                    .unwrap_or_default();
                match &v.scalar {
                    Scalar::Exact(r)
                        if !self.fractions
                            && !r.is_integer()
                            && r.numer().to_string().len() + r.denom().to_string().len() > 14 =>
                    {
                        // A long fraction (a converted unit, say) is unreadable: show the decimal.
                        let text = format!("{} {}{unit}", sym.approx, self.float(ratio_to_f64(r)));
                        self.answer_block(vec![format!(
                            "{}  {}",
                            strong(&text),
                            tag("(approximation)")
                        )])
                    }
                    Scalar::Exact(r) => {
                        let exact = self.exact_text(r);
                        let mut body = vec![strong(&format!("{}{unit}", self.localize(&exact)))];
                        if exact.contains('/') {
                            let approx = self.decimal_text(r);
                            let (sign, tail) = if is_terminating(r) && self.fits_precision(r) {
                                ("=", String::new())
                            } else {
                                (
                                    sym.approx,
                                    format!("  {}", tag(&format!("({} d.p.)", self.precision))),
                                )
                            };
                            body.push(format!(
                                "{}{tail}",
                                plain(&format!("{sign} {approx}{unit}"))
                            ));
                        }
                        self.answer_block(body)
                    }
                    Scalar::Approx(f) => {
                        let text = format!("{} {}{unit}", sym.approx, self.float(*f));
                        self.answer_block(vec![format!(
                            "{}  {}",
                            strong(&text),
                            tag("(approximation)")
                        )])
                    }
                }
            }
            Answer::Symbolic { exact, approx } => self.answer_block(vec![
                format!(
                    "{}  {}",
                    strong(&self.expr(match exact {
                        Expr::Group(inner) => inner,
                        other => other,
                    })),
                    tag("(exact)")
                ),
                format!(
                    "{}  {}",
                    plain(&format!("{} {}", sym.approx, self.float(*approx))),
                    tag("(approximation)")
                ),
            ]),
            Answer::Ratio(a, b) => self.answer_block(vec![strong(&format!("{a} : {b}"))]),
            Answer::Items(items) => {
                let mut body: Vec<String> = Vec::new();
                for item in items {
                    let approx = matches!(item, Item::Approx { .. });
                    for (i, line) in self.item_lines(item).into_iter().enumerate() {
                        let mut text = strong(&line);
                        if approx && i == 0 {
                            text.push_str(&format!("  {}", tag("(approximation)")));
                        }
                        body.push(text);
                    }
                }
                self.answer_block(body)
            }
        }
    }

    /// Exact value as an integer, a decimal that fits the precision, or `a/b`.
    fn exact_text(&self, answer: &BigRational) -> String {
        if let Some(sci) = scientific_form(answer) {
            sci
        } else if answer.is_integer()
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

    fn verification_lines(
        &self,
        v: &Verification,
        sym: &Symbols,
        evidence: &[String],
    ) -> Vec<String> {
        let (status, role, detail) = match v {
            Verification::Verified(d) => (format!("{} verified", sym.check), Role::Accent, d),
            Verification::ApproximatelyChecked(d) => (
                format!("{} approximately checked", sym.approx),
                Role::Muted,
                d,
            ),
            Verification::Unverified(d) => {
                ("not independently verified".to_string(), Role::Muted, d)
            }
            Verification::Failed(d) => ("CHECK FAILED".to_string(), Role::Error, d),
        };
        let ind = self.indent();
        let label_width = if self.stacked { 0 } else { LABEL_WIDTH };
        let full = format!("{status} - {detail}");
        let wrapped = wrap(&full, self.width.saturating_sub(INDENT + label_width));
        let mut out = Vec::new();
        if self.stacked {
            out.push(String::new());
            out.push(format!("{ind}{}", self.paint(Role::Muted, "Verification")));
        }
        for (i, line) in wrapped.iter().enumerate() {
            let head = if self.stacked {
                String::new()
            } else if i == 0 {
                self.paint(Role::Muted, &format!("{:<LABEL_WIDTH$}", "Check"))
            } else {
                " ".repeat(LABEL_WIDTH)
            };
            let body = if i == 0 {
                let (lead, rest) = line.split_at(status.len().min(line.len()));
                format!(
                    "{}{}",
                    self.paint(role, lead),
                    self.paint(Role::Muted, rest)
                )
            } else {
                self.paint(Role::Muted, line)
            };
            out.push(format!("{ind}{head}{body}"));
        }
        if self.stacked {
            for line in evidence {
                let text = self.fancy(line).replace("[ok]", sym.check);
                out.push(format!("{ind}{}", self.math(&text, false)));
            }
        }
        out
    }

    // ----- numbers and notes -------------------------------------------------

    /// Replaces ASCII `-` signs in a number string with the theme's minus.
    fn localize(&self, text: &str) -> String {
        text.replace('-', self.sym().minus)
    }

    /// Converts the ASCII operators used in engine-written text to the theme's symbols.
    fn fancy(&self, text: &str) -> String {
        if !self.caps.unicode {
            return text
                .replace("+/-", "+-")
                .replace('∫', "int ")
                .replace('π', "pi")
                .replace('≤', "<=")
                .replace('≥', ">=")
                .replace('∞', "inf")
                .replace('∪', "U")
                .replace('∅', "empty set")
                .replace('−', "-");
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
        let text = if let Some(sci) = scientific_form(r) {
            sci
        } else if self.fractions && !r.is_integer() {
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
        // Room for the margin, the step label column, a label such as `A^-1 =`, and brackets.
        let budget = self
            .width
            .saturating_sub(INDENT + LABEL_WIDTH + MATRIX_LABEL_ROOM + 4)
            .max(MIN_MATRIX_WIDTH);
        let whole: usize = widths.iter().sum::<usize>() + 2 * cols.saturating_sub(1);
        if whole <= budget {
            return Self::bracketed(&cells, &widths, 0..cols, self.caps.unicode);
        }
        // Too wide for the terminal: show it in blocks of columns, one block under the next.
        let mut lines = Vec::new();
        let mut start = 0;
        while start < cols {
            let mut end = start + 1;
            let mut used = widths[start];
            while end < cols && used + 2 + widths[end] <= budget {
                used += 2 + widths[end];
                end += 1;
            }
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(if end - start == 1 {
                format!("Column {}", start + 1)
            } else {
                format!("Columns {}-{}", start + 1, end)
            });
            lines.extend(Self::bracketed(
                &cells,
                &widths,
                start..end,
                self.caps.unicode,
            ));
            start = end;
        }
        lines
    }

    fn bracketed(
        cells: &[Vec<String>],
        widths: &[usize],
        columns: std::ops::Range<usize>,
        unicode: bool,
    ) -> Vec<String> {
        let n = cells.len();
        cells
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let body = columns
                    .clone()
                    .map(|c| format!("{:>w$}", row[c], w = widths[c]))
                    .collect::<Vec<_>>()
                    .join("  ");
                let (open, close) = if !unicode || n == 1 {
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
            Expr::Ineq(a, rel, b) => format!(
                "{} {} {}",
                self.fmt(a, PLAIN),
                match (rel, self.caps.unicode) {
                    (Rel::Le, true) => "≤",
                    (Rel::Ge, true) => "≥",
                    (rel, _) => rel.symbol(),
                },
                self.fmt(b, PLAIN)
            ),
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
                    let mut left = left;
                    left.push_str(&self.fmt(rhs, PLAIN));
                    return left;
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
                // Append to the left text in place: building a long left-leaning sum then
                // costs time proportional to its length rather than its length squared.
                let mut out = self.fmt(lhs, left);
                out.push_str(&text);
                out.push_str(&right_text);
                out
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
    // `3.14i`: an approximate imaginary part is written like an exact one.
    if matches!(lhs, Expr::Approx(_)) && matches!(rhs, Expr::Ident(n) if n == "i") {
        return true;
    }
    let rhs_ok = match rhs {
        Expr::Ident(n) => single(n),
        // `2sin(x)` and `3√2` read well; `3root(27, 3)` and `2log10(x)` run together.
        Expr::Call { name, .. } => name == "sqrt" || name.chars().count() <= 3,
        Expr::Group(_) => true,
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

/// Breaks a long expression after the commas of its argument lists, preferring the end of a
/// matrix row (`], `), and indents the continuation lines. Nothing inside a number or name
/// is split, and a line with no comma is left whole.
fn break_math(text: &str, width: usize) -> Vec<String> {
    const CONTINUATION: &str = "  ";
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return vec![text.to_string()];
    }
    // (position after the comma and space, ends a row)
    let breaks: Vec<(usize, bool)> = (0..chars.len().saturating_sub(1))
        .filter(|&i| chars[i] == ',' && chars[i + 1] == ' ')
        .map(|i| (i + 2, i > 0 && chars[i - 1] == ']'))
        .collect();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut room = width;
    while chars.len() - start > room {
        let limit = start + room;
        let window: Vec<&(usize, bool)> = breaks
            .iter()
            .filter(|(at, _)| *at > start && *at <= limit)
            .collect();
        let half = start + room / 2;
        let pick = window
            .iter()
            .rev()
            .find(|(at, row)| *row && *at >= half)
            .or_else(|| window.last())
            .map(|(at, _)| *at);
        let Some(at) = pick else {
            // No comma fits: take the next one that does appear, or give up and keep it whole.
            match breaks.iter().find(|(at, _)| *at > limit) {
                Some((at, _)) => {
                    let line: String = chars[start..*at].iter().collect();
                    lines.push(format!(
                        "{}{}",
                        if lines.is_empty() { "" } else { CONTINUATION },
                        line.trim_end()
                    ));
                    start = *at;
                    room = width.saturating_sub(CONTINUATION.len());
                    continue;
                }
                None => break,
            }
        };
        let line: String = chars[start..at].iter().collect();
        lines.push(format!(
            "{}{}",
            if lines.is_empty() { "" } else { CONTINUATION },
            line.trim_end()
        ));
        start = at;
        room = width.saturating_sub(CONTINUATION.len());
    }
    let rest: String = chars[start..].iter().collect();
    lines.push(format!(
        "{}{}",
        if lines.is_empty() { "" } else { CONTINUATION },
        rest
    ));
    lines
}

/// Breaks `text` into lines of at most `width` characters at spaces.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(20);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let extra = usize::from(!line.is_empty());
            if !line.is_empty() && line.chars().count() + extra + word.chars().count() > width {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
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
    if notation == Notation::Standard && (-4..FLOAT_DIGITS).contains(&magnitude) && !rounds_to_zero
    {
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
/// `1.2044e24` or `1e-10`: only for values that are mostly zeros, which are hard to read in full.
fn scientific_form(r: &BigRational) -> Option<String> {
    let negative = r.is_negative();
    let (digits, exponent) = if r.is_integer() {
        let digits = r.numer().magnitude().to_string();
        let exponent = digits.len() as i64 - 1;
        (digits, exponent)
    } else {
        // A terminating decimal such as 0.000000005: k places make it a whole number.
        let mut scaled = r.numer().magnitude().clone();
        let denom = r.denom().magnitude().clone();
        let mut k = 0usize;
        while &scaled % &denom != num_bigint::BigUint::default() {
            scaled *= 10u32;
            k += 1;
            if k > 80 {
                return None;
            }
        }
        let digits = (&scaled / &denom).to_string();
        let exponent = digits.len() as i64 - 1 - k as i64;
        // Only very small values read better in scientific form: 1.9990234375 stays as it is.
        if k < 7 || digits.len() > 15 || exponent >= -4 {
            return None;
        }
        (digits, exponent)
    };
    let trimmed = digits.trim_end_matches('0');
    if r.is_integer() && (digits.len() < 16 || (digits.len() - trimmed.len()) * 2 < digits.len()) {
        return None;
    }
    let mantissa = match trimmed.split_at(1) {
        (first, "") => first.to_string(),
        (first, rest) => format!("{first}.{rest}"),
    };
    Some(format!(
        "{}{mantissa}e{exponent}",
        if negative { "-" } else { "" }
    ))
}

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
        assert!(lines[1].trim_start().starts_with("= 2 + 12"));
        assert!(lines[1].contains("3 * 4 = 12"));
        assert!(lines[2].trim_start().starts_with("= 14"));
        assert!(text.contains("Answer   14"));
        assert!(text.contains("OK verified"));
    }

    #[test]
    fn non_terminating_fractions_show_exact_and_approximate() {
        let text = render("1/3");
        assert!(text.contains("Answer   1/3"));
        assert!(text.contains("~= 0.3333333333  (10 d.p.)"));
    }

    #[test]
    fn fraction_input_stays_fractional_and_decimal_input_stays_decimal() {
        let text = render("3/4 + 2/5");
        assert!(text.contains("  3/4 + 2/5"));
        assert!(text.contains("= 23/20"));
        assert!(text.contains("Answer   23/20"));
        assert!(text.contains("= 1.15"));
        assert!(render("0.5 + 0.25").contains("Answer   0.75"));
        assert!(render("200 + 10%").contains("Answer   220"));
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
            text.contains("(1/3)^2") && text.contains("Answer   1/9"),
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
        assert!(text.contains("Answer   14"));
    }

    #[test]
    fn parse_errors_point_at_the_problem() {
        let input = "2 + * 3";
        let err = solve(input, Context::new(Mode::Simple, true)).unwrap_err();
        let text = plain().calc_error(input, &err, None);
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].trim_start().starts_with("error:"));
        assert_eq!(lines[2].find('^'), Some(4 + 4));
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
