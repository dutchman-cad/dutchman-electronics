//! The parts' 3D models as STEP files beside the board: a `model` in each footprint that links
//! one with a path from the project's folder, and each different file once. A model that the
//! document only links to keeps its link, as the document has it.
//! `docs/neutral-format/kicad-writer.md` has the form and what we checked.
use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use dutchman_board_core::{Note, Refusal, Stage};
use dutchman_board_model::{
    Color, Component, Document, Id, ModelInstance, ResourceData, BODIES_OF_NO_PART, HOLDS_ATTRIBUTE,
};

use super::{dropped, Growth};

/// The folder of the model files, beside the board.
pub const MODEL_FOLDER: &str = "3dmodels";

/// A STEP file that a written board links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// From the folder of the board, with `/` between its two names. The file name is safe on
    /// every platform.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// The largest model file that we write, and the most bytes of all of them.
const MAX_MODEL: u64 = 32 << 20;
const MAX_TOTAL: u64 = 128 << 20;
/// The most different files, and the most models on one part.
const MAX_FILES: usize = 4096;
const MAX_PER_PART: usize = 64;
/// The longest link that is written, in bytes.
const MAX_LINK: usize = 1024;
/// The longest part of a file name that comes from the source, in bytes.
const MAX_STEM: usize = 100;
/// How much of a file's digest its name carries, so that two different files do not take the
/// same name, also from two boards in one folder.
const DIGEST: usize = 12;

/// How a model stands, as KiCad's `model` says it.
struct Stands {
    offset: [f64; 3],
    scale: [f64; 3],
    rotate: [f64; 3],
}

/// The model files of one board.
pub(super) struct Models {
    /// Whether the caller takes the files.
    take: bool,
    /// The file name of each different file, by its digest.
    names: BTreeMap<String, String>,
    /// The names that are taken, in small letters.
    taken: BTreeSet<String>,
    /// The resources that are written, or counted as withheld.
    used: BTreeSet<Id>,
    files: Vec<ModelFile>,
    total: u64,
    /// The models of parts that a caller of the board alone does not get.
    withheld: u64,
}

impl Models {
    pub(super) fn new(take: bool) -> Models {
        Models {
            take,
            names: BTreeMap::new(),
            taken: BTreeSet::new(),
            used: BTreeSet::new(),
            files: Vec::new(),
            total: 0,
            withheld: 0,
        }
    }

    /// Writes the models of one component into its footprint.
    pub(super) fn part(
        &mut self,
        document: &Document,
        component: &Component,
        growth: &mut Growth,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Result<(), Refusal> {
        // The stand-in for the bodies of no part keeps a hidden one, hidden, so that all the
        // source board holds is there.
        let keeps_hidden = component
            .attributes
            .get(HOLDS_ATTRIBUTE)
            .is_some_and(|holds| holds == BODIES_OF_NO_PART);
        let mut count = 0_usize;
        for (i, model) in component.models.iter().enumerate() {
            growth.report(notes)?;
            let field = format!("{path}/models/{i}");
            let link = link(document, &model.resource);
            if !self.take && link.is_none() {
                self.withheld = self.withheld.saturating_add(1);
                self.used.insert(model.resource.clone());
                continue;
            }
            if component.placement.mirror == Some(true) {
                left_out(notes, &field, "A model of a mirrored part is not written");
                continue;
            }
            let hidden = model.visible == Some(false);
            if hidden && !keeps_hidden && link.is_none() {
                left_out(notes, &field, "A hidden model is not written");
                continue;
            }
            if model.unit_scale.is_some_and(|unit| unit != 1.0) {
                left_out(
                    notes,
                    &field,
                    "A STEP model gives its own unit of length, so the unit given on the board is \
                 not used",
                );
                continue;
            }
            let Some(stands) = stands(model) else {
                left_out(
                    notes,
                    &field,
                    "This 3D model is bent in a way KiCad cannot do, so it is missing from the \
                     new file",
                );
                continue;
            };
            if count >= MAX_PER_PART {
                left_out(
                    notes,
                    &field,
                    &format!("A part has at most {MAX_PER_PART} models"),
                );
                continue;
            }
            let (target, opacity) = match link {
                Some(uri) => {
                    if uri.len() > MAX_LINK
                        || uri.contains("://")
                        || uri.chars().any(char::is_control)
                    {
                        left_out(
                            notes,
                            &field,
                            "The link to the file of this 3D model is not a path that KiCad \
                             reads, so it is missing from the new file",
                        );
                        continue;
                    }
                    self.used.insert(model.resource.clone());
                    (uri.to_string(), model.appearance.as_ref().and_then(opacity))
                }
                None => match self.file(document, &model.resource, growth, output.len())? {
                    Ok(name) => (
                        format!("${{KIPRJMOD}}/{MODEL_FOLDER}/{name}"),
                        model.appearance.as_ref().and_then(opacity),
                    ),
                    Err(why) => {
                        left_out(notes, &field, &why);
                        continue;
                    }
                },
            };
            if model.appearance.is_some() && opacity.is_none() {
                dropped(notes, &format!("{field}/appearance"));
            }
            output.push_str(&format!(
                "(model {}{}{} (offset (xyz {})) (scale (xyz {})) (rotate (xyz {})))\n",
                super::quoted(&target),
                if hidden { " (hide yes)" } else { "" },
                opacity.map_or_else(String::new, |o| format!(" (opacity {o})")),
                triple(stands.offset),
                triple(stands.scale),
                triple(stands.rotate),
            ));
            count = count.saturating_add(1);
        }
        Ok(())
    }

    /// The name of a resource's file, keeping the file the first time. The inner error says why
    /// the file is not written.
    fn file(
        &mut self,
        document: &Document,
        id: &Id,
        growth: &Growth,
        output: usize,
    ) -> Result<Result<String, String>, Refusal> {
        let Some(resource) = document.resources.get(id) else {
            return Ok(Err(
                "This 3D model points to no file, so it is missing from the new file".into(),
            ));
        };
        if let Some(name) = self.names.get(&resource.sha256) {
            self.used.insert(id.clone());
            return Ok(Ok(name.clone()));
        }
        let ResourceData::Embedded { base64 } = &resource.data else {
            return Ok(Err(
                "The board only links to the file of this 3D model, so it is missing from the new \
             file. Add it in KiCad"
                    .into(),
            ));
        };
        let size = resource.byte_length;
        if size > MAX_MODEL {
            return Ok(Err(format!(
                "The model file has {size} bytes, and one may have at most {MAX_MODEL}"
            )));
        }
        if self.total.saturating_add(size) > MAX_TOTAL || self.files.len() >= MAX_FILES {
            return Ok(Err(format!(
                "A board takes at most {MAX_FILES} model files with {MAX_TOTAL} bytes in all"
            )));
        }
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(base64) else {
            return Ok(Err(
                "The file of this 3D model is damaged, so it is missing from the new file".into(),
            ));
        };
        if !is_step(&bytes) {
            return Ok(Err("Only a STEP model is written".into()));
        }
        growth.budget.check(
            "max_output_bytes",
            growth.budget.max_output_bytes,
            (output as u64)
                .saturating_add(self.total)
                .saturating_add(size),
        )?;
        let original = resource.original_name.as_deref().unwrap_or(id);
        let name = self.name(original, &resource.sha256);
        self.total = self.total.saturating_add(size);
        self.files.push(ModelFile {
            path: format!("{MODEL_FOLDER}/{name}"),
            bytes,
        });
        self.names.insert(resource.sha256.clone(), name.clone());
        self.used.insert(id.clone());
        Ok(Ok(name))
    }

    /// A file name for every platform from the source's name and the file's digest. Nothing of a
    /// folder in the source's name stays, and no character that a file system or a link could
    /// take for something else. With a dot only before the ending, and the digest before it, the
    /// name is never one that Windows keeps for a device.
    fn name(&mut self, original: &str, digest: &str) -> String {
        let last = original.rsplit(['/', '\\']).next().unwrap_or(original);
        let lower = last.to_ascii_lowercase();
        let (stem, ending) = [".step", ".stp"]
            .iter()
            .find_map(|ending| {
                let at = lower.strip_suffix(*ending)?.len();
                Some((last.get(..at)?, *ending))
            })
            .unwrap_or((last, ".step"));
        let mut safe = String::new();
        for c in stem.trim().chars() {
            if safe.len().saturating_add(c.len_utf8()) > MAX_STEM {
                break;
            }
            let plain = c.is_alphanumeric() || " -_()+,=".contains(c);
            safe.push(if plain { c } else { '_' });
        }
        if safe.is_empty() {
            safe.push_str("model");
        }
        let short: String = digest.chars().take(DIGEST).collect();
        // A file that we wrote before keeps its name, so that a board converted again links the
        // same file.
        let before = safe.strip_suffix(&format!("-{short}")).map(str::len);
        if let Some(length) = before.filter(|length| *length > 0) {
            safe.truncate(length);
        }
        let mut name = format!("{safe}-{short}{ending}");
        let mut number = 1_usize;
        while !self.taken.insert(name.to_lowercase()) {
            number = number.saturating_add(1);
            name = format!("{safe}-{short}-{number}{ending}");
        }
        name
    }

    /// Notes what of the document's resources does not go with the board, and gives the files.
    pub(super) fn finish(
        self,
        document: &Document,
        growth: &mut Growth,
        output: &str,
        notes: &mut Vec<Note>,
    ) -> Result<Vec<ModelFile>, Refusal> {
        if self.withheld > 0 {
            let mut note = Note::new(
                "target.feature_dropped",
                Stage::Encode,
                format!(
                    "The {} 3D models of the parts are not included: only the board was asked for",
                    self.withheld
                ),
            )
            .with_path("/resources");
            note.count = self.withheld;
            notes.push(note);
        }
        for (id, resource) in &document.resources {
            if !self.used.contains(id) {
                dropped(notes, &format!("/resources/{id}"));
            } else if self.take && resource.license.is_some() {
                dropped(notes, &format!("/resources/{id}/license"));
            }
            growth.report(notes)?;
        }
        growth.check(output, notes)?;
        Ok(self.files)
    }
}

/// The link of a resource that the document only links to.
fn link<'a>(document: &'a Document, id: &Id) -> Option<&'a str> {
    match &document.resources.get(id)?.data {
        ResourceData::Linked { uri } if !uri.is_empty() => Some(uri),
        _ => None,
    }
}

/// The opacity that the source's description of an appearance states in KiCad's words,
/// `(opacity 0.5)`, and nothing else.
fn opacity(color: &Color) -> Option<f64> {
    if color.rgba.is_some() {
        return None;
    }
    let value: f64 = color
        .source
        .as_deref()?
        .strip_prefix("(opacity ")?
        .strip_suffix(')')?
        .parse()
        .ok()?;
    (0.0..=1.0).contains(&value).then_some(value)
}

fn left_out(notes: &mut Vec<Note>, path: &str, why: &str) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, why).with_path(path));
}

/// STEP files start with `ISO-10303-21`, after an optional byte order mark and white space.
fn is_step(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes.trim_ascii_start().starts_with(b"ISO-10303-21")
}

fn triple(v: [f64; 3]) -> String {
    let [x, y, z] = v.map(|n| if n == 0.0 { 0.0 } else { n });
    format!("{x} {y} {z}")
}

/// Rounds away what the sines and cosines leave behind.
fn round(value: f64) -> f64 {
    (value * 1e9).round() / 1e9
}

/// The offset, scale, and `rotate` of a transform that is a scale, then turns about X, Y, and Z,
/// then a move. `None` for a shear or a mirror. KiCad's `rotate` turns a model the other way
/// about each axis, so its angles are the negated ones.
fn stands(model: &ModelInstance) -> Option<Stands> {
    let [xx, xy, xz, tx, yx, yy, yz, ty, zx, zy, zz, tz] = model.transform.matrix;
    let columns = [[xx, yx, zx], [xy, yy, zy], [xz, yz, zz]];
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let scale = [0, 1, 2].map(|i: usize| {
        columns
            .get(i)
            .map_or(0.0, |column| dot(column, column).sqrt())
    });
    if scale.iter().any(|s| !s.is_finite() || *s <= 0.0) {
        return None;
    }
    let [sx, sy, sz] = scale;
    let [x, y, z] = columns;
    let (x, y, z) = (x.map(|v| v / sx), y.map(|v| v / sy), z.map(|v| v / sz));
    let square = [dot(&x, &y), dot(&x, &z), dot(&y, &z)]
        .iter()
        .all(|d| d.abs() < 1e-6);
    let handed = x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0])
        + x[2] * (y[0] * z[1] - y[1] * z[0]);
    if !square || handed <= 0.0 || ![tx, ty, tz].iter().all(|v| v.is_finite()) {
        return None;
    }
    let level = x[0].hypot(x[1]);
    let about_y = (-x[2]).atan2(level);
    let (about_x, about_z) = if level > 1e-9 {
        (y[2].atan2(z[2]), x[1].atan2(x[0]))
    } else {
        // Y is turned by a quarter turn, and X and Z turn about one line: all of it goes to X.
        ((-z[1]).atan2(y[1]), 0.0)
    };
    Some(Stands {
        offset: [tx, ty, tz],
        scale: scale.map(round),
        rotate: [about_x, about_y, about_z].map(|a| -round(a.to_degrees())),
    })
}
