use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A validation error. Findings are not loss notes: they say the document is not valid, and
/// they never lower or raise a loss severity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// Stable code from [`FINDING_CODES`].
    pub code: String,
    /// JSON pointer to the offending value.
    pub path: String,
    pub message: String,
}

/// A registered finding code and what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindingInfo {
    pub code: &'static str,
    pub meaning: &'static str,
}

const fn f(code: &'static str, meaning: &'static str) -> FindingInfo {
    FindingInfo { code, meaning }
}

/// Every finding code the validator can return. Meanings never change; codes are never reused.
pub const FINDING_CODES: &[FindingInfo] = &[
    f(
        "document.format",
        "The format name is not the supported one",
    ),
    f("document.version", "The format version is not supported"),
    f("document.units", "The units are not millimeter and degree"),
    f(
        "document.tolerance",
        "A comparison tolerance is not finite and positive",
    ),
    f("id.empty", "An ID is empty"),
    f(
        "id.duplicate",
        "An ID appears twice where it must be unique",
    ),
    f(
        "ref.missing",
        "A reference names an object that does not exist",
    ),
    f("ref.cycle", "References form a cycle where none is allowed"),
    f("ref.kind", "A reference names an object of the wrong kind"),
    f("number.not_finite", "A number is NaN or infinite"),
    f(
        "number.out_of_range",
        "A number is outside its allowed range",
    ),
    f(
        "dimension.not_positive",
        "A dimension that must be positive is not",
    ),
    f("curve.invalid", "A curve has invalid parameters"),
    f(
        "curve.sweep",
        "An arc sweep is zero or outside [-360, 360] degrees",
    ),
    f(
        "curve.interval",
        "A trimmed parameter interval is empty or outside the curve domain",
    ),
    f(
        "spline.invalid",
        "A spline has an invalid degree, knot vector, weights, or control points",
    ),
    f(
        "path.not_continuous",
        "Consecutive curve uses of a closed contour do not meet within the tolerance",
    ),
    f("path.empty", "A path or contour has no curves"),
    f(
        "region.winding",
        "A region outer contour is not counterclockwise or a hole is not clockwise",
    ),
    f(
        "region.hole_outside",
        "A hole is not inside its outer contour",
    ),
    f(
        "region.self_intersecting",
        "A contour crosses itself and no fill rule is given",
    ),
    f(
        "layer.pair",
        "A paired-layer reference is not mutual or crosses sides",
    ),
    f(
        "layer.kind_mismatch",
        "A layer is used for something its kind does not allow",
    ),
    f(
        "stack.order",
        "Stack strata are not ordered top to bottom without overlap",
    ),
    f(
        "stack.thickness_mismatch",
        "The nominal thickness and the summed strata disagree",
    ),
    f("stack.span", "A layer span is not ordered along the stack"),
    f(
        "designator.duplicate",
        "Two components share a reference designator",
    ),
    f(
        "transform.inconsistent",
        "A stored transform contradicts the decomposed placement",
    ),
    f("transform.singular", "A transform cannot be inverted"),
    f("padstack.empty", "A padstack names no layer"),
    f(
        "drill.invalid",
        "A drill operation has an invalid profile, span, or back-drill",
    ),
    f("group.cycle", "Groups contain each other"),
    f(
        "rule.selector",
        "A rule selector is empty or names no object",
    ),
    f(
        "resource.length",
        "The embedded bytes do not have the declared length",
    ),
    f(
        "resource.digest",
        "The embedded bytes do not have the declared SHA-256",
    ),
    f(
        "resource.encoding",
        "Embedded bytes are not valid padded base64",
    ),
    f(
        "resource.digest_format",
        "A digest is not 64 lowercase hexadecimal digits",
    ),
    f("extension.name", "An extension key is not namespaced"),
    f(
        "extension.required_unknown",
        "A required extension is not understood",
    ),
    f(
        "fidelity.link",
        "A source-fidelity record links to nothing or to a missing object",
    ),
    f("font.unresolved", "A TrueType font names no resource"),
    f(
        "net.membership",
        "A net's pin list and a component's pad net disagree",
    ),
    f(
        "component.body_mode",
        "A component's body mode and its model instances disagree",
    ),
    f("shape.invalid", "A pad shape has invalid structure"),
    f(
        "note.invalid",
        "A note in the document is not registered, is demoted, or has a disallowed disposition",
    ),
    f(
        "coordinate.range",
        "A coordinate exceeds the 100,000 mm limit",
    ),
    f(
        "schematic.pin_net",
        "A schematic pin is on more than one net",
    ),
    f(
        "schematic.link",
        "A link between a schematic and its board is not one to one or contradicts its other end",
    ),
    f(
        "schematic.net_mismatch",
        "A schematic net and its linked board net have different pins",
    ),
];

/// Looks a finding code up.
pub fn finding_info(code: &str) -> Option<&'static FindingInfo> {
    FINDING_CODES.iter().find(|c| c.code == code)
}

impl Finding {
    pub fn new(code: &str, path: impl Into<String>, message: impl Into<String>) -> Finding {
        Finding {
            code: code.to_string(),
            path: path.into(),
            message: message.into(),
        }
    }
}
