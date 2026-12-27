//! Canonical JSON (RFC 8785): number and string forms, key order, and the fixed point of
//! reserialization.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod common;

use common::*;
use dutchman_board_core::Budget;
use dutchman_board_format_neutral::{canonical_bytes, format_f64, parse_value, pretty_bytes};
use serde_json::{json, Value};

fn canon(v: &Value) -> String {
    String::from_utf8(canonical_bytes(v, u64::MAX).unwrap()).unwrap()
}

#[test]
fn numbers_use_the_ecmascript_form() {
    let cases: &[(f64, &str)] = &[
        (0.0, "0"),
        (-0.0, "0"),
        (1.0, "1"),
        (-1.0, "-1"),
        (100.0, "100"),
        (4.5, "4.5"),
        (0.5, "0.5"),
        (0.000001, "0.000001"),
        (0.0000001, "1e-7"),
        (1e21, "1e+21"),
        (1e20, "100000000000000000000"),
        (123456789012345680000.0, "123456789012345680000"),
        (9007199254740992.0, "9007199254740992"),
        (0.1 + 0.2, "0.30000000000000004"),
        (5e-324, "5e-324"),
        (1.7976931348623157e308, "1.7976931348623157e+308"),
        (-2.5e-10, "-2.5e-10"),
        (12.5, "12.5"),
    ];
    for (value, want) in cases {
        assert_eq!(format_f64(*value).as_deref(), Some(*want), "{value:e}");
    }
    assert_eq!(format_f64(f64::NAN), None);
    assert_eq!(format_f64(f64::INFINITY), None);
}

#[test]
fn a_number_parses_back_to_the_same_binary64_value() {
    for value in [
        0.1,
        1.0 / 3.0,
        2.0f64.sqrt(),
        1e-7,
        123456.789e3,
        5e-324,
        1.7976931348623157e308,
        -0.000123,
    ] {
        let text = format_f64(value).unwrap();
        let back: f64 = text.parse().unwrap();
        assert_eq!(back.to_bits(), value.to_bits(), "{text}");
    }
}

#[test]
fn integers_keep_their_exact_digits() {
    assert_eq!(
        canon(&json!(18446744073709551615u64)),
        "18446744073709551615"
    );
    assert_eq!(
        canon(&json!(-9223372036854775808i64)),
        "-9223372036854775808"
    );
    assert_eq!(canon(&json!(0)), "0");
}

#[test]
fn keys_sort_by_utf16_code_units_and_whitespace_is_gone() {
    let value = parse_value(
        br#"{ "b": 1, "a": [ true , null ], "\u20ac": "x", "\ud83d\ude00": 2, "\uff5e": 3 }"#,
        &Budget::default(),
    )
    .unwrap();
    // U+1F600 is the surrogate pair D83D DE00, which sorts before U+FF5E in UTF-16 order even
    // though it is the larger code point.
    assert_eq!(
        canon(&value),
        "{\"a\":[true,null],\"b\":1,\"\u{20ac}\":\"x\",\"\u{1F600}\":2,\"\u{ff5e}\":3}"
    );
}

#[test]
fn strings_escape_only_what_json_requires() {
    let value = Value::String("a\"b\\c/d\u{8}\u{c}\n\r\t\u{1f}\u{7f}é€😀".to_string());
    assert_eq!(
        canon(&value),
        "\"a\\\"b\\\\c/d\\b\\f\\n\\r\\t\\u001f\u{7f}é€😀\""
    );
}

#[test]
fn canonical_bytes_of_canonical_bytes_are_identical() {
    let budget = Budget::default();
    for name in valid_names() {
        let value = valid_value(&name);
        let once = canonical_bytes(&value, budget.max_output_bytes).unwrap();
        let reparsed = parse_value(&once, &budget).unwrap();
        let twice = canonical_bytes(&reparsed, budget.max_output_bytes).unwrap();
        assert_eq!(once, twice, "{name}");
    }
}

#[test]
fn the_pretty_form_is_the_same_data_with_the_same_key_order() {
    let budget = Budget::default();
    let value = valid_value("two-layer-board");
    let pretty = pretty_bytes(&value, budget.max_output_bytes).unwrap();
    assert!(pretty.ends_with(b"\n"));
    let reparsed = parse_value(&pretty, &budget).unwrap();
    assert_eq!(
        canonical_bytes(&reparsed, budget.max_output_bytes).unwrap(),
        canonical_bytes(&value, budget.max_output_bytes).unwrap()
    );
}

#[test]
fn the_output_limit_refuses_instead_of_truncating() {
    let value = valid_value("two-layer-board");
    let refusal = canonical_bytes(&value, 100).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn negative_zero_in_a_document_is_written_as_positive_zero() {
    let mut value = valid_value("minimal");
    value["x"] = serde_json::Number::from_f64(-0.0).map_or(Value::Null, Value::Number);
    assert_eq!(canon(&value).matches("\"x\":0").count(), 1);
}

#[test]
fn a_string_without_escapes_is_written_as_it_is_and_counted() {
    let value = json!("é / €");
    assert_eq!(canon(&value), "\"é / €\"");
    let size = canon(&value).len() as u64;
    assert!(canonical_bytes(&value, size).is_ok());
    assert!(canonical_bytes(&value, size - 1).is_err());
}
