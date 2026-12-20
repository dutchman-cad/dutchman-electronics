//! Semantic comparison of two documents.
//!
//! Identifiers compare directly (neutral round trips). Numbers compare exactly or within a
//! tolerance; curve types, trim intervals, and path order are part of the values compared, so
//! a faceted arc never equals an arc. Notes compare by code, severity, stage, disposition, and
//! count, never by wording. Matching IDs across formats (a bijection) belongs to the adapters.

use dutchman_board_core::{Budget, BudgetExceeded, Note, WorkMeter};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document::Document;

/// How to compare numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareOptions {
    /// Largest accepted absolute difference between two numbers. `0.0` demands identical
    /// binary64 values, which is what the neutral writer preserves.
    pub tolerance: f64,
    /// Most differences listed; the rest are counted.
    pub max_differences: usize,
}

impl Default for CompareOptions {
    fn default() -> Self {
        CompareOptions {
            tolerance: 0.0,
            max_differences: 100,
        }
    }
}

/// What differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceKind {
    /// Present on one side only.
    Presence,
    /// Different JSON types or different variants.
    Type,
    /// Different numbers or strings.
    Value,
    /// Arrays of different length.
    Length,
    /// Notes differ in code, severity, stage, disposition, or count.
    Notes,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Difference {
    /// JSON pointer.
    pub path: String,
    pub kind: DifferenceKind,
    pub detail: String,
}

/// The result of a comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Comparison {
    pub equal: bool,
    pub differences: Vec<Difference>,
    /// Differences found beyond the listed ones.
    pub omitted: u64,
}

struct Walk<'a> {
    opts: &'a CompareOptions,
    meter: WorkMeter,
    out: Vec<Difference>,
    omitted: u64,
    depth_limit: u32,
}

impl Walk<'_> {
    fn diff(&mut self, path: &str, kind: DifferenceKind, detail: impl Into<String>) {
        if self.out.len() < self.opts.max_differences {
            self.out.push(Difference {
                path: path.to_string(),
                kind,
                detail: detail.into(),
            });
        } else {
            self.omitted = self.omitted.saturating_add(1);
        }
    }

    fn walk(&mut self, path: &str, a: &Value, b: &Value, depth: u32) -> Result<(), BudgetExceeded> {
        self.meter.spend(1)?;
        if depth > self.depth_limit {
            return Err(BudgetExceeded {
                limit: "max_depth".into(),
                allowed: u64::from(self.depth_limit),
                requested: u64::from(depth),
            });
        }
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                for (k, va) in x {
                    let p = format!("{path}/{}", k.replace('~', "~0").replace('/', "~1"));
                    match y.get(k) {
                        Some(vb) => self.walk(&p, va, vb, depth + 1)?,
                        None => {
                            self.diff(&p, DifferenceKind::Presence, "only in the first document")
                        }
                    }
                }
                for k in y.keys().filter(|k| !x.contains_key(*k)) {
                    let p = format!("{path}/{}", k.replace('~', "~0").replace('/', "~1"));
                    self.diff(&p, DifferenceKind::Presence, "only in the second document");
                }
            }
            (Value::Array(x), Value::Array(y)) => {
                if x.len() != y.len() {
                    self.diff(
                        path,
                        DifferenceKind::Length,
                        format!("{} entries against {}", x.len(), y.len()),
                    );
                }
                for (i, (va, vb)) in x.iter().zip(y.iter()).enumerate() {
                    self.walk(&format!("{path}/{i}"), va, vb, depth + 1)?;
                }
            }
            (Value::Number(x), Value::Number(y)) => {
                let (fx, fy) = (
                    x.as_f64().unwrap_or(f64::NAN),
                    y.as_f64().unwrap_or(f64::NAN),
                );
                let same = if x.is_f64() || y.is_f64() {
                    fx == fy || (fx - fy).abs() <= self.opts.tolerance
                } else {
                    x == y
                };
                if !same {
                    self.diff(path, DifferenceKind::Value, format!("{x} against {y}"));
                }
            }
            (Value::String(x), Value::String(y)) if x == y => {}
            (Value::Bool(x), Value::Bool(y)) if x == y => {}
            (Value::Null, Value::Null) => {}
            (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) => {
                self.diff(path, DifferenceKind::Value, "values differ");
            }
            _ => self.diff(path, DifferenceKind::Type, "different kinds of value"),
        }
        Ok(())
    }
}

fn note_keys(
    notes: &[Note],
) -> Vec<(
    String,
    dutchman_board_core::Severity,
    dutchman_board_core::Stage,
    dutchman_board_core::Disposition,
    u64,
)> {
    let mut keys: Vec<_> = notes.iter().map(Note::key).collect();
    keys.sort();
    keys
}

/// Compares two documents. Fails only when a budget is exceeded. Both documents must be valid
/// (a NaN has no JSON form and compares as null).
pub fn compare(
    a: &Document,
    b: &Document,
    opts: &CompareOptions,
    budget: &Budget,
) -> Result<Comparison, BudgetExceeded> {
    let to_value = |d: &Document| {
        let mut v = serde_json::to_value(d).unwrap_or(Value::Null);
        if let Value::Object(m) = &mut v {
            m.remove("notes");
        }
        v
    };
    let (va, vb) = (to_value(a), to_value(b));
    let mut walk = Walk {
        opts,
        meter: WorkMeter::new(budget),
        out: Vec::new(),
        omitted: 0,
        depth_limit: budget.max_depth.saturating_add(16),
    };
    walk.walk("", &va, &vb, 0)?;
    if note_keys(&a.notes) != note_keys(&b.notes) {
        walk.diff(
            "/notes",
            DifferenceKind::Notes,
            "notes differ in code, severity, stage, disposition, or count",
        );
    }
    let equal = walk.out.is_empty() && walk.omitted == 0;
    Ok(Comparison {
        equal,
        differences: walk.out,
        omitted: walk.omitted,
    })
}
