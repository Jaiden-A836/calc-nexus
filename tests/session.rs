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
    assert!(banner.contains("Mode       Simple"));
    assert!(banner.contains("Auto       ON"));
    assert!(banner.contains("Precision  10 decimal places"));
    assert!(banner.contains("Enter an expression or /help."));
}

#[test]
fn calculates_with_working_and_answer() {
    let text = output(session().handle("(1 + 2) * 3"));
    assert!(text.contains("= 3 * 3"));
    assert!(text.contains("Answer  9"));
}

#[test]
fn mode_gating_and_auto_suggestion() {
    let mut s = session();
    let Reply::Error(text) = s.handle("sin(1)") else {
        panic!("expected error")
    };
    assert!(text.contains("requires Scientific"));
    assert!(text.contains("Auto: try /mode scientific"));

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
    assert!(output(s.handle("200 + 10%")).contains("Answer  200.1"));
    s.handle("/auto on");
    assert!(output(s.handle("200 + 10%")).contains("Answer  220"));
}

#[test]
fn precision_command_changes_approximations() {
    let mut s = session();
    s.handle("/precision 3");
    assert!(output(s.handle("2/3")).contains("~= 0.667 (3 d.p.)"));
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
