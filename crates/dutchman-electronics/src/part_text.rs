//! The package's printed-layer choice, kept separate from design conversion.
use board_model::{InputFormat, Note, ReadOutcome, Severity};

/// Only a `read` request supplies a look. Other package callers keep the reader's defaults.
pub(crate) fn read(
    format: &dyn InputFormat,
    bytes: &[u8],
    selection: &crate::package::Selection<'_>,
) -> Option<Result<(ReadOutcome, Vec<board_model::Graphic>), String>> {
    #[cfg(feature = "eagle")]
    if format.id() == "eagle_brd" {
        let look = selection.look?;
        let part_text = match look.part_text.unwrap_or("names") {
            "all" => eagle_brd::PartText::All,
            "none" => eagle_brd::PartText::None,
            _ => eagle_brd::PartText::Names,
        };
        return Some(
            eagle_brd::Eagle
                .read_for_print(
                    bytes,
                    selection.layer_map.unwrap_or(&Default::default()),
                    &eagle_brd::ReadOptions { part_text },
                )
                .map_err(|e| e.to_string()),
        );
    }
    let _ = (format, bytes, selection);
    None
}

pub(crate) fn note_ignored(
    format: &dyn InputFormat,
    look: Option<&crate::look::Look>,
    outcome: &mut ReadOutcome,
) {
    if format.id() != "eagle_brd" && look.is_some_and(|look| look.part_text.is_some()) {
        outcome.notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "We ignored --part-text for {}: this format states what is printed. \
                 The option only chooses printed part layers in Eagle / Fusion Electronics boards.",
                format.name()
            ),
        });
    }
}
