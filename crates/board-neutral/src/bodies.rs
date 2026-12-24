//! STEP files for the part bodies that have no model file: a flat outline with a height, and a
//! ball. A target that takes model files gets them; `board_step` writes the solids.
//!
//! Each shape is written at its own origin (the first point of its outline at the foot of the
//! body, or the center of the ball), and the part's instance of the file moves it there. So the
//! same shape at many places, also in different footprints, is one file.
//!
//! The board file is hostile input, so what is generated is bounded: the pieces of one outline,
//! the work on all outlines, the number of shapes, and their bytes.
use std::collections::BTreeMap;
use std::fmt::Write as _;

use board_model as b;
use board_step::StepError;

/// The most pieces (lines and arcs) of one outline.
const MAX_SEGMENTS: usize = 1024;
/// The most different shapes that are tried, and the most bytes of the files of all of them.
const MAX_SHAPES: usize = 2048;
const MAX_BYTES: u64 = 32 << 20;
/// The most outline points of all different shapes: a line counts one, and an arc as many as
/// `board_step` can sample it with to see that the outline does not cross itself.
const MAX_POINTS: usize = 500_000;
const ARC_POINTS: usize = 72;

/// A body in its own frame.
pub(crate) struct Shape {
    solid: Solid,
    color: Option<[u8; 3]>,
    /// Where the shape's origin stands in the model's own frame, before its turns and offset.
    pub(crate) at: [f64; 3],
}

enum Solid {
    /// From 0 up to `height`.
    Prism {
        outline: b::Contour,
        height: f64,
    },
    Ball {
        radius: f64,
    },
}

/// Why a shape gets no file.
#[derive(Clone)]
pub(crate) enum Lost {
    /// One of the bounds above, or those of the model files of the document.
    Bound,
    /// Its numbers make no solid.
    Broken(String),
}

/// A written file and the name that says what it holds.
pub(crate) struct File {
    pub(crate) name: &'static str,
    pub(crate) bytes: Vec<u8>,
}

/// The shape of a body that has no model file; `None` for a model that has or links one.
pub(crate) fn shape(model: &b::ModelRef) -> Option<Result<Shape, Lost>> {
    let color = model.color.map(|c| [c.r, c.g, c.b]);
    match &model.source {
        b::ModelSource::Embedded { .. } | b::ModelSource::External { .. } => None,
        b::ModelSource::Extruded {
            outline,
            standoff,
            height,
        } => Some(prism(outline, *standoff, *height, color)),
        b::ModelSource::Sphere { center, z, radius } => Some(Ok(Shape {
            solid: Solid::Ball { radius: *radius },
            color,
            at: [center.x, center.y, *z],
        })),
    }
}

fn prism(
    outline: &b::Contour,
    standoff: f64,
    height: f64,
    color: Option<[u8; 3]>,
) -> Result<Shape, Lost> {
    if outline.segments.len() > MAX_SEGMENTS {
        return Err(Lost::Bound);
    }
    let Some(origin) = outline.segments.first().map(|first| match first {
        b::Segment::Line { from, .. } => *from,
        b::Segment::Arc { center, .. } => *center,
    }) else {
        return Err(Lost::Broken("it has no outline".into()));
    };
    let moved = |p: b::Point| b::Point {
        x: p.x - origin.x,
        y: p.y - origin.y,
    };
    let segments = outline
        .segments
        .iter()
        .map(|segment| match *segment {
            b::Segment::Line { from, to } => b::Segment::Line {
                from: moved(from),
                to: moved(to),
            },
            b::Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => b::Segment::Arc {
                center: moved(center),
                radius,
                start_deg,
                end_deg,
                clockwise,
            },
        })
        .collect();
    Ok(Shape {
        solid: Solid::Prism {
            outline: b::Contour { segments },
            height: height - standoff,
        },
        color,
        at: [origin.x, origin.y, standoff],
    })
}

impl Shape {
    /// Equal for shapes that are the same within a millionth of a millimeter (or degree).
    fn key(&self) -> String {
        let mut key = format!("{:?}", self.color);
        let mut add = |values: &[f64]| {
            for value in values {
                // Adding zero turns a negative zero into zero.
                let _ = write!(key, " {}", (value * 1e6).round() + 0.0);
            }
        };
        match &self.solid {
            Solid::Ball { radius } => add(&[*radius]),
            Solid::Prism { outline, height } => {
                add(&[*height]);
                for segment in &outline.segments {
                    match *segment {
                        b::Segment::Line { from, to } => add(&[from.x, from.y, to.x, to.y]),
                        b::Segment::Arc {
                            center,
                            radius,
                            start_deg,
                            end_deg,
                            clockwise,
                        } => add(&[
                            center.x,
                            center.y,
                            radius,
                            start_deg,
                            end_deg,
                            f64::from(u8::from(clockwise)),
                        ]),
                    }
                }
            }
        }
        key
    }

    fn points(&self) -> usize {
        match &self.solid {
            Solid::Ball { .. } => 1,
            Solid::Prism { outline, .. } => outline.segments.iter().fold(0, |sum, segment| {
                sum.saturating_add(match segment {
                    b::Segment::Line { .. } => 1,
                    b::Segment::Arc { .. } => ARC_POINTS,
                })
            }),
        }
    }

    fn write(&self) -> Result<File, StepError> {
        let (name, step) = match &self.solid {
            Solid::Ball { radius } => (
                "ball",
                board_step::colored_sphere(*radius, "ball", self.color)?,
            ),
            Solid::Prism { outline, height } => {
                let name = match outline.segments.as_slice() {
                    [b::Segment::Arc { .. }] => "cylinder",
                    _ => "body",
                };
                (
                    name,
                    board_step::colored_prism(outline, 0.0, *height, name, self.color)?,
                )
            }
        };
        Ok(File {
            name,
            bytes: step.text.into_bytes(),
        })
    }
}

/// The shapes of one conversion: what became of each different one, and what is used up.
pub(crate) struct Shapes<T> {
    made: BTreeMap<String, Result<T, Lost>>,
    points: usize,
    bytes: u64,
}

impl<T: Clone> Shapes<T> {
    pub(crate) fn new() -> Shapes<T> {
        Shapes {
            made: BTreeMap::new(),
            points: 0,
            bytes: 0,
        }
    }

    /// What `keep` made of the shape's file, the same for every equal shape.
    pub(crate) fn file(
        &mut self,
        shape: &Shape,
        keep: impl FnOnce(File) -> Option<T>,
    ) -> Result<T, Lost> {
        let key = shape.key();
        if let Some(made) = self.made.get(&key) {
            return made.clone();
        }
        let points = self.points.saturating_add(shape.points());
        if self.made.len() >= MAX_SHAPES || points > MAX_POINTS {
            return Err(Lost::Bound);
        }
        self.points = points;
        let made = match shape.write() {
            Ok(file) => {
                let bytes = self.bytes.saturating_add(file.bytes.len() as u64);
                if bytes > MAX_BYTES {
                    Err(Lost::Bound)
                } else {
                    let kept = keep(file).ok_or(Lost::Bound);
                    if kept.is_ok() {
                        self.bytes = bytes;
                    }
                    kept
                }
            }
            Err(StepError::Outline(why) | StepError::TooLarge(why) | StepError::Size(why)) => {
                Err(Lost::Broken(why))
            }
        };
        self.made.insert(key, made.clone());
        made
    }
}

/// The note of a body that is left out; `whose` says which body, as "of this part".
pub(crate) fn note(model: &b::ModelRef, lost: Option<&Lost>, whose: &str) -> String {
    let what = match model.source {
        b::ModelSource::Sphere { .. } => "a ball",
        _ => "an outline with a height",
    };
    let why = match lost {
        None => ", with no model file".to_string(),
        Some(Lost::Broken(why)) => format!(" that makes no solid ({why})"),
        Some(Lost::Bound) => format!(
            ", and more than we make model files for (at most {MAX_SHAPES} different shapes \
             of {MAX_BYTES} bytes, outlines of at most {MAX_SEGMENTS} pieces, and \
             {MAX_POINTS} outline points in all, where an arc counts {ARC_POINTS})"
        ),
    };
    format!(
        "A 3D shape {whose} is only {what}{why}, so it is missing from the new file. Add a \
         3D model there if you need it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outlines of arcs reach the point bound long before those of shapes and bytes.
    #[test]
    fn the_note_of_a_bound_names_the_point_bound() {
        let ball = b::ModelRef {
            scale: [1.0; 3],
            name: String::new(),
            source: b::ModelSource::Sphere {
                center: b::Point { x: 0.0, y: 0.0 },
                z: 0.0,
                radius: 1.0,
            },
            offset: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
            opacity: None,
        };
        let said = note(&ball, Some(&Lost::Bound), "of this part");
        assert!(said.contains("500000 outline points in all"), "{said}");
        assert!(said.contains("an arc counts 72"), "{said}");
    }
}
