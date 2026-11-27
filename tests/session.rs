use calc_nexus::config::Settings;
use calc_nexus::session::{Reply, Session};
use calc_nexus::terminal::Capabilities;

fn session() -> Session {
    Session::new(Settings::default(), None, Capabilities::PLAIN)
}

fn output(reply: Reply) -> String {
    match reply {
        Reply::Output(text) => text,
        other => panic!("expected output, got {other:?}"),
    }
}

#[test]
fn defaults_match_the_specified_startup_state() {
    let s = session();
    assert!(s.settings().auto);
    let banner = s.banner();
    assert!(banner.contains("Mode       Solver"));
    assert!(banner.contains("Auto       ON"));
    assert!(banner.contains("Precision  10 decimal places"));
    assert!(banner.contains("/help"));
}

#[test]
fn calculates_with_working_and_answer() {
    let text = output(session().handle("(1 + 2) * 3"));
    assert!(text.contains("= 3 * 3"));
    assert!(text.contains("Answer   9"));
}

#[test]
fn mode_gating_and_auto_suggestion() {
    let mut s = session();
    s.handle("/mode simple");
    let Reply::Error(text) = s.handle("sin(1)") else {
        panic!("expected error")
    };
    assert!(text.contains("requires Scientific"));
    assert!(text.contains("Switch with /mode scientific"));

    s.handle("/auto off");
    let Reply::Error(text) = s.handle("sin(1)") else {
        panic!("expected error")
    };
    assert!(!text.contains("Auto: try"));
}

#[test]
fn auto_off_keeps_arithmetic_identical_but_drops_shorthand() {
    let mut s = session();
    let on = output(s.handle("50 * 20%"));
    s.handle("/auto off");
    let off = output(s.handle("50 * 20%"));
    assert_eq!(on, off);
    assert!(matches!(s.handle("20% of 50"), Reply::Error(_)));
    assert!(output(s.handle("200 + 10%")).contains("Answer   200.1"));
    s.handle("/auto on");
    assert!(output(s.handle("200 + 10%")).contains("Answer   220"));
}

#[test]
fn precision_command_changes_approximations() {
    let mut s = session();
    s.handle("/precision 3");
    assert!(output(s.handle("2/3")).contains("~= 0.667  (3 d.p.)"));
}

#[test]
fn settings_persist_when_a_path_is_configured() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut s = Session::new(Settings::default(), Some(path.clone()), Capabilities::PLAIN);
    s.handle("/mode solver");
    s.handle("/precision 6");
    let saved = Settings::load(&path).unwrap();
    assert_eq!(saved.mode.name(), "Solver");
    assert_eq!(saved.precision, 6);
}

#[test]
fn quit_and_bad_commands() {
    let mut s = session();
    assert_eq!(s.handle("/quit"), Reply::Quit);
    assert!(matches!(s.handle("/nope"), Reply::Error(_)));
    assert_eq!(s.handle("   "), Reply::Output(String::new()));
}

fn solver_session() -> Session {
    let mut s = session();
    s.handle("/mode solver");
    s
}

#[test]
fn angle_setting_changes_trigonometry_consistently() {
    let mut s = session();
    s.handle("/mode scientific");
    assert!(output(s.handle("sin(30)")).contains("Answer   1/2"));
    s.handle("/angle radians");
    let text = output(s.handle("sin(30)"));
    assert!(text.contains("~= -0.988031624"), "{text}");
    assert!(output(s.handle("sin(pi/6)")).contains("Answer   1/2"));
    s.handle("/angle degrees");
    assert!(output(s.handle("sin(30)")).contains("Answer   1/2"));
}

#[test]
fn history_lists_and_reruns_calculations() {
    let mut s = session();
    s.handle("2 + 2");
    s.handle("2 + 2");
    s.handle("3 * 3");
    s.handle("1 / 0");
    assert_eq!(s.history(), ["2 + 2", "3 * 3"]);
    let list = output(s.handle("/history"));
    assert!(list.contains("2 + 2") && list.contains("3 * 3"));
    let rerun = output(s.handle("/history 2"));
    assert!(rerun.contains("Answer   9"));
    assert!(matches!(s.handle("/history 9"), Reply::Error(_)));
    s.handle("/history clear");
    assert!(s.history().is_empty());
}

#[test]
fn steps_setting_hides_working() {
    let mut s = session();
    s.handle("/steps off");
    let text = output(s.handle("2 + 3 * 4"));
    assert!(!text.contains("3 * 4 = 12"));
    assert!(text.contains("Answer   14"));
}

#[test]
fn unicode_and_notation_settings() {
    let mut s = solver_session();
    s.handle("/format sci");
    let text = output(s.handle("sqrt(2) * 1000000"));
    assert!(text.contains("e6"), "{text}");
}

#[test]
fn all_new_settings_persist() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut s = Session::new(Settings::default(), Some(path.clone()), Capabilities::PLAIN);
    s.handle("/angle radians");
    s.handle("/format sci");
    s.handle("/steps off");
    s.handle("/color never");
    let saved = Settings::load(&path).unwrap();
    assert_eq!(saved.angle.name(), "radians");
    assert_eq!(saved.notation.name(), "scientific");
    assert!(!saved.steps);
    // A new session starts from the saved file.
    let restarted = Session::new(saved, Some(path), Capabilities::PLAIN);
    assert_eq!(restarted.settings().angle.name(), "radians");
}

#[test]
fn clear_and_help_commands() {
    let mut s = session();
    assert_eq!(s.handle("/clear"), Reply::Clear);
    let help = output(s.handle("/help"));
    for cmd in ["/mode", "/angle", "/history", "/steps", "/clear", "/exit"] {
        assert!(help.contains(cmd), "help should mention {cmd}");
    }
}

#[test]
fn one_run_overrides_are_not_saved_to_the_config() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let saved = Settings::default();
    let overridden = Settings {
        unicode: calc_nexus::config::Detect::Never,
        precision: 3,
        ..saved.clone()
    };
    let mut s =
        Session::new(overridden, Some(path.clone()), Capabilities::PLAIN).with_stored(saved);
    s.handle("/mode scientific");
    let written = Settings::load(&path).unwrap();
    assert_eq!(written.mode.name(), "Scientific");
    assert_eq!(
        written.precision, 10,
        "the --precision override must not be written"
    );
    assert_eq!(written.unicode, calc_nexus::config::Detect::Auto);
    // The active session still uses the override.
    assert_eq!(s.settings().precision, 3);
}

// ----- Stage 4 audit: robustness ---------------------------------------------------

#[test]
fn absurdly_deep_or_long_input_is_an_error_not_a_crash() {
    let mut s = session();
    let deep = format!("{}1{}", "(".repeat(500), ")".repeat(500));
    assert!(matches!(s.handle(&deep), Reply::Error(t) if t.contains("nested too deeply")));
    let signs = format!("{}1", "-".repeat(500));
    assert!(matches!(s.handle(&signs), Reply::Error(t) if t.contains("nested too deeply")));
    let long = format!("{}1", "1+".repeat(5000));
    assert!(matches!(s.handle(&long), Reply::Error(t) if t.contains("too long")));
    // The session still works afterwards.
    assert!(output(s.handle("1+1")).contains("Answer   2"));
}

#[test]
fn deep_but_allowed_input_still_evaluates() {
    let mut s = session();
    let nested = format!("{}1{}", "(".repeat(90), ")".repeat(90));
    assert!(output(s.handle(&nested)).contains("Answer   1"));
}

#[test]
fn errors_never_enter_history() {
    let mut s = session();
    s.handle("1/0");
    s.handle("2+");
    s.handle("2+2");
    assert_eq!(s.history(), ["2+2"]);
}

#[test]
fn long_sums_stay_responsive() {
    // Like the binary, run on a large stack: a long sum is a deep expression tree.
    let handle = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| {
            let mut s = session();
            let sum = format!("{}1", "1+".repeat(1500));
            let start = std::time::Instant::now();
            let text = output(s.handle(&sum));
            assert!(text.contains("Answer   1501"));
            // About 0.4 s in a release build; the bound only catches large regressions.
            assert!(start.elapsed() < std::time::Duration::from_secs(30));
        })
        .unwrap();
    handle.join().unwrap();
}

fn answer(s: &mut Session, line: &str) -> String {
    match s.handle(line) {
        Reply::Output(text) => text,
        Reply::Error(text) => panic!("{line}: {text}"),
        _ => panic!("{line}: no output"),
    }
}

#[test]
fn ans_reuses_the_previous_answer() {
    let mut s = session();
    let Reply::Error(text) = s.handle("ans + 1") else {
        panic!("expected error")
    };
    assert!(text.contains("no previous answer") || text.contains("there is none"));
    answer(&mut s, "2 + 3");
    assert!(answer(&mut s, "ans * 4").contains("Answer   20"));
    assert!(answer(&mut s, "ANS + 1").contains("Answer   21"));
}

#[test]
fn remainder_and_integer_functions() {
    let mut s = session();
    s.handle("/mode simple");
    for (input, expected) in [
        ("10 % 3", "Answer   1"),
        ("10 mod 3", "Answer   1"),
        ("-7 mod 3", "Answer   2"),
        ("gcd(12, 18)", "Answer   6"),
        ("lcm(4, 6)", "Answer   12"),
        ("20% of 50", "Answer   10"),
        ("5%", "Answer   0.05"),
    ] {
        assert!(answer(&mut s, input).contains(expected), "{input}");
    }
    s.handle("/mode scientific");
    assert!(answer(&mut s, "ncr(5, 2)").contains("Answer   10"));
    assert!(answer(&mut s, "npr(5, 2)").contains("Answer   20"));
}

#[test]
fn number_forms() {
    let mut s = session();
    assert!(answer(&mut s, "2 ** 10").contains("Answer   1024"));
    assert!(answer(&mut s, "0x1F + 0b101").contains("Answer   36"));
    assert!(answer(&mut s, "1_000 + 5").contains("Answer   1005"));
    let Reply::Error(text) = s.handle("1,000 + 5") else {
        panic!("expected error")
    };
    assert!(text.contains("1_000"));
}

#[test]
fn spoken_forms_mean_the_same_as_the_call_forms() {
    let pairs = [
        ("x^2 - 5x + 6 factor", "factor(x^2 - 5x + 6)"),
        ("solve for x: 2x+1=5", "solve(2x+1=5, x)"),
        ("limit sin(x)/x as x->0", "limit(sin(x)/x, x, 0)"),
        ("lim x->0 sin(x)/x", "limit(sin(x)/x, x, 0)"),
        ("mean of 1,2,3", "mean(1, 2, 3)"),
        ("stdev 2 4 4 5 9", "stdev(2, 4, 4, 5, 9)"),
        ("hex 255", "255 to hex"),
        ("binary 10", "10 to binary"),
        ("solve x^2-5x+6", "x^2-5x+6 = 0"),
    ];
    for (spoken, plain) in pairs {
        let answer = |line: &str| {
            let text = output(session().handle(line));
            text.lines()
                .skip_while(|l| !l.contains("Answer") && !l.contains("ANSWER"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let (a, b) = (answer(spoken), answer(plain));
        assert!(!a.is_empty(), "no answer for `{spoken}`");
        assert_eq!(a, b, "`{spoken}` should answer like `{plain}`");
    }
}

#[test]
fn typing_savers_give_the_same_answer_as_the_long_form() {
    let pairs = [
        ("circle_area(3)", "circle_area(r = 3)"),
        ("slope(0, 0, 2, 4)", "slope(x1 = 0, y1 = 0, x2 = 2, y2 = 4)"),
        ("hypot(3, 4)", "sqrt(3^2 + 4^2)"),
        ("pct(5, 20)", "5 / 20 * 100"),
        ("avg(2, 4, 9)", "mean(2, 4, 9)"),
        ("is 97 prime", "isprime(97)"),
        ("prime factors of 360", "factors(360)"),
        ("2 tau", "2 * (2 pi)"),
    ];
    let answer = |line: &str| {
        let text = output(session().handle(line));
        text.lines()
            .skip_while(|l| !l.contains("Answer") && !l.contains("ANSWER"))
            .take(2)
            .map(|l| l.split("Check").next().unwrap_or(l).trim().to_string())
            .collect::<Vec<_>>()
            .join("|")
    };
    for (short, long) in pairs {
        assert_eq!(answer(short), answer(long), "`{short}` vs `{long}`");
    }
}

#[test]
fn helpers_report_the_wrong_number_of_values() {
    let Reply::Error(text) = session().handle("hypot(3)") else {
        panic!("expected an error")
    };
    assert!(text.contains("takes 2 values: hypotenuse(a, b)"));
    let Reply::Error(text) = session().handle("circle_area(3, 4)") else {
        panic!("expected an error")
    };
    assert!(text.contains("too many values"));
}
