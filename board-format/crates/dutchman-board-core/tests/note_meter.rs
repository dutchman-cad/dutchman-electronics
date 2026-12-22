//! A loss report has a size limit of its own: many notes end in a refusal, not in a long list.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note, NoteMeter, Refusal, RefusalKind, Stage};

fn note(i: usize) -> Note {
    Note::new("target.feature_dropped", Stage::Encode, "Not written")
        .with_object(format!("object-{i}"))
        .with_path(format!("/boards/b/objects/{i}"))
}

fn limit(max_output_bytes: u64) -> Budget {
    Budget {
        max_output_bytes,
        ..Budget::default()
    }
}

#[test]
fn the_size_counted_is_never_more_than_the_json_of_the_notes() {
    let notes: Vec<Note> = (0..1000).map(note).collect();
    let json = serde_json::to_vec(&notes).unwrap().len() as u64;
    NoteMeter::default().check(&limit(json), &notes).unwrap();
}

#[test]
fn each_note_counts_once_however_often_the_list_is_checked() {
    let mut notes = Vec::new();
    let mut meter = NoteMeter::default();
    // 200 notes count as about 33,000 bytes, so counting any of them twice would not fit.
    let budget = limit(50_000);
    for i in 0..200 {
        notes.push(note(i));
        meter.check(&budget, &notes).unwrap();
        meter.check(&budget, &notes).unwrap();
    }
}

#[test]
fn too_many_notes_refuse_with_a_stable_code() {
    let notes: Vec<Note> = (0..1000).map(note).collect();
    let mut meter = NoteMeter::default();
    let error = meter.check(&limit(50_000), &notes).unwrap_err();
    let refusal = Refusal::from(error);
    assert_eq!(refusal.code, "budget.max_output_bytes");
    assert_eq!(refusal.kind, RefusalKind::Budget);
}
