//! The package's printed-layer choice, kept separate from design conversion.
use board_model::{InputFormat, Note, ReadOutcome, Severity};

type PrintRead = (
    ReadOutcome,
    Vec<board_model::Graphic>,
    Vec<board_model::Layer>,
);

/// Only a `read` request supplies a look. Other package callers keep the reader's defaults.
pub(crate) fn read(
    format: &dyn InputFormat,
    bytes: &[u8],
    selection: &crate::package::Selection<'_>,
) -> Option<Result<PrintRead, String>> {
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
                    &eagle_brd::ReadOptions {
                        part_text,
                        part_text_given: look.part_text.is_some(),
                        silk_from: match look.silk_from.unwrap_or("auto") {
                            "drawing" => eagle_brd::SilkFrom::Drawing,
                            "made" => eagle_brd::SilkFrom::Made,
                            "both" => eagle_brd::SilkFrom::Both,
                            _ => eagle_brd::SilkFrom::Auto,
                        },
                    },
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
    if format.id() != "eagle_brd" && look.is_some_and(|look| look.silk_from.is_some()) {
        outcome.notes.push(Note {
            severity: Severity::Info,
            message: format!("We ignored --silk-from for {}: this choice by layer name applies only to Eagle / Fusion Electronics boards.", format.name()),
        });
    }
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
