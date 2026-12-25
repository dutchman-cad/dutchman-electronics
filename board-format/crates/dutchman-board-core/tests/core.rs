//! The notes and code registry, aggregation, findings, refusals, and budgets.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::collections::BTreeSet;

use dutchman_board_core::{
    finding_info, Budget, BudgetExceeded, CommandReport, Disposition, ExitCode, Finding,
    LossCounts, Note, NoteAggregator, Refusal, RefusalKind, Registry, RegistryError, Severity,
    Stage, WorkMeter, FINDING_CODES, NOTE_CODES, REPORT_VERSION,
};

/// The initial stable codes the specification reserves, in its table order.
const SPEC_CODES: [&str; 17] = [
    "source.opaque_retained",
    "source.unsupported_dropped",
    "source.recovery_applied",
    "layer.unmapped",
    "geometry.approximated",
    "numeric.quantized",
    "text.font_substituted",
    "text.variable_unresolved",
    "resource.unresolved",
    "resource.checksum_mismatch",
    "zone.fill_stale",
    "rule.opaque_retained",
    "target.feature_dropped",
    "target.intent_flattened",
    "target.setting_derived",
    "fidelity.invalidated",
    "legacy.unclassified",
];

#[test]
fn the_registry_holds_exactly_the_specified_codes() {
    let have: Vec<&str> = NOTE_CODES.iter().map(|c| c.code).collect();
    assert_eq!(have, SPEC_CODES);
    let unique: BTreeSet<&str> = have.iter().copied().collect();
    assert_eq!(unique.len(), have.len(), "a code is registered twice");
    for info in NOTE_CODES {
        assert!(!info.dispositions.is_empty(), "{}", info.code);
        assert!(!info.meaning.is_empty(), "{}", info.code);
        let (namespace, name) = info.code.split_once('.').unwrap();
        assert!(!namespace.is_empty() && !name.is_empty());
        assert!(
            info.code
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'_'),
            "{}",
            info.code
        );
    }
}

#[test]
fn a_note_starts_from_its_registered_default() {
    for info in NOTE_CODES {
        let note = Note::new(info.code, Stage::Decode, "message");
        assert_eq!(note.severity, info.severity, "{}", info.code);
        assert_eq!(
            Some(&note.disposition),
            info.dispositions.first(),
            "{}",
            info.code
        );
        assert_eq!(note.count, 1);
        Registry::core().check_note(&note).unwrap();
    }
    let loss = Note::new("target.feature_dropped", Stage::Encode, "x");
    assert_eq!(
        (loss.severity, loss.disposition),
        (Severity::Dropped, Disposition::Dropped)
    );
    let info = Note::new("source.opaque_retained", Stage::Decode, "x");
    assert_eq!(
        (info.severity, info.disposition),
        (Severity::Info, Disposition::RetainedOpaque)
    );
    let derived = Note::new("target.setting_derived", Stage::Encode, "x");
    assert_eq!(
        (derived.severity, derived.disposition),
        (Severity::Info, Disposition::Substituted)
    );
}

#[test]
fn an_unregistered_code_is_refused() {
    let note = Note::new("made.up_code", Stage::Check, "x");
    assert_eq!(
        Registry::core().check_note(&note),
        Err(RegistryError::Unregistered("made.up_code".into()))
    );
    assert!(!Registry::core().is_registered("made.up_code"));
    assert!(Registry::core().is_registered("layer.unmapped"));
}

#[test]
fn a_loss_cannot_be_demoted_to_pass_strict_mode() {
    for info in NOTE_CODES {
        if info.severity == Severity::Info {
            continue;
        }
        let mut note = Note::new(info.code, Stage::Encode, "x");
        note.severity = Severity::Info;
        assert!(
            matches!(
                Registry::core().check_note(&note),
                Err(RegistryError::Demoted { .. })
            ),
            "{} was demoted without a refusal",
            info.code
        );
    }
    // Raising a severity is allowed: a caller may call a loss worse than the default.
    let mut note = Note::new("layer.unmapped", Stage::Decode, "x");
    note.severity = Severity::Dropped;
    Registry::core().check_note(&note).unwrap();
}

#[test]
fn a_disposition_the_code_does_not_allow_is_refused() {
    let note =
        Note::new("layer.unmapped", Stage::Decode, "x").with_disposition(Disposition::Dropped);
    assert_eq!(
        Registry::core().check_note(&note),
        Err(RegistryError::DispositionNotAllowed {
            code: "layer.unmapped".into(),
            disposition: Disposition::Dropped
        })
    );
    let legacy =
        Note::new("legacy.unclassified", Stage::Decode, "x").with_disposition(Disposition::Dropped);
    Registry::core().check_note(&legacy).unwrap();
}

#[test]
fn codec_namespaces_register_once_and_stay_inside_their_prefix() {
    let mut registry = Registry::core();
    registry
        .register_namespace(
            "altium",
            &[
                (
                    "altium.unknown_record",
                    Severity::Info,
                    &[Disposition::RetainedOpaque][..],
                ),
                (
                    "altium.bad_unit",
                    Severity::Degraded,
                    &[Disposition::Approximated, Disposition::Substituted][..],
                ),
            ],
        )
        .unwrap();
    assert!(registry.is_registered("altium.bad_unit"));
    let mut note = Note::new("altium.bad_unit", Stage::Decode, "x");
    note.severity = Severity::Degraded;
    note.disposition = Disposition::Approximated;
    registry.check_note(&note).unwrap();
    note.severity = Severity::Info;
    assert!(
        matches!(
            registry.check_note(&note),
            Err(RegistryError::Demoted { .. })
        ),
        "codec codes cannot be demoted either"
    );
    // The core registry does not learn codec codes.
    assert!(!Registry::core().is_registered("altium.bad_unit"));

    for (namespace, codes) in [
        ("altium", vec![]),
        ("layer", vec![]),
        ("source", vec![]),
        ("legacy", vec![]),
        ("", vec![]),
        ("Upper", vec![]),
        ("has.dot", vec![]),
        (
            "kicad",
            vec![("other.code", Severity::Info, &[Disposition::Preserved][..])],
        ),
        (
            "kicad",
            vec![("kicad.", Severity::Info, &[Disposition::Preserved][..])],
        ),
    ] {
        let err = registry.register_namespace(namespace, &codes).unwrap_err();
        assert!(
            matches!(err, RegistryError::BadNamespace(_)),
            "{namespace:?}"
        );
    }
    // A refused registration leaves nothing behind.
    assert!(!registry.is_registered("other.code"));
    registry
        .register_namespace(
            "kicad",
            &[(
                "kicad.arc_approximated",
                Severity::Degraded,
                &[Disposition::Approximated][..],
            )],
        )
        .unwrap();
}

#[test]
fn aggregation_keeps_exact_counts_and_bounded_examples() {
    let mut agg = NoteAggregator::new(2);
    for i in 0..5 {
        agg.add(Note::new("layer.unmapped", Stage::Decode, "m").with_object(format!("layer-{i}")));
    }
    agg.add(Note::new("layer.unmapped", Stage::Encode, "m").with_object("elsewhere"));
    let mut big = Note::new("zone.fill_stale", Stage::Check, "m");
    big.objects = vec!["a".into(), "b".into(), "c".into(), "d".into()];
    big.count = 4;
    agg.add(big);
    let notes = agg.finish();
    assert_eq!(
        notes.len(),
        3,
        "one note per code, severity, stage, and disposition"
    );
    let decode = notes
        .iter()
        .find(|n| n.code == "layer.unmapped" && n.stage == Stage::Decode)
        .unwrap();
    assert_eq!(decode.count, 5);
    assert_eq!(decode.objects, ["layer-0", "layer-1"]);
    assert_eq!(decode.omitted_examples, 3);
    let encode = notes
        .iter()
        .find(|n| n.code == "layer.unmapped" && n.stage == Stage::Encode)
        .unwrap();
    assert_eq!((encode.count, encode.omitted_examples), (1, 0));
    let zone = notes.iter().find(|n| n.code == "zone.fill_stale").unwrap();
    assert_eq!(
        (zone.count, zone.objects.len(), zone.omitted_examples),
        (4, 2, 2)
    );
}

#[test]
fn aggregation_through_the_registry_refuses_what_it_would_not_accept() {
    let registry = Registry::core();
    let good = vec![
        Note::new("layer.unmapped", Stage::Decode, "a"),
        Note::new("layer.unmapped", Stage::Decode, "b"),
    ];
    let merged = registry.aggregate(good, 10).unwrap();
    assert_eq!(merged.len(), 1);
    assert_eq!(merged.first().unwrap().count, 2);
    let bad = vec![
        Note::new("layer.unmapped", Stage::Decode, "a"),
        Note::new("nope.nope", Stage::Decode, "b"),
    ];
    assert!(registry.aggregate(bad, 10).is_err());
}

#[test]
fn loss_counts_add_exact_occurrences_by_severity() {
    let mut a = Note::new("source.opaque_retained", Stage::Decode, "x");
    a.count = 7;
    let mut b = Note::new("layer.unmapped", Stage::Decode, "x");
    b.count = 3;
    let mut c = Note::new("target.feature_dropped", Stage::Encode, "x");
    c.count = u64::MAX;
    let counts = LossCounts::of(&[a, b.clone(), b, c.clone(), c]);
    assert_eq!((counts.info, counts.degraded), (7, 6));
    assert_eq!(
        counts.dropped,
        u64::MAX,
        "counts saturate instead of wrapping"
    );
}

#[test]
fn refusals_map_to_the_documented_exit_codes() {
    let table = [
        (RefusalKind::Invalid, 1),
        (RefusalKind::Usage, 2),
        (RefusalKind::Unsupported, 3),
        (RefusalKind::Io, 4),
        (RefusalKind::Budget, 5),
        (RefusalKind::Internal, 6),
    ];
    for (kind, code) in table {
        assert_eq!(kind.exit_code(), ExitCode(code));
    }
    assert_eq!(ExitCode::OK, ExitCode(0));
    let refusal: Refusal = BudgetExceeded {
        limit: "max_depth".into(),
        allowed: 64,
        requested: 65,
    }
    .into();
    assert_eq!(
        (refusal.kind, refusal.code.as_str()),
        (RefusalKind::Budget, "budget.max_depth")
    );
    assert!(refusal.to_string().contains("65"));
}

#[test]
fn budgets_check_named_limits_before_work() {
    let budget = Budget::default();
    budget.check("max_depth", 64, 64).unwrap();
    let err = budget.check("max_depth", 64, 65).unwrap_err();
    assert_eq!(
        (err.limit.as_str(), err.allowed, err.requested),
        ("max_depth", 64, 65)
    );
    assert!(budget.max_input_bytes > 0 && budget.max_work_units > 0 && budget.max_depth > 0);
}

#[test]
fn the_work_meter_stops_at_the_limit_and_does_not_wrap() {
    let budget = Budget {
        max_work_units: 10,
        ..Budget::default()
    };
    let mut meter = WorkMeter::new(&budget);
    meter.spend(6).unwrap();
    meter.spend(4).unwrap();
    assert_eq!(meter.used(), 10);
    let err = meter.spend(1).unwrap_err();
    assert_eq!(
        (err.limit.as_str(), err.allowed, err.requested),
        ("max_work_units", 10, 11)
    );
    assert!(meter.spend(u64::MAX).is_err());
    assert_eq!(meter.used(), u64::MAX, "the total saturates");
}

#[test]
fn finding_codes_are_unique_registered_and_described() {
    let mut seen = BTreeSet::new();
    for info in FINDING_CODES {
        assert!(seen.insert(info.code), "{} is registered twice", info.code);
        assert!(!info.meaning.is_empty());
        assert_eq!(
            finding_info(info.code).map(|i| i.meaning),
            Some(info.meaning)
        );
        assert!(info.code.contains('.'));
        assert!(
            info.code
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'_'),
            "{}",
            info.code
        );
    }
    assert!(finding_info("not.a_code").is_none());
    // Findings and notes share no codes: a validation error is never a loss note.
    let notes: BTreeSet<&str> = NOTE_CODES.iter().map(|c| c.code).collect();
    assert!(seen.is_disjoint(&notes));
}

#[test]
fn notes_and_findings_round_trip_and_keep_their_fields_closed() {
    let mut note = Note::new(
        "geometry.approximated",
        Stage::Encode,
        "an arc became segments",
    );
    note.method = Some("chord".into());
    note.requested_tolerance = Some(0.001);
    note.error_bound = Some(0.0004);
    note.target_format = Some("example".into());
    let text = serde_json::to_string(&note).unwrap();
    assert!(text.contains("\"stage\":\"encode\""));
    assert!(text.contains("\"severity\":\"Degraded\""));
    assert!(text.contains("\"disposition\":\"approximated\""));
    let back: Note = serde_json::from_str(&text).unwrap();
    assert_eq!(back, note);

    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["surprise"] = serde_json::json!(1);
    assert!(serde_json::from_value::<Note>(value).is_err());

    let finding = Finding::new(
        "ref.missing",
        "/boards/b/routes/r/layer",
        "layer does not exist",
    );
    let back: Finding = serde_json::from_str(&serde_json::to_string(&finding).unwrap()).unwrap();
    assert_eq!(back, finding);
}

#[test]
fn a_command_report_carries_the_documented_members() {
    let mut report = CommandReport::new("check");
    report
        .notes
        .push(Note::new("layer.unmapped", Stage::Check, "x"));
    report.loss_counts = LossCounts::of(&report.notes);
    let value = serde_json::to_value(&report).unwrap();
    assert_eq!(value["report_version"], REPORT_VERSION);
    assert_eq!(REPORT_VERSION, "1");
    for member in [
        "report_version",
        "command",
        "status",
        "source",
        "target",
        "artifacts",
        "findings",
        "notes",
        "loss_counts",
        "refusal",
    ] {
        assert!(value.get(member).is_some(), "the report has no {member}");
    }
    assert_eq!(value["status"], "ok");
    assert!(value["refusal"].is_null());
    assert_eq!(value["loss_counts"]["degraded"], 1);
}

#[test]
fn what_is_left_out_is_said_in_plain_words() {
    for (path, message) in [
        (
            "/boards/b/vias/v/drills",
            "A via loses a hole, or a setting of one in the file. Compare it with the original \
             board.",
        ),
        (
            "/boards/b/footprints/f/pads/1/padstack/thermal",
            "A pad loses its settings for how pads and zones join in the file. Check there how \
             pads and zones join.",
        ),
        (
            "/boards/b/vias/v",
            "A via could not be written and is missing from the file. Add it there if you need it.",
        ),
        (
            "/boards/b/vias/v/protection/plugged",
            "A via loses its plugging setting in the file. Tell the board maker if it matters.",
        ),
        (
            "/free_models",
            "This is not in the file: the board's free models. Compare it with the original board.",
        ),
    ] {
        assert_eq!(dutchman_board_core::not_written("the file", path), message);
    }
}

#[test]
fn notes_that_say_the_same_are_counted_in_one() {
    let lost = |path: &str, message: &str| {
        Note::new("target.feature_dropped", Stage::Encode, message).with_path(path)
    };
    let gathered = dutchman_board_core::gather(vec![
        lost("/a", "one"),
        lost("/b", "two"),
        lost("/c", "one"),
        lost("/a", "one"),
    ]);
    assert_eq!(gathered.len(), 2);
    // Two parts may use one footprint, and both say what its pad loses.
    assert_eq!(gathered[0].count, 2);
    assert_eq!(gathered[0].field_paths, ["/a", "/c"]);
    assert_eq!(gathered[1].field_paths, ["/b"]);
}

#[test]
fn a_path_said_twice_is_listed_once() {
    let about = |path: &str| {
        Note::new("target.feature_dropped", Stage::Encode, "It is left out").with_path(path)
    };
    let gathered = dutchman_board_core::gather(vec![about("/a"), about("/a"), about("/b")]);
    assert_eq!(gathered.len(), 1);
    assert_eq!(gathered[0].count, 3);
    assert_eq!(gathered[0].omitted_examples, 1);
    assert_eq!(gathered[0].field_paths, ["/a", "/b"]);
}
