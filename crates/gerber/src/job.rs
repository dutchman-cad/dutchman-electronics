//! The Gerber job file (Job Format 2020.08): JSON with the board's general specs, its files
//! and their roles, and its material stack-up.

use serde_json::Value;

/// One entry of `FilesAttributes`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct JobFile {
    pub path: String,
    /// `FileFunction`, split at its commas.
    pub function: Vec<String>,
    pub polarity: Option<String>,
}

/// One entry of `MaterialStackup`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Material {
    pub kind: String,
    pub thickness: Option<f64>,
    pub color: Option<String>,
}

/// What the reader takes from a job file.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Job {
    /// `ProjectId`: name, GUID and revision as the Layer Format's `.ProjectId` writes them.
    pub project: Option<String>,
    pub name: Option<String>,
    pub layer_number: Option<u32>,
    pub thickness: Option<f64>,
    pub finish: Option<String>,
    pub files: Vec<JobFile>,
    pub stackup: Vec<Material>,
    /// Entries of `DesignRules`, which the board model has no place for.
    pub design_rules: usize,
    /// `GeneralSpecs` flags set to true that describe the board's manufacture: impedance control,
    /// castellated holes, edge plating, edge connector.
    pub flags: Vec<String>,
    /// `ViaProtection`: the IPC-4761 types the job says the board's vias have, `None` left out. It
    /// does not say which vias.
    pub via_protection: Vec<String>,
    /// Material properties some `MaterialStackup` entry gives beyond type, thickness and color.
    pub material_properties: Vec<String>,
}

/// `GeneralSpecs` flags (Job Format) the reader does not keep.
const FLAGS: [&str; 4] = [
    "ImpedanceControlled",
    "Castellated",
    "EdgePlating",
    "EdgeConnector",
];

/// `MaterialStackup` members (Job Format) the reader does not keep.
const MATERIAL_PROPERTIES: [&str; 3] = ["Material", "DielectricConstant", "LossTangent"];

/// True when `head` starts like a job file: a JSON object with a `Header` member in it.
pub(crate) fn looks_like_job(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with('{') && text.contains("\"Header\"")
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// Reads a job file.
pub(crate) fn read(bytes: &[u8]) -> Result<Job, String> {
    board_model::input_limits::check_json(bytes).map_err(|e| e.to_string())?;
    let v: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("not a JSON job file: {e}"))?;
    if !v.get("Header").is_some_and(Value::is_object) {
        return Err("the job file has no Header".into());
    }
    let specs = v.get("GeneralSpecs");
    let at = |key: &str| specs.and_then(|s| s.get(key));
    let project = at("ProjectId").map(|p| {
        let part = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        [part("Name"), part("GUID"), part("Revision")].join(",")
    });
    let name = at("ProjectId")
        .and_then(|p| p.get("Name"))
        .and_then(text)
        .filter(|n| !n.is_empty());
    let files = v
        .get("FilesAttributes")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .filter_map(|f| {
                    Some(JobFile {
                        path: f.get("Path").and_then(text)?,
                        function: f
                            .get("FileFunction")
                            .and_then(Value::as_str)
                            .map(|s| s.split(',').map(|p| p.trim().to_string()).collect())
                            .unwrap_or_default(),
                        polarity: f.get("FilePolarity").and_then(text),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let stackup = v
        .get("MaterialStackup")
        .and_then(Value::as_array)
        .map(|layers| {
            layers
                .iter()
                .map(|m| Material {
                    kind: m.get("Type").and_then(text).unwrap_or_default(),
                    thickness: m
                        .get("Thickness")
                        .and_then(Value::as_f64)
                        .filter(|t| t.is_finite() && *t >= 0.0),
                    color: m.get("Color").and_then(text),
                })
                .collect()
        })
        .unwrap_or_default();
    let design_rules = v
        .get("DesignRules")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let flags = FLAGS
        .iter()
        .filter(|f| at(f) == Some(&Value::Bool(true)))
        .map(|f| (*f).to_string())
        .collect();
    let via_protection = at("ViaProtection")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(text)
        .filter(|t| t != "None")
        .collect();
    let materials = v.get("MaterialStackup").and_then(Value::as_array);
    let given = |property: &str| {
        let present = |x: &Value| x.get(property).is_some_and(|y| !y.is_null());
        materials.is_some_and(|m| m.iter().any(present))
    };
    let material_properties = MATERIAL_PROPERTIES
        .iter()
        .filter(|p| given(p))
        .map(|p| (*p).to_string())
        .collect();
    Ok(Job {
        design_rules,
        flags,
        via_protection,
        material_properties,
        project,
        name,
        layer_number: at("LayerNumber")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        thickness: at("BoardThickness")
            .and_then(Value::as_f64)
            .filter(|t| t.is_finite() && *t > 0.0),
        finish: at("Finish").and_then(text),
        files,
        stackup,
    })
}

/// The color name of a job file color, when it is one of the Job Format's names.
pub(crate) fn color_name(text: &str) -> Option<&str> {
    let name = text.split(',').next()?.trim();
    ["Red", "Yellow", "Green", "Blue", "White", "Black"]
        .contains(&name)
        .then_some(name)
}

/// A job file color (`Green`, `R12G34B56`, either with a finish after a comma) as 8-bit sRGB.
/// The named colors are plain sRGB primaries and mixes; the Job Format names no values for them.
pub(crate) fn color(text: &str) -> Option<(u8, u8, u8)> {
    let name = text.split(',').next()?.trim();
    let named = match name {
        "Red" => Some((255, 0, 0)),
        "Yellow" => Some((255, 255, 0)),
        "Green" => Some((0, 128, 0)),
        "Blue" => Some((0, 0, 255)),
        "White" => Some((255, 255, 255)),
        "Black" => Some((0, 0, 0)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let rest = name.strip_prefix('R')?;
    let (r, rest) = rest.split_once('G')?;
    let (g, b) = rest.split_once('B')?;
    Some((r.parse().ok()?, g.parse().ok()?, b.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deeply_nested_job_is_refused_before_building_a_tree() {
        let nested = format!(
            "{{\"Header\":{{}},\"extra\":{}0{}}}",
            "[".repeat(65),
            "]".repeat(65),
        );
        let error = read(nested.as_bytes()).unwrap_err();
        assert!(error.contains("nesting"), "{error}");
        let files = [crate::SetFile {
            name: "hostile.gbrjob".into(),
            bytes: nested.into_bytes(),
        }];
        assert!(matches!(
            crate::read_set("hostile.gbrjob", &files),
            Err(board_model::ReadError::Invalid(_))
        ));
    }

    #[test]
    fn reads_kicads_job_file() {
        let job = read(
            br#"{"Header":{"GenerationSoftware":{"Vendor":"KiCad"}},
            "GeneralSpecs":{"ProjectId":{"Name":"b","GUID":"0","Revision":"C1"},
              "LayerNumber":2,"BoardThickness":1.6,"Finish":"ENIG"},
            "FilesAttributes":[{"Path":"b-F_Mask.gts","FileFunction":"SolderMask,Top",
              "FilePolarity":"Negative"}],
            "MaterialStackup":[{"Type":"SolderMask","Thickness":0.01,"Color":"Green"}]}"#,
        )
        .expect("reads");
        assert_eq!(job.project.as_deref(), Some("b,0,C1"));
        assert_eq!(job.layer_number, Some(2));
        assert_eq!(job.files[0].function, vec!["SolderMask", "Top"]);
        assert_eq!(job.stackup[0].color.as_deref(), Some("Green"));
        assert!(looks_like_job(b"{\n  \"Header\": {"));
        assert!(!looks_like_job(b"{\"a\":1}"));
        assert_eq!(color("R10G20B30, Matte"), Some((10, 20, 30)));
        assert_eq!(color("White"), Some((255, 255, 255)));
        assert_eq!(color("Purple"), None);
    }
}
