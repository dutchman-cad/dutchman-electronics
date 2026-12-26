//! The certain part of an offset pad, pending a measured copper export.
use board_model::{Note, Severity};

pub(super) fn report(owner: &str, number: Option<&str>, notes: &mut Vec<Note>) {
    crate::note(
        notes,
        Severity::Warning,
        format!(
            "{owner}: offset pad {} retains its plated hole and round ring; the offset copper extension, its direction, and its elongation are omitted because no measured export establishes them",
            number.unwrap_or("without a number"),
        ),
    );
}
