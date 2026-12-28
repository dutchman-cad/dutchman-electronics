//! Gerber X3 component layers (Layer Format 6.9): each `ComponentMain` flash (5.6.10) is one
//! part, placed at the flash with the object attributes it carries: `.C` its designator (5.6.15),
//! `.CRot`, `.CFtp`, `.CVal` and `.CHgt` (5.6.16). The layer's other objects (outlines, pins,
//! fiducials) are not placements. A component layer's pads on its copper layer, the objects with
//! a `.P` attribute (5.6.14), become the part's own pads, so the package can recognize its
//! package: all of a part's pads on that layer, or none of them.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{CopperItem, PartFields, Placement, Point, Severity, Side, MAX_INPUT_BYTES};

use crate::assemble::Notes;
use crate::layer::{FlashKind, LayerFile, Object, PadFlash};
use crate::shape::{Area, Bounds, FlattenedArea};

/// The most names a note lists.
const MAX_LISTED: usize = 20;
/// The tallest part read from `.CHgt`, in mm; a taller one is taken as a mistake.
const MAX_HEIGHT: f64 = 1000.0;
/// The most pad-against-clear-object comparisons one copper layer gets when taking its pads.
pub(crate) const MAX_PAD_CHECKS: usize = 10_000_000;
/// The bytes of attribute values that the parts of a set may copy. A file gives an attribute once
/// for all the flashes after it, so a few hundred kilobytes could ask for gigabytes.
pub(crate) const MAX_COPIED_VALUES: usize = MAX_INPUT_BYTES;
/// The most distinct unread attribute names named in a note each; the rest are counted together.
pub(crate) const MAX_UNREAD_NAMES: usize = 64;

/// The object attributes read into a [`Placement`]. Every other one is named in a note.
const READ: [&str; 5] = [".C", ".CRot", ".CFtp", ".CVal", ".CHgt"];

/// The object attributes that a design file keeps as a part's data fields, with the field's name
/// (Layer Format 5.6.16). `.CSup` is apart: its fields are pairs of a supplier and a part name.
const FIELDS: [(&str, &str); 7] = [
    (".CMfr", "Manufacturer"),
    (".CMPN", "Manufacturer part number"),
    (".CMnt", "Mount type"),
    (".CPgN", "Package name"),
    (".CPgD", "Package description"),
    (".CLbN", "Library name"),
    (".CLbD", "Library description"),
];
const SUPPLIER: &str = ".CSup";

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
    /// Unread attributes past [`MAX_UNREAD_NAMES`] names: how many times one was on a part.
    unread_more: usize,
    part_fields: PartFields,
    /// The bytes of attribute values that the parts copied: past [`MAX_COPIED_VALUES`] the set is
    /// refused.
    pub copied: usize,
}

pub(crate) fn listed(list: &[String]) -> String {
    let mut shown: Vec<String> = list.iter().take(MAX_LISTED).cloned().collect();
    let more = list.len().saturating_sub(MAX_LISTED);
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    board_model::english_list(&shown, board_model::Conjunction::And)
}

/// A decimal as the Layer Format writes one (3.4.1): an optional sign, digits and at most one
/// decimal point.
pub(crate) fn decimal(text: &str) -> Option<f64> {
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
pub(crate) fn normalized(deg: f64) -> f64 {
    let r = deg.rem_euclid(360.0);
    if r > 180.0 {
        r - 360.0
    } else {
        r
    }
}

/// Reads the parts of one component layer, `name`, whose parts sit on `side`, with their data
/// fields when `design`.
pub(crate) fn read(
    name: &str,
    side: Side,
    file: &LayerFile,
    tally: &mut Tally,
    design: bool,
) -> Vec<Placement> {
    tally.files.push(format!(
        "{name} ({})",
        match side {
            Side::Top => "top",
            Side::Bottom => "bottom",
        }
    ));
    let mut parts = Vec::new();
    for flash in &file.components {
        tally.copied = flash
            .attributes
            .iter()
            .flat_map(|(_, values)| values.iter())
            .fold(tally.copied, |n, v| n.saturating_add(v.len()));
        if tally.copied > MAX_COPIED_VALUES {
            break;
        }
        let get = |key: &str| {
            flash
                .attributes
                .iter()
                .find(|(k, _)| &**k == key)
                .map(|(_, v)| v.join(","))
        };
        for (key, _) in &flash.attributes {
            let kept = design && (**key == *SUPPLIER || FIELDS.iter().any(|(k, _)| *k == &**key));
            if kept || READ.contains(&&**key) {
                continue;
            }
            if let Some(n) = tally.unread.get_mut(&**key) {
                *n += 1;
            } else if tally.unread.len() < MAX_UNREAD_NAMES {
                tally.unread.insert(key.to_string(), 1);
            } else {
                tally.unread_more += 1;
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
        let mut properties = BTreeMap::new();
        for (key, values) in flash.attributes.iter().filter(|_| design) {
            if let Some((_, field)) = FIELDS.iter().find(|(k, _)| *k == &**key) {
                let value = values.join(",");
                if !value.is_empty() {
                    tally.part_fields.add(&mut properties, field, &value);
                }
            } else if **key == *SUPPLIER {
                for pair in values.chunks(2) {
                    let value = pair.join(": ");
                    if pair.iter().any(|v| !v.is_empty()) {
                        tally.part_fields.add(&mut properties, "Supplier", &value);
                    }
                }
            }
        }
        parts.push(Placement {
            designator,
            footprint: get(".CFtp").unwrap_or_default(),
            at: flash.at,
            rotation_deg,
            side,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: get(".CVal").unwrap_or_default(),
            // A component layer lists the parts to place.
            fitted: true,
            height,
            properties,
        });
    }
    parts
}

/// The notes for everything the component layers gave, after all of them were read into `parts`.
/// With `design`, [`crate::design::add_components`] tells what became of the other objects.
pub(crate) fn notes(tally: &Tally, parts: &[Placement], design: bool, notes: &mut Notes) {
    if tally.files.is_empty() {
        return;
    }
    notes.add(
        Severity::Info,
        format!(
            "placed {} part(s) from the component layers {}, with no 3D models (a part whose \
             pads make a package the package writer knows gets its standard body); {}; \
             a component layer has no do-not-populate flag, so every part is read as fitted",
            parts.len(),
            listed(&tally.files),
            if design {
                "the layers' objects other than parts, outlines, and pins were omitted"
            } else {
                "the layers' outlines, pins, and other objects are not part of the board model \
                 and were omitted"
            }
        ),
    );
    if !tally.without_designator.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "{} ComponentMain flash(es) without a .C (reference designator) were omitted: {}",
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
                "{} part(s) have their height from .CHgt, used as the height of a part's \
                 standard body, when it gets one",
                tally.heights
            ),
        );
    }
    for note in tally.part_fields.notes() {
        notes.add(note.severity, note.message);
    }
    for (name, count) in &tally.unread {
        notes.add(
            Severity::Info,
            format!("{name} on {count} part(s) was omitted: the board model has no place for it"),
        );
    }
    if tally.unread_more > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{} more attribute(s) on parts, with names past the first {MAX_UNREAD_NAMES} \
                 named above, were omitted: the board model has no place for them",
                tally.unread_more
            ),
        );
    }
}

/// The pads [`pads`] took from one copper layer, and the parts that keep theirs as copper.
#[derive(Default)]
pub(crate) struct Taken {
    /// Each pad by the index of the object it replaces.
    pub pads: BTreeMap<usize, CopperItem>,
    /// The parts with a `.P` object on the layer that cannot all be taken: all their pads stay
    /// plain copper.
    pub refused: Vec<String>,
    /// The layer has more than [`MAX_PAD_CHECKS`] pad-against-clear-object comparisons: no pad
    /// was taken.
    pub over_limit: bool,
}

/// The notes for the pads that stayed plain copper: `refused` names parts, `over_limit` copper
/// files.
pub(crate) fn pad_notes(refused: &[String], over_limit: &[String], notes: &mut Notes) {
    if !refused.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "part(s) whose pads on their copper layer cannot all be taken whole (a pad drawn \
                 as a region or a draw, a pad with a hole in its shape, a pad a later clear \
                 object touches, a through-hole pad without flashed lands at its drilled hole on \
                 both outer layers): their surface pads stay plain copper and their through-hole \
                 pads belong to no part, so they get no standard body: {}",
                listed(refused)
            ),
        );
    }
    if !over_limit.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "more than {MAX_PAD_CHECKS} pad-against-clear-object checks on copper layer \
                 file(s) {}: none of their pads became a part's own pad, so their parts get no \
                 standard body",
                listed(over_limit)
            ),
        );
    }
}

/// The objects of a copper layer that become pads of the parts in `owners`. A part's objects
/// with a `.P` naming it become its pads only when every one of them can: a flash of an SMD or
/// BGA pad aperture (5.6.10), drawn dark outside blocks and step and repeat, whose areas have no
/// holes, and that no clear object after it can touch. Otherwise all of them stay in the layer's
/// copper, so a part never gets some of its pads and then the body of another package: a
/// through-hole pad (`ComponentPad`) has its hole in the drill files, and without it it would
/// look like an SMD pad. The objects in `through` already are through-hole pads
/// ([`crate::lands`]): they are neither taken again nor a reason to refuse their part.
pub(crate) fn pads(
    file: &LayerFile,
    layer: usize,
    owners: &BTreeSet<String>,
    through: &BTreeSet<usize>,
) -> Taken {
    let mut taken = Taken::default();
    let mut refused: BTreeSet<&str> = file
        .other_pads
        .iter()
        .map(|n| &**n)
        .filter(|n| owners.contains(*n))
        .collect();
    let mut by_part: BTreeMap<&str, Vec<&PadFlash>> = BTreeMap::new();
    for p in file.pads.iter().filter(|p| !through.contains(&p.object)) {
        if owners.contains(&*p.refdes) && !refused.contains(&*p.refdes) {
            by_part.entry(&p.refdes).or_default().push(p);
        }
    }
    let wanted: usize = by_part.values().map(Vec::len).sum();
    let clear: Vec<(usize, Bounds)> = if wanted == 0 {
        Vec::new()
    } else {
        file.objects
            .iter()
            .enumerate()
            .filter(|(_, o)| !o.dark)
            .filter_map(|(i, o)| bounds(o).map(|b| (i, b)))
            .collect()
    };
    if wanted.saturating_mul(clear.len()) > MAX_PAD_CHECKS {
        taken.over_limit = true;
        return taken;
    }
    for (part, list) in by_part {
        let items: Option<Vec<(usize, CopperItem)>> = list
            .iter()
            .map(|p| pad(file, p, layer, &clear).map(|item| (p.object, item)))
            .collect();
        match items {
            Some(items) => taken.pads.extend(items),
            None => {
                refused.insert(part);
            }
        }
    }
    taken.refused = refused.into_iter().map(str::to_string).collect();
    taken
}

/// One pad flash as a pad of its own, or `None` when it cannot be one (see [`pads`]).
fn pad(
    file: &LayerFile,
    p: &PadFlash,
    layer: usize,
    clear: &[(usize, Bounds)],
) -> Option<CopperItem> {
    let smd = p
        .function
        .as_ref()
        .and_then(|f| f.first())
        .is_some_and(|f| f == "SMDPad" || f == "BGAPad");
    let object = file.objects.get(p.object)?;
    let b = bounds(object)?;
    let touched = clear.iter().any(|(j, cb)| *j > p.object && cb.overlaps(&b));
    if !smd || !object.dark || touched || object.areas.iter().any(|a| !a.holes.is_empty()) {
        return None;
    }
    Some(CopperItem::PolygonPad {
        // The second field of `.P` (5.6.14) is the pad number.
        number: p
            .pin
            .as_ref()
            .and_then(|fields| fields.get(1))
            .filter(|n| !n.is_empty())
            .cloned(),
        net: object.net.as_deref().map(str::to_string),
        inner: Vec::new(),
        layer,
        at: Point {
            x: p.at.x,
            y: p.at.y,
        },
        shapes: object.areas.iter().map(|a| a.outer.clone()).collect(),
        bottom: None,
        hole: None,
        plated: false,
        owner: Some(p.refdes.to_string()),
        // The mask is the mask layer's: the pad opens none of its own.
        tented: [Some(true); 2],
        mask_expansion: [None; 2],
    })
}

/// The solder mask openings of one side, and the drill files' hole points, each in order of x:
/// what [`exposed`] looks a flash up in.
pub(crate) struct Exposure {
    /// Each opening with its box, in order of the box's left edge.
    openings: Vec<(Bounds, FlattenedArea)>,
    /// The farthest right edge of the openings up to and including each one.
    reach: Vec<f64>,
    /// Hole centers and slot ends, in order of x.
    holes: Vec<Point>,
}

impl Exposure {
    pub(crate) fn new(openings: &[Area], mut holes: Vec<Point>) -> Self {
        let mut openings: Vec<(Bounds, FlattenedArea)> = openings
            .iter()
            .filter_map(|a| Some((a.bounds()?, FlattenedArea::new(a))))
            .collect();
        openings.sort_by(|a, b| a.0.min.x.total_cmp(&b.0.min.x));
        let reach = openings
            .iter()
            .scan(f64::NEG_INFINITY, |far, (b, _)| {
                *far = far.max(b.max.x);
                Some(*far)
            })
            .collect();
        holes.sort_by(|a, b| a.x.total_cmp(&b.x));
        Exposure {
            openings,
            reach,
            holes,
        }
    }

    /// Whether an opening lies over `at`; `None` once `checks` passes [`MAX_PAD_CHECKS`].
    pub(crate) fn open(&self, at: Point, checks: &mut usize) -> Option<bool> {
        let end = self.openings.partition_point(|(b, _)| b.min.x <= at.x);
        for ((b, area), reach) in self.openings.iter().zip(&self.reach).take(end).rev() {
            if *reach < at.x {
                break;
            }
            *checks = checks.saturating_add(1);
            if *checks > MAX_PAD_CHECKS {
                return None;
            }
            let inside = at.x <= b.max.x && at.y >= b.min.y && at.y <= b.max.y;
            if inside && area.touches(at) {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Whether a hole lies in the box; `None` once `checks` passes [`MAX_PAD_CHECKS`].
    fn drilled(&self, area: Bounds, checks: &mut usize) -> Option<bool> {
        let start = self.holes.partition_point(|p| p.x < area.min.x);
        for p in self.holes.iter().skip(start) {
            if p.x > area.max.x {
                break;
            }
            *checks = checks.saturating_add(1);
            if *checks > MAX_PAD_CHECKS {
                return None;
            }
            if p.y >= area.min.y && p.y <= area.max.y {
                return Some(true);
            }
        }
        Some(false)
    }
}

/// The flashes without a `.P` that become pads of no part: a mask opening lies over the flash,
/// no hole is drilled in it, it has no hole of its own shape, and no later clear object can
/// touch it. A flash that `listed` knows from elsewhere (a test netlist) needs no opening; the
/// number of those without one comes with the pads. `None` when finding them takes more than
/// [`MAX_PAD_CHECKS`] comparisons.
pub(crate) fn exposed(
    file: &LayerFile,
    layer: usize,
    exposure: &Exposure,
    listed: Option<&dyn Fn(Point) -> bool>,
) -> Option<(BTreeMap<usize, CopperItem>, usize)> {
    let mut pads = BTreeMap::new();
    let mut covered = 0usize;
    if (exposure.openings.is_empty() && listed.is_none()) || file.flashes.is_empty() {
        return Some((pads, covered));
    }
    let clear: Vec<(usize, Bounds)> = file
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.dark)
        .filter_map(|(i, o)| bounds(o).map(|b| (i, b)))
        .collect();
    if file.flashes.len().saturating_mul(clear.len()) > MAX_PAD_CHECKS {
        return None;
    }
    let mut checks = 0usize;
    for flash in file.flashes.iter().filter(|f| f.kind != FlashKind::Via) {
        let Some(object) = file.objects.get(flash.object) else {
            continue;
        };
        let Some(b) = bounds(object) else {
            continue;
        };
        let touched = clear
            .iter()
            .any(|(j, cb)| *j > flash.object && cb.overlaps(&b));
        if touched || object.areas.iter().any(|a| !a.holes.is_empty()) {
            continue;
        }
        let open = exposure.open(flash.at, &mut checks)?;
        if !(open || listed.is_some_and(|listed| listed(flash.at)))
            || exposure.drilled(b, &mut checks)?
        {
            continue;
        }
        if !open {
            covered = covered.saturating_add(1);
        }
        pads.insert(
            flash.object,
            CopperItem::PolygonPad {
                number: None,
                net: object.net.as_deref().map(str::to_string),
                inner: Vec::new(),
                layer,
                at: flash.at,
                shapes: object.areas.iter().map(|a| a.outer.clone()).collect(),
                bottom: None,
                hole: None,
                plated: false,
                owner: None,
                // The mask is the mask layer's: the pad opens none of its own.
                tented: [Some(true); 2],
                mask_expansion: [None; 2],
            },
        );
    }
    Some((pads, covered))
}

/// The parts of a set without component layers: each designator the taken pads name, at the
/// middle of its pads, on the side of the first one, at rotation 0.
pub(crate) fn from_pads(pads: &BTreeMap<String, (Side, Bounds)>) -> Vec<Placement> {
    pads.iter()
        .map(|(designator, (side, b))| Placement {
            designator: designator.clone(),
            footprint: String::new(),
            at: Point {
                x: (b.min.x + b.max.x) / 2.0,
                y: (b.min.y + b.max.y) / 2.0,
            },
            rotation_deg: 0.0,
            side: *side,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        })
        .collect()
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

    fn layer(text: &str) -> LayerFile {
        match crate::layer::read(text.as_bytes()) {
            Ok(f) => f,
            Err(e) => panic!("{e}"),
        }
    }

    const HEAD: &str =
        "%FSLAX46Y46*%\n%MOMM*%\n%TA.AperFunction,SMDPad,CuDef*%\n%ADD10C,1*%\n%TD*%\n";

    #[test]
    fn the_pad_check_limit_takes_no_pad_and_says_so() {
        // 3200 pads of U9 against 3200 clear objects: more than MAX_PAD_CHECKS comparisons.
        let n = 3200;
        assert!(n * n > MAX_PAD_CHECKS);
        let flashes = "X0Y0D03*\n".repeat(n);
        let clear = "X50000000Y0D03*\n".repeat(n);
        let f = layer(&format!(
            "{HEAD}D10*\n%TO.P,U9,1*%\n{flashes}%TD*%\n%LPC*%\n{clear}M02*\n"
        ));
        let owners: BTreeSet<String> = ["U9".to_string()].into();
        let taken = pads(&f, 0, &owners, &BTreeSet::new());
        assert!(taken.over_limit && taken.pads.is_empty() && taken.refused.is_empty());
        let mut notes = Notes::default();
        pad_notes(&[], &["F_Cu.gtl".to_string()], &mut notes);
        assert!(notes.list().iter().any(|n| n.severity == Severity::Warning
            && n.message
                .starts_with(&format!("more than {MAX_PAD_CHECKS} pad-against"))
            && n.message.contains("F_Cu.gtl")));
        // One pad fewer on each side is under the limit, and all are taken.
        let flashes = "X0Y0D03*\n".repeat(n - 100);
        let f = layer(&format!(
            "{HEAD}D10*\n%TO.P,U9,1*%\n{flashes}%TD*%\n%LPC*%\n{clear}M02*\n"
        ));
        let taken = pads(&f, 0, &owners, &BTreeSet::new());
        assert!(!taken.over_limit);
        assert_eq!(taken.pads.len(), n - 100);
    }

    #[test]
    fn a_part_gets_all_its_pads_or_none() {
        // R1: two SMD pads. R2: an SMD pad and a region. R3: an SMD pad and a through-hole pad.
        // R4: two SMD pads, one touched by a later clear object. R5 is not an owner.
        let f = layer(&format!(
            "{HEAD}%TA.AperFunction,ComponentPad*%\n%ADD11C,1.5*%\n%TD*%\nD10*\n\
             %TO.P,R1,1*%\nX0Y0D03*\n%TO.P,R1,2*%\nX2000000Y0D03*\n\
             %TO.P,R2,1*%\nX0Y10000000D03*\n%TO.P,R2,2*%\nG36*\nX2000000Y10000000D02*\n\
             X3000000Y10000000D01*\nX3000000Y11000000D01*\nX2000000Y10000000D01*\nG37*\n\
             %TO.P,R3,1*%\nX0Y20000000D03*\nD11*\n%TO.P,R3,2*%\nX2000000Y20000000D03*\nD10*\n\
             %TO.P,R4,1*%\nX0Y30000000D03*\n%TO.P,R4,2*%\nX2000000Y30000000D03*\n\
             %TO.P,R5,1*%\nX0Y40000000D03*\n%TD*%\n%LPC*%\nX2000000Y30500000D03*\nM02*\n"
        ));
        let owners: BTreeSet<String> = ["R1", "R2", "R3", "R4"].map(String::from).into();
        let taken = pads(&f, 0, &owners, &BTreeSet::new());
        let owned: Vec<String> = taken
            .pads
            .values()
            .filter_map(|p| match p {
                CopperItem::PolygonPad { owner, .. } => owner.clone(),
                _ => None,
            })
            .collect();
        assert_eq!(owned, ["R1", "R1"]);
        // Each keeps the number its own .P gives.
        let numbers: Vec<_> = taken.pads.values().map(CopperItem::pad_number).collect();
        assert_eq!(numbers, [Some("1"), Some("2")]);
        assert_eq!(taken.refused, ["R2", "R3", "R4"]);
        assert!(!taken.over_limit);
        let mut notes = Notes::default();
        pad_notes(&taken.refused, &[], &mut notes);
        assert!(notes.list().iter().any(|n| n.severity == Severity::Info
            && n.message.contains("their surface pads stay plain copper")
            && n.message.ends_with(": R2, R3, and R4")));
    }

    #[test]
    fn unread_attribute_names_are_bounded() {
        // 100 parts, each with an attribute name of its own.
        let mut text = String::from(
            "%TF.FileFunction,Component,L1,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n\
             %TA.AperFunction,ComponentMain*%\n%ADD10C,0.3*%\n%TD*%\nD10*\n",
        );
        for i in 0..100 {
            text.push_str(&format!("%TO.C,R{i}*%\n%TO.X{i},1*%\nX0Y0D03*\n%TD*%\n"));
        }
        text.push_str("M02*\n");
        let mut tally = Tally::default();
        let parts = read("pos.gbr", Side::Top, &layer(&text), &mut tally, false);
        assert_eq!(parts.len(), 100);
        assert_eq!(
            (tally.unread.len(), tally.unread_more),
            (MAX_UNREAD_NAMES, 36)
        );
        let mut list = Notes::default();
        notes(&tally, &parts, false, &mut list);
        let unread = list
            .list()
            .iter()
            .filter(|n| n.message.contains("was omitted"))
            .count();
        assert_eq!(unread, MAX_UNREAD_NAMES);
        assert!(list
            .list()
            .iter()
            .any(|n| n.message.starts_with("36 more attribute(s) on parts")));
    }

    #[test]
    fn a_height_in_an_inch_file_is_in_mm() {
        let f = layer(
            "%TF.FileFunction,Component,L1,Top*%\n%FSLAX24Y24*%\n%MOIN*%\n\
             %TA.AperFunction,ComponentMain*%\n%ADD10C,0.01*%\n%TD*%\nD10*\n\
             %TO.C,R1*%\n%TO.CRot,0*%\n%TO.CHgt,0.05*%\nX10000Y20000D03*\nM02*\n",
        );
        let mut tally = Tally::default();
        let parts = read("pos.gbr", Side::Top, &f, &mut tally, false);
        assert_eq!(parts.len(), 1);
        let h = parts[0].height.unwrap_or_default();
        assert!((h - 1.27).abs() < 1e-9, "{h}");
        assert!((parts[0].at.x - 25.4).abs() < 1e-9 && (parts[0].at.y - 50.8).abs() < 1e-9);
    }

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
