//! Canonical encoding of a neutral document.

use dutchman_board_core::{Budget, Finding, Refusal, RefusalKind};
use dutchman_board_model::{validate, Document};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::canonical::canonical_bytes;

/// Canonical bytes and their digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    /// SHA-256 of `bytes`, lowercase hexadecimal. It is never stored in the document.
    pub sha256: String,
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn refuse_findings(findings: &[Finding]) -> Refusal {
    let first = findings
        .first()
        .map_or_else(String::new, |f| format!("{} at {}", f.code, f.path));
    Refusal::new(
        RefusalKind::Invalid,
        "encode.invalid_document",
        format!(
            "the document has {} validation finding(s); first: {first}",
            findings.len()
        ),
    )
}

/// Refuses a number that has no JSON form; a non-finite value must never be written as `null`.
fn refuse_not_finite(findings: &[Finding]) -> Result<(), Refusal> {
    match findings.iter().find(|f| f.code == "number.not_finite") {
        Some(bad) => Err(Refusal::new(
            RefusalKind::Invalid,
            "encode.not_finite",
            format!("number at {} is not finite", bad.path),
        )),
        None => Ok(()),
    }
}

/// Canonical bytes of a document whose findings are already known.
fn canonical(doc: &Document, findings: &[Finding], budget: &Budget) -> Result<Encoded, Refusal> {
    refuse_not_finite(findings)?;
    let value: Value = serde_json::to_value(doc)
        .map_err(|e| Refusal::new(RefusalKind::Internal, "encode.internal", e.to_string()))?;
    let bytes = canonical_bytes(&value, budget.max_output_bytes)?;
    Ok(Encoded {
        sha256: digest(&bytes),
        bytes,
    })
}

/// Canonical bytes of any document that has only finite numbers. This is the inspection path
/// (`dump`): it does not require semantic validity.
pub fn dump(doc: &Document, budget: &Budget) -> Result<Encoded, Refusal> {
    let findings = validate(doc, budget).map_err(Refusal::from)?;
    canonical(doc, &findings, budget)
}

/// Canonical bytes of a valid document. Invalid structure refuses.
pub fn encode(doc: &Document, budget: &Budget) -> Result<Encoded, Refusal> {
    let findings = validate(doc, budget).map_err(Refusal::from)?;
    refuse_not_finite(&findings)?;
    if !findings.is_empty() {
        return Err(refuse_findings(&findings));
    }
    canonical(doc, &findings, budget)
}

/// SHA-256 of canonical bytes, lowercase hexadecimal.
pub fn sha256_hex(bytes: &[u8]) -> String {
    digest(bytes)
}
