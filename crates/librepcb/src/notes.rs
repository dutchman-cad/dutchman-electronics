//! Counted notes: each kind of loss is one note with a count.

use crate::sexpr::Node;
use board_model::{source_shorts::printable, Note, Severity};
use std::collections::BTreeMap;

/// The most kinds of unknown record we name; the rest share one note.
const MAX_UNKNOWN: usize = 40;

#[derive(Debug, Default)]
pub struct Tally {
    /// By severity (as a number, so that losses come first) and message.
    counts: BTreeMap<(u8, &'static str), usize>,
    unknown: BTreeMap<String, usize>,
    more_unknown: usize,
}

impl Tally {
    fn add(&mut self, severity: u8, n: usize, message: &'static str) {
        if n > 0 {
            let count = self.counts.entry((severity, message)).or_default();
            *count = count.saturating_add(n);
        }
    }

    /// Something was left out.
    pub fn dropped(&mut self, n: usize, message: &'static str) {
        self.add(0, n, message);
    }

    /// Something was read by an assumption.
    pub fn assumed(&mut self, n: usize, message: &'static str) {
        self.add(1, n, message);
    }

    pub fn info(&mut self, n: usize, message: &'static str) {
        self.add(2, n, message);
    }

    /// Counts every list inside `node` whose name is not in `known`, so that a record we have
    /// never seen is never lost silently.
    pub fn others(&mut self, node: &Node, known: &[&str]) {
        for list in &node.lists {
            if !known.contains(&list.name) {
                self.unknown(&format!(
                    "{} in {}",
                    printable(list.name),
                    printable(node.name)
                ));
            }
        }
    }

    fn unknown(&mut self, what: &str) {
        if let Some(count) = self.unknown.get_mut(what) {
            *count = count.saturating_add(1);
        } else if self.unknown.len() < MAX_UNKNOWN {
            self.unknown.insert(what.to_string(), 1);
        } else {
            self.more_unknown = self.more_unknown.saturating_add(1);
        }
    }

    pub fn into_notes(self) -> Vec<Note> {
        let mut out: Vec<Note> = self
            .unknown
            .into_iter()
            .map(|(what, n)| Note {
                severity: Severity::Dropped,
                message: format!("{n} unknown record(s) {what}: omitted"),
            })
            .collect();
        if self.more_unknown > 0 {
            out.push(Note {
                severity: Severity::Dropped,
                message: format!("{} more unknown record(s): omitted", self.more_unknown),
            });
        }
        out.extend(
            self.counts
                .into_iter()
                .map(|((severity, message), n)| Note {
                    severity: match severity {
                        0 => Severity::Dropped,
                        1 => Severity::Warning,
                        _ => Severity::Info,
                    },
                    message: format!("{n} {message}"),
                }),
        );
        out
    }
}
