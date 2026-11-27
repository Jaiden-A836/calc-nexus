//! Interactive session state shared by the REPL and one-shot use.

use std::path::PathBuf;

use crate::auto::{explain_when_off, suggest_mode};
use crate::command::{Command, HistoryArg, UnitArg, parse_command};
use crate::config::Settings;
use crate::definitions::{self, Definitions, UnitEntry};
use crate::engine::{Context, Variables, formulas, solve, solve_full};
use crate::error::CalcError;
use crate::render::Renderer;
use crate::solution::Solution;
use crate::terminal::Capabilities;
use crate::units::{self, dim_name};

/// Most calculations kept in the in-memory history.
const HISTORY_LIMIT: usize = 1000;

/// Result of handling one line of input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Output(String),
    Error(String),
    Clear,
    Quit,
}

pub struct Session {
    settings: Settings,
    /// What is written to the config file: the saved settings plus changes made in this
    /// session, without one-run command-line overrides such as `--ascii`.
    stored: Settings,
    config_path: Option<PathBuf>,
    definitions_path: Option<PathBuf>,
    caps: Capabilities,
    history: Vec<String>,
    /// What `ans` stands for.
    last: Option<String>,
    /// Names made with `let`, and the text each stands for.
    lets: std::collections::BTreeMap<String, String>,
    vars: Variables,
}

impl Session {
    /// `config_path` of `None` disables persistence of setting changes.
    pub fn new(settings: Settings, config_path: Option<PathBuf>, caps: Capabilities) -> Self {
        Self {
            stored: settings.clone(),
            settings,
            config_path,
            definitions_path: None,
            caps,
            history: Vec::new(),
            last: None,
            lets: std::collections::BTreeMap::new(),
            vars: Variables::new(),
        }
    }

    /// Sets the settings that are saved to the config file, when they differ from the
    /// active ones because of command-line overrides.
    pub fn with_stored(mut self, stored: Settings) -> Self {
        self.stored = stored;
        self
    }

    /// Where `/unit` saves the user's units and formulas (`None` keeps them for this run only).
    pub fn with_definitions(mut self, path: Option<PathBuf>) -> Self {
        self.definitions_path = path;
        self
    }

    /// Applies a setting change to the active and the saved settings.
    fn update(&mut self, change: impl Fn(&mut Settings)) {
        change(&mut self.settings);
        change(&mut self.stored);
    }

    /// Seeds the calculation history (for example from the previous session).
    pub fn with_history(mut self, mut entries: Vec<String>) -> Self {
        let excess = entries.len().saturating_sub(HISTORY_LIMIT);
        entries.drain(..excess);
        self.history = entries;
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn capabilities(&self) -> Capabilities {
        self.caps
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    pub fn renderer(&self) -> Renderer {
        Renderer::new(self.caps, self.settings.precision)
            .with_notation(self.settings.notation)
            .with_width(crate::terminal::width())
    }

    /// The text of the input prompt: the mode, plus whatever differs from the usual
    /// (Auto off, radians, a non-default precision).
    pub fn prompt(&self) -> String {
        let s = &self.settings;
        let mut parts = vec![s.mode.name().to_lowercase()];
        if !s.auto {
            parts.push("auto off".into());
        }
        if s.mode >= crate::mode::Mode::Scientific {
            parts.push(
                if s.angle == crate::config::Angle::Radians {
                    "rad"
                } else {
                    "deg"
                }
                .into(),
            );
        }
        if s.precision != Settings::default().precision {
            parts.push(format!("{} dp", s.precision));
        }
        format!("calc [{}]> ", parts.join(", "))
    }

    pub fn banner(&self) -> String {
        self.renderer().banner(&self.settings)
    }

    pub fn handle(&mut self, line: &str) -> Reply {
        let line = line.trim();
        if line.is_empty() {
            return Reply::Output(String::new());
        }
        if line.starts_with('/') {
            return match parse_command(line) {
                Ok(command) => self.run_command(command),
                Err(message) => Reply::Error(self.renderer().error_line(&message)),
            };
        }
        let reply = self.calculate(line);
        if matches!(reply, Reply::Output(_))
            && self.history.last().map(String::as_str) != Some(line)
        {
            self.history.push(line.to_string());
            if self.history.len() > HISTORY_LIMIT {
                self.history.remove(0);
            }
        }
        reply
    }

    fn context(&self) -> Context<'_> {
        Context {
            mode: self.settings.mode,
            auto: self.settings.auto,
            angle: self.settings.angle,
            vars: &self.vars,
        }
    }

    /// Solves `line` with the current settings.
    pub fn solve(&self, line: &str) -> Result<Solution, CalcError> {
        solve(line, self.context())
    }

    fn calculate(&mut self, line: &str) -> Reply {
        let r = self.renderer();
        if let Some(rest) = line
            .strip_prefix("let ")
            .or_else(|| line.strip_prefix("Let "))
        {
            return self.define(rest);
        }
        if line.eq_ignore_ascii_case("let") {
            return self.define("");
        }
        let line = &line.replace('∞', "inf");
        let bare = bare_solve(line);
        let rewritten = natural(bare.as_deref().unwrap_or_else(|| strip_lead_in(line)));
        let line = rewritten.as_str();
        let with_names;
        let line = if self.lets.is_empty() {
            line
        } else {
            with_names = substitute_names(line, &self.lets);
            with_names.as_str()
        };
        let taken = |name: &str| self.lets.contains_key(name) || self.vars.contains_key(name);
        let expanded = match crate::shortcuts::expand(line, &taken) {
            Ok(text) => text,
            Err(message) => return Reply::Error(r.error_line(&message)),
        };
        // In an equation `tau` and `phi` are far more likely unknowns (torque, an angle) than
        // the constants, so only the long physical names are written out there.
        let is_equation = expanded.contains(['=', '<', '>', ';']);
        let kept = |name: &str| {
            taken(name)
                || (is_equation
                    && crate::shortcuts::find_constant(name).is_some_and(|c| c.group == "math"))
        };
        let with_constants = substitute_with(&expanded, &crate::shortcuts::constants(&kept), false);
        let line = with_constants.as_str();
        let substituted;
        let line = match &self.last {
            Some(last) if mentions_ans(line) => {
                substituted = substitute_ans(line, last);
                substituted.as_str()
            }
            None if mentions_ans(line) => {
                return Reply::Error(r.error_line(
                    "`ans` is the previous answer, and there is none yet. Calculate something first.",
                ));
            }
            _ => line,
        };
        // A bug in an engine must cost one calculation, not the whole session.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            solve_full(line, self.context())
        }))
        .unwrap_or_else(|_| {
            Err(CalcError::Eval(crate::error::EvalError::Invalid(
                "internal error while calculating this input (the session is unaffected)".into(),
            )))
        });
        match result {
            Ok(outcome) => {
                if let Some((name, value)) = outcome.assignment {
                    self.vars.insert(name, value);
                } else if let Some(last) = last_result(line, &outcome.solution) {
                    self.last = Some(last);
                }
                Reply::Output(r.solution(&outcome.solution, self.settings.steps))
            }
            Err(error) => {
                let suggestion = self.settings.auto.then(|| suggest_mode(&error)).flatten();
                let examples = Renderer::examples(self.settings.mode);
                let mut text = r.calc_error_with(line, &error, suggestion, Some(examples));
                if !self.settings.auto
                    && let Some(hint) = explain_when_off(line, &error)
                {
                    text.push('\n');
                    text.push_str(&r.notice(&hint));
                }
                Reply::Error(text)
            }
        }
    }

    fn run_command(&mut self, command: Command) -> Reply {
        let r = self.renderer();
        let show = |s: &Settings| Reply::Output(r.settings_block(s, false));
        match command {
            Command::Quit => Reply::Quit,
            Command::Clear => Reply::Clear,
            Command::Help(topic) => match r.help(topic.as_deref()) {
                Ok(text) => Reply::Output(text),
                Err(message) => Reply::Error(r.error_line(&message)),
            },
            Command::Settings => Reply::Output(r.settings_block(&self.settings, true)),
            Command::Mode(None) => Reply::Output(r.modes_list(self.settings.mode)),
            Command::Auto(None) | Command::Precision(None) => show(&self.settings),
            Command::Angle(None) => {
                Reply::Output(r.notice(&format!("Angle: {}", self.settings.angle.name())))
            }
            Command::Format(None) => {
                Reply::Output(r.notice(&format!("Format: {}", self.settings.notation.name())))
            }
            Command::Steps(None) => Reply::Output(r.notice(&format!(
                "Steps: {}",
                if self.settings.steps { "ON" } else { "OFF" }
            ))),
            Command::Color(None) => {
                Reply::Output(r.notice(&format!("Color: {:?}", self.settings.color).to_lowercase()))
            }
            Command::Mode(Some(mode)) => {
                self.update(|s| s.mode = mode);
                self.changed(format!("Mode: {mode} - {}", mode.description()))
            }
            Command::Auto(Some(on)) => {
                self.update(|s| s.auto = on);
                self.changed(format!("Auto {}.", if on { "ON" } else { "OFF" }))
            }
            Command::Precision(Some(n)) => {
                self.update(|s| s.precision = n);
                self.changed(format!("Precision set to {n} decimal places."))
            }
            Command::Angle(Some(angle)) => {
                self.update(|s| s.angle = angle);
                self.changed(format!("Angles are now in {}.", angle.name()))
            }
            Command::Format(Some(notation)) => {
                self.update(|s| s.notation = notation);
                self.changed(format!("Format set to {}.", notation.name()))
            }
            Command::Steps(Some(on)) => {
                self.update(|s| s.steps = on);
                self.changed(format!("Steps {}.", if on { "ON" } else { "OFF" }))
            }
            Command::Color(Some(choice)) => {
                self.update(|s| s.color = choice);
                self.caps = Capabilities::detect(&self.settings);
                self.changed(format!(
                    "Color set to {}.",
                    format!("{choice:?}").to_lowercase()
                ))
            }
            Command::History(arg) => self.history_command(arg),
            Command::Unit(arg) => self.unit_command(arg),
            Command::Vars => Reply::Output(self.vars_list()),
            Command::VarsClear => {
                self.vars.clear();
                self.lets.clear();
                Reply::Output(r.notice("All stored names and matrices were forgotten."))
            }
            Command::Examples(topic) => match topic.as_deref() {
                None | Some("") => Reply::Output(r.examples_overview()),
                Some(name) => match crate::examples::find(name) {
                    Some(t) => Reply::Output(r.examples_page(t)),
                    None => Reply::Error(r.error_line(&format!(
                        "no examples called `{name}`; try /examples to see the topics"
                    ))),
                },
            },
            Command::Ref(query) => match crate::reference::lookup(&r, query.as_deref()) {
                Ok(text) => Reply::Output(text),
                Err(message) => Reply::Error(r.error_line(&message)),
            },
            Command::Units => {
                let rows: Vec<_> = crate::units::all()
                    .iter()
                    .map(|d| (d.names.join(", "), dim_name(&d.dim)))
                    .collect();
                Reply::Output(r.list("Units", &rows))
            }
            Command::Formulas => {
                let rows: Vec<_> = formulas::all()
                    .iter()
                    .map(|f| (f.id.to_string(), f.title.to_string()))
                    .collect();
                Reply::Output(r.list(
                    "Formulas (solve for any unknown: name(a = ..., b = ...))",
                    &rows,
                ))
            }
        }
    }

    fn unit_command(&mut self, arg: UnitArg) -> Reply {
        let r = self.renderer();
        let error = |message: String| Reply::Error(r.error_line(&message));
        let mut defs = match &self.definitions_path {
            Some(path) => match Definitions::load(path) {
                Ok(defs) => defs,
                Err(e) => return error(e),
            },
            None => Definitions::default(),
        };
        let message = match arg {
            UnitArg::Define { names, value } => {
                if let Err(e) = definitions::define_unit(&names, &value) {
                    return error(e);
                }
                let message = format!("Unit defined: 1 {} = {value}", names[0]);
                defs.unit.push(UnitEntry { names, value });
                message
            }
            UnitArg::Remove(name) => match units::remove_user_unit(&name) {
                Err(e) => return error(e),
                Ok(false) => return error(format!("`{name}` is not a unit you defined")),
                Ok(true) => {
                    defs.unit.retain(|u| !u.names.contains(&name));
                    format!("Unit removed: {name}")
                }
            },
        };
        let mut out = r.notice(&message);
        if let Some(path) = &self.definitions_path
            && let Err(e) = defs.save(path)
        {
            out.push('\n');
            out.push_str(&r.error_line(&format!("could not save the definition: {e}")));
        }
        Reply::Output(out)
    }

    fn history_command(&mut self, arg: HistoryArg) -> Reply {
        let r = self.renderer();
        match arg {
            HistoryArg::List if self.history.is_empty() => {
                Reply::Output(r.notice("No calculations yet."))
            }
            HistoryArg::List => {
                let rows: Vec<_> = self
                    .history
                    .iter()
                    .enumerate()
                    .map(|(i, entry)| {
                        let summary = self
                            .solve(entry)
                            .map(|s| r.plain().summary(&s))
                            .unwrap_or_default();
                        ((i + 1).to_string(), format!("{entry}   {summary}"))
                    })
                    .collect();
                Reply::Output(r.list("History (/history n re-runs an entry)", &rows))
            }
            HistoryArg::Clear => {
                self.history.clear();
                Reply::Output(r.notice("History cleared."))
            }
            HistoryArg::Run(n) => match self.history.get(n - 1).cloned() {
                Some(entry) => {
                    let header = r.notice(&format!("#{n}: {entry}"));
                    match self.calculate(&entry) {
                        Reply::Output(text) => Reply::Output(format!("{header}\n{text}")),
                        other => other,
                    }
                }
                None => Reply::Error(r.error_line(&format!("no history entry {n}"))),
            },
        }
    }

    fn vars_list(&self) -> String {
        let r = self.renderer();
        if self.vars.is_empty() && self.lets.is_empty() {
            return r.notice(
                "Nothing is stored yet. Remember a value with: let m = 5 kg   (or a matrix: A = [[1, 2], [3, 4]])",
            );
        }
        let mut rows: Vec<_> = self
            .lets
            .iter()
            .map(|(k, v)| (k.clone(), v.trim_matches(['(', ')']).to_string()))
            .collect();
        rows.extend(self.vars.iter().map(|(k, v)| (k.clone(), r.expr(v))));
        r.list("Stored values", &rows)
    }

    /// Saves settings (when a path is configured) and reports the change.
    fn changed(&self, message: String) -> Reply {
        let r = self.renderer();
        let mut out = r.notice(&message);
        if let Some(path) = &self.config_path
            && let Err(e) = self.stored.save(path)
        {
            out.push('\n');
            out.push_str(&r.error_line(&format!("could not save settings: {e}")));
        }
        Reply::Output(out)
    }
}

/// The text `ans` stands for after a calculation: an exact number, or the exact irrational
/// input such as `sqrt(2)`. Equations, matrices and other results are not remembered.
fn last_result(line: &str, solution: &Solution) -> Option<String> {
    use crate::solution::Answer;
    use num_traits::Signed;
    match &solution.answer {
        Answer::Symbolic { .. } if !line.contains('=') && !line.contains(';') => {
            Some(format!("({line})"))
        }
        Answer::Value(v) if v.unit.is_none() => v.as_rational().map(|r| {
            if r.is_integer() && !r.is_negative() {
                r.to_string()
            } else {
                format!("({r})")
            }
        }),
        _ => None,
    }
}

/// Replaces the word `ans` with the previous answer.
fn substitute_ans(line: &str, last: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.eq_ignore_ascii_case("ans") {
            out.push_str(last);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in line.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn mentions_ans(line: &str) -> bool {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|w| w.eq_ignore_ascii_case("ans"))
}

/// Drops a leading request word, so `solve x + 1 = 3`, `calculate 2+2` and `what is 2+2` work.
/// A call such as `solve(...)` is left alone.
fn strip_lead_in(line: &str) -> &str {
    const LEADS: [&str; 8] = [
        "what is ",
        "what's ",
        "calculate ",
        "compute ",
        "evaluate ",
        "solve ",
        "find ",
        "convert ",
    ];
    let lower = line.to_ascii_lowercase();
    for lead in LEADS {
        if lower.starts_with(lead) {
            let rest = line[lead.len()..].trim_start();
            if !rest.is_empty()
                && !(rest.starts_with('(') && is_one_call(rest.trim_end_matches('?').trim_end()))
            {
                return rest.trim_end_matches('?').trim_end();
            }
        }
    }
    line
}

impl Session {
    /// `let name = value`: works the value out and remembers it under `name`.
    fn define(&mut self, rest: &str) -> Reply {
        let r = self.renderer();
        let usage = "let remembers a value: let m = 5 kg, then use m in later lines";
        let Some((name, value)) = rest.split_once('=') else {
            return Reply::Error(r.error_line(usage));
        };
        let (name, value) = (name.trim(), value.trim());
        let valid = !name.is_empty()
            && name
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        if !valid || value.is_empty() {
            return Reply::Error(r.error_line(usage));
        }
        let lower = name.to_ascii_lowercase();
        if lower == "ans"
            || crate::mode::is_function_name(&lower)
            || crate::mode::is_constant(&lower)
            || crate::mode::required_mode(&lower).is_some()
        {
            return Reply::Error(r.error_line(&format!(
                "`{name}` already means something in Calc-Nexus; pick another name"
            )));
        }
        let value = if self.lets.is_empty() {
            value.to_string()
        } else {
            substitute_names(value, &self.lets)
        };
        let value = match &self.last {
            Some(last) if mentions_ans(&value) => substitute_ans(&value, last),
            _ => value,
        };
        match solve_full(&value, self.context()) {
            Ok(outcome) => {
                let shown = value.clone();
                self.lets.insert(name.to_string(), format!("({value})"));
                if let Some(last) = last_result(&value, &outcome.solution) {
                    self.last = Some(last);
                }
                Reply::Output(r.notice(&format!(
                    "{name} = {shown}   (remembered; use {name} in later lines, /vars lists, /vars clear forgets)"
                )))
            }
            Err(error) => Reply::Error(r.calc_error(&value, &error, None)),
        }
    }
}

/// Replaces remembered names (from `let`) in `line`. A name directly after a number is left
/// alone so `5 m` stays five metres, and so are `name = ...` arguments and conversion targets.
fn substitute_names(line: &str, names: &std::collections::BTreeMap<String, String>) -> String {
    substitute_with(line, names, true)
}

/// [`substitute_names`], optionally also replacing a name that follows a number (`2 tau`).
fn substitute_with(
    line: &str,
    names: &std::collections::BTreeMap<String, String>,
    protect_units: bool,
) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut previous_word = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let before = out.trim_end().chars().last();
            let rest: Vec<char> = chars[i..]
                .iter()
                .skip_while(|c| c.is_whitespace())
                .copied()
                .collect();
            let argument_name = rest.first() == Some(&'=') && rest.get(1) != Some(&'=');
            let after_number = protect_units && before.is_some_and(|b| b.is_ascii_digit());
            let after_unit_word = matches!(previous_word.as_str(), "to" | "in");
            match names.get(&word) {
                Some(text) if !argument_name && !after_number && !after_unit_word => {
                    out.push_str(text);
                }
                _ => out.push_str(&word),
            }
            previous_word = word;
        } else {
            if !c.is_whitespace() {
                previous_word.clear();
            }
            out.push(c);
            i += 1;
        }
    }
    out
}

/// True when `text` is one bracketed group, such as `(x, y)`, spanning the whole text.
fn is_one_call(text: &str) -> bool {
    if !text.starts_with('(') {
        return false;
    }
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1 == text.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// Spoken whole-number questions as calls.
fn natural_number_question(lower: &str) -> Option<String> {
    let lower = lower.trim().trim_end_matches('?').trim();
    let whole = |text: &str| {
        let t = text.trim().replace('_', "");
        (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit())).then_some(t)
    };
    if let Some(rest) = lower.strip_prefix("is ")
        && let Some(n) = rest
            .strip_suffix(" prime")
            .or_else(|| rest.strip_suffix(" a prime"))
            .or_else(|| rest.strip_suffix(" a prime number"))
            .and_then(whole)
    {
        return Some(format!("isprime({n})"));
    }
    for (prefix, name) in [
        ("prime factors of ", "factors"),
        ("prime factorization of ", "factors"),
        ("prime factorisation of ", "factors"),
        ("divisors of ", "divisors"),
        ("factors of ", "divisors"),
        ("next prime after ", "nextprime"),
        ("next prime ", "nextprime"),
        ("totient of ", "totient"),
        ("fibonacci of ", "fib"),
        ("fibonacci ", "fib"),
        ("digit sum of ", "digsum"),
    ] {
        if let Some(n) = lower.strip_prefix(prefix).and_then(whole) {
            return Some(format!("{name}({n})"));
        }
    }
    None
}

/// `solve x^2 - 5x + 6`: an expression with no `=` or inequality is solved for zero.
fn bare_solve(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let rest = lower.strip_prefix("solve ")?;
    let rest = line[line.len() - rest.len()..]
        .trim()
        .trim_end_matches('?')
        .trim_end();
    let relation = rest.contains(['=', '<', '>', '≤', '≥', '≠', ';']);
    let has_unknown = rest.chars().any(char::is_alphabetic);
    let is_call = rest.starts_with('(') || rest.to_ascii_lowercase().starts_with("for ");
    let unfinished = rest.ends_with(['+', '-', '*', '/', '^', '(', ',']);
    (!relation && has_unknown && !is_call && !unfinished && !rest.is_empty())
        .then(|| format!("{rest} = 0"))
}

/// `limit EXPR as x -> A` and `lim x -> A EXPR` as a `limit(EXPR, x, A)` call.
fn natural_limit(line: &str, lower: &str) -> Option<String> {
    let body = if lower.starts_with("limit ") {
        &line[6..]
    } else if lower.starts_with("lim ") {
        &line[4..]
    } else {
        return None;
    };
    let body = body.trim().replace('→', "->");
    if body.starts_with('(') && is_one_call(&body) {
        return None;
    }
    let arrow_of = |text: &str| -> Option<(usize, usize)> {
        text.find("->")
            .map(|i| (i, 2))
            .or_else(|| text.find(" to ").map(|i| (i, 4)))
    };
    // EXPR as x -> A
    if let Some(at) = body.to_ascii_lowercase().rfind(" as ") {
        let (expr, tail) = (body[..at].trim(), body[at + 4..].trim());
        let (arrow, width) = arrow_of(tail)?;
        let (var, point) = (tail[..arrow].trim(), tail[arrow + width..].trim());
        if !expr.is_empty() && !var.is_empty() && !point.is_empty() {
            return Some(format!("limit({expr}, {var}, {point})"));
        }
        return None;
    }
    // x -> A EXPR
    let arrow = body.find("->")?;
    let var = body[..arrow].trim();
    let (point, expr) = body[arrow + 2..].trim().split_once(char::is_whitespace)?;
    (!var.is_empty() && !expr.trim().is_empty())
        .then(|| format!("limit({}, {var}, {point})", expr.trim()))
}

/// Turns textbook and spoken forms into calls: `d/dx x^3`, `derivative of x^3`,
/// `integral of x^2 dx`, `factor x^2 - 9`.
fn natural(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let single_var = |text: &str| -> char {
        let mut word = String::new();
        let mut found = None;
        for c in text.chars().chain(std::iter::once(' ')) {
            if c.is_alphanumeric() || c == '_' {
                word.push(c);
            } else {
                if word.chars().count() == 1 {
                    let w = word.chars().next().unwrap_or('x');
                    if w.is_alphabetic() && w != 'e' && w != 'i' && found.is_none() {
                        found = Some(w);
                    }
                }
                word.clear();
            }
        }
        found.unwrap_or('x')
    };
    let after = |prefix: &str| line[prefix.len()..].trim();
    // d/dx expr
    let bytes = lower.as_bytes();
    if lower.starts_with("d/d")
        && bytes.len() > 4
        && bytes[3].is_ascii_alphabetic()
        && !lower[4..].starts_with(|c: char| c.is_alphanumeric())
    {
        let var = line[3..4].to_string();
        let rest = line[4..].trim();
        if !rest.is_empty() {
            return format!("diff({rest}, {var})");
        }
    }
    for prefix in ["derivative of ", "differentiate ", "diff "] {
        if lower.starts_with(prefix) && !after(prefix).starts_with('(') {
            let rest = after(prefix);
            return format!("diff({rest}, {})", single_var(rest));
        }
    }
    for prefix in ["integral of ", "integrate ", "∫"] {
        if lower.starts_with(prefix) && !after(prefix).starts_with('(') {
            let mut rest = after(prefix).to_string();
            let mut var = None;
            let words: Vec<&str> = rest.split_whitespace().collect();
            if let Some(last) = words.last()
                && last.len() == 2
                && last.starts_with('d')
                && last[1..].chars().all(char::is_alphabetic)
            {
                var = last[1..].chars().next();
                rest = rest[..rest.rfind(last).unwrap_or(rest.len())]
                    .trim()
                    .to_string();
            }
            let var = var.unwrap_or_else(|| single_var(&rest));
            return format!("integrate({rest}, {var})");
        }
    }
    for prefix in ["ph of ", "poh of "] {
        if lower.starts_with(prefix) {
            return format!("{}({})", &prefix[..prefix.len() - 4], after(prefix));
        }
    }
    for name in ["factor", "expand", "simplify"] {
        let prefix = format!("{name} ");
        if lower.starts_with(&prefix) && !is_one_call(after(&prefix)) {
            return format!("{name}({})", after(&prefix));
        }
    }
    // `for x: 2x + 1 = 5` (what is left of `solve for x: ...`).
    if lower.starts_with("for ")
        && let Some((head, equation)) = line.split_once(':')
    {
        let var = head[4..].trim();
        let equation = equation.trim();
        if !var.is_empty()
            && var.chars().all(|c| c.is_alphanumeric() || c == '_')
            && !equation.is_empty()
        {
            return format!("solve({equation}, {var})");
        }
    }
    // `x^2 - 5x + 6 factor`: the verb after the expression.
    for name in ["factor", "expand", "simplify"] {
        let suffix = format!(" {name}");
        if lower.ends_with(&suffix) && lower.len() > suffix.len() {
            let body = line[..line.len() - suffix.len()].trim();
            if !body.is_empty() && !body.contains('=') {
                return format!("{name}({body})");
            }
        }
    }
    // `limit sin(x)/x as x -> 0`, `lim x->0 sin(x)/x`.
    if let Some(call) = natural_limit(line, &lower) {
        return call;
    }
    // `mean of 1, 2, 3` and `mean 1, 2, 3`.
    for name in [
        "mean", "median", "mode", "stdevp", "stdev", "varp", "var", "range",
    ] {
        for lead in [format!("{name} of "), format!("{name} ")] {
            if lower.starts_with(&lead) && !after(&lead).starts_with('(') {
                let rest = after(&lead);
                if rest.contains(',') || rest.contains(' ') {
                    let list = rest.replace(" and ", ",").replace(char::is_whitespace, ",");
                    let list: Vec<&str> = list.split(',').filter(|p| !p.is_empty()).collect();
                    return format!("{name}({})", list.join(", "));
                }
            }
        }
    }
    // `hex 255`, `binary 10`, `octal 64`: the base word before the number.
    for (word, target) in [
        ("hexadecimal", "hex"),
        ("hex", "hex"),
        ("binary", "binary"),
        ("bin", "binary"),
        ("octal", "octal"),
        ("oct", "octal"),
        ("decimal", "decimal"),
    ] {
        let lead = format!("{word} ");
        if lower.starts_with(&lead) {
            let rest = after(&lead);
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) && !rest.contains(" to ") {
                return format!("{rest} to {target}");
            }
        }
    }
    // `is 97 prime`, `prime factors of 360`, `divisors of 36`, `next prime after 100`.
    if let Some(call) = natural_number_question(&lower) {
        return call;
    }
    // `x^2 + y = 3 for x`: say which unknown to solve for.
    if let Some(at) = lower.rfind(" for ") {
        let (equation, var) = (line[..at].trim(), line[at + 5..].trim());
        let is_name = !var.is_empty() && var.chars().all(|c| c.is_alphanumeric() || c == '_');
        if is_name
            && (equation.contains('=') || equation.contains('<') || equation.contains('>'))
            && !equation.contains(';')
        {
            return format!("solve({equation}, {var})");
        }
    }
    line.to_string()
}
