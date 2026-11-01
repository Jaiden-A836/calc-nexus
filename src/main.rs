use std::process::ExitCode;

use clap::Parser;

use calc_nexus::cli::Cli;
use calc_nexus::config::{self, Detect, Settings};
use calc_nexus::repl;
use calc_nexus::session::{Reply, Session};
use calc_nexus::terminal::Capabilities;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let config_path = cli.config.clone().or_else(config::default_path);

    let mut warning = None;
    let mut settings = match &config_path {
        Some(path) => Settings::load(path).unwrap_or_else(|e| {
            warning = Some(e.to_string());
            Settings::default()
        }),
        None => Settings::default(),
    };
    let stored = settings.clone();
    if let Some(mode) = cli.mode {
        settings.mode = mode;
    }
    if let Some(auto) = cli.auto {
        settings.auto = auto;
    }
    if let Some(precision) = cli.precision {
        settings.precision = precision;
    }
    if cli.no_color {
        settings.color = Detect::Never;
    }
    if cli.ascii {
        settings.unicode = Detect::Never;
    }

    let caps = Capabilities::detect(&settings);
    if let Some(warning) = warning {
        eprintln!("warning: {warning}; using default settings");
    }

    if !cli.expression.is_empty() {
        // One-shot runs never persist settings.
        let mut session = Session::new(settings, None, caps);
        return match session.handle(&cli.expression.join(" ")) {
            Reply::Output(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Reply::Error(text) => {
                eprintln!("{text}");
                ExitCode::FAILURE
            }
            Reply::Clear | Reply::Quit => ExitCode::SUCCESS,
        };
    }

    let history = config_path.as_deref().map(config::history_path);
    let color = caps.color;
    let entries = history
        .as_deref()
        .map(config::load_history)
        .unwrap_or_default();
    let mut session = Session::new(settings, config_path, caps)
        .with_stored(stored)
        .with_history(entries);
    match repl::run(&mut session, history.as_deref(), color) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
