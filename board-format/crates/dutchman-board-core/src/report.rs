use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::finding::Finding;
use crate::note::{Note, Severity};
use crate::refusal::Refusal;

/// Overall result of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Refused,
    Failed,
}

/// A file a command wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub path: String,
    /// SHA-256 of the artifact bytes, lowercase hexadecimal.
    pub sha256: String,
    pub bytes: u64,
}

/// Exact counts of notes by severity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LossCounts {
    pub info: u64,
    pub degraded: u64,
    pub dropped: u64,
}

impl LossCounts {
    pub fn of(notes: &[Note]) -> LossCounts {
        let mut counts = LossCounts::default();
        for note in notes {
            let slot = match note.severity {
                Severity::Info => &mut counts.info,
                Severity::Degraded => &mut counts.degraded,
                Severity::Dropped => &mut counts.dropped,
            };
            *slot = slot.saturating_add(note.count);
        }
        counts
    }
}

/// The one JSON object a command prints with `--json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandReport {
    pub report_version: String,
    pub command: String,
    pub status: Status,
    /// Identity of the source: its format name and version, when known.
    pub source: Option<String>,
    /// Identity of the target, when the command writes one.
    pub target: Option<String>,
    pub artifacts: Vec<Artifact>,
    pub findings: Vec<Finding>,
    pub notes: Vec<Note>,
    pub loss_counts: LossCounts,
    pub refusal: Option<Refusal>,
}

impl CommandReport {
    pub fn new(command: &str) -> CommandReport {
        CommandReport {
            report_version: crate::REPORT_VERSION.to_string(),
            command: command.to_string(),
            status: Status::Ok,
            source: None,
            target: None,
            artifacts: Vec::new(),
            findings: Vec::new(),
            notes: Vec::new(),
            loss_counts: LossCounts::default(),
            refusal: None,
        }
    }
}
