//! Limits on the output and on the loss report while they grow.
use dutchman_board_core::{Budget, Note, NoteMeter, Refusal};
use serde_json::Value;

/// A wire point of a trace takes at least this many bytes.
pub(super) const WIRE_BYTES: u64 = 50;
/// A point takes at least this many bytes.
pub(super) const POINT_BYTES: u64 = 13;

/// Counts what is already built. One shared footprint repeats for every part that uses it, so a
/// small document can ask for far more output than it holds. We refuse as soon as the finished
/// output cannot fit, not after building all of it in memory.
pub(super) struct Growth<'a> {
    budget: &'a Budget,
    notes: NoteMeter,
    seen: usize,
    bytes: u64,
}

impl<'a> Growth<'a> {
    pub(super) fn new(budget: &'a Budget) -> Growth<'a> {
        Growth {
            budget,
            notes: NoteMeter::default(),
            seen: 0,
            bytes: 0,
        }
    }

    /// Counts the elements and notes added since the last call.
    pub(super) fn check(&mut self, out: &[Value], notes: &[Note]) -> Result<(), Refusal> {
        self.elements(out)?;
        self.notes.check(self.budget, notes)?;
        Ok(())
    }

    /// Counts the elements added since the last call.
    pub(super) fn elements(&mut self, out: &[Value]) -> Result<(), Refusal> {
        for element in out.iter().skip(self.seen) {
            self.bytes = self.bytes.saturating_add(least_bytes(element));
        }
        self.seen = out.len();
        self.room(0)
    }

    /// Counts text added to an element that was counted before.
    pub(super) fn add(&mut self, text: &str) -> Result<(), Refusal> {
        self.bytes = self.bytes.saturating_add(text.len() as u64);
        self.room(0)
    }

    /// Whether at least `bytes` more still fit.
    pub(super) fn room(&self, bytes: u64) -> Result<(), Refusal> {
        self.budget.check(
            "max_output_bytes",
            self.budget.max_output_bytes,
            self.bytes.saturating_add(bytes),
        )?;
        Ok(())
    }
}

/// A size that the canonical JSON of a value never falls below.
fn least_bytes(value: &Value) -> u64 {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => 1,
        Value::String(text) => (text.len() as u64).saturating_add(2),
        Value::Array(items) => items
            .iter()
            .map(|v| least_bytes(v).saturating_add(1))
            .fold(1, u64::saturating_add),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, v)| least_bytes(v).saturating_add(key.len() as u64 + 4))
            .fold(1, u64::saturating_add),
    }
}
