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
