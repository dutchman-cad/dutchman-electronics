//! The 3D models of the parts. A model file the source holds becomes an embedded resource,
//! once for each different file, and each part that uses it gets an instance with the part-local
//! transform. A body without a file (an outline with a height, or a ball) gets a STEP file from
//! [`crate::bodies`] when the target takes model files; else it has no place on a part and gets
//! a note there.
use std::collections::BTreeMap;

use base64::Engine as _;
use board_model as b;
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model as n;
use sha2::{Digest, Sha256};

use crate::{bodies, dropped};

/// The largest offset, in millimeters, and scale that a model instance may have.
const LARGEST_OFFSET: f64 = 1e5;
const LARGEST_SCALE: f64 = 1e6;

/// The media type of a STEP file.
const STEP_TYPE: &str = "model/step";

/// What became of one embedded model file.
#[derive(Clone)]
enum Kept {
    Resource(String),
    TooLarge,
}

/// The model files of one conversion.
pub(crate) struct Models<'a> {
    files: BTreeMap<&'a str, &'a b::EmbeddedModel>,
    /// What each file ID became, so a file is encoded once for hundreds of parts.
    by_id: BTreeMap<&'a str, Kept>,
    /// The resource of each different file, by its digest.
    by_digest: BTreeMap<String, String>,
    /// The most bytes of one file and of all files in base64, so that the neutral file can be
    /// read back under the same limits.
    largest: u64,
    most: u64,
    held: u64,
    /// The files made for bodies without one; `None` leaves those bodies out.
    shapes: Option<bodies::Shapes<String>>,
}

impl<'a> Models<'a> {
    pub(crate) fn new(
        files: &'a [b::EmbeddedModel],
        budget: &Budget,
        make_bodies: bool,
    ) -> Models<'a> {
        let mut by_name = BTreeMap::new();
        for file in files {
            by_name.entry(file.id.as_str()).or_insert(file);
        }
        Models {
            files: by_name,
            by_id: BTreeMap::new(),
            by_digest: BTreeMap::new(),
            largest: (budget.max_string_bytes / 4)
                .saturating_mul(3)
                .min(budget.max_resource_bytes),
            most: budget.max_input_bytes / 2,
            held: 0,
            shapes: make_bodies.then(bodies::Shapes::new),
        }
    }

    fn keep(&mut self, id: &'a str, doc: &mut n::Document) -> Option<Kept> {
        if let Some(kept) = self.by_id.get(id) {
            return Some(kept.clone());
        }
        let file = *self.files.get(id)?;
        let kept = self.store(&file.step, &file.name, doc);
        self.by_id.insert(id, kept.clone());
        Some(kept)
    }

    /// The resource of one file's bytes, the same for equal bytes.
    fn store(&mut self, bytes: &[u8], name: &str, doc: &mut n::Document) -> Kept {
        let length = bytes.len() as u64;
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let encoded = (length / 3).saturating_add(1).saturating_mul(4);
        if let Some(resource) = self.by_digest.get(&digest) {
            Kept::Resource(resource.clone())
        } else if length > self.largest || self.held.saturating_add(encoded) > self.most {
            Kept::TooLarge
        } else {
            self.held = self.held.saturating_add(encoded);
            let resource = format!("model-{}", self.by_digest.len());
            doc.resources.insert(
                resource.clone(),
                n::Resource {
                    media_type: media_type(bytes).into(),
                    byte_length: length,
                    sha256: digest.clone(),
                    original_name: Some(name.to_string()),
                    data: n::ResourceData::Embedded {
                        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
                    },
                    native_checksum: None,
                    license: None,
                },
            );
            self.by_digest.insert(digest, resource.clone());
            Kept::Resource(resource)
        }
    }

    /// Gives the part an instance of the STEP file of a body without a model file, or says why
    /// not in a note at the part.
    fn body(
        &mut self,
        model: &b::ModelRef,
        shape: Result<bodies::Shape, bodies::Lost>,
        out: &mut n::Component,
        doc: &mut n::Document,
        path: &str,
        field: &str,
    ) {
        let Some(mut shapes) = self.shapes.take() else {
            dropped(doc, path, bodies::note(model, None));
            return;
        };
        let opacity = model.opacity.or(model.color.and_then(|c| c.opacity));
        if opacity.is_some_and(|o| o <= 0.0) {
            dropped(
                doc,
                &format!("{field}/opacity"),
                "A 3D shape of this part is fully see-through, so it is left out.",
            );
        } else {
            let made = shape.and_then(|shape| {
                let resource = shapes.file(&shape, |file| {
                    let name = format!("{}.step", file.name);
                    match self.store(&file.bytes, &name, doc) {
                        Kept::Resource(resource) => Some(resource),
                        Kept::TooLarge => None,
                    }
                })?;
                Ok((resource, shape.at))
            });
            match made {
                Ok((resource, at)) => match transform(model).and_then(|t| moved(t, at)) {
                    Some(transform) => {
                        if opacity.is_some_and(|o| o < 1.0) {
                            dropped(
                                doc,
                                &format!("{field}/opacity"),
                                "The opacity of this 3D model is left out.",
                            );
                        }
                        out.models.push(instance(resource, transform));
                    }
                    None => dropped(
                        doc,
                        field,
                        "This 3D model has an offset, turn, or scale that is not usable.",
                    ),
                },
                Err(lost) => dropped(doc, path, bodies::note(model, Some(&lost))),
            }
        }
        self.shapes = Some(shapes);
    }

    /// Gives the part at `path` an instance for each model it has a file for, and a note for
    /// everything else.
    pub(crate) fn part(
        &mut self,
        source: &'a b::Placement,
        out: &mut n::Component,
        doc: &mut n::Document,
        path: &str,
    ) {
        // A part that shows no body lists no instance, so its hidden models only get a note.
        let shown: &'a [b::ModelRef] = if source.models_hidden {
            if !source.models.is_empty() {
                dropped(
                    doc,
                    path,
                    "The original board hides the 3D models of this part, so they are left out.",
                );
            }
            &[]
        } else {
            source.models.as_slice()
        };
        for (i, model) in shown.iter().enumerate() {
            let field = format!("{path}/models/{i}");
            let id = match &model.source {
                b::ModelSource::Embedded { id } => id.as_str(),
                b::ModelSource::External { file, .. } => {
                    dropped(
                        doc,
                        &field,
                        format!(
                            "The 3D model file {file:?} is linked, not stored in the board, and \
                             is left out."
                        ),
                    );
                    continue;
                }
                b::ModelSource::Extruded { .. } | b::ModelSource::Sphere { .. } => {
                    if let Some(shape) = bodies::shape(model) {
                        self.body(model, shape, out, doc, path, &field);
                    }
                    continue;
                }
            };
            let Some(transform) = transform(model) else {
                dropped(
                    doc,
                    &field,
                    "This 3D model has an offset, turn, or scale that is not usable.",
                );
                continue;
            };
            let resource = match self.keep(id, doc) {
                Some(Kept::Resource(resource)) => resource,
                Some(Kept::TooLarge) => {
                    dropped(
                        doc,
                        &field,
                        format!(
                            "This 3D model is left out: a model file may have at most {} bytes, \
                             and all of them together at most {} bytes in base64.",
                            self.largest, self.most
                        ),
                    );
                    continue;
                }
                None => {
                    doc.notes.push(
                        Note::new(
                            "resource.unresolved",
                            Stage::Encode,
                            "We could not read the file of this 3D model, so it is missing from \
                             the new file. Add it there if you need it.",
                        )
                        .with_path(field),
                    );
                    continue;
                }
            };
            if model.opacity.is_some_and(|o| o < 1.0) {
                dropped(
                    doc,
                    &format!("{field}/opacity"),
                    "The opacity of this 3D model is left out.",
                );
            }
            out.models.push(instance(resource, transform));
        }
        if !out.models.is_empty() {
            out.body_mode = n::BodyMode::Shown;
        }
        if source.height.is_some() {
            dropped(
                doc,
                &format!("{path}/height"),
                "The height of this part is not written.",
            );
        }
    }
}

fn instance(resource: String, transform: n::Transform3) -> n::ModelInstance {
    n::ModelInstance {
        resource,
        transform,
        unit_scale: None,
        visible: None,
        appearance: None,
    }
}

/// The transform of a file whose origin stands at `at` in the model's own frame. `None` when
/// that lands out of all proportion.
fn moved(mut transform: n::Transform3, at: [f64; 3]) -> Option<n::Transform3> {
    let [x, y, z] = at;
    let [xx, xy, xz, tx, yx, yy, yz, ty, zx, zy, zz, tz] = transform.matrix;
    let to = [
        xx * x + xy * y + xz * z + tx,
        yx * x + yy * y + yz * z + ty,
        zx * x + zy * y + zz * z + tz,
    ];
    if !to.iter().all(|v| v.abs() <= LARGEST_OFFSET) {
        return None;
    }
    let [tx, ty, tz] = to;
    transform.matrix = [xx, xy, xz, tx, yx, yy, yz, ty, zx, zy, zz, tz];
    Some(transform)
}

/// The part-local transform of a model: scaled, turned about X, then Y, then Z, then moved.
/// `None` for numbers that are not finite, not positive scales, or out of all proportion.
fn transform(model: &b::ModelRef) -> Option<n::Transform3> {
    let usable = model.offset.iter().all(|v| v.abs() <= LARGEST_OFFSET)
        && model.rotation_deg.iter().all(|v| v.is_finite())
        && model
            .scale
            .iter()
            .all(|v| *v > 1.0 / LARGEST_SCALE && *v <= LARGEST_SCALE);
    if !usable {
        return None;
    }
    let [a, b, c] = model.rotation_deg.map(|d| (d % 360.0).to_radians());
    let ((sa, ca), (sb, cb), (sc, cc)) = (a.sin_cos(), b.sin_cos(), c.sin_cos());
    let [x, y, z] = model.scale;
    let [tx, ty, tz] = model.offset;
    Some(n::Transform3 {
        matrix: [
            cc * cb * x,
            (cc * sb * sa - sc * ca) * y,
            (cc * sb * ca + sc * sa) * z,
            tx,
            sc * cb * x,
            (sc * sb * sa + cc * ca) * y,
            (sc * sb * ca - cc * sa) * z,
            ty,
            -sb * x,
            cb * sa * y,
            cb * ca * z,
            tz,
        ],
    })
}

/// STEP files start with `ISO-10303-21`, after an optional byte order mark and white space.
fn media_type(bytes: &[u8]) -> &'static str {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.trim_ascii_start().starts_with(b"ISO-10303-21") {
        STEP_TYPE
    } else {
        "application/octet-stream"
    }
}
