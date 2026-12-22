use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Caller policy for one operation. Limits are checked before allocation or expansion; the
/// smaller of a codec limit and the caller's limit applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Budget {
    /// Largest accepted input, in bytes.
    pub max_input_bytes: u64,
    /// Deepest accepted nesting of JSON arrays and objects.
    pub max_depth: u32,
    /// Most JSON values (every object, array, and scalar) in one document.
    pub max_values: u64,
    /// Most entries in any one collection.
    pub max_collection_entries: u64,
    /// Longest accepted string, in bytes.
    pub max_string_bytes: u64,
    /// Largest expanded size of one embedded resource, in bytes.
    pub max_resource_bytes: u64,
    /// Largest total expanded size of all embedded bytes, in bytes.
    pub max_total_resource_bytes: u64,
    /// Largest output, in bytes. The findings and notes of a validation count as output.
    pub max_output_bytes: u64,
    /// Work units for validation and comparison (about one curve sample or one comparison).
    pub max_work_units: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            max_input_bytes: 64 * 1024 * 1024,
            max_depth: 64,
            max_values: 4_000_000,
            max_collection_entries: 1_000_000,
            max_string_bytes: 16 * 1024 * 1024,
            max_resource_bytes: 256 * 1024 * 1024,
            max_total_resource_bytes: 512 * 1024 * 1024,
            max_output_bytes: 512 * 1024 * 1024,
            max_work_units: 100_000_000,
        }
    }
}

/// A limit was reached. This is a structured refusal, never a partial result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetExceeded {
    /// The name of the exceeded limit, such as `max_depth`.
    pub limit: String,
    pub allowed: u64,
    pub requested: u64,
}

impl std::fmt::Display for BudgetExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "limit {} is {}, input needs {}",
            self.limit, self.allowed, self.requested
        )
    }
}

impl std::error::Error for BudgetExceeded {}

impl Budget {
    /// Checks one measured quantity against one named limit.
    pub fn check(&self, limit: &str, allowed: u64, requested: u64) -> Result<(), BudgetExceeded> {
        if requested > allowed {
            Err(BudgetExceeded {
                limit: limit.to_string(),
                allowed,
                requested,
            })
        } else {
            Ok(())
        }
    }
}

/// Counts algorithmic work against `max_work_units`.
#[derive(Debug, Clone)]
pub struct WorkMeter {
    allowed: u64,
    used: u64,
}

impl WorkMeter {
    pub fn new(budget: &Budget) -> WorkMeter {
        WorkMeter {
            allowed: budget.max_work_units,
            used: 0,
        }
    }

    /// Spends `units`; fails once the total passes the limit.
    pub fn spend(&mut self, units: u64) -> Result<(), BudgetExceeded> {
        self.used = self.used.saturating_add(units);
        if self.used > self.allowed {
            Err(BudgetExceeded {
                limit: "max_work_units".to_string(),
                allowed: self.allowed,
                requested: self.used,
            })
        } else {
            Ok(())
        }
    }

    pub fn used(&self) -> u64 {
        self.used
    }
}
