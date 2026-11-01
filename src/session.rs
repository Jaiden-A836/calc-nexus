//! Interactive session state shared by the REPL and one-shot use.

use std::path::PathBuf;

use crate::auto::suggest_mode;
use crate::command::{Command, parse_command};
use crate::config::Settings;
use crate::engine::{Context, solve};
use crate::render::Renderer;
use crate::terminal::Capabilities;

/// Result of handling one line of input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Output(String),
    Error(String),
    Quit,
}

pub struct Session {
    settings: Settings,
    config_path: Option<PathBuf>,
    caps: Capabilities,
}

impl Session {
    /// `config_path` of `None` disables persistence of setting changes.
    pub fn new(settings: Settings, config_path: Option<PathBuf>, caps: Capabilities) -> Self {
        Self {
            settings,
            config_path,
            caps,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn renderer(&self) -> Renderer {
        Renderer::new(self.caps, self.settings.precision)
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
        self.calculate(line)
    }

    fn calculate(&self, line: &str) -> Reply {
        let ctx = Context {
            mode: self.settings.mode,
            auto: self.settings.auto,
        };
        let r = self.renderer();
        match solve(line, ctx) {
            Ok(solution) => Reply::Output(r.solution(&solution)),
            Err(error) => {
                let suggestion = self.settings.auto.then(|| suggest_mode(&error)).flatten();
                Reply::Error(r.calc_error(line, &error, suggestion))
            }
        }
    }

    fn run_command(&mut self, command: Command) -> Reply {
        let r = self.renderer();
        match command {
            Command::Quit => Reply::Quit,
            Command::Help => Reply::Output(r.help()),
            Command::Settings => Reply::Output(r.settings_block(&self.settings)),
            Command::Mode(None) => Reply::Output(r.modes_list(self.settings.mode)),
            Command::Mode(Some(mode)) => {
                self.settings.mode = mode;
                self.changed(format!("Mode set to {mode}."))
            }
            Command::Auto(None) => Reply::Output(r.settings_block(&self.settings)),
            Command::Auto(Some(on)) => {
                self.settings.auto = on;
                self.changed(format!("Auto {}.", if on { "ON" } else { "OFF" }))
            }
            Command::Precision(None) => Reply::Output(r.settings_block(&self.settings)),
            Command::Precision(Some(n)) => {
                self.settings.precision = n;
                self.changed(format!("Precision set to {n} decimal places."))
            }
        }
    }

    /// Saves settings (when a path is configured) and reports the change.
    fn changed(&self, message: String) -> Reply {
        let r = self.renderer();
        let mut out = r.notice(&message);
        if let Some(path) = &self.config_path
            && let Err(e) = self.settings.save(path)
        {
            out.push('\n');
            out.push_str(&r.error_line(&format!("could not save settings: {e}")));
        }
        Reply::Output(out)
    }
}
