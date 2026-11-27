//! Interactive prompt: history, completion and hints via rustyline.

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustyline::completion::{Completer, Pair};
use rustyline::config::Configurer;
use rustyline::error::ReadlineError;
use rustyline::highlight::{CmdKind, Highlighter};
use rustyline::hint::{Hinter, HistoryHinter};
use rustyline::history::FileHistory;
use rustyline::validate::Validator;
use rustyline::{
    Cmd, ConditionalEventHandler, Context, Editor, Event, EventContext, EventHandler, Helper,
    KeyEvent, RepeatCount,
};

use crate::command::COMMAND_NAMES;
use crate::config;
use crate::session::{Reply, Session};
use crate::terminal::ColorLevel;
use crate::theme::{Role, paint, paint_math};

/// Ctrl-Q: quit from anywhere on the line.
struct QuitKey(Arc<AtomicBool>);

impl ConditionalEventHandler for QuitKey {
    fn handle(&self, _: &Event, _: RepeatCount, _: bool, _: &EventContext) -> Option<Cmd> {
        self.0.store(true, Ordering::SeqCst);
        Some(Cmd::Interrupt)
    }
}

struct NexusHelper {
    hinter: HistoryHinter,
    color: ColorLevel,
}

impl Helper for NexusHelper {}
impl Validator for NexusHelper {}

/// Words that can follow a command, for completion.
fn command_arguments(command: &str) -> Vec<String> {
    let words: &[&str] = match command {
        "/mode" => &["simple", "scientific", "solver"],
        "/auto" | "/steps" => &["on", "off"],
        "/angle" => &["degrees", "radians"],
        "/format" => &["standard", "scientific"],
        "/color" => &["auto", "on", "off"],
        "/history" => &["clear"],
        "/ref" => {
            return crate::reference::page_names()
                .into_iter()
                .map(|(n, _)| n)
                .collect();
        }
        _ => &[],
    };
    words.iter().map(|w| (*w).to_string()).collect()
}

impl Completer for NexusHelper {
    type Candidate = Pair;

    fn complete(
        &self,
        line: &str,
        pos: usize,
        _ctx: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<Pair>)> {
        let head = &line[..pos];
        let (start, candidates): (usize, Vec<String>) = if head.starts_with('/') {
            match head.split_once(char::is_whitespace) {
                None => (1, COMMAND_NAMES.iter().map(|c| (*c).to_string()).collect()),
                Some((command, rest)) => {
                    (pos - rest.trim_start().len(), command_arguments(command))
                }
            }
        } else {
            // Function, command and formula names, once two letters have been typed.
            let start = head
                .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
                .map_or(0, |i| {
                    i + head[i..].chars().next().map_or(1, char::len_utf8)
                });
            if pos - start < 2 {
                return Ok((pos, Vec::new()));
            }
            let query = head[start..].to_lowercase();
            let mut all =
                crate::complete::catalog(&CALLED, &WORDS, &|n| template(n).map(str::to_string));
            for unit in crate::units::all()
                .into_iter()
                .flat_map(|u| u.names.iter())
                .filter(|n| n.chars().all(char::is_alphabetic))
            {
                all.push(crate::complete::Candidate {
                    name: (*unit).to_string(),
                    signature: (*unit).to_string(),
                    meaning: "unit".to_string(),
                    called: false,
                });
            }
            let mut seen = std::collections::HashSet::new();
            all.retain(|c| seen.insert(c.name.clone()));
            let pairs = crate::complete::rank(&query, all, 30)
                .into_iter()
                .map(|c| {
                    let open = c.called && !line[pos..].starts_with('(');
                    let display = if c.meaning.is_empty() {
                        c.signature.clone()
                    } else {
                        format!("{:<34} {}", c.signature, c.meaning)
                    };
                    Pair {
                        replacement: if open { format!("{}(", c.name) } else { c.name },
                        display,
                    }
                })
                .collect();
            return Ok((start, pairs));
        };
        let prefix = head[start..].to_lowercase();
        let pairs = candidates
            .into_iter()
            .filter(|c| c.starts_with(&prefix))
            .map(|c| Pair {
                replacement: c.clone(),
                display: c,
            })
            .collect();
        Ok((start, pairs))
    }
}

/// Words that start natural phrases, offered next to function and unit names.
const WORDS: [&str; 12] = [
    "solve",
    "derivative",
    "integral",
    "convert",
    "factor",
    "expand",
    "simplify",
    "limit",
    "binary",
    "hex",
    "octal",
    "decimal",
];

/// Functions that are always written with brackets: completing one adds the `(`.
const CALLED: [&str; 22] = [
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "sqrt",
    "cbrt",
    "ln",
    "log",
    "log2",
    "exp",
    "abs",
    "det",
    "inv",
    "diff",
    "integrate",
    "taylor",
    "gcd",
    "lcm",
    "mean",
    "stdev",
];

/// What to type after a command name, shown dimmed until the user starts typing it.
fn template(word: &str) -> Option<&'static str> {
    Some(match word {
        "solve" => " 2x + 3 = 11",
        "diff" => "(x^2, x)",
        "integrate" => "(x^2, x)",
        "limit" => "(sin(x)/x, x, 0)",
        "taylor" => "(sin(x), x, 0, 5)",
        "factor" => " x^2 - 5x + 6",
        "expand" => " (x + 1)^2",
        "simplify" => " (x^2 - 1)/(x - 1)",
        "det" => "([[1,2],[3,4]])",
        "inv" => "([[1,2],[3,4]])",
        "convert" => " 10 km to mi",
        "derivative" => " of x^3",
        "integral" => " of x^2",
        "mean" => "(2, 4, 4, 5, 9)",
        "stdev" => "(2, 4, 4, 5, 9)",
        "gcd" => "(12, 18)",
        "sqrt" => "(16)",
        "hex" | "binary" | "octal" => " 255",
        "sum" => "(2k+1, k, 1, 10)",
        _ => return None,
    })
}

impl Hinter for NexusHelper {
    type Hint = String;

    fn hint(&self, line: &str, pos: usize, ctx: &Context<'_>) -> Option<String> {
        if let Some(history) = self.hinter.hint(line, pos, ctx) {
            return Some(history);
        }
        if pos != line.len() || line.starts_with('/') {
            return None;
        }
        // Just after `name(`: show what goes inside.
        if let Some(call) = line.strip_suffix('(') {
            let word = call
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .unwrap_or("");
            if let Some(helper) = crate::shortcuts::find_helper(&word.to_lowercase()) {
                return Some(format!("{})", helper.params.join(", ")));
            }
            if crate::engine::numtheory::NAMES
                .iter()
                .any(|(n, _)| *n == word)
            {
                return Some("n)".to_string());
            }
        }
        let word = line
            .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("");
        // Only a name typed on its own at the start of the line.
        (line.trim_start() == word)
            .then(|| template(&word.to_lowercase()))
            .flatten()
            .map(str::to_string)
    }
}

impl Highlighter for NexusHelper {
    fn highlight_prompt<'b, 's: 'b, 'p: 'b>(
        &'s self,
        prompt: &'p str,
        _default: bool,
    ) -> Cow<'b, str> {
        // `calc [solver, rad]> `: the name and arrow in orange, the mode brackets in steel.
        let color = self.color;
        let Some((head, rest)) = prompt.split_once('[') else {
            return Cow::Owned(paint(color, Role::Accent, prompt));
        };
        let Some((inside, tail)) = rest.split_once(']') else {
            return Cow::Owned(paint(color, Role::Accent, prompt));
        };
        let (mode, extra) = inside.split_once(',').map_or((inside, ""), |(m, e)| (m, e));
        let extra = if extra.is_empty() {
            String::new()
        } else {
            paint(color, Role::Muted, &format!(",{extra}"))
        };
        Cow::Owned(format!(
            "{}{}{}{}{}{}",
            paint(color, Role::Accent, head),
            paint(color, Role::Muted, "["),
            paint(color, Role::Accent, mode),
            extra,
            paint(color, Role::Muted, "]"),
            paint(color, Role::Accent, tail)
        ))
    }

    fn highlight<'l>(&self, line: &'l str, _pos: usize) -> Cow<'l, str> {
        if self.color == ColorLevel::None {
            return Cow::Borrowed(line);
        }
        // A `/command` is colored as a function name, the rest as math.
        if line.trim_start().starts_with('/') {
            let split = line.find(char::is_whitespace).unwrap_or(line.len());
            let (command, rest) = line.split_at(split);
            return Cow::Owned(format!(
                "{}{}",
                paint(self.color, Role::Function, command),
                paint_math(self.color, rest, false)
            ));
        }
        Cow::Owned(paint_math(self.color, line, false))
    }

    fn highlight_char(&self, _line: &str, _pos: usize, _kind: CmdKind) -> bool {
        self.color != ColorLevel::None
    }

    fn highlight_hint<'h>(&self, hint: &'h str) -> Cow<'h, str> {
        Cow::Owned(paint(self.color, Role::Muted, hint))
    }
}

/// The label on a reply's frame: the command for `/commands`, otherwise `result`.
fn reply_label(line: &str) -> String {
    let word = line.split_whitespace().next().unwrap_or("");
    if word.starts_with('/') {
        word.to_string()
    } else {
        "result".to_string()
    }
}

/// Runs the interactive loop until the user quits.
pub fn run(
    session: &mut Session,
    history_path: Option<&Path>,
    color: ColorLevel,
) -> rustyline::Result<()> {
    let mut editor: Editor<NexusHelper, FileHistory> = Editor::new()?;
    editor.set_max_history_size(config::HISTORY_FILE_LIMIT)?;
    // Tab lists every match instead of cycling through them one at a time.
    editor.set_completion_type(rustyline::CompletionType::List);
    editor.set_completion_prompt_limit(30);
    editor.set_helper(Some(NexusHelper {
        hinter: HistoryHinter::new(),
        color,
    }));
    let quit = Arc::new(AtomicBool::new(false));
    editor.bind_sequence(
        KeyEvent::ctrl('Q'),
        EventHandler::Conditional(Box::new(QuitKey(quit.clone()))),
    );
    if let Some(path) = history_path {
        // A missing history file is normal on first run.
        let _ = editor.load_history(path);
    }

    println!("{}", session.banner());
    let mut outcome = Ok(());
    loop {
        if let Some(helper) = editor.helper_mut() {
            helper.color = session.capabilities().color;
        }
        match editor.readline(&session.prompt()) {
            Ok(line) => {
                if !line.trim().is_empty() {
                    let _ = editor.add_history_entry(line.as_str());
                }
                match session.handle(&line) {
                    Reply::Output(text) if text.is_empty() => {}
                    Reply::Output(text) => {
                        let label = reply_label(&line);
                        println!("{}\n", session.renderer().frame(&label, &text, false));
                    }
                    Reply::Error(text) => {
                        println!("{}\n", session.renderer().frame("error", &text, true));
                    }
                    Reply::Clear => editor.clear_screen()?,
                    Reply::Quit => {
                        println!("{}\n", session.renderer().notice("Goodbye."));
                        break;
                    }
                }
            }
            Err(ReadlineError::Interrupted) => {
                if quit.load(Ordering::SeqCst) {
                    println!("{}\n", session.renderer().notice("Goodbye."));
                    break;
                }
                continue;
            }
            Err(ReadlineError::Eof) => {
                println!("{}\n", session.renderer().notice("Goodbye."));
                break;
            }
            Err(e) => {
                outcome = Err(e);
                break;
            }
        }
    }

    if let Some(path) = history_path {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = editor.save_history(path) {
            eprintln!("warning: could not save history to {}: {e}", path.display());
        }
    }
    outcome
}
