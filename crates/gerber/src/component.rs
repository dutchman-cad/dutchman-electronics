//! Gerber X3 component layers (Layer Format 6.9): each `ComponentMain` flash (5.6.10) is one
//! part, placed at the flash with the object attributes it carries: `.C` its designator (5.6.15),
//! `.CRot`, `.CFtp`, `.CVal` and `.CHgt` (5.6.16). The layer's other objects (outlines, pins,
//! fiducials) are not placements. A component layer's pads on its copper layer, the flashes with a
//! `.P` attribute (5.6.14), become the part's own pads, so the package can recognize its package.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{Contour, CopperItem, Placement, Point, Severity, Side};

use crate::assemble::Notes;
use crate::layer::{LayerFile, Object, PadFlash};
use crate::shape::Bounds;

/// The most names a note lists.
const MAX_LISTED: usize = 20;
/// The tallest part read from `.CHgt`, in mm; a taller one is taken as a mistake.
const MAX_HEIGHT: f64 = 1000.0;
/// The most pad-against-clear-object comparisons one copper layer gets when taking its pads.
const MAX_PAD_CHECKS: usize = 10_000_000;

/// The object attributes read into a [`Placement`]. Every other one is named in a note.
const READ: [&str; 5] = [".C", ".CRot", ".CFtp", ".CVal", ".CHgt"];

/// What the component layers of a set said, gathered over all of them for the notes.
#[derive(Default)]
pub(crate) struct Tally {
    files: Vec<String>,
    without_designator: Vec<String>,
    without_rotation: Vec<String>,
    bad_rotation: Vec<String>,
    bad_height: Vec<String>,
    heights: usize,
    unread: BTreeMap<String, usize>,
}

fn listed(list: &[String]) -> String {
    let shown: Vec<&str> = list.iter().take(MAX_LISTED).map(String::as_str).collect();
    let more = list.len().saturating_sub(MAX_LISTED);
    if more > 0 {
        format!("{} and {more} more", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

/// A decimal as the Layer Format writes one (3.4.1): an optional sign, digits and at most one
/// decimal point.
fn decimal(text: &str) -> Option<f64> {
    let t = text.trim();
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    let ok = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().filter(|b| *b == b'.').count() <= 1
        && digits.bytes().any(|b| b.is_ascii_digit());
    if !ok {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// An angle in degrees in (-180, 180].
fn normalized(deg: f64) -> f64 {
    let r = deg.rem_euclid(360.0);
    if r > 180.0 {
        r - 360.0
    } else {
        r
    }
}

/// Reads the parts of one component layer, `name`, whose parts sit on `side`.
pub(crate) fn read(name: &str, side: Side, file: &LayerFile, tally: &mut Tally) -> Vec<Placement> {
    tally.files.push(format!(
        "{name} ({})",
        match side {
            Side::Top => "top",
            Side::Bottom => "bottom",
        }
    ));
    let mut parts = Vec::new();
    for flash in &file.components {
        let get = |key: &str| {
            flash
                .attributes
                .iter()
                .find(|(k, _)| &**k == key)
                .map(|(_, v)| v.join(","))
        };
        for (key, _) in &flash.attributes {
            if !READ.contains(&&**key) {
                *tally.unread.entry(key.to_string()).or_default() += 1;
            }
        }
        let Some(designator) = get(".C").filter(|d| !d.is_empty()) else {
            tally
                .without_designator
                .push(format!("{name} at ({:.4}, {:.4})", flash.at.x, flash.at.y));
            continue;
        };
        let rotation = match get(".CRot") {
            None => {
                tally.without_rotation.push(designator.clone());
                0.0
            }
            Some(text) => decimal(&text).unwrap_or_else(|| {
                tally.bad_rotation.push(format!("{designator} ({text})"));
                0.0
            }),
        };
        // `.CRot` is counterclockwise seen from the top on both sides. Rotation zero of a
        // bottom-side part is the top-side part's zero flipped along the X axis (5.6.16): its x
        // negated, seen from the top. The board model's bottom-side part at rotation zero is
        // flipped about its X axis instead (`Placement`: its y negated). The two flips differ by
        // half a turn about Z, so the model's rotation is `.CRot` + 180. (KiCad 10.0.8 writes its
        // bottom-side parts at 90 and 150 degrees as `.CRot` -90 and -30.)
        let rotation_deg = match side {
            Side::Top => rotation,
            Side::Bottom => normalized(rotation + 180.0),
        };
        let height = get(".CHgt").and_then(|text| {
            let h = decimal(&text).map(|v| v * flash.unit);
            match h {
                Some(h) if h > 0.0 && h <= MAX_HEIGHT => {
                    tally.heights += 1;
                    Some(h)
                }
                _ => {
                    tally.bad_height.push(format!("{designator} ({text})"));
                    None
                }
            }
        });
        parts.push(Placement {
            designator,
            footprint: get(".CFtp").unwrap_or_default(),
            at: flash.at,
            rotation_deg,
            side,
            models: Vec::new(),
            models_hidden: false,
            source_kind: String::new(),
            comment: get(".CVal").unwrap_or_default(),
            // A component layer lists the parts to place.
            fitted: true,
            height,
        });
    }
    parts
}

/// The notes for everything the component layers gave, after all of them were read into `parts`.
pub(crate) fn notes(tally: &Tally, parts: &[Placement], notes: &mut Notes) {
    if tally.files.is_empty() {
        return;
    }
    notes.add(
        Severity::Info,
        format!(
            "placed {} part(s) from the component layers {}, with no 3D models (a part whose \
             pads make a package the package writer knows gets its standard body); the layers' \
             outlines, pins and other objects are not part of the board model and were not read",
            parts.len(),
            listed(&tally.files)
        ),
    );
    if !tally.without_designator.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "{} ComponentMain flash(es) without a .C (reference designator) were left out: {}",
                tally.without_designator.len(),
                listed(&tally.without_designator)
            ),
        );
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for p in parts {
        *seen.entry(p.designator.as_str()).or_default() += 1;
    }
    let twice: Vec<String> = seen
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(d, n)| format!("{d} ({n} parts)"))
        .collect();
    if !twice.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "designator(s) given to more than one part, all placed; their pads cannot be told \
                 apart, so they get no standard body: {}",
                listed(&twice)
            ),
        );
    }
    if !tally.without_rotation.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "part(s) without a .CRot, placed at 0 degrees: {}",
                listed(&tally.without_rotation)
            ),
        );
    }
    if !tally.bad_rotation.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "part(s) whose .CRot is not a decimal, placed at 0 degrees: {}",
                listed(&tally.bad_rotation)
            ),
        );
    }
    if !tally.bad_height.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "part(s) whose .CHgt is not a height above 0 and up to {MAX_HEIGHT} mm, read \
                 without a height: {}",
                listed(&tally.bad_height)
            ),
        );
    }
    if tally.heights > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{} part(s) have their height from .CHgt; their standard bodies take it",
                tally.heights
            ),
        );
    }
    for (name, count) in &tally.unread {
        notes.add(
            Severity::Info,
            format!("{name} on {count} part(s) was not read: the board model has no place for it"),
        );
    }
}

/// The objects of a copper layer that become pads of the parts in `owners`: flashes with a `.P`
/// naming one of them whose aperture is an SMD or BGA pad (5.6.10), drawn dark, whose areas have
/// no holes, and that no clear object after them can touch. A through-hole pad
/// (`ComponentPad`) stays in the layer's copper: its hole is in the drill files, and a pad without
/// it would look like an SMD pad. Gives each object's index and its pad.
pub(crate) fn pads(
    file: &LayerFile,
    layer: usize,
    owners: &BTreeSet<String>,
) -> BTreeMap<usize, CopperItem> {
    let mut found = BTreeMap::new();
    let wanted: Vec<&PadFlash> = file
        .pads
        .iter()
        .filter(|p| owners.contains(&*p.refdes))
        .filter(|p| {
            p.function
                .as_ref()
                .and_then(|f| f.first())
                .is_some_and(|f| f == "SMDPad" || f == "BGAPad")
        })
        .collect();
    if wanted.is_empty() {
        return found;
    }
    let clear: Vec<(usize, Bounds)> = file
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.dark)
        .filter_map(|(i, o)| bounds(o).map(|b| (i, b)))
        .collect();
    if wanted.len().saturating_mul(clear.len()) > MAX_PAD_CHECKS {
        return found;
    }
    for p in wanted {
        let Some(object) = file.objects.get(p.object) else {
            continue;
        };
        let Some(b) = bounds(object) else {
            continue;
        };
        let touched = clear.iter().any(|(j, cb)| *j > p.object && cb.overlaps(&b));
        if !object.dark || touched || object.areas.iter().any(|a| !a.holes.is_empty()) {
            continue;
        }
        let shapes: Vec<Contour> = object.areas.iter().map(|a| a.outer.clone()).collect();
        found.insert(
            p.object,
            CopperItem::PolygonPad {
                inner: Vec::new(),
                layer,
                at: Point {
                    x: p.at.x,
                    y: p.at.y,
                },
                shapes,
                bottom: None,
                hole: None,
                plated: false,
                owner: Some(p.refdes.to_string()),
                // The mask is the mask layer's: the pad opens none of its own.
                tented: [Some(true); 2],
                mask_expansion: [None; 2],
            },
        );
    }
    found
}

fn bounds(o: &Object) -> Option<Bounds> {
    o.areas
        .iter()
        .filter_map(crate::shape::Area::bounds)
        .reduce(Bounds::join)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_and_angles() {
        assert_eq!(decimal("-90"), Some(-90.0));
        assert_eq!(decimal("+1.5"), Some(1.5));
        assert_eq!(decimal(".5"), Some(0.5));
        assert_eq!(decimal("1e3"), None);
        assert_eq!(decimal("NaN"), None);
        assert_eq!(decimal("1.2.3"), None);
        assert_eq!(decimal("-"), None);
        assert_eq!(normalized(-90.0 + 180.0), 90.0);
        assert_eq!(normalized(-30.0 + 180.0), 150.0);
        assert_eq!(normalized(90.0 + 180.0), -90.0);
        assert_eq!(normalized(180.0), 180.0);
    }
}
