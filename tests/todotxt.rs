use my_todo::todotxt::{self, ParsedTask};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    input: String,
    parsed: ParsedTask,
    canonical: String,
}

fn cases() -> Vec<Case> {
    serde_json::from_str(include_str!("fixtures/todotxt_cases.json")).unwrap()
}

#[test]
fn parses_fixtures() {
    for case in cases() {
        assert_eq!(
            todotxt::parse(&case.input),
            case.parsed,
            "case: {}",
            case.name
        );
    }
}

#[test]
fn serialises_to_canonical_form() {
    for case in cases() {
        assert_eq!(
            todotxt::format(&case.parsed),
            case.canonical,
            "case: {}",
            case.name
        );
    }
}

#[test]
fn canonical_form_round_trips() {
    for case in cases() {
        assert_eq!(
            todotxt::parse(&case.canonical),
            case.parsed,
            "case: {}",
            case.name
        );
    }
}

#[test]
fn private_detection_is_case_insensitive() {
    assert!(todotxt::parse("Gift @Private").is_private());
    assert!(!todotxt::parse("Gift @privately").is_private());
}
