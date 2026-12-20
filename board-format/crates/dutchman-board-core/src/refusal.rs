use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::budget::BudgetExceeded;

/// The process exit codes of the command line contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExitCode(pub u8);

impl ExitCode {
    /// The operation completed under the chosen policy; notes may still exist.
    pub const OK: ExitCode = ExitCode(0);
    /// Invalid input or a structural or semantic validation error.
    pub const INVALID: ExitCode = ExitCode(1);
    /// Usage or option error.
    pub const USAGE: ExitCode = ExitCode(2);
    /// Unsupported format, version, or feature, or a strict loss-policy refusal.
    pub const UNSUPPORTED: ExitCode = ExitCode(3);
    /// File or resource I/O, a missing required resource, or a checksum failure.
    pub const IO: ExitCode = ExitCode(4);
    /// A resource, work, or output budget was exceeded.
    pub const BUDGET: ExitCode = ExitCode(5);
    /// Unexpected internal failure; never a successful partial artifact.
    pub const INTERNAL: ExitCode = ExitCode(6);
}

/// Why an operation refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    Invalid,
    Usage,
    Unsupported,
    Io,
    Budget,
    Internal,
}

impl RefusalKind {
    pub fn exit_code(self) -> ExitCode {
        match self {
            RefusalKind::Invalid => ExitCode::INVALID,
            RefusalKind::Usage => ExitCode::USAGE,
            RefusalKind::Unsupported => ExitCode::UNSUPPORTED,
            RefusalKind::Io => ExitCode::IO,
            RefusalKind::Budget => ExitCode::BUDGET,
            RefusalKind::Internal => ExitCode::INTERNAL,
        }
    }
}

/// A typed refusal. It is separate from loss severity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    pub kind: RefusalKind,
    /// A stable code, such as `decode.duplicate_key` or `budget.max_depth`.
    pub code: String,
    pub message: String,
}

impl Refusal {
    pub fn new(kind: RefusalKind, code: &str, message: impl Into<String>) -> Refusal {
        Refusal {
            kind,
            code: code.to_string(),
            message: message.into(),
        }
    }
}

impl From<BudgetExceeded> for Refusal {
    fn from(e: BudgetExceeded) -> Refusal {
        Refusal {
            kind: RefusalKind::Budget,
            code: format!("budget.{}", e.limit),
            message: e.to_string(),
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Refusal {}
