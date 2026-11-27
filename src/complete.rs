//! Ranked completion: what to offer for the letters typed so far.
//!
//! Matches are ordered the way an editor does it: names that start with the letters first, then
//! names whose words start with them (`ctf` finds `celsius_to_fahrenheit`), then names that
//! contain them, then names that hold them in order (`hyp` is also in `hypotenuse`, `cfht` is
//! in `celsius_to_fahrenheit`).

use crate::shortcuts;

/// One thing that can be typed.
pub struct Candidate {
    pub name: String,
    /// How it is called, such as `hypotenuse(a, b)`; just the name when it takes no brackets.
    pub signature: String,
    /// A few words on what it does; may be empty.
    pub meaning: String,
    /// Whether choosing it should add the opening bracket.
    pub called: bool,
}

/// How well `query` matches `name`: lower is better, `None` is no match.
pub fn score(query: &str, name: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    if name.starts_with(query) {
        return Some(0);
    }
    if initials_match(query, name) {
        return Some(1);
    }
    if name.split('_').any(|w| w.starts_with(query)) {
        return Some(2);
    }
    if name.contains(query) {
        return Some(3);
    }
    in_order(query, name).then_some(4)
}

/// `ctf` against `celsius_to_fahrenheit`: each letter starts the next word.
fn initials_match(query: &str, name: &str) -> bool {
    let initials: String = name.split('_').filter_map(|w| w.chars().next()).collect();
    initials.len() > 1 && initials.starts_with(query)
}

fn in_order(query: &str, name: &str) -> bool {
    let mut letters = name.chars();
    query.chars().all(|q| letters.any(|c| c == q))
}

/// Candidates matching `query`, best first. Names are unique; `limit` caps the list.
pub fn rank(query: &str, candidates: Vec<Candidate>, limit: usize) -> Vec<Candidate> {
    let query = query.to_lowercase();
    let mut scored: Vec<(u8, Candidate)> = candidates
        .into_iter()
        .filter_map(|c| score(&query, &c.name).map(|s| (s, c)))
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sa.cmp(sb)
            .then(
                a.meaning
                    .starts_with("same as")
                    .cmp(&b.meaning.starts_with("same as")),
            )
            .then(a.name.len().cmp(&b.name.len()))
            .then(a.name.cmp(&b.name))
    });
    scored.into_iter().map(|(_, c)| c).take(limit).collect()
}

/// Everything a calculation line can start a word with.
pub fn catalog(
    called: &[&str],
    words: &[&str],
    templates: &dyn Fn(&str) -> Option<String>,
) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for helper in shortcuts::HELPERS {
        let signature = format!("{}({})", helper.name, helper.params.join(", "));
        out.push(Candidate {
            name: helper.name.to_string(),
            signature,
            meaning: helper.meaning.to_string(),
            called: true,
        });
        for alias in helper.aliases {
            out.push(Candidate {
                name: (*alias).to_string(),
                signature: format!("{alias}({})", helper.params.join(", ")),
                meaning: format!("same as {}", helper.name),
                called: true,
            });
        }
    }
    for (alias, target, _) in shortcuts::ALIASES {
        out.push(Candidate {
            name: (*alias).to_string(),
            signature: format!("{alias}(…)"),
            meaning: format!("same as {target}"),
            called: true,
        });
    }
    for constant in shortcuts::CONSTANTS {
        out.push(Candidate {
            name: constant.name.to_string(),
            signature: constant.name.to_string(),
            meaning: constant.meaning.to_string(),
            called: false,
        });
    }
    for (name, _) in crate::engine::numtheory::NAMES {
        out.push(Candidate {
            name: (*name).to_string(),
            signature: format!("{name}(n)"),
            meaning: String::new(),
            called: true,
        });
    }
    for name in crate::mode::all_names() {
        let is_called = called.contains(&name);
        out.push(Candidate {
            name: name.to_string(),
            signature: templates(name).map_or_else(|| name.to_string(), |t| format!("{name}{t}")),
            meaning: String::new(),
            called: is_called,
        });
    }
    for word in words {
        out.push(Candidate {
            name: (*word).to_string(),
            signature: templates(word)
                .map_or_else(|| (*word).to_string(), |t| format!("{word}{t}")),
            meaning: String::new(),
            called: false,
        });
    }
    // The first entry for a name wins: helpers carry the best signature and meaning.
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.name.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_beats_initials_beats_contains() {
        assert_eq!(score("hyp", "hypotenuse"), Some(0));
        assert_eq!(score("ctf", "celsius_to_fahrenheit"), Some(1));
        assert_eq!(score("fahr", "celsius_to_fahrenheit"), Some(2));
        assert_eq!(score("sius", "celsius_to_fahrenheit"), Some(3));
        assert_eq!(score("cfht", "celsius_to_fahrenheit"), Some(4));
        assert_eq!(score("zzz", "hypotenuse"), None);
    }

    #[test]
    fn ranking_puts_the_closest_name_first() {
        let names = |q: &str| -> Vec<String> {
            rank(q, catalog(&[], &[], &|_| None), 10)
                .into_iter()
                .map(|c| c.name)
                .collect()
        };
        assert!(names("hypot").iter().any(|n| n == "hypotenuse"));
        assert!(names("ctf").contains(&"celsius_to_fahrenheit".to_string()));
        assert_eq!(names("is_pr")[0], "is_prime");
    }

    #[test]
    fn every_candidate_is_listed_once() {
        let all = catalog(&[], &[], &|_| None);
        let mut names: Vec<_> = all.iter().map(|c| c.name.clone()).collect();
        let before = names.len();
        names.sort();
        names.dedup();
        assert_eq!(before, names.len());
    }
}
