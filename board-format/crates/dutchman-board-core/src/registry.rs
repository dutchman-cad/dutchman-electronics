use std::collections::BTreeMap;

use crate::note::{Disposition, Note, Severity};

/// A registered note code: a fact, with a default severity and the dispositions it may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeInfo {
    pub code: &'static str,
    pub severity: Severity,
    pub dispositions: &'static [Disposition],
    pub meaning: &'static str,
}

use Disposition as D;
use Severity as S;

/// The initial stable codes. A meaning never changes and a code is never reused.
pub const NOTE_CODES: &[CodeInfo] = &[
    CodeInfo {
        code: "source.opaque_retained",
        severity: S::Info,
        dispositions: &[D::RetainedOpaque],
        meaning: "Bytes retained; semantic interpretation unavailable",
    },
    CodeInfo {
        code: "source.unsupported_dropped",
        severity: S::Dropped,
        dispositions: &[D::Dropped],
        meaning: "Identified source feature could not be retained",
    },
    CodeInfo {
        code: "source.recovery_applied",
        severity: S::Degraded,
        dispositions: &[D::Approximated, D::Substituted],
        meaning: "Documented recovery changes interpretation; include assumptions",
    },
    CodeInfo {
        code: "layer.unmapped",
        severity: S::Degraded,
        dispositions: &[D::Unresolved],
        meaning: "Layer identity retained but role unresolved",
    },
    CodeInfo {
        code: "geometry.approximated",
        severity: S::Degraded,
        dispositions: &[D::Approximated],
        meaning: "Exact carrier replaced in the output; include error bound",
    },
    CodeInfo {
        code: "numeric.quantized",
        severity: S::Degraded,
        dispositions: &[D::Approximated],
        meaning: "Target grid or unit conversion changes numeric values",
    },
    CodeInfo {
        code: "text.font_substituted",
        severity: S::Degraded,
        dispositions: &[D::Substituted],
        meaning: "Requested glyph source replaced",
    },
    CodeInfo {
        code: "text.variable_unresolved",
        severity: S::Degraded,
        dispositions: &[D::Unresolved],
        meaning: "Expression retained without a reliable value",
    },
    CodeInfo {
        code: "resource.unresolved",
        severity: S::Degraded,
        dispositions: &[D::Unresolved],
        meaning: "Referenced resource unavailable or disallowed",
    },
    CodeInfo {
        code: "resource.checksum_mismatch",
        severity: S::Degraded,
        dispositions: &[D::Unresolved],
        meaning: "Available bytes do not match the expected checksum",
    },
    CodeInfo {
        code: "zone.fill_stale",
        severity: S::Degraded,
        dispositions: &[D::Unresolved],
        meaning: "Filled result cannot be established as current",
    },
    CodeInfo {
        code: "rule.opaque_retained",
        severity: S::Info,
        dispositions: &[D::RetainedOpaque],
        meaning: "Rule expression retained without executable neutral semantics",
    },
    CodeInfo {
        code: "target.feature_dropped",
        severity: S::Dropped,
        dispositions: &[D::Dropped],
        meaning: "Target cannot carry a named design feature",
    },
    CodeInfo {
        code: "target.intent_flattened",
        severity: S::Degraded,
        dispositions: &[D::Substituted, D::Approximated],
        meaning: "Editable feature becomes final geometry or text",
    },
    CodeInfo {
        code: "fidelity.invalidated",
        severity: S::Degraded,
        dispositions: &[D::Dropped, D::Unresolved],
        meaning: "Retained native data no longer safe after editing",
    },
    CodeInfo {
        code: "legacy.unclassified",
        severity: S::Info,
        dispositions: &[
            D::Preserved,
            D::RetainedOpaque,
            D::Approximated,
            D::Substituted,
            D::Unresolved,
            D::Dropped,
        ],
        meaning: "Original diagnostic retained pending code audit",
    },
    CodeInfo {
        code: "schematic.link_unresolved",
        severity: S::Degraded,
        dispositions: &[D::Unresolved],
        meaning: "A schematic object has no single, consistent match on the board; its link stays unknown",
    },
];

/// Why a note was refused by the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// The code is not registered.
    Unregistered(String),
    /// The severity is below the code's registered default: a loss cannot be demoted.
    Demoted {
        code: String,
        default: Severity,
        given: Severity,
    },
    /// The disposition is not allowed for the code.
    DispositionNotAllowed {
        code: String,
        disposition: Disposition,
    },
    /// A codec namespace was registered twice, or a code lies outside its namespace.
    BadNamespace(String),
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegistryError::Unregistered(code) => write!(f, "note code {code} is not registered"),
            RegistryError::Demoted {
                code,
                default,
                given,
            } => {
                write!(
                    f,
                    "note {code} reports {given:?}, below its registered {default:?}"
                )
            }
            RegistryError::DispositionNotAllowed { code, disposition } => {
                write!(f, "note {code} may not have disposition {disposition:?}")
            }
            RegistryError::BadNamespace(name) => {
                write!(f, "cannot register codec namespace {name}")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// The core codes plus any codec namespaces registered by adapters.
#[derive(Debug, Clone)]
pub struct Registry {
    codec: BTreeMap<String, CodeInfoOwned>,
    namespaces: Vec<String>,
}

#[derive(Debug, Clone)]
struct CodeInfoOwned {
    severity: Severity,
    dispositions: Vec<Disposition>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::core()
    }
}

impl Registry {
    /// The core codes only.
    pub fn core() -> Registry {
        Registry {
            codec: BTreeMap::new(),
            namespaces: Vec::new(),
        }
    }

    /// Registers the codes of one codec namespace (`altium.`, for example). Each code must start
    /// with the namespace and a dot. The namespace and its codes must not collide with
    /// registered ones.
    pub fn register_namespace(
        &mut self,
        namespace: &str,
        codes: &[(&str, Severity, &[Disposition])],
    ) -> Result<(), RegistryError> {
        let valid = !namespace.is_empty()
            && namespace
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        let core_taken = NOTE_CODES
            .iter()
            .any(|c| c.code.split('.').next() == Some(namespace));
        if !valid || core_taken || self.namespaces.iter().any(|n| n == namespace) {
            return Err(RegistryError::BadNamespace(namespace.to_string()));
        }
        let prefix = format!("{namespace}.");
        for (code, _, _) in codes {
            if !code.starts_with(&prefix) || code.len() == prefix.len() {
                return Err(RegistryError::BadNamespace((*code).to_string()));
            }
        }
        self.namespaces.push(namespace.to_string());
        for (code, severity, dispositions) in codes {
            self.codec.insert(
                (*code).to_string(),
                CodeInfoOwned {
                    severity: *severity,
                    dispositions: dispositions.to_vec(),
                },
            );
        }
        Ok(())
    }

    pub fn is_registered(&self, code: &str) -> bool {
        NOTE_CODES.iter().any(|c| c.code == code) || self.codec.contains_key(code)
    }

    /// Checks a note against the registry: registered, not demoted, disposition allowed.
    pub fn check_note(&self, note: &Note) -> Result<(), RegistryError> {
        let (default, allowed): (Severity, Vec<Disposition>) =
            if let Some(core) = NOTE_CODES.iter().find(|c| c.code == note.code) {
                (core.severity, core.dispositions.to_vec())
            } else if let Some(info) = self.codec.get(&note.code) {
                (info.severity, info.dispositions.clone())
            } else {
                return Err(RegistryError::Unregistered(note.code.clone()));
            };
        if note.severity < default {
            return Err(RegistryError::Demoted {
                code: note.code.clone(),
                default,
                given: note.severity,
            });
        }
        if !allowed.contains(&note.disposition) {
            return Err(RegistryError::DispositionNotAllowed {
                code: note.code.clone(),
                disposition: note.disposition,
            });
        }
        Ok(())
    }
}
