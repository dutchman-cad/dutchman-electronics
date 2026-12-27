//! Milestone 1 exit criteria, part two: hostile inputs refuse safely. Every limit is checked
//! before work, a refusal carries a stable code, and nothing panics.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod common;

use common::*;
use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_neutral::{decode, dump, encode, parse_value};
use dutchman_board_model::{check, Document, Point};

fn refusal_code(bytes: &[u8], budget: &Budget) -> String {
    decode(bytes, budget).unwrap_err().code
}

fn minimal_bytes() -> Vec<u8> {
    read("valid/minimal.json")
}

#[test]
fn empty_and_truncated_input_refuse() {
    let budget = Budget::default();
    assert_eq!(refusal_code(b"", &budget), "decode.syntax");
    let full = read("valid/two-layer-board.json");
    for cut in [1, 10, full.len() / 3, full.len() / 2, full.len() - 3] {
        let code = refusal_code(full.get(..cut).unwrap(), &budget);
        assert_eq!(code, "decode.syntax", "cut at {cut}");
    }
}

#[test]
fn a_byte_order_mark_invalid_utf8_and_trailing_bytes_refuse() {
    let budget = Budget::default();
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend(minimal_bytes());
    assert_eq!(refusal_code(&with_bom, &budget), "decode.bom");
    assert_eq!(refusal_code(&[b'{', 0xFF, b'}'], &budget), "decode.utf8");
    let mut trailing = minimal_bytes();
    trailing.extend(b" {}");
    assert_eq!(refusal_code(&trailing, &budget), "decode.syntax");
}

#[test]
fn duplicate_keys_refuse_at_any_depth() {
    let budget = Budget::default();
    let top =
        br#"{"format":"name.pcb","format":"name.pcb","format_version":"1.0","project":{"id":"p"}}"#;
    assert_eq!(refusal_code(top, &budget), "decode.duplicate_key");
    let deep = br#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p","id":"q"}}"#;
    assert_eq!(refusal_code(deep, &budget), "decode.duplicate_key");
    let in_array = br#"{"a":[{"k":1,"k":2}]}"#;
    assert_eq!(
        parse_value(in_array, &budget).unwrap_err().code,
        "decode.duplicate_key"
    );
}

#[test]
fn deep_nesting_refuses_before_parsing() {
    let budget = Budget::default();
    for depth in [65usize, 1000, 100_000] {
        let mut text = vec![b'['; depth];
        text.extend(vec![b']'; depth]);
        let refusal = decode(&text, &budget).unwrap_err();
        assert_eq!(refusal.code, "budget.max_depth", "depth {depth}");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
    // Brackets inside strings do not count.
    let quoted = br#"{"a":"[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[["}"#;
    assert!(parse_value(quoted, &budget).is_ok());
    // A smaller caller limit wins over the codec default.
    let small = Budget {
        max_depth: 3,
        ..Budget::default()
    };
    assert_eq!(
        parse_value(b"[[[[1]]]]", &small).unwrap_err().code,
        "budget.max_depth"
    );
    assert!(parse_value(b"[[[1]]]", &small).is_ok());
}

#[test]
fn size_count_and_string_limits_refuse() {
    let small = Budget {
        max_input_bytes: 10,
        ..Budget::default()
    };
    assert_eq!(
        refusal_code(&minimal_bytes(), &small),
        "budget.max_input_bytes"
    );

    let few_values = Budget {
        max_values: 5,
        ..Budget::default()
    };
    assert_eq!(
        parse_value(b"[1,2,3,4,5,6,7]", &few_values)
            .unwrap_err()
            .code,
        "budget.max_values"
    );

    let few_entries = Budget {
        max_collection_entries: 3,
        ..Budget::default()
    };
    assert_eq!(
        parse_value(b"[1,2,3,4]", &few_entries).unwrap_err().code,
        "budget.max_collection_entries"
    );
    assert_eq!(
        parse_value(br#"{"a":1,"b":2,"c":3,"d":4}"#, &few_entries)
            .unwrap_err()
            .code,
        "budget.max_collection_entries"
    );
    assert!(parse_value(b"[1,2,3]", &few_entries).is_ok());

    let short_strings = Budget {
        max_string_bytes: 4,
        ..Budget::default()
    };
    assert_eq!(
        parse_value(br#"["abcde"]"#, &short_strings)
            .unwrap_err()
            .code,
        "budget.max_string_bytes"
    );
    assert_eq!(
        parse_value(br#"{"abcde":1}"#, &short_strings)
            .unwrap_err()
            .code,
        "budget.max_string_bytes"
    );
    assert!(parse_value(br#"["abcd"]"#, &short_strings).is_ok());
}

#[test]
fn a_wide_document_is_refused_by_count_not_by_running_out_of_memory() {
    // Half a million small values in one array, against a limit of one thousand.
    let mut text = String::from("[");
    for i in 0..500_000 {
        if i > 0 {
            text.push(',');
        }
        text.push('0');
    }
    text.push(']');
    let budget = Budget {
        max_collection_entries: 1000,
        ..Budget::default()
    };
    assert_eq!(
        parse_value(text.as_bytes(), &budget).unwrap_err().code,
        "budget.max_collection_entries"
    );
}

#[test]
fn the_wrong_format_version_or_shape_refuses_with_a_typed_reason() {
    let budget = Budget::default();
    let wrong_format = br#"{"format":"other","format_version":"1.0","project":{"id":"p"}}"#;
    let refusal = decode(wrong_format, &budget).unwrap_err();
    assert_eq!(
        (refusal.code.as_str(), refusal.kind),
        ("decode.format", RefusalKind::Unsupported)
    );

    let newer = br#"{"format":"name.pcb","format_version":"2.0","project":{"id":"p"}}"#;
    let refusal = decode(newer, &budget).unwrap_err();
    assert_eq!(
        (refusal.code.as_str(), refusal.kind),
        ("decode.version", RefusalKind::Unsupported)
    );

    let missing = br#"{"format":"name.pcb","project":{"id":"p"}}"#;
    assert_eq!(refusal_code(missing, &budget), "decode.version");

    for not_an_object in [&b"[]"[..], b"1", b"\"x\"", b"null", b"true"] {
        assert_eq!(refusal_code(not_an_object, &budget), "decode.shape");
    }
}

#[test]
fn unknown_core_fields_and_wrong_types_refuse() {
    let budget = Budget::default();
    let extra = br#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"bogus":1}"#;
    assert_eq!(refusal_code(extra, &budget), "decode.shape");
    let nested = br#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p","bogus":1}}"#;
    assert_eq!(refusal_code(nested, &budget), "decode.shape");
    let wrong_type = br#"{"format":"name.pcb","format_version":"1.0","project":{"id":7}}"#;
    assert_eq!(refusal_code(wrong_type, &budget), "decode.shape");
    let missing_project = br#"{"format":"name.pcb","format_version":"1.0"}"#;
    assert_eq!(refusal_code(missing_project, &budget), "decode.shape");
    let bad_variant = br#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p"},
        "boards":{"b":{"layers":{"l":{"kind":"not_a_kind","side":"top"}}}}}"#;
    assert_eq!(refusal_code(bad_variant, &budget), "decode.shape");
}

#[test]
fn numbers_with_no_binary64_value_refuse() {
    let budget = Budget::default();
    for number in ["1e999", "-1e999"] {
        let text = format!(
            r#"{{"format":"name.pcb","format_version":"1.0","project":{{"id":"p"}},"tolerances":{{"linear":{number},"angular":1}}}}"#
        );
        assert!(decode(text.as_bytes(), &budget).is_err(), "{number}");
    }
    for bad in [
        "NaN",
        "Infinity",
        "-Infinity",
        "0x10",
        "01",
        "1.",
        ".5",
        "+1",
    ] {
        let text = format!(
            r#"{{"format":"name.pcb","format_version":"1.0","project":{{"id":"p"}},"tolerances":{{"linear":{bad},"angular":1}}}}"#
        );
        assert!(decode(text.as_bytes(), &budget).is_err(), "{bad}");
    }
}

#[test]
fn a_non_finite_number_never_reaches_canonical_bytes() {
    let budget = Budget::default();
    let mut doc: Document = decode_valid("two-layer-board");
    doc.boards.get_mut("b1").unwrap().frame.origin = Point::new(f64::NAN, 0.0);
    let report = check(&doc, &budget).unwrap();
    assert!(report
        .findings
        .iter()
        .any(|f| f.code == "number.not_finite"));
    for refusal in [
        encode(&doc, &budget).unwrap_err(),
        dump(&doc, &budget).unwrap_err(),
    ] {
        assert_eq!(refusal.code, "encode.not_finite");
        assert_eq!(refusal.kind, RefusalKind::Invalid);
    }
    doc.boards.get_mut("b1").unwrap().frame.origin = Point::new(f64::INFINITY, 0.0);
    assert!(encode(&doc, &budget).is_err());
}

#[test]
fn the_output_limit_refuses_and_returns_no_partial_bytes() {
    let doc = decode_valid("two-layer-board");
    let budget = Budget {
        max_output_bytes: 200,
        ..Budget::default()
    };
    let refusal = encode(&doc, &budget).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
    assert_eq!(refusal.kind, RefusalKind::Budget);
    assert_eq!(
        dump(&doc, &budget).unwrap_err().code,
        "budget.max_output_bytes"
    );
}

#[test]
fn a_resource_that_declares_more_than_the_limit_is_refused_before_expansion() {
    let doc = decode_valid("two-layer-board");
    let mut big = doc.clone();
    big.resources.get_mut("res_model").unwrap().byte_length = 1_000_000_000;
    let budget = Budget {
        max_resource_bytes: 1000,
        ..Budget::default()
    };
    let err = check(&big, &budget).unwrap_err();
    assert_eq!(err.limit, "max_resource_bytes");
    assert_eq!(
        encode(&big, &budget).unwrap_err().code,
        "budget.max_resource_bytes"
    );

    // The total over all resources is limited as well.
    let total = Budget {
        max_total_resource_bytes: 5,
        ..Budget::default()
    };
    let err = check(&doc, &total).unwrap_err();
    assert_eq!(err.limit, "max_total_resource_bytes");
}

#[test]
fn validation_work_is_metered_and_exhaustion_is_a_refusal() {
    let doc = decode_valid("two-layer-board");
    let budget = Budget {
        max_work_units: 20,
        ..Budget::default()
    };
    let err = check(&doc, &budget).unwrap_err();
    assert_eq!(err.limit, "max_work_units");
    let refusal = encode(&doc, &budget).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
    assert_eq!(refusal.kind, RefusalKind::Budget);
}

#[test]
fn a_huge_polygon_cannot_burn_unbounded_time() {
    // Each long edge of this 20,000-point zigzag lies beside all others, so the
    // self-intersection test has to compare them pairwise; the meter stops it.
    let mut points = String::new();
    for i in 0..20_000 {
        let x = if i % 2 == 0 { 0 } else { 50 };
        points.push_str(&format!(r#"{{"x":{x},"y":{}}},"#, f64::from(i) * 0.002));
    }
    // The way back runs around the zigzag.
    points.push_str(r#"{"x":60,"y":39.998},{"x":60,"y":-1},{"x":-1,"y":-1}"#);
    let text = format!(
        r#"{{"format":"name.pcb","format_version":"1.0","project":{{"id":"p"}},"boards":{{"b":{{
            "layers":{{"c":{{"kind":"copper","side":"top"}}}},
            "footprints":{{"f":{{"pads":{{"p":{{"number":"1","position":{{"x":0,"y":0}},
              "padstack":{{"layers":{{"c":{{"state":"shape","shape":{{"type":"polygon","points":[{points}]}}}}}}}}}}}}}}}}}}}}}}"#
    );
    let budget = Budget {
        max_work_units: 1_000_000,
        ..Budget::default()
    };
    let doc = decode(text.as_bytes(), &budget).unwrap().document;
    let err = check(&doc, &budget).unwrap_err();
    assert_eq!(err.limit, "max_work_units");
}

#[test]
fn cyclic_groups_and_dangling_references_are_findings_not_loops() {
    let budget = Budget::default();
    let text = r#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":{"groups":{
        "a":{"members":[{"kind":"group","id":"b2"},{"kind":"group","id":"a"}]},
        "b2":{"members":[{"kind":"group","id":"c"}]},
        "c":{"members":[{"kind":"group","id":"a"}]}}}}}"#;
    let doc = decode(text.as_bytes(), &budget).unwrap().document;
    let report = check(&doc, &budget).unwrap();
    assert!(
        report.findings.iter().any(|f| f.code == "group.cycle"),
        "{:?}",
        report.findings
    );
}

#[test]
fn arbitrary_garbage_never_panics() {
    let budget = Budget {
        max_depth: 32,
        ..Budget::default()
    };
    let mut seed = 0x2545F4914F6CDD1Du64;
    let valid = read("valid/two-layer-board.json");
    for round in 0..300 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let mut bytes = valid.clone();
        // Flip a few bytes of a valid document, and sometimes cut it short.
        for k in 0..4u64 {
            let at = ((seed >> (k * 8)) as usize).wrapping_mul(2654435761) % bytes.len();
            if let Some(b) = bytes.get_mut(at) {
                *b = (seed >> (k * 5 + 3)) as u8;
            }
        }
        if round % 3 == 0 {
            bytes.truncate((seed as usize) % bytes.len());
        }
        let _ = decode(&bytes, &budget).map(|d| check(&d.document, &budget));
    }
}

#[test]
fn an_invalid_document_still_has_one_canonical_form() {
    let budget = Budget::default();
    for case in invalid_cases() {
        let bytes = serde_json::to_vec(&invalid_value(&case)).unwrap();
        let first = dump(&decode(&bytes, &budget).unwrap().document, &budget).unwrap();
        let again = decode(&first.bytes, &budget).unwrap().document;
        let second = dump(&again, &budget).unwrap();
        assert_eq!(first.bytes, second.bytes, "{}", case["name"]);
        assert!(encode(&again, &budget).is_err(), "{}", case["name"]);
    }
}
