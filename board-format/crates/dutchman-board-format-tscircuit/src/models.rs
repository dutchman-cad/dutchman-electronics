//! The parts' 3D models as STEP files in a folder beside the Circuit JSON file: one
//! `cad_component` for each model of a part, with a relative `model_step_url`, and each
//! different file once. `docs/neutral-format/tscircuit-writer.md` has the form, the frame, and
//! its sources.
use std::collections::BTreeSet;

use dutchman_board_core::{Budget, Note, Refusal, Stage};
use dutchman_board_model::{
    object_path, Component, Document, Id, ModelFile, ModelFiles, ModelInstance, NoModelFile, Point,
    Side, MODEL_FOLDER,
};
use serde_json::{json, Value};

use super::{loss, Growth};

/// The most models on one part.
const MAX_PER_PART: usize = 64;

/// Where a model stands, as tscircuit's published converter and viewer read a `cad_component`:
/// the file's point `v` lands at `position + Rx Ry Rz (scale v - origin)`, so a turn about Z
/// comes first and one about X last.
#[derive(Debug)]
struct Stands {
    position: [f64; 3],
    rotation: [f64; 3],
    origin: [f64; 3],
    scale: f64,
}

/// The model files of one board.
pub(super) struct Models {
    files: ModelFiles,
    /// The resources that are written.
    used: BTreeSet<Id>,
}

/// The part that the models are on: its ID in the written file, the path of its component in the
/// document, and half the board's thickness.
pub(super) struct Part<'a> {
    pub(super) owner: &'a str,
    pub(super) path: &'a str,
    pub(super) half: f64,
}

impl Models {
    pub(super) fn new() -> Models {
        Models {
            files: ModelFiles::default(),
            used: BTreeSet::new(),
        }
    }

    /// Adds a `cad_component` for each model of the part that can be written, and a note for
    /// each other one. Returns how many it added.
    pub(super) fn part(
        &mut self,
        document: &Document,
        component: &Component,
        part: &Part<'_>,
        out: &mut Vec<Value>,
        notes: &mut Vec<Note>,
        (budget, growth): (&Budget, &mut Growth),
    ) -> Result<usize, Refusal> {
        let mut count = 0_usize;
        for (i, model) in component.models.iter().enumerate() {
            growth.report(notes)?;
            let field = format!("{}/models/{i}", part.path);
            if count >= MAX_PER_PART {
                left_out(
                    notes,
                    &field,
                    &format!("A part has at most {MAX_PER_PART} models"),
                );
                continue;
            }
            if model.visible == Some(false) {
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
            let Some(stands) = stands(component, model, part.half) else {
                left_out(
                    notes,
                    &field,
                    "This 3D model is bent or stretched in a way a Circuit JSON file cannot state, \
                     so it is missing from the new file",
                );
                continue;
            };
            let name = match self.files.name_of(document, &model.resource, budget, 0)? {
                Ok(name) => name,
                Err(why) => {
                    left_out(notes, &field, &why_not(why));
                    continue;
                }
            };
            self.used.insert(model.resource.clone());
            let xyz = |[x, y, z]: [f64; 3]| json!({"x": x, "y": y, "z": z});
            let mut element = json!({
                "type": "cad_component",
                "cad_component_id": format!("{}/model/{i}", part.owner),
                "pcb_component_id": part.owner,
                "source_component_id": part.owner,
                "position": xyz(stands.position),
                "rotation": xyz(stands.rotation),
                "model_origin_position": xyz(stands.origin),
                "model_step_url": format!("./{MODEL_FOLDER}/{name}"),
            });
            if stands.scale != 1.0 {
                if let Some(fields) = element.as_object_mut() {
                    let factor = json!(stands.scale);
                    fields.insert("model_unit_to_mm_scale_factor".into(), factor);
                }
            }
            out.push(element);
            if model.appearance.is_some() {
                loss(notes, &format!("{field}/appearance"));
            }
            count = count.saturating_add(1);
            growth.check(out, notes)?;
        }
        Ok(count)
    }

    /// Notes what of the document's resources does not go with the file, and gives the files.
    pub(super) fn finish(
        self,
        document: &Document,
        notes: &mut Vec<Note>,
        growth: &mut Growth,
    ) -> Result<Vec<ModelFile>, Refusal> {
        let pictures = crate::envelope::picture_files(document);
        let resources = document.resources.iter();
        let mut resources = resources
            .filter(|(id, _)| !pictures.contains(id.as_str()))
            .peekable();
        if self.used.is_empty() {
            if resources.peek().is_some() {
                loss(notes, "/resources");
            }
        } else {
            for (id, resource) in resources {
                let path = object_path("", "resources", id);
                if !self.used.contains(id) {
                    loss(notes, &path);
                } else if resource.license.is_some() {
                    loss(notes, &format!("{path}/license"));
                }
                growth.report(notes)?;
            }
        }
        Ok(self.files.into_files())
    }
}

/// Where the model of a part on the top or the bottom stands. A model is scaled, turned, and
/// moved in the part's frame; the bottom turns that frame half round about X, and the part's
/// rotation turns it about Z. `None` for a shear, a mirror, or a scale that differs by axis.
fn stands(component: &Component, model: &ModelInstance, half: f64) -> Option<Stands> {
    let [xx, xy, xz, tx, yx, yy, yz, ty, zx, zy, zz, tz] = model.transform.matrix;
    let columns = [[xx, yx, zx], [xy, yy, zy], [xz, yz, zz]];
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let [x, y, z] = columns;
    let scales = [x, y, z].map(|column| dot(&column, &column).sqrt());
    let [sx, sy, sz] = scales;
    let usable = |s: f64| s.is_finite() && s > 0.0 && (s - sx).abs() <= sx * 1e-6;
    if !scales.into_iter().all(usable) || ![tx, ty, tz].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (x, y, z) = (x.map(|v| v / sx), y.map(|v| v / sy), z.map(|v| v / sz));
    let square = [dot(&x, &y), dot(&x, &z), dot(&y, &z)]
        .iter()
        .all(|d| d.abs() < 1e-6);
    let handed = x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0])
        + x[2] * (y[0] * z[1] - y[1] * z[0]);
    if !square || handed <= 0.0 {
        return None;
    }
    let place = &component.placement;
    let face = if place.side == Side::Bottom {
        -1.0
    } else {
        1.0
    };
    let (sin, cos) = (place.rotation % 360.0).to_radians().sin_cos();
    // A vector of the part's frame in the board's.
    let board = |[a, b, c]: [f64; 3]| {
        let (b, c) = (face * b, face * c);
        [cos * a - sin * b, sin * a + cos * b, c]
    };
    let [ax, _, az] = board(x);
    let [bx, by, bz] = board(y);
    let [cx, cy, cz] = board(z);
    // The angles of Rx Ry Rz, whose columns are those three.
    let level = ax.hypot(bx);
    let about_y = cx.atan2(level);
    let (about_x, about_z) = if level > 1e-9 {
        ((-cy).atan2(cz), (-bx).atan2(ax))
    } else {
        // Y is turned by a quarter turn, and X and Z turn about one line: all of it goes to X.
        (bz.atan2(by), 0.0)
    };
    let [dx, dy, dz] = board([tx, ty, tz]);
    let Point { x: px, y: py } = place.position;
    let mut position = [px + dx, py + dy, face * half + dz];
    let mut origin = [0.0; 3];
    // The viewer moves a part on the bottom that stands at or above the board's middle to the
    // other side. There the part keeps its face, and the model's origin takes the height.
    if place.side == Side::Bottom && position[2] >= 0.0 {
        let above = position[2] + half;
        position[2] = -half;
        origin = [-above * az, -above * bz, -above * cz];
    }
    if !position.iter().chain(&origin).all(|v| v.is_finite()) {
        return None;
    }
    let angle = |radians: f64| {
        let degrees = round(radians.to_degrees());
        if degrees == -180.0 {
            180.0
        } else {
            degrees
        }
    };
    Some(Stands {
        position: position.map(round),
        rotation: [about_x, about_y, about_z].map(angle),
        origin: origin.map(round),
        scale: round(sx),
    })
}

/// Rounds away what the sines and cosines leave behind, and the sign of a zero.
fn round(value: f64) -> f64 {
    let rounded = (value * 1e9).round() / 1e9;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// Why a model file is not written.
fn why_not(why: NoModelFile) -> String {
    match why {
        NoModelFile::Missing => {
            "This 3D model points to no file, so it is missing from the new file".into()
        }
        NoModelFile::Linked => {
            "The board only links to the file of this 3D model, so it is missing from the new file"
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

fn left_out(notes: &mut Vec<Note>, path: &str, why: &str) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, why).with_path(path));
}
