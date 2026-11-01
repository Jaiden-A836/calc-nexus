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
        if self.vars.is_empty() {
            return r.notice("No stored values. Assign one with: A = [[1, 2], [3, 4]]");
        }
        let rows: Vec<_> = self
            .vars
            .iter()
            .map(|(k, v)| (k.clone(), r.expr(v)))
            .collect();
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
