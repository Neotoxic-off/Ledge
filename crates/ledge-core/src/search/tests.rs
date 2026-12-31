//! Tests of the search.

use super::*;

const NEVER: UseCount = UseCount(0);

fn ranked<'a>(names: &[(&'a str, Category, UseCount)], query: &str) -> Vec<&'a str> {
    let mut index = SearchIndex::default();
    for (name, category, uses) in names {
        index.push(name, *category, *uses);
    }
    let found = index.search(query, names.len());
    found.iter().map(|id| names[id.0].0).collect()
}

#[test]
fn better_kinds_of_match_come_first() {
    let names = [
        "mad nice nut",
        "xxnote",
        "My Notes",
        "Notepad",
        "note",
        "nice old tune",
        "nothing",
    ]
    .map(|name| (name, Category::File, NEVER));
    let expected = ["note", "Notepad", "My Notes", "xxnote", "nice old tune"];
    assert_eq!(ranked(&names, "NOTE"), expected);
}

#[test]
fn initials_words_accents_and_camel_case_match() {
    let cases = [
        ("vsc", "Visual Studio Code"),
        ("code vis", "Visual Studio Code"),
        ("elephant", "Bel Éléphant.txt"),
        ("Télé", "television"),
        ("shell", "PowerShell"),
        ("vscde", "Visual Studio Code"),
        ("10", "Windows10"),
    ];
    for (query, name) in cases {
        let found = ranked(&[(name, Category::App, NEVER)], query);
        assert_eq!(found, [name], "{query}");
    }
}

#[test]
fn unrelated_and_empty_queries_find_nothing() {
    for query in ["xyz", "", "  "] {
        let found = ranked(&[("Notepad", Category::App, NEVER)], query);
        assert!(found.is_empty(), "{query:?}");
    }
}

#[test]
fn category_and_habits_break_ties() {
    let names = [
        ("Paint.txt", Category::File, NEVER),
        ("Paint 3D", Category::App, NEVER),
        ("Paint.NET", Category::App, UseCount(30)),
    ];
    let expected = ["Paint.NET", "Paint 3D", "Paint.txt"];
    assert_eq!(ranked(&names, "pai"), expected);
}

#[test]
fn record_use_moves_a_candidate_up() {
    let mut index = SearchIndex::default();
    assert!(index.is_empty());
    let first = index.push("aa", Category::App, NEVER);
    let second = index.push("ab", Category::App, NEVER);
    assert_eq!(index.search("a", 1), [first]);
    index.record_use(second);
    index.record_use(CandidateId(99));
    assert_eq!(index.search("a", 1), [second]);
}

#[test]
fn twenty_thousand_names_are_ranked_and_limited() {
    let mut index = SearchIndex::default();
    for number in 0..20_000 {
        let name = format!("Quarterly Report {number} final.docx");
        index.push(&name, Category::File, NEVER);
    }
    let app = index.push("Reporter", Category::App, UseCount(3));
    let start = std::time::Instant::now();
    let found = index.search("report", 8);
    let fuzzy = index.search("qrpfnl", 8);
    println!("two searches of 20,000 names: {:?}", start.elapsed());
    assert_eq!((found.len(), fuzzy.len()), (8, 8));
    assert_eq!(found[0], app);
    assert_eq!(index.len(), 20_001);
}
