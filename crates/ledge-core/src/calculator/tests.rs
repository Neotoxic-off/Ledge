//! Tests of the calculator.

use proptest::prelude::*;

use super::tape::MAX_ENTRIES;
use super::*;
use crate::testing::{TestResult, close};

const RESULTS: &[(&str, f64)] = &[
    ("1 + 2 * 3", 7.0),
    ("(1 + 2) * 3", 9.0),
    ("8 / 4 / 2", 1.0),
    ("2^3^2", 512.0),
    ("-2^2", -4.0),
    ("2^-1", 0.5),
    ("2 * -3", -6.0),
    ("--3", 3.0),
    (".5 + 1.", 1.5),
    ("15% of 249", 37.35),
    ("15% OF (200 + 49)", 37.35),
    ("249 + 15%", 286.35),
    ("249 - 10%", 224.1),
    ("5% + 3%", 0.08),
    ("200 * 10%", 20.0),
    ("10 + 15% of 200", 40.0),
    ("1,234.5 × 2 ÷ 1", 2469.0),
    ("2e3 + 1E-1", 2000.1),
    ("0.1 + 0.2 - 0.3", 0.0),
];

const ERRORS: &[(&str, CalcError)] = &[
    ("  ", CalcError::Empty),
    ("1 +", CalcError::Unfinished),
    ("(1 + 2", CalcError::Unclosed),
    ("1 + 2)", CalcError::Unexpected(')')),
    ("(1 2)", CalcError::Unexpected('2')),
    ("2 & 3", CalcError::Unexpected('&')),
    ("hello", CalcError::Unexpected('h')),
    ("1.2.3", CalcError::BadNumber),
    (".", CalcError::BadNumber),
    ("1,5", CalcError::BadNumber),
    ("1.5,000", CalcError::BadNumber),
    ("3 of 4", CalcError::OfNeedsPercent),
    ("1 / 0", CalcError::DivisionByZero),
    ("0^-1", CalcError::DivisionByZero),
    ("9^9^9", CalcError::TooLarge),
    ("1e999", CalcError::TooLarge),
    ("(-8)^0.5", CalcError::Undefined),
    ("ans + 1", CalcError::NoPrevious),
];

const SHOWN: &[(f64, &str, &str)] = &[
    (0.1 + 0.2, "0.3", "0.3"),
    (100.0 - 99.9, "0.1", "0.1"),
    (1.0 / 3.0, "0.3333333333", "0.3333333333"),
    (1_234_567.5, "1234567.5", "1,234,567.5"),
    (-1234.0, "-1234", "-1,234"),
    (-123.0, "-123", "-123"),
    (-0.0, "0", "0"),
    (1e21, "1e21", "1e21"),
    (0.000_123, "0.000123", "0.000123"),
    (0.000_000_012, "1.2e-8", "1.2e-8"),
];

#[test]
fn evaluate_computes() -> TestResult {
    for (input, expected) in RESULTS {
        let result = evaluate(input).map_err(|error| format!("{input}: {error}"))?;
        assert!(close(result.value(), *expected), "{input} = {result}");
    }
    Ok(())
}

#[test]
fn evaluate_reports_what_is_wrong() {
    for (input, expected) in ERRORS {
        assert_eq!(evaluate(input), Err(*expected), "{input}");
    }
}

#[test]
fn evaluate_is_bounded() {
    let too_long = "1".repeat(MAX_LENGTH + 1);
    assert_eq!(evaluate(&too_long), Err(CalcError::TooLong));
    assert_eq!(evaluate(&"(".repeat(200)), Err(CalcError::TooDeep));
    assert_eq!(evaluate(&"-".repeat(200)), Err(CalcError::TooDeep));
}

#[test]
fn evaluate_query_ignores_text_that_is_not_a_calculation() {
    for input in [
        "",
        "42",
        "-42",
        "1e5",
        "7-zip",
        "notepad++",
        "c/c++",
        "2 +",
        "100%x",
    ] {
        assert_eq!(evaluate_query(input), None, "{input}");
    }
    let result = evaluate_query("15% of 249");
    assert!(result.is_some_and(|number| close(number.value(), 37.35)));
}

#[test]
fn numbers_are_tidy() {
    for (value, plain, shown) in SHOWN {
        let number = Number::new(*value);
        assert_eq!(number.to_plain(), *plain);
        assert_eq!(number.to_string(), *shown);
    }
}

#[test]
fn tape_reuses_the_last_result() -> TestResult {
    let mut tape = Tape::default();
    for input in ["+ 5", "- 8", "^2", "ans * 1000"] {
        tape.push(input)?;
    }
    assert_eq!(tape.push("1 /"), Err(CalcError::Unfinished));
    let entries: Vec<String> = tape
        .entries()
        .map(|entry| format!("{} = {}", entry.expression, entry.result))
        .collect();
    let expected = ["+ 5 = 5", "5 - 8 = -3", "(-3) ^2 = 9", "ans * 1000 = 9,000"];
    assert_eq!(entries, expected);
    tape.clear();
    assert_eq!(tape.push("ans"), Err(CalcError::NoPrevious));
    Ok(())
}

#[test]
fn tape_is_bounded() -> TestResult {
    let mut tape = Tape::default();
    for _ in 0..=MAX_ENTRIES {
        tape.push("1")?;
    }
    assert_eq!(tape.entries().count(), MAX_ENTRIES);
    Ok(())
}

proptest! {
    #[test]
    fn evaluate_never_panics(input in any::<String>(), maths in "[-0-9+*/^%()., eofans]{0,60}") {
        prop_assert!(evaluate_query(&input).is_none_or(|number| number.value().is_finite()));
        if let Ok(number) = evaluate(&maths) {
            prop_assert!(number.value().is_finite());
        }
    }

    #[test]
    fn shown_numbers_can_be_typed_again(value in -1e18_f64..1e18) {
        let again = evaluate(&Number::new(value).to_string());
        let tolerance = 1e-9 * value.abs().max(1.0);
        prop_assert!(again.is_ok_and(|again| (again.value() - value).abs() <= tolerance));
    }
}
