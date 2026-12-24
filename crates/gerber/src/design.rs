//! What a design file keeps and the solid of a board does not show: the solder paste openings
//! and the fabrication and assembly drawings. Only [`crate::read_set_for_design`] adds them, on
//! layers after all others, so no earlier layer index changes.
//!
//! A pad whose own shape is a paste opening says it has paste ([`PadPaste::Own`] of 0) and the
//! opening is not drawn a second time; the other pads of a side with a paste file say they have
//! none, and every opening that is not a pad's shape stays a filled area of its own.

use std::collections::HashMap;

use board_model::{
    Board, Contour, CopperItem, Graphic, Layer, LayerKind, LayerPurpose, PadPaste, Severity, Side,
};

use crate::assemble::{areas_of, Notes};
use crate::layer::LayerFile;
use crate::shape::{self, Area, Bounds};

/// The most areas the paste and drawing layers of one set add together.
const MAX_DRAWN: usize = 500_000;
/// The grid, in mm, on which pads are looked up by the middle of their box.
const CELL: f64 = 0.01;
/// How far, in mm, the sides of the boxes of an opening and its pad may lie apart.
const BOX_SLACK: f64 = 0.002;
/// The most pads looked at for openings, over the whole set.
const MAX_CANDIDATES: usize = 2_000_000;
/// The most sampled points of one opening and pad that are compared as areas.
const MAX_COMPARED: usize = 4_096;
/// The most sampled points compared as areas over the whole set.
const MAX_COMPARED_TOTAL: usize = 8_000_000;
/// The most sampled points of one object's areas that are merged into one outline.
const MAX_MERGED: usize = 20_000;

/// What an extra layer is in the board model.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Meaning {
    pub kind: LayerKind,
    pub side: Option<Side>,
    pub purpose: Option<LayerPurpose>,
}

/// A file whose role the solid of a board has no use for, and a design file keeps.
pub(crate) struct Extra<'a> {
    pub meaning: Meaning,
    pub name: &'a str,
    pub file: &'a LayerFile,
    pub negative: bool,
}

/// What a `.FileFunction` means to a design file, when it is one of those kept: `Paste` of a side,
/// `AssemblyDrawing` of a side, or `FabricationDrawing` (Layer Format 5.6.3).
pub(crate) fn meaning(function: &[String]) -> Option<Meaning> {
    let side = match function.get(1).map(|f| f.to_ascii_lowercase()).as_deref() {
        Some("top") => Some(Side::Top),
        Some("bot") => Some(Side::Bottom),
        _ => None,
    };
    let meaning = |kind, side, purpose| {
        Some(Meaning {
            kind,
            side,
            purpose,
        })
    };
    match function.first()?.to_ascii_lowercase().as_str() {
        "paste" | "solderpaste" => meaning(LayerKind::Paste, Some(side?), None),
        "assemblydrawing" => meaning(LayerKind::Other, Some(side?), Some(LayerPurpose::Assembly)),
        "fabricationdrawing" => meaning(
            LayerKind::Other,
            None,
            Some(LayerPurpose::Other("fabrication drawing".into())),
        ),
        _ => None,
    }
}

/// One object's areas as the outlines it covers: a macro aperture (a rounded rectangle, say) is
/// several overlapping areas, and one opening. They stay as they are when they are too detailed
/// to merge or cannot be.
fn merged(group: Vec<Area>) -> Vec<Area> {
    if group.len() < 2 {
        return group;
    }
    let points = group.iter().fold(0usize, |n, a| {
        n.saturating_add(shape::flattened_points(&a.outer))
    });
    if points > MAX_MERGED {
        return group;
    }
    let parts: Vec<(bool, &Area)> = group.iter().map(|a| (true, a)).collect();
    shape::render(&parts).unwrap_or(group)
}

/// The areas of one layer, one group for each opening or drawn object. Objects stay apart unless
/// clear ones (or a negative image) make the layer one picture.
fn groups(
    extra: &Extra<'_>,
    board_area: Option<&Area>,
) -> Result<Option<Vec<Vec<Area>>>, shape::BooleanFailed> {
    let objects = &extra.file.objects;
    if !extra.negative && objects.iter().all(|o| o.dark) {
        return Ok(Some(objects.iter().map(|o| o.areas.clone()).collect()));
    }
    Ok(areas_of(objects, !extra.negative, board_area)?
        .map(|areas| areas.into_iter().map(|a| vec![a]).collect()))
}

/// A surface pad that may be a paste opening's shape.
struct Candidate<'a> {
    /// Its index in [`Board::copper`].
    index: usize,
    top: bool,
    shapes: &'a [Contour],
    bounds: Bounds,
    taken: bool,
}

fn cell(b: &Bounds) -> (i64, i64) {
    // `as` saturates, and the neighbors are reached with saturating steps.
    let at = |low: f64, high: f64| ((low + high) / 2.0 / CELL).floor() as i64;
    (at(b.min.x, b.max.x), at(b.min.y, b.max.y))
}

fn close(a: &Bounds, b: &Bounds) -> bool {
    a.contains(b, BOX_SLACK) && b.contains(a, BOX_SLACK)
}

/// The pads of the outer layers, and where to find them.
struct Pads<'a> {
    list: Vec<Candidate<'a>>,
    by_cell: HashMap<(bool, i64, i64), Vec<usize>>,
    looked: usize,
    compared: usize,
}

impl<'a> Pads<'a> {
    fn new(copper: &'a [CopperItem], layers: &[Layer]) -> Pads<'a> {
        let mut pads = Pads {
            list: Vec::new(),
            by_cell: HashMap::new(),
            looked: 0,
            compared: 0,
        };
        for (index, item) in copper.iter().enumerate() {
            let CopperItem::PolygonPad {
                layer,
                shapes,
                hole: None,
                ..
            } = item
            else {
                continue;
            };
            let Some(side) = layers.get(*layer).and_then(|l| l.side) else {
                continue;
            };
            let Some(bounds) = shapes
                .iter()
                .filter_map(shape::contour_bounds)
                .reduce(Bounds::join)
            else {
                continue;
            };
            let top = side == Side::Top;
            let (x, y) = cell(&bounds);
            pads.by_cell
                .entry((top, x, y))
                .or_default()
                .push(pads.list.len());
            pads.list.push(Candidate {
                index,
                top,
                shapes,
                bounds,
                taken: false,
            });
        }
        pads
    }

    /// Takes the pad on this side whose shape the opening is, and gives its index in the copper.
    fn take(&mut self, top: bool, opening: &[Area]) -> Option<usize> {
        if opening.iter().any(|a| !a.holes.is_empty()) {
            return None;
        }
        let bounds = opening
            .iter()
            .filter_map(Area::bounds)
            .reduce(Bounds::join)?;
        let (x, y) = cell(&bounds);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let key = (top, x.saturating_add(dx), y.saturating_add(dy));
                let Some(bucket) = self.by_cell.get_mut(&key) else {
                    continue;
                };
                let mut at = 0;
                while let Some(&k) = bucket.get(at) {
                    if self.looked >= MAX_CANDIDATES {
                        return None;
                    }
                    self.looked = self.looked.saturating_add(1);
                    if let Some(pad) = self.list.get_mut(k) {
                        if close(&pad.bounds, &bounds)
                            && same(pad.shapes, opening, &mut self.compared)
                        {
                            pad.taken = true;
                            bucket.swap_remove(at);
                            return Some(pad.index);
                        }
                    }
                    at += 1;
                }
            }
        }
        None
    }
}

/// The area that areas with holes cover.
fn size(areas: &[Area]) -> f64 {
    areas
        .iter()
        .map(|a| {
            let holes: f64 = a.holes.iter().map(|h| shape::contour_area(h).abs()).sum();
            shape::contour_area(&a.outer).abs() - holes
        })
        .sum()
}

/// Whether a pad's contours and an opening without holes cover the same area.
fn same(pad: &[Contour], opening: &[Area], compared: &mut usize) -> bool {
    if pad.len() == opening.len() && pad.iter().zip(opening).all(|(c, a)| *c == a.outer) {
        return true;
    }
    let points = pad
        .iter()
        .chain(opening.iter().map(|a| &a.outer))
        .fold(0usize, |n, c| n.saturating_add(shape::flattened_points(c)));
    if points > MAX_COMPARED || compared.saturating_add(points) > MAX_COMPARED_TOTAL {
        return false;
    }
    *compared = compared.saturating_add(points);
    let pad: Vec<Area> = pad.iter().cloned().map(Area::solid).collect();
    let pad_refs: Vec<&Area> = pad.iter().collect();
    let opening_refs: Vec<&Area> = opening.iter().collect();
    // Slivers along the edges of the two are not a difference.
    let slack = (size(&pad) * 1e-3).max(2e-5);
    [
        shape::subtract(&pad, &opening_refs),
        shape::subtract(opening, &pad_refs),
    ]
    .into_iter()
    .all(|left| left.is_ok_and(|left| size(&left) <= slack))
}

/// Adds the extra layers to the board.
pub(crate) fn add(
    board: &mut Board,
    extras: &[Extra<'_>],
    board_area: Option<&Area>,
    notes: &mut Notes,
) {
    let mut pads = Pads::new(&board.copper, &board.layers);
    // The sides, top first, that have a paste file, and those whose openings are not all read.
    let mut pasted = [false; 2];
    let mut incomplete = [false; 2];
    let mut drawn = 0usize;
    let mut over = 0usize;
    for extra in extras {
        let name = extra.name;
        let paste = extra.meaning.kind == LayerKind::Paste;
        let top = extra.meaning.side == Some(Side::Top);
        let at = usize::from(!top);
        let groups = match groups(extra, board_area) {
            Ok(Some(groups)) => groups,
            failed => {
                let why = if failed.is_ok() {
                    "it is drawn as what is not there, and the set has no profile to take it from"
                } else {
                    "its dark and clear objects could not be combined"
                };
                notes.add(Severity::Dropped, format!("{name} was omitted: {why}"));
                if let (true, Some(side)) = (paste, incomplete.get_mut(at)) {
                    *side = true;
                }
                continue;
            }
        };
        for w in &extra.file.warnings {
            notes.add(Severity::Warning, format!("{name}: {w}"));
        }
        for i in &extra.file.infos {
            notes.add(Severity::Info, format!("{name}: {i}"));
        }
        if let (true, Some(side)) = (paste, pasted.get_mut(at)) {
            *side = true;
        }
        let layer = board.layers.len();
        board.layers.push(Layer {
            name: name.to_string(),
            kind: extra.meaning.kind,
            side: extra.meaning.side,
            position: None,
            purpose: extra.meaning.purpose.clone(),
            pair: None,
            counts: None,
        });
        for group in groups {
            if paste {
                if let Some(index) = pads.take(top, &group) {
                    board.pad_paste.insert(index, PadPaste::Own(0.0));
                    continue;
                }
            }
            for area in merged(group) {
                if drawn >= MAX_DRAWN {
                    over = over.saturating_add(1);
                    if let (true, Some(side)) = (paste, incomplete.get_mut(at)) {
                        *side = true;
                    }
                    continue;
                }
                drawn += 1;
                board.graphics.push(Graphic::Area {
                    layer,
                    contour: area.outer,
                    holes: area.holes,
                    owner: None,
                });
            }
        }
    }
    // The paste files hold every opening of their side, so a pad that is none of them has no
    // paste of its own shape.
    for pad in pads.list.iter().filter(|p| !p.taken) {
        let at = usize::from(!pad.top);
        if pasted.get(at) == Some(&true) && incomplete.get(at) == Some(&false) {
            board.pad_paste.insert(pad.index, PadPaste::Off);
        }
    }
    if over > 0 {
        notes.add(
            Severity::Dropped,
            format!(
                "{over} area(s) of the paste and drawing layers past the first {MAX_DRAWN} were \
                 omitted"
            ),
        );
    }
}
