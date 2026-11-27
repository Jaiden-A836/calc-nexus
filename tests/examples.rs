//! Every example shown by `/examples` must work as written.

use calc_nexus::config::Settings;
use calc_nexus::examples::TOPICS;
use calc_nexus::session::{Reply, Session};
use calc_nexus::terminal::Capabilities;

fn session() -> Session {
    Session::new(Settings::default(), None, Capabilities::PLAIN)
}

#[test]
fn every_example_runs_without_error() {
    for topic in TOPICS {
        let mut s = session();
        for item in topic.items {
            match s.handle(item.input) {
                Reply::Output(text) => {
                    assert!(!text.trim().is_empty(), "{}: empty output", item.input);
                    assert!(
                        !text.contains("CHECK FAILED"),
                        "{}: the check failed\n{text}",
                        item.input
                    );
                }
                other => panic!("{} ({}): {other:?}", item.input, topic.name),
            }
        }
    }
}

#[test]
fn topics_are_listed_and_findable() {
    let mut s = session();
    let Reply::Output(text) = s.handle("/examples") else {
        panic!("no overview")
    };
    for topic in TOPICS {
        assert!(
            text.contains(topic.name),
            "{} missing from /examples",
            topic.name
        );
        let Reply::Output(page) = s.handle(&format!("/examples {}", topic.name)) else {
            panic!("no page for {}", topic.name)
        };
        assert!(page.contains(topic.items[0].input));
    }
    assert!(matches!(s.handle("/examples nonsense"), Reply::Error(_)));
    assert!(matches!(s.handle("/examples chem"), Reply::Output(_)));
}

#[test]
fn every_reference_line_runs_and_every_name_is_found() {
    use calc_nexus::reference::all_cards;
    let mut s = session();
    for card in all_cards() {
        match s.handle(&card.try_it) {
            Reply::Output(text) => {
                assert!(!text.contains("CHECK FAILED"), "{}", card.try_it);
            }
            other => panic!("{} ({:?}): {other:?}", card.try_it, card.names),
        }
        for name in &card.names {
            let Reply::Output(text) = s.handle(&format!("/ref {name}")) else {
                panic!("/ref {name} found nothing")
            };
            assert!(
                text.contains(&card.try_it) || text.contains(&card.names[0]),
                "/ref {name} should show its card"
            );
        }
    }
}

#[test]
fn ref_covers_formulas_units_and_misses() {
    let mut s = session();
    let Reply::Output(text) = s.handle("/ref ideal_gas") else {
        panic!("formula page")
    };
    assert!(text.contains("P*V = n*R*T"));
    let Reply::Output(text) = s.handle("/ref kg") else {
        panic!("unit page")
    };
    assert!(text.contains("mass"));
    let Reply::Error(text) = s.handle("/ref sinn") else {
        panic!("miss")
    };
    assert!(text.contains("did you mean") && text.contains("sin"));
    assert!(matches!(s.handle("/ref"), Reply::Output(_)));
}

/// Keep `/ref` complete: every function, command, constant and formula the calculator knows must
/// have a page. Add a card to `src/reference.rs` (or a row to `src/shortcuts.rs`, which feeds
/// `/ref` by itself) when this fails.
#[test]
fn every_known_name_has_a_reference_page() {
    let mut s = session();
    let missing: Vec<&str> = calc_nexus::mode::all_names()
        .into_iter()
        .filter(|name| !matches!(s.handle(&format!("/ref {name}")), Reply::Output(_)))
        .collect();
    assert!(
        missing.is_empty(),
        "no /ref page for: {}. Add a card in src/reference.rs",
        missing.join(", ")
    );
}
