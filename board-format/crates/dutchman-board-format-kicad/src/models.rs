//! The parts' 3D models as STEP files beside the board: a `model` in each footprint that links
//! one with a path from the project's folder, and each different file once. A model that the
//! document only links to keeps its link, as the document has it.
//! `docs/neutral-format/kicad-writer.md` has the form and what we checked.
use std::collections::BTreeSet;

use dutchman_board_core::{Listed, Note, Refusal, Stage};
use dutchman_board_model::{
    object_path, Color, Component, Document, Id, ModelFile, ModelFiles, ModelInstance, NoModelFile,
    ResourceData, BODIES_OF_NO_PART, HOLDS_ATTRIBUTE, MODEL_FOLDER,
};

use super::{dropped, Growth};

/// The most models on one part.
const MAX_PER_PART: usize = 64;
/// The longest link that is written, in bytes.
const MAX_LINK: usize = 1024;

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
    files: ModelFiles,
    /// The resources that are written, or counted as withheld.
    used: BTreeSet<Id>,
    /// The models of parts that a caller of the board alone does not get.
    withheld: Listed,
}

impl Models {
    pub(super) fn new(take: bool) -> Models {
        Models {
            take,
            files: ModelFiles::default(),
            used: BTreeSet::new(),
            withheld: Listed::default(),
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
                self.withheld.add_times(field, 1);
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
        let name = self
            .files
            .name_of(document, id, growth.budget, output as u64)?;
        if name.is_ok() {
            self.used.insert(id.clone());
        }
        Ok(name.map_err(why_not))
    }

    /// Takes files that the board itself holds: its pictures.
    pub(super) fn use_files(&mut self, files: &BTreeSet<Id>) {
        self.used.extend(files.iter().cloned());
    }

    /// Notes what of the document's resources does not go with the board, and gives the files.
    pub(super) fn finish(
        self,
        document: &Document,
        growth: &mut Growth,
        output: &str,
        notes: &mut Vec<Note>,
    ) -> Result<Vec<ModelFile>, Refusal> {
        if !self.withheld.is_empty() {
            let note = Note::new(
                "target.feature_dropped",
                Stage::Encode,
                format!(
                    "The {} 3D models of the parts are not included: only the board was asked for",
                    self.withheld.count()
                ),
            );
            notes.push(self.withheld.note(note));
        }
        for (id, resource) in &document.resources {
            let path = object_path("", "resources", id);
            if !self.used.contains(id) {
                dropped(notes, &path);
            } else if self.take && resource.license.is_some() {
                dropped(notes, &format!("{path}/license"));
            }
            growth.report(notes)?;
        }
        growth.check(output, notes)?;
        Ok(self.files.into_files())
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

/// Why a model file is not written, in the words of the KiCad writer.
fn why_not(why: NoModelFile) -> String {
    match why {
        NoModelFile::Missing => {
            "This 3D model points to no file, so it is missing from the new file".into()
        }
        NoModelFile::Linked => {
            "The board only links to the file of this 3D model, so it is missing from the new \
             file. Add it in KiCad"
                .into()
        }
        NoModelFile::TooLarge { size, most } => {
            format!("The model file has {size} bytes, and one may have at most {most}")
        }
        NoModelFile::Full { files, bytes } => {
            format!("A board takes at most {files} model files with {bytes} bytes in all")
        }
        NoModelFile::Damaged => {
            "The file of this 3D model is damaged, so it is missing from the new file".into()
        }
        NoModelFile::NotStep => "Only a STEP model is written".into(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_core::{Budget, NoteMeter};
    use serde_json::json;

    /// A document whose one resource has this data.
    fn document(base64: &str) -> serde_json::Result<Document> {
        let mut document = Document::new("p");
        let resource = serde_json::from_value(json!({"media_type": "model/step",
            "byte_length": 5, "sha256": "00",
            "data": {"storage": "embedded", "base64": base64}}))?;
        document.resources.insert("m".into(), resource);
        Ok(document)
    }

    #[test]
    fn a_file_that_is_refused_is_decoded_once() -> serde_json::Result<()> {
        let budget = Budget::default();
        let growth = Growth {
            budget: &budget,
            notes: NoteMeter::default(),
            sizes: crate::sizes::Sizes::default(),
            held: Vec::new(),
        };
        let id: Id = "m".into();
        let mut models = Models::new(true);
        // `solid` in base64, which is no STEP file, and then one: the answer is remembered.
        for base64 in ["c29saWQ=", "SVNPLTEwMzAzLTIxOw=="] {
            let answer = models.file(&document(base64)?, &id, &growth, 0);
            let wanted = Err("Only a STEP model is written".to_string());
            assert!(matches!(answer, Ok(found) if found == wanted), "{base64}");
        }
        Ok(())
    }
}
