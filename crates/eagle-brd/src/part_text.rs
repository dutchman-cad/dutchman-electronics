//! Our choice of printed part layers; an Eagle board does not save its export selection.
use super::*;

/// Which name/value layers to draw. Other layers and the parts' stored values stay unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartText {
    /// Keep the reader's original behavior, also used for design conversion.
    #[default]
    All,
    /// Draw names (25/26), leaving values (27/28) out.
    Names,
    /// Leave both name and value layers out.
    None,
}

/// Options for the Eagle reader. Defaults preserve the original reader output.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadOptions {
    pub part_text: PartText,
    /// Drawing preserves editable layers; print callers normally select Auto.
    pub silk_from: crate::SilkFrom,
    /// Whether the caller explicitly supplied --part-text.
    pub part_text_given: bool,
}

/// Counts source items, before one text or polygon becomes several drawing primitives.
#[derive(Default)]
pub(super) struct Omitted {
    names: usize,
    values: usize,
    drawings: usize,
}

impl Omitted {
    pub(super) fn skip(&mut self, choice: PartText, tag: &str, a: &copper::Attrs) -> bool {
        let layer = a.get("layer").and_then(|s| s.parse::<u8>().ok());
        let skip = match choice {
            PartText::All => false,
            PartText::Names => matches!(layer, Some(27 | 28)),
            PartText::None => matches!(layer, Some(25..=28)),
        };
        if !skip
            || a.get("display").is_some_and(|s| s == "off")
            || (matches!(tag, "text" | "attribute")
                && a.get("content").is_none_or(|s| s.trim().is_empty()))
        {
            return false;
        }
        let count = if !matches!(tag, "text" | "attribute") {
            &mut self.drawings
        } else if matches!(layer, Some(25 | 26)) {
            &mut self.names
        } else {
            &mut self.values
        };
        *count = count.saturating_add(1);
        true
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.names = self.names.saturating_add(other.names);
        self.values = self.values.saturating_add(other.values);
        self.drawings = self.drawings.saturating_add(other.drawings);
    }

    /// Returns whether the selection omitted anything, so we report the choice only once.
    pub(super) fn note(self, out: &mut ReadOutcome) -> bool {
        if self.names == 0 && self.values == 0 && self.drawings == 0 {
            return false;
        }
        note(
            &mut out.notes,
            Severity::Info,
            format!(
                "We left out {} name texts, {} value texts, and {} drawings on part-text layers \
                 25–28. The Eagle file does not say which of these layers are printed; this is \
                 our choice. Use --part-text all|names|none to change it (read defaults to names). \
                 The parts' stored values are unchanged.",
                self.names, self.values, self.drawings
            ),
        );
        true
    }
}
