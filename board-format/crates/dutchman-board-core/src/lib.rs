//! Reports, notes, the stable code registry, findings, refusals, and budgets.
//!
//! These types carry no board geometry. Every operation of the neutral board format returns
//! them beside its result, so a loss is never silent.

mod budget;
mod files;
mod finding;
mod left_out;
mod listed;
mod note;
mod refusal;
mod registry;
mod report;

pub use budget::{Budget, BudgetExceeded, WorkMeter};
pub use files::{put_in_place, Unplaced};
pub use finding::{finding_info, Finding, FindingInfo, FINDING_CODES};
pub use left_out::not_written;
pub use listed::{Listed, MAX_LISTED};
pub use note::{gather, Disposition, Note, NoteAggregator, NoteMeter, Severity, Stage};
pub use refusal::{ExitCode, Refusal, RefusalKind};
pub use registry::{CodeInfo, Registry, RegistryError, NOTE_CODES};
pub use report::{Artifact, CommandReport, LossCounts, Status};

/// The version of the report contract (`report_version`), separate from the document version.
pub const REPORT_VERSION: &str = "1";
