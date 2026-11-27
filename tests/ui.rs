//! Presentation tests: theme colors, fallbacks, width handling, prompt, help and errors.

use calc_nexus::command::COMMAND_NAMES;
use calc_nexus::config::Settings;
use calc_nexus::engine::{Context, solve};
use calc_nexus::mode::Mode;
use calc_nexus::render::{Renderer, wrap};
use calc_nexus::session::{Reply, Session};
use calc_nexus::terminal::{Capabilities, ColorLevel};

/// Accent, error, code (steel), text, border, ok and warn from `forge_ui::palette::Roles`,
/// then the five syntax colors: number, operator, function, variable and constant.
const PALETTE: [&str; 12] = [
    "217;120;57",
    "209;123;112",
    "143;156;172",
    "229;232;238",
    "72;81;93",
    "121;184;155",
    "213;161;95",
    "198;120;221",
    "86;182;194",
    "97;175;239",
    "229;192;123",
    "224;140;150",
];

fn caps(color: ColorLevel, unicode: bool) -> Capabilities {
    Capabilities { color, unicode }
}

fn session(c: Capabilities) -> Session {
    let mut s = Session::new(Settings::default(), None, c);
    s.handle("/mode solver");
    s
}

fn text(reply: Reply) -> String {
    match reply {
        Reply::Output(t) | Reply::Error(t) => t,
        other => panic!("{other:?}"),
    }
}

const SAMPLES: [&str; 8] = [
    "2(x + 3) = 14",
    "x^2 - 2 = 0",
    "inv([[2,1],[1,1]])",
    "sqrt(144) + 2 * pi",
    "newton2(m = 5 kg, a = 2 m/s^2)",
    "diff(x^2 sin(x), x)",
    "5 km to m",
    "1 / 0",
];

#[test]
fn truecolor_output_uses_only_the_industrial_forge_palette() {
    let mut s = session(caps(ColorLevel::TrueColor, true));
    let mut seen = std::collections::BTreeSet::new();
    for input in SAMPLES {
        let out = text(s.handle(input));
        for piece in out.split("\x1b[").skip(1) {
            if let Some(rgb) = piece
                .strip_prefix("38;2;")
                .or_else(|| piece.strip_prefix("1;38;2;"))
            {
                seen.insert(rgb.split('m').next().unwrap().to_string());
            }
        }
    }
    assert!(!seen.is_empty());
    for rgb in &seen {
        assert!(PALETTE.contains(&rgb.as_str()), "unexpected color {rgb}");
    }
    // Orange, warm light, steel and rust red all appear across these results.
    for rgb in ["217;120;57", "229;232;238", "143;156;172", "209;123;112"] {
        assert!(seen.contains(rgb), "{rgb} never used");
    }
}

#[test]
fn roles_map_to_the_specified_colors() {
    let mut s = session(caps(ColorLevel::TrueColor, true));
    let out = text(s.handle("2x + 4 = 10"));
    assert!(
        out.contains("\x1b[1;38;2;217;120;57mANSWER"),
        "the heading is bold burnt orange"
    );
    assert!(
        out.contains("\x1b[1;38;2;229;192;123mx") && out.contains("\x1b[1;38;2;198;120;221m3"),
        "the answer is bold, with the variable and number in their syntax colors"
    );
    assert!(
        out.contains("\x1b[38;2;86;182;194m="),
        "operators have their own color"
    );
    assert!(
        out.contains("\x1b[38;2;143;156;172mSubtract 4"),
        "step descriptions are steel"
    );
    let err = text(s.handle("1 / 0"));
    assert!(
        err.contains("\x1b[38;2;209;123;112merror:"),
        "errors are rust red"
    );
}

#[test]
fn limited_color_terminals_get_basic_codes_only() {
    for level in [ColorLevel::Ansi16, ColorLevel::Ansi256] {
        let mut s = session(caps(level, true));
        for input in SAMPLES {
            let out = text(s.handle(input));
            assert!(!out.contains("38;2;"), "no truecolor codes at {level:?}");
            if level == ColorLevel::Ansi16 {
                assert!(!out.contains("38;5;"));
            }
        }
    }
}

#[test]
fn no_color_output_has_no_escape_codes_and_ascii_has_no_unicode() {
    let mut s = session(caps(ColorLevel::None, false));
    for input in SAMPLES {
        let out = text(s.handle(input));
        assert!(!out.contains('\x1b'), "{input}");
        assert!(out.is_ascii(), "{input} produced non-ASCII text:\n{out}");
    }
    assert!(text(s.handle("/help")).is_ascii());
    assert!(session(caps(ColorLevel::None, false)).banner().is_ascii());
}

#[test]
fn unicode_terminals_get_math_symbols() {
    let mut s = session(caps(ColorLevel::None, true));
    let out = text(s.handle("2(x + 3) = 14"));
    assert!(
        out.contains('÷') && out.contains('−') && out.contains('─'),
        "{out}"
    );
    assert!(out.contains('✓'));
}

#[test]
fn wrap_never_splits_words_or_exceeds_the_width() {
    let lines = wrap("one two three four five six seven eight nine ten", 20);
    assert!(lines.iter().all(|l| l.chars().count() <= 20), "{lines:?}");
    assert_eq!(
        lines.join(" "),
        "one two three four five six seven eight nine ten"
    );
    // A word longer than the width stays whole.
    assert_eq!(wrap("supercalifragilisticexpialidocious", 20).len(), 1);
    assert_eq!(wrap("", 20), vec![String::new()]);
}

#[test]
fn narrow_terminals_wrap_descriptions_and_checks() {
    let width = 48;
    for input in [
        "x^2 - 5x + 6 = 0",
        "integrate(x*e^x, x)",
        "sqrt(144) + 2 * pi",
    ] {
        let solution = solve(input, Context::new(Mode::Solver, true)).unwrap();
        let out = Renderer::new(caps(ColorLevel::None, true), 10)
            .with_width(width)
            .solution(&solution, true);
        for line in out.lines() {
            // Mathematics is never broken, so an expression may exceed the width; prose may not.
            let is_prose = !line.contains('=')
                && !line.contains('(')
                && !line.trim().is_empty()
                && line.chars().count() > 10;
            if is_prose {
                assert!(
                    line.chars().count() <= width,
                    "`{line}` is too wide ({input})"
                );
            }
        }
        assert!(out.contains("Verification") || out.contains("Check"));
    }
}

#[test]
fn the_prompt_shows_what_matters_and_nothing_extra() {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    assert_eq!(s.prompt(), "calc [solver, deg]> ");
    s.handle("/mode simple");
    assert_eq!(s.prompt(), "calc [simple]> ");
    s.handle("/mode scientific");
    assert_eq!(s.prompt(), "calc [scientific, deg]> ");
    s.handle("/angle radians");
    s.handle("/auto off");
    s.handle("/precision 4");
    assert_eq!(s.prompt(), "calc [scientific, auto off, rad, 4 dp]> ");
    s.handle("/auto on");
    s.handle("/precision 10");
    s.handle("/mode simple");
    assert_eq!(
        s.prompt(),
        "calc [simple]> ",
        "angle is not shown where it does not apply"
    );
}

#[test]
fn the_banner_states_mode_auto_precision_and_angle() {
    let banner = Session::new(Settings::default(), None, Capabilities::PLAIN).banner();
    for row in [
        "Mode       Solver",
        "Auto       ON",
        "Precision  10 decimal places",
        "Angle      degrees",
        "/help",
    ] {
        assert!(banner.contains(row), "banner lacks `{row}`:\n{banner}");
    }
}

#[test]
fn every_help_topic_renders_and_the_overview_lists_every_command() {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    let overview = text(s.handle("/help"));
    for command in COMMAND_NAMES {
        if matches!(command, "quit" | "help") {
            continue; // /exit is the documented spelling
        }
        assert!(
            overview.contains(&format!("/{command}")),
            "overview lacks /{command}"
        );
    }
    for topic in [
        "modes",
        "simple",
        "scientific",
        "solver",
        "units",
        "auto",
        "settings",
        "history",
        "limits",
    ] {
        let help = text(s.handle(&format!("/help {topic}")));
        assert!(help.lines().count() >= 4, "/help {topic} is too thin");
        assert!(
            overview.contains(topic),
            "overview does not point to {topic}"
        );
    }
    assert!(matches!(s.handle("/help bananas"), Reply::Error(e) if e.contains("no help topic")));
}

#[test]
fn help_examples_actually_work() {
    // Every example the help advertises for each mode must calculate.
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    for (mode, examples) in [
        (
            "simple",
            &[
                "125 * 48",
                "(125 + 75) / 4",
                "3/4 + 2/5",
                "15% of 850",
                "200 + 10%",
                "12:8",
                "3:4 = x:20",
                "(-3)^2",
            ][..],
        ),
        (
            "scientific",
            &[
                "sqrt(144) + 2 * pi",
                "sin(30)",
                "log(100)",
                "log(8, 2)",
                "cbrt(27)",
                "root(32, 5)",
                "5!",
                "1.5e3 * 2",
                "round(2.567, 1)",
            ][..],
        ),
        (
            "solver",
            &[
                "2(x + 3) = 14",
                "x^2 - 5x + 6 = 0",
                "x + y = 3; x - y = 1",
                "expand((x+1)^3)",
                "factor(x^2 - 9)",
                "det([[1,2],[3,4]])",
                "dot([1,2,3],[4,5,6])",
                "diff(x^2, x)",
                "integrate(x^2, x, 0, 3)",
                "limit(sin(x)/x, x, 0)",
                "mean(2, 4, 4, 5)",
                "newton2(m = 5 kg, a = 2 m/s^2)",
                "circle_area(r = 3 m)",
                "5 km to m",
                "5 km + 300 m",
                "100 degC to degF",
                "dim(5 km / 2 h)",
                "convert(60 mph, kph)",
            ][..],
        ),
    ] {
        s.handle(&format!("/mode {mode}"));
        for example in examples {
            assert!(
                matches!(s.handle(example), Reply::Output(_)),
                "[{mode}] help example `{example}` failed"
            );
        }
    }
}

#[test]
fn syntax_errors_point_at_the_problem_and_offer_examples() {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    s.handle("/mode simple");
    let out = text(s.handle("3 +"));
    assert!(
        out.contains("error:")
            && out.contains('^')
            && out.contains("Try:")
            && out.contains("15% of 850"),
        "{out}"
    );
    s.handle("/mode solver");
    assert!(text(s.handle("2 + * 3")).contains("det([[1,2],[3,4]])"));
    // Domain errors do not get syntax examples.
    assert!(!text(s.handle("1 / 0")).contains("Try:"));
}

#[test]
fn mistyped_commands_get_a_suggestion() {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    assert!(text(s.handle("/mod")).contains("did you mean /mode"));
    assert!(text(s.handle("/hisotry")).contains("did you mean /history"));
    assert!(text(s.handle("/precision abc")).contains("0 to 50"));
}

#[test]
fn feedback_names_the_new_state() {
    let mut s = Session::new(Settings::default(), None, Capabilities::PLAIN);
    assert!(text(s.handle("/mode solver")).contains("Mode: Solver"));
    assert!(text(s.handle("/angle radians")).contains("radians"));
    assert!(text(s.handle("/auto off")).contains("Auto OFF"));
    let modes = text(s.handle("/mode"));
    assert!(
        modes.lines().any(|l| l.contains("> Solver")),
        "the active mode is marked:\n{modes}"
    );
    assert_eq!(s.handle("/exit"), Reply::Quit);
}

#[test]
fn piped_one_shot_runs_cleanly() {
    let exe = env!("CARGO_BIN_EXE_calc-nexus");
    let ok = std::process::Command::new(exe)
        .args(["--config", "/nonexistent/c.toml", "2 + 2"])
        .output()
        .unwrap();
    assert!(ok.status.success());
    let stdout = String::from_utf8(ok.stdout).unwrap();
    assert!(
        stdout.contains("Answer   4") && !stdout.contains('\x1b'),
        "no color when piped:\n{stdout}"
    );
    let bad = std::process::Command::new(exe)
        .args(["--config", "/nonexistent/c.toml", "1 / 0"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(
        String::from_utf8(bad.stderr)
            .unwrap()
            .contains("division by zero")
    );
}

#[test]
fn piped_interactive_session_ends_with_a_goodbye() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_calc-nexus"))
        .env("CALC_NEXUS_CONFIG", dir.path().join("c.toml"))
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"6 * 7\n/exit\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("CALC-NEXUS")
            && stdout.contains("Answer   42")
            && stdout.contains("Goodbye."),
        "{stdout}"
    );
}

#[test]
fn wide_matrices_are_shown_in_column_blocks() {
    let width = 50;
    for input in [
        "rref([[1,2,3,4,5,6,7,8],[2,3,4,5,6,7,8,9],[1,0,1,0,1,0,1,3]])",
        "inv([[2,1,0,1],[1,3,1,0],[0,1,4,1],[1,0,1,5]])",
    ] {
        let solution = solve(input, Context::new(Mode::Solver, true)).unwrap();
        let out = Renderer::new(caps(ColorLevel::None, true), 10)
            .with_width(width)
            .solution(&solution, true);
        for line in out.lines() {
            assert!(
                line.chars().count() <= width,
                "`{line}` is wider than {width} ({input})"
            );
        }
    }
    let solution = solve(
        "rref([[1,2,3,4,5,6,7,8],[2,3,4,5,6,7,8,9],[1,0,1,0,1,0,1,3]])",
        Context::new(Mode::Solver, true),
    )
    .unwrap();
    let out = Renderer::new(caps(ColorLevel::None, true), 10)
        .with_width(50)
        .solution(&solution, true);
    assert!(out.contains("Columns 1-"));
    // At a normal width the matrix stays whole.
    let wide = Renderer::new(caps(ColorLevel::None, true), 10)
        .with_width(120)
        .solution(&solution, true);
    assert!(!wide.contains("Columns 1-"));
}
