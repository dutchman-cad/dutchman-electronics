use std::collections::{BTreeMap, HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::budget::{Budget, BudgetExceeded};
use crate::registry::{Registry, NOTE_CODES};

/// How much a note says was lost. Ordered: a loss must never be reported below its default.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum Severity {
    /// No known semantic loss, or opaque data safely retained with meaning unknown.
    Info,
    /// Content changed, approximated, substituted, unresolved, or possibly incorrect.
    Degraded,
    /// Named content absent from the result.
    Dropped,
}

/// The operation that produced a note.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Decode,
    Migrate,
    Check,
    Encode,
    Resolve,
    Render,
}

/// What happened to the content a note names.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Preserved,
    RetainedOpaque,
    Approximated,
    Substituted,
    Unresolved,
    Dropped,
}

/// One accounted-for fact about a transfer. The `code` identifies the fact; the `message` is
/// English for people and is never compared.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Note {
    /// Stable registered code, such as `layer.unmapped`.
    pub code: String,
    pub severity: Severity,
    pub stage: Stage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_release: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_release: Option<String>,
    /// Object IDs (or source locations) the note is about. A bounded list of examples.
    #[serde(default)]
    pub objects: Vec<String>,
    /// JSON-pointer field paths the note is about.
    #[serde(default)]
    pub field_paths: Vec<String>,
    /// Exact number of occurrences, which may exceed `objects.len()`.
    pub count: u64,
    pub message: String,
    pub disposition: Disposition,
    /// Occurrences whose object IDs were left out of `objects` to bound the list.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub omitted_examples: u64,
    /// For an approximation: the method used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// For an approximation: the tolerance that was requested, in the unit of the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_tolerance: Option<f64>,
    /// For an approximation: the measured or proven error bound, in the unit of the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_bound: Option<f64>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Note {
    /// A note with the registered default severity and disposition for `code`. An unregistered
    /// code gets `Degraded`/`Unresolved`, which `Registry::check_note` then refuses.
    pub fn new(code: &str, stage: Stage, message: impl Into<String>) -> Note {
        let info = NOTE_CODES.iter().find(|c| c.code == code);
        Note {
            code: code.to_string(),
            severity: info.map_or(Severity::Degraded, |c| c.severity),
            stage,
            source_format: None,
            source_release: None,
            target_format: None,
            target_release: None,
            objects: Vec::new(),
            field_paths: Vec::new(),
            count: 1,
            message: message.into(),
            disposition: info
                .and_then(|c| c.dispositions.first().copied())
                .unwrap_or(Disposition::Unresolved),
            omitted_examples: 0,
            method: None,
            requested_tolerance: None,
            error_bound: None,
        }
    }

    pub fn with_object(mut self, id: impl Into<String>) -> Note {
        self.objects.push(id.into());
        self
    }

    pub fn with_path(mut self, path: impl Into<String>) -> Note {
        self.field_paths.push(path.into());
        self
    }

    pub fn with_disposition(mut self, disposition: Disposition) -> Note {
        self.disposition = disposition;
        self
    }

    /// The part of a note that comparisons use: everything except wording and examples.
    pub fn key(&self) -> (String, Severity, Stage, Disposition, u64) {
        (
            self.code.clone(),
            self.severity,
            self.stage,
            self.disposition,
            self.count,
        )
    }
}

/// All that a note says apart from its objects.
#[derive(PartialEq, Eq, Hash)]
struct Says {
    code: String,
    severity: Severity,
    stage: Stage,
    disposition: Disposition,
    message: String,
    formats: [Option<String>; 4],
    method: Option<String>,
    requested_tolerance: Option<u64>,
    error_bound: Option<u64>,
}

/// Makes one counted note of the notes that say the same about different objects. It holds every
/// path of each, and stands where the first one stood. An object that several of them name, such as
/// a pad of a footprint that more than one part uses, is there and counted once. A note that counts
/// more objects than it has paths, or that names objects in another way, stays as it is.
pub fn gather(notes: Vec<Note>) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::with_capacity(notes.len());
    let mut places: HashMap<Says, usize> = HashMap::new();
    // The paths that each counted note has.
    let mut held: HashSet<(usize, String)> = HashSet::new();
    for mut note in notes {
        let listed = !note.field_paths.is_empty() && note.count == note.field_paths.len() as u64;
        if !listed || !note.objects.is_empty() || note.omitted_examples != 0 {
            out.push(note);
            continue;
        }
        let says = Says {
            code: note.code.clone(),
            severity: note.severity,
            stage: note.stage,
            disposition: note.disposition,
            message: note.message.clone(),
            formats: [
                note.source_format.clone(),
                note.source_release.clone(),
                note.target_format.clone(),
                note.target_release.clone(),
            ],
            method: note.method.clone(),
            requested_tolerance: note.requested_tolerance.map(f64::to_bits),
            error_bound: note.error_bound.map(f64::to_bits),
        };
        let place = *places.entry(says).or_insert(out.len());
        // The same said about a path twice, as of two arcs of one outline, names it once. Both
        // are counted, and the second has no path of its own.
        let said = note.count;
        note.field_paths
            .retain(|path| held.insert((place, path.clone())));
        match out.get_mut(place) {
            Some(first) => {
                first.count = first.count.saturating_add(said);
                first.omitted_examples = first
                    .count
                    .saturating_sub(first.field_paths.len() as u64)
                    .saturating_sub(note.field_paths.len() as u64);
                first.field_paths.append(&mut note.field_paths);
            }
            None => {
                note.omitted_examples = said.saturating_sub(note.field_paths.len() as u64);
                out.push(note);
            }
        }
    }
    for place in places.into_values() {
        if let Some(note) = out.get_mut(place) {
            once_each(note);
        }
    }
    out
}

/// Leaves out the paths that the note has already.
fn once_each(note: &mut Note) {
    let new: Vec<bool> = {
        let mut known = HashSet::with_capacity(note.field_paths.len());
        let paths = note.field_paths.iter();
        paths.map(|path| known.insert(path.as_str())).collect()
    };
    let mut new = new.into_iter();
    note.field_paths.retain(|_| new.next().unwrap_or(true));
    note.count = note.field_paths.len() as u64;
}

/// Merges notes with the same code, severity, stage, and disposition. Counts stay exact; the
/// list of example objects is bounded, and the notes say how many examples were left out.
#[derive(Debug)]
pub struct NoteAggregator {
    max_examples: usize,
    merged: BTreeMap<(String, Severity, Stage, Disposition), Note>,
}

impl NoteAggregator {
    pub fn new(max_examples: usize) -> NoteAggregator {
        NoteAggregator {
            max_examples,
            merged: BTreeMap::new(),
        }
    }

    pub fn add(&mut self, note: Note) {
        let key = (
            note.code.clone(),
            note.severity,
            note.stage,
            note.disposition,
        );
        let max = self.max_examples;
        match self.merged.get_mut(&key) {
            None => {
                let mut first = note;
                let extra = first.objects.len().saturating_sub(max);
                first.objects.truncate(max);
                first.omitted_examples = first.omitted_examples.saturating_add(extra as u64);
                self.merged.insert(key, first);
            }
            Some(into) => {
                into.count = into.count.saturating_add(note.count);
                into.omitted_examples = into.omitted_examples.saturating_add(note.omitted_examples);
                for object in note.objects {
                    if into.objects.len() < max {
                        into.objects.push(object);
                    } else {
                        into.omitted_examples = into.omitted_examples.saturating_add(1);
                    }
                }
            }
        }
    }

    pub fn finish(self) -> Vec<Note> {
        self.merged.into_values().collect()
    }
}

/// Limits the notes of one operation. A report is output too, so its size counts against
/// `max_output_bytes` on its own: one shared footprint placed many times must not grow a list
/// of losses without end.
#[derive(Debug, Default)]
pub struct NoteMeter {
    seen: usize,
    bytes: u64,
}

impl NoteMeter {
    /// The JSON of a note without its texts takes more than this.
    const LEAST_BYTES: u64 = 100;

    /// Counts the notes added since the last call. The size is a lower bound of their JSON.
    pub fn check(&mut self, budget: &Budget, notes: &[Note]) -> Result<(), BudgetExceeded> {
        for note in notes.iter().skip(self.seen) {
            let texts = note.objects.iter().chain(&note.field_paths);
            let bytes = texts.chain([&note.code, &note.message]).map(String::len);
            self.bytes = bytes.fold(
                self.bytes.saturating_add(NoteMeter::LEAST_BYTES),
                |sum, n| sum.saturating_add(n as u64),
            );
        }
        self.seen = notes.len();
        budget.check("max_output_bytes", budget.max_output_bytes, self.bytes)
    }
}

impl Registry {
    /// Aggregates `notes` after checking that each is registered, not demoted, and allowed.
    pub fn aggregate(
        &self,
        notes: Vec<Note>,
        max_examples: usize,
    ) -> Result<Vec<Note>, crate::RegistryError> {
        let mut agg = NoteAggregator::new(max_examples);
        for note in notes {
            self.check_note(&note)?;
            agg.add(note);
        }
        Ok(agg.finish())
    }
}
