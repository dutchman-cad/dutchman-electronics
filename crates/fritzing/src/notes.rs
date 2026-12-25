//! The read report: things of the same kind are counted into one line.

use std::collections::BTreeMap;

use board_model::{Note, Severity};

/// The most lines about things left out. A real sketch has a few.
const MAX_KINDS: usize = 200;

/// One kind of thing, for one and for several of them.
pub(crate) type Kind = (&'static str, &'static str);

#[derive(Debug, Default)]
pub(crate) struct Notes {
    done: Vec<Note>,
    omitted: BTreeMap<(Kind, String), usize>,
    /// Things beyond [`MAX_KINDS`].
    more: usize,
}

impl Notes {
    pub fn add(&mut self, severity: Severity, message: impl std::fmt::Display) {
        self.done.push(Note {
            severity,
            message: format!("Fritzing: {message}"),
        });
    }

    /// Counts one thing that was left out, with the reason.
    pub fn omit(&mut self, kind: Kind, why: &str) {
        let key = (kind, why.to_owned());
        if self.omitted.len() >= MAX_KINDS && !self.omitted.contains_key(&key) {
            self.more = self.more.saturating_add(1);
            return;
        }
        let count = self.omitted.entry(key).or_default();
        *count = count.saturating_add(1);
    }

    pub fn finish(self) -> Vec<Note> {
        let mut out: Vec<Note> = self
            .omitted
            .into_iter()
            .map(|(((one, several), why), count)| Note {
                severity: Severity::Dropped,
                message: if count == 1 {
                    format!("Fritzing: omitted 1 {one}: {why}")
                } else {
                    format!("Fritzing: omitted {count} {several}: {why}")
                },
            })
            .collect();
        if self.more > 0 {
            out.push(Note {
                severity: Severity::Dropped,
                message: format!("Fritzing: omitted {} more things", self.more),
            });
        }
        out.extend(self.done);
        out
    }
}

/// "1 part", "3 parts".
pub(crate) fn counted(count: usize, (one, several): Kind) -> String {
    format!("{count} {}", if count == 1 { one } else { several })
}
