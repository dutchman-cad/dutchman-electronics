//! Limits on the output and on the loss report while they grow.
use dutchman_board_core::{Budget, Note, NoteMeter, Refusal, RefusalKind, WorkMeter};
use dutchman_board_format_neutral::canonical_bytes;
use dutchman_board_model::Point;
use serde_json::{json, Value};
use std::collections::BTreeMap;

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
    /// Point lists that are finished text already, by the place of their element: the name of the
    /// empty list in that element, and its entries. As JSON values the chords of one short arc
    /// would take many times the room of their text.
    lists: BTreeMap<usize, Vec<(&'static str, Vec<u8>)>>,
}

impl<'a> Growth<'a> {
    pub(super) fn new(budget: &'a Budget) -> Growth<'a> {
        Growth {
            budget,
            notes: NoteMeter::default(),
            seen: 0,
            bytes: 0,
            lists: BTreeMap::new(),
        }
    }

    /// Half of the work that `work` has left, and a meter with it, for one thing that can be left
    /// out. So a single thing never takes what the rest of the board needs.
    pub(super) fn half(&self, work: &WorkMeter) -> (u64, WorkMeter) {
        let max_work_units = self.budget.max_work_units.saturating_sub(work.used()) / 2;
        let meter = WorkMeter::new(&Budget {
            max_work_units,
            ..self.budget.clone()
        });
        (max_work_units, meter)
    }

    /// Counts the elements and notes added since the last call.
    pub(super) fn check(&mut self, out: &[Value], notes: &[Note]) -> Result<(), Refusal> {
        self.elements(out)?;
        self.report(notes)
    }

    /// Counts the notes added since the last call.
    pub(super) fn report(&mut self, notes: &[Note]) -> Result<(), Refusal> {
        self.notes.check(self.budget, notes)?;
        Ok(())
    }

    /// Adds one entry to a list that is kept as text, and counts its bytes.
    pub(super) fn entry(&mut self, list: &mut Vec<u8>, entry: &Value) -> Result<(), Refusal> {
        let before = list.len();
        if !list.is_empty() {
            list.push(b',');
        }
        list.extend(canonical_bytes(entry, self.budget.max_output_bytes)?);
        let added = list.len().saturating_sub(before);
        self.bytes = self.bytes.saturating_add(added as u64);
        self.room(0)
    }

    /// Keeps the text of the list `field`, which is empty in the element at `place`.
    pub(super) fn keep(&mut self, place: usize, field: &'static str, list: Vec<u8>) {
        self.lists.entry(place).or_default().push((field, list));
    }

    /// Keeps points as the text of the list `field`, which is empty in the element at `place`.
    pub(super) fn points(
        &mut self,
        place: usize,
        field: &'static str,
        points: &[Point],
    ) -> Result<(), Refusal> {
        let mut list = Vec::new();
        for point in points {
            self.entry(&mut list, &json!(point))?;
        }
        self.keep(place, field, list);
        Ok(())
    }

    /// Adds one contour to a list of contours that is kept as text. `around` is the text before
    /// and after the points of each contour.
    pub(super) fn contour(
        &mut self,
        list: &mut Vec<u8>,
        around: (&str, &str),
        points: impl Iterator<Item = Value>,
    ) -> Result<(), Refusal> {
        let mut contour = Vec::new();
        for point in points {
            self.entry(&mut contour, &point)?;
        }
        if !list.is_empty() {
            list.push(b',');
        }
        list.extend(around.0.as_bytes());
        list.append(&mut contour);
        list.extend(around.1.as_bytes());
        self.add(around.0)?;
        self.add(around.1)
    }

    /// The canonical text of all elements, with every kept list in its place.
    pub(super) fn finish(mut self, out: Vec<Value>) -> Result<Vec<u8>, Refusal> {
        let limit = self.budget.max_output_bytes;
        let mut bytes = vec![b'['];
        for (i, element) in out.into_iter().enumerate() {
            if i > 0 {
                bytes.push(b',');
            }
            let text = canonical_bytes(&element, limit.saturating_sub(bytes.len() as u64))?;
            let lists = self.lists.remove(&i).unwrap_or_default();
            fill(&text, lists, &mut bytes).ok_or_else(|| {
                Refusal::new(
                    RefusalKind::Internal,
                    "encode.internal",
                    "a point list has lost its element",
                )
            })?;
            self.budget
                .check("max_output_bytes", limit, bytes.len() as u64)?;
        }
        bytes.push(b']');
        self.budget
            .check("max_output_bytes", limit, bytes.len() as u64)?;
        Ok(bytes)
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

/// Adds the text of an element to `bytes`, with the entries of each list in the empty list of that
/// name. `None` when the element has no such list. A quotation mark inside a string is escaped, so
/// only the field itself matches.
fn fill(text: &[u8], lists: Vec<(&'static str, Vec<u8>)>, bytes: &mut Vec<u8>) -> Option<()> {
    let mut places = Vec::new();
    for (field, list) in lists {
        let empty = format!("\"{field}\":[]");
        let at = text
            .windows(empty.len())
            .position(|part| part == empty.as_bytes())?;
        // Between the two brackets.
        places.push((at.checked_add(empty.len())?.checked_sub(1)?, list));
    }
    places.sort_by_key(|(at, _)| *at);
    let mut done = 0usize;
    for (at, list) in places {
        bytes.extend_from_slice(text.get(done..at)?);
        bytes.extend(list);
        done = at;
    }
    bytes.extend_from_slice(text.get(done..)?);
    Some(())
}

/// A size that the canonical JSON of a value never falls below.
pub(super) fn least_bytes(value: &Value) -> u64 {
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
