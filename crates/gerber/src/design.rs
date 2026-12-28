//! What a design file keeps and the solid of a board does not show: the solder paste openings,
//! the glue, the drawings, and the outlines and pins of the component layers. Only
//! [`crate::read_set_for_design`] adds them, on layers after all others, so no earlier layer index
//! changes.
//!
//! A pad whose own shape is a paste opening says it has paste ([`PadPaste::Own`] of 0) and the
//! opening is not drawn a second time; the other pads of a side with a paste file say they have
//! none, and every opening that is not a pad's shape stays a filled area of its own.
//!
//! On the silkscreen and the other layers, a draw with a round aperture is a line or an arc as
//! wide as the aperture, and draws that go on where the last one ended are one path. Our board
//! `tests/fab-set` shows it: KiCad 10.0.9 plots each of its lines as such a draw, with the line's
//! own ends and width. What would look different as a line stays a filled area.

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use board_model::{
    Board, Contour, CopperItem, Graphic, HorizontalAnchor, Layer, LayerKind, LayerPurpose,
    PadPaste, Segment, Severity, Side, StrokeFont, Text, TextAnchor, TextFont, VerticalAnchor,
    KICAD_LINE_PITCH,
};

use crate::assemble::{areas_of, image, uncut, Notes};
use crate::component::listed;
use crate::layer::{Fields, LayerFile, Object, OutlineDraw, Path};
use crate::shape::{self, Area, Bounds};

/// The most areas, lines, and arcs the paste and drawing layers of one set add together.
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
/// The height of the letters that name a pin, in mm, and their pen. A component layer has only the
/// place of a pin; both sizes are ours.
const PIN_TEXT: f64 = 0.3;
const PIN_PEN: f64 = 0.05;
/// Ends of draws this close (mm) meet: an arc's ends are rounded with its center. A little under
/// 0.001 mm, the tolerance of this repository, so that rounding never makes a joined path one with
/// a gap.
const JOINED: f64 = 9e-4;
/// The most letters of a pin's number and function that are written beside it.
const MAX_PIN_TEXT: usize = 64;

/// What an extra layer is in the board model.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Meaning {
    pub kind: LayerKind,
    pub side: Option<Side>,
    pub purpose: Option<LayerPurpose>,
    /// What the file tells the fabricator to do to the board, which a drawing does not do.
    pub work: Option<&'static str>,
}

/// A file whose role the solid of a board has no use for, and a design file keeps.
pub(crate) struct Extra<'a> {
    pub meaning: Meaning,
    pub name: &'a str,
    pub file: &'a mut LayerFile,
    pub negative: bool,
    /// A layer mapping gives the file another role after the read, so an opening that is a pad's
    /// shape is drawn too, and the pad has no paste.
    pub moves: bool,
}

/// What a `.FileFunction` means to a design file, when it is one of those kept (Layer Format
/// 5.6.3; docs/support/gerber.md lists them all). Only a file that says so itself is a courtyard:
/// the format has no function for one, and what KiCad writes for its courtyard layers is
/// `Other,User`, as for its user layers.
pub(crate) fn meaning(function: &[String]) -> Option<Meaning> {
    let side = match function.get(1).map(|f| f.to_ascii_lowercase()).as_deref() {
        Some("top") => Some(Side::Top),
        Some("bot") => Some(Side::Bottom),
        _ => None,
    };
    let drawing = |side, purpose| {
        Some(Meaning {
            kind: LayerKind::Other,
            side,
            purpose: Some(purpose),
            work: None,
        })
    };
    let other = |words: &str| LayerPurpose::Other(words.to_string());
    let mask = |words: &str| drawing(Some(side?), other(words));
    let work = |side, words: &str, work| {
        drawing(side, other(words)).map(|m| Meaning {
            work: Some(work),
            ..m
        })
    };
    // The field in which `Other` and `OtherDrawing` say in their own words what they are.
    let own = || {
        let words = function.get(1)?.trim().to_lowercase();
        (!words.is_empty()).then_some(words)
    };
    match function.first()?.to_ascii_lowercase().as_str() {
        "paste" | "solderpaste" => Some(Meaning {
            kind: LayerKind::Paste,
            side: Some(side?),
            purpose: None,
            work: None,
        }),
        "glue" => drawing(Some(side?), LayerPurpose::GluePoints),
        "carbonmask" => mask("carbon mask"),
        "goldmask" => mask("gold mask"),
        "heatsinkmask" => mask("heatsink mask"),
        "peelablemask" => mask("peelable mask"),
        "silvermask" => mask("silver mask"),
        "tinmask" => mask("tin mask"),
        "depthrout" => work(Some(side?), "depth rout", "routing to a depth"),
        "vcut" => work(side, "v-cut", "v-cuts"),
        "viafill" => work(None, "via fill", "filling of vias"),
        "assemblydrawing" => drawing(Some(side?), LayerPurpose::Assembly),
        "fabricationdrawing" => drawing(None, other("fabrication drawing")),
        "drillmap" => drawing(None, other("drill map")),
        "vcutmap" => drawing(None, other("v-cut map")),
        "arraydrawing" => drawing(None, other("array drawing")),
        "other" | "otherdrawing" => {
            let words = own()?;
            let purpose = if words == "courtyard" {
                LayerPurpose::Courtyard
            } else {
                LayerPurpose::Other(words)
            };
            drawing(None, purpose)
        }
        _ => None,
    }
}

/// The file function of a drawing without attributes, by its name: the functions KiCad 10.0.9
/// writes into the files of these names (`tests/fab-set/full`), of which `tests/fab-set/plain` has
/// the same without attributes.
pub(crate) fn name_function(name: &str) -> Option<Vec<String>> {
    let lower = name.to_ascii_lowercase();
    let (stem, extension) = lower.rsplit_once('.')?;
    let function: &[&str] = match extension {
        "gta" => &["Glue", "Top"],
        "gba" => &["Glue", "Bot"],
        "gbr" => {
            let rules: [(&str, &[&str]); 9] = [
                ("-f_adhesive", &["Glue", "Top"]),
                ("-b_adhesive", &["Glue", "Bot"]),
                ("-f_fab", &["AssemblyDrawing", "Top"]),
                ("-b_fab", &["AssemblyDrawing", "Bot"]),
                ("-f_courtyard", &["Other", "User"]),
                ("-b_courtyard", &["Other", "User"]),
                ("-margin", &["Other", "User"]),
                ("-user_comments", &["Other", "Comment"]),
                ("-user_drawings", &["OtherDrawing", "Comment"]),
            ];
            let user = |stem: &str| {
                stem.rsplit_once("-user_").is_some_and(|(_, n)| {
                    !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit())
                })
            };
            match rules.into_iter().find(|(end, _)| stem.ends_with(end)) {
                Some((_, function)) => function,
                None if user(stem) => &["Other", "User"],
                None => return None,
            }
        }
        _ => return None,
    };
    Some(function.iter().map(ToString::to_string).collect())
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
    extra: &mut Extra<'_>,
    board_area: Option<&Area>,
) -> Result<Option<Vec<Vec<Area>>>, shape::BooleanFailed> {
    let objects = std::mem::take(&mut extra.file.objects);
    if !extra.negative && objects.iter().all(|o| o.dark) {
        return Ok(Some(objects.into_iter().map(|o| o.areas).collect()));
    }
    Ok(areas_of(&objects, !extra.negative, board_area)?
        .map(|areas| areas.into_iter().map(|a| vec![a]).collect()))
}

/// One thing on a drawing layer, with the part its `.C` names.
enum Piece {
    /// A line or arc of a round pen of this width.
    Line {
        segment: Segment,
        width: f64,
        part: Option<Arc<str>>,
    },
    Fill {
        areas: Vec<Area>,
        part: Option<Arc<str>>,
    },
}

/// The draws of the silkscreen and drawing layers that did not become lines, by the reason, and
/// the drawings that lost their part with it.
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    /// Drawn with an aperture that is not a circle.
    odd: usize,
    /// They end where they start: a dot has no line.
    dots: usize,
    /// A clear object after them may take a part of them away.
    cut: usize,
    /// On a layer that draws what is not there.
    negative: usize,
    /// Drawn with a circle of size zero, which leaves no ink.
    nothing: usize,
    /// Drawings with a `.C` that are cut or on a negative layer.
    untied: usize,
}

impl Kept {
    fn add(&mut self, more: Kept) {
        for (count, more) in [
            (&mut self.odd, more.odd),
            (&mut self.dots, more.dots),
            (&mut self.cut, more.cut),
            (&mut self.negative, more.negative),
            (&mut self.nothing, more.nothing),
            (&mut self.untied, more.untied),
        ] {
            *count = count.saturating_add(more);
        }
    }

    fn notes(&self, notes: &mut Notes) {
        let reasons = [
            (self.odd, "drawn with an aperture that is not round"),
            (self.dots, "dots, which end where they start"),
            (self.cut, "where a clear object can cut them"),
            (self.negative, "on a layer that draws what is not there"),
        ];
        let said: Vec<String> = reasons
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, why)| format!("{count} {why}"))
            .collect();
        if !said.is_empty() {
            notes.add(
                Severity::Info,
                format!(
                    "draws on the silkscreen and drawing layers that are kept as filled areas, not \
                     as lines: {}",
                    board_model::english_list(&said, board_model::Conjunction::And)
                ),
            );
        }
        if self.nothing > 0 {
            notes.add(
                Severity::Info,
                format!(
                    "{} draw(s) on the silkscreen and drawing layers with a round aperture of size \
                     zero leave no ink and were omitted",
                    self.nothing
                ),
            );
        }
        if self.untied > 0 {
            notes.add(
                Severity::Warning,
                format!(
                    "{} drawing(s) of parts are combined with others by clear objects or a \
                     negative layer: what they draw is kept, and their tie to a part was omitted",
                    self.untied
                ),
            );
        }
    }
}

/// Whether an object is a draw, not a flash or a region.
fn is_draw(object: &Object) -> bool {
    matches!(object.path, Some(Path::Stroke(_)))
}

/// What a dark object that nothing cuts is in the design.
fn piece(object: &Object, kept: &mut Kept) -> Option<Piece> {
    let part = object.part.clone();
    if let Some(Path::Stroke(segment)) = &object.path {
        let moves = match segment {
            Segment::Line { from, to } => shape::dist(*from, *to) > shape::SAME,
            // An arc that ends where it starts is a whole circle.
            Segment::Arc { .. } => true,
        };
        let count = match object.pen {
            Some(width) if width > 0.0 && moves => {
                return Some(Piece::Line {
                    segment: segment.clone(),
                    width,
                    part,
                });
            }
            Some(width) if width > 0.0 => &mut kept.dots,
            Some(_) => {
                kept.nothing = kept.nothing.saturating_add(1);
                return None;
            }
            None => &mut kept.odd,
        };
        *count = count.saturating_add(1);
    }
    Some(Piece::Fill {
        areas: object.areas.clone(),
        part,
    })
}

/// The silkscreens of a set with what each holds, by their index in [`Board::layers`]. They are
/// read with the layers of the board and drawn when all parts are known.
#[derive(Default)]
pub(crate) struct Legends {
    layers: Vec<(usize, Vec<Piece>)>,
    kept: Kept,
}

impl Legends {
    /// Reads a silkscreen that draws its ink.
    pub(crate) fn read(
        &mut self,
        layer: usize,
        objects: &[&Object],
    ) -> Result<(), shape::BooleanFailed> {
        let found = apart(objects, &mut self.kept)?;
        self.layers.push((layer, found));
        Ok(())
    }
}

/// What a drawing layer holds; a negative one is one picture. `None` when a negative layer has no
/// board area.
fn pieces(
    extra: &mut Extra<'_>,
    board_area: Option<&Area>,
    kept: &mut Kept,
) -> Result<Option<Vec<Piece>>, shape::BooleanFailed> {
    // The file's objects are given up: nothing else of the board comes from them.
    if !extra.negative {
        return apart(&std::mem::take(&mut extra.file.objects), kept).map(Some);
    }
    let objects = &extra.file.objects;
    let counts = Kept {
        negative: objects.iter().filter(|o| is_draw(o)).count(),
        untied: objects.iter().filter(|o| o.part.is_some()).count(),
        ..Kept::default()
    };
    let Some(groups) = groups(extra, board_area)? else {
        return Ok(None);
    };
    kept.add(counts);
    Ok(Some(groups.into_iter().map(fill).collect()))
}

/// Areas of no part.
fn fill(areas: Vec<Area>) -> Piece {
    Piece::Fill { areas, part: None }
}

/// What the objects of a layer draw. Those that a clear one can cut become one picture; the others
/// stay apart.
fn apart<O: Borrow<Object>>(
    objects: &[O],
    kept: &mut Kept,
) -> Result<Vec<Piece>, shape::BooleanFailed> {
    let mut counts = Kept::default();
    let mut out = Vec::new();
    let mut others: Vec<&Object> = Vec::new();
    for (object, whole) in objects.iter().zip(uncut(objects)) {
        let object: &Object = object.borrow();
        if whole {
            out.extend(piece(object, &mut counts));
            continue;
        }
        if object.dark {
            counts.cut = counts.cut.saturating_add(usize::from(is_draw(object)));
            let named = usize::from(object.part.is_some());
            counts.untied = counts.untied.saturating_add(named);
        }
        others.push(object);
    }
    // Clear objects alone draw nothing.
    if others.iter().any(|o| o.dark) {
        out.extend(image(&others)?.into_iter().map(|area| fill(vec![area])));
    }
    kept.add(counts);
    Ok(out)
}

/// Whether a run of draws ends where it starts.
fn closed(contour: &Contour) -> bool {
    match (contour.segments.first(), contour.segments.last()) {
        (Some(first), Some(last)) => {
            shape::dist(shape::ends(first).0, shape::ends(last).1) <= JOINED
        }
        _ => false,
    }
}

/// Whether `next` starts where the last draw of an open run ended.
fn goes_on(contour: &Contour, next: &Segment) -> bool {
    !closed(contour)
        && contour
            .segments
            .last()
            .is_some_and(|last| shape::dist(shape::ends(last).1, shape::ends(next).0) <= JOINED)
}

/// Draws a line or arc: as the next piece of the last path when it goes on from there on the same
/// layer, as wide and of the same part, else as a path of its own.
fn draw(
    graphics: &mut Vec<Graphic>,
    layer: usize,
    segment: Segment,
    width: f64,
    owner: Option<String>,
) {
    if let Some(Graphic::Path {
        layer: last_layer,
        contour,
        width: last_width,
        owner: last_owner,
    }) = graphics.last_mut()
    {
        if *last_layer == layer
            && *last_width == width
            && *last_owner == owner
            && goes_on(contour, &segment)
        {
            contour.segments.push(segment);
            return;
        }
    }
    graphics.push(Graphic::Path {
        layer,
        contour: Contour {
            segments: vec![segment],
        },
        width,
        owner,
    });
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

/// Draws the silkscreens, and adds the extra layers to the board.
pub(crate) fn add(
    board: &mut Board,
    legends: Legends,
    extras: &mut [Extra<'_>],
    board_area: Option<&Area>,
    notes: &mut Notes,
) {
    let parts = parts_by_name(board);
    let long = board
        .components
        .iter()
        .filter(|p| p.designator.len() > MAX_OWNER_NAME)
        .count();
    if long > 0 {
        notes.add(
            Severity::Dropped,
            format!(
                "{long} part(s) have a name longer than {MAX_OWNER_NAME} bytes: the tie of \
                 drawings to them is omitted"
            ),
        );
    }
    let mut kept = legends.kept;
    // The drawings whose part is not there, or there more than once, and the names of those parts.
    let mut strays = 0usize;
    let mut strange: BTreeSet<String> = BTreeSet::new();
    let mut tie = |part: Option<Arc<str>>| {
        let name = part?;
        if parts.get(&*name).copied().flatten().is_some() {
            return Some(name.to_string());
        }
        strays = strays.saturating_add(1);
        if !strange.contains(&*name) {
            strange.insert(name.to_string());
        }
        None
    };
    // The limits of the file and the set bound the silkscreens, as they do in a package.
    for (layer, found) in legends.layers {
        for piece in found {
            match piece {
                Piece::Line {
                    segment,
                    width,
                    part,
                } => draw(&mut board.graphics, layer, segment, width, tie(part)),
                Piece::Fill { areas, part } => {
                    let owner = tie(part);
                    board
                        .graphics
                        .extend(areas.into_iter().map(|a| Graphic::Area {
                            layer,
                            contour: a.outer,
                            holes: a.holes,
                            owner: owner.clone(),
                        }));
                }
            }
        }
    }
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
        let found = if paste {
            groups(extra, board_area)
                .map(|groups| groups.map(|g| g.into_iter().map(fill).collect::<Vec<_>>()))
        } else {
            pieces(extra, board_area, &mut kept)
        };
        let found = match found {
            Ok(Some(found)) => found,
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
        if let Some(work) = extra.meaning.work.filter(|_| !found.is_empty()) {
            notes.add(
                Severity::Warning,
                format!(
                    "{name} asks for {work}; it is kept as a drawing, and the board itself was \
                     read without it, so that was omitted there"
                ),
            );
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
        for piece in found {
            let (group, part) = match piece {
                Piece::Fill { areas, part } => (areas, part),
                Piece::Line {
                    segment,
                    width,
                    part,
                } => {
                    if drawn >= MAX_DRAWN {
                        over = over.saturating_add(1);
                    } else {
                        drawn += 1;
                        draw(&mut board.graphics, layer, segment, width, tie(part));
                    }
                    continue;
                }
            };
            let owner = tie(part);
            if paste && !extra.moves {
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
                    owner: owner.clone(),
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
                "{over} area(s) and line(s) of the paste and drawing layers past the first \
                 {MAX_DRAWN} were omitted"
            ),
        );
    }
    kept.notes(notes);
    if strays > 0 {
        let names: Vec<String> = strange.into_iter().collect();
        notes.add(
            Severity::Warning,
            format!(
                "{strays} drawing(s) name a part that the board does not have, or has more than \
                 once, so their tie to it was omitted: {}",
                listed(&names)
            ),
        );
    }
}

/// The outline types of a component layer (5.6.10), the purpose of the layer each is drawn on, and
/// the words added to the file's name for it.
fn outline_types() -> [(&'static str, LayerPurpose, &'static str); 4] {
    [
        ("Courtyard", LayerPurpose::Courtyard, "courtyards"),
        ("Body", LayerPurpose::Body3D, "bodies"),
        ("Lead2Lead", LayerPurpose::ComponentOutline, "lead to lead"),
        ("Footprint", LayerPurpose::ComponentOutline, "footprints"),
    ]
}

/// The parts of a board, by designator: the place in [`Board::components`] of each that has the
/// designator alone, with its side.
/// The longest part name that drawings are tied to. Each drawing of a part gets a copy of the name,
/// and there can be [`MAX_DRAWN`] of them.
const MAX_OWNER_NAME: usize = 1024;

fn parts_by_name(board: &Board) -> HashMap<String, Option<(usize, Side)>> {
    let mut found: HashMap<String, Option<(usize, Side)>> = HashMap::new();
    let tied = |name: &str| name.len() <= MAX_OWNER_NAME;
    for (i, p) in board.components.iter().enumerate() {
        if !tied(&p.designator) {
            continue;
        }
        found
            .entry(p.designator.clone())
            .and_modify(|one| *one = None)
            .or_insert(Some((i, p.side)));
    }
    found
}

/// The draws of one outline: those that follow each other in the file, are of one type and part,
/// and each start where the last one ended.
struct Chain<'a> {
    first: &'a OutlineDraw,
    contour: Contour,
}

impl Chain<'_> {
    fn closed(&self) -> bool {
        closed(&self.contour)
    }

    fn takes(&self, draw: &OutlineDraw) -> bool {
        self.first.function == draw.function
            && self.first.part == draw.part
            && self.first.width == draw.width
            && goes_on(&self.contour, &draw.segment)
    }
}

fn chains(draws: &[OutlineDraw]) -> Vec<Chain<'_>> {
    let mut chains: Vec<Chain<'_>> = Vec::new();
    for draw in draws {
        match chains.last_mut() {
            Some(chain) if chain.takes(draw) => chain.contour.segments.push(draw.segment.clone()),
            _ => chains.push(Chain {
                first: draw,
                contour: Contour {
                    segments: vec![draw.segment.clone()],
                },
            }),
        }
    }
    chains
}

/// What a pin is called on its drawing: its number, and its function when it has one. Characters
/// that are no letters of a line become spaces.
fn pin_text(pin: &Fields) -> (String, bool) {
    let words: Vec<&str> = pin
        .iter()
        .skip(1)
        .take(2)
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .collect();
    let clean = |c: char| if c.is_control() { ' ' } else { c };
    let text = words.join(" ");
    let shortened = text.chars().count() > MAX_PIN_TEXT;
    (
        text.chars().take(MAX_PIN_TEXT).map(clean).collect(),
        shortened,
    )
}

/// The layer of the assembly drawing of a side, when the set has one.
fn assembly_layer(board: &Board, side: Side) -> Option<usize> {
    board.layers.iter().position(|l| {
        l.kind == LayerKind::Other
            && l.side == Some(side)
            && l.purpose == Some(LayerPurpose::Assembly)
    })
}

/// Draws the outlines and the pins of the component layers (6.9), each kind on a layer of its own.
/// The body of a part belongs on the assembly drawing of its side, when the set has one.
/// A pin is only a place with a name here: it does not make the copper there a pad of the part,
/// which only the copper file's own `.P` does.
pub(crate) fn add_components(
    board: &mut Board,
    files: &[(&str, Side, &LayerFile)],
    notes: &mut Notes,
) {
    let parts = parts_by_name(board);
    let (mut outlines, mut pins, mut over, mut shortened) = (0usize, 0usize, 0usize, 0usize);
    // The outlines that are on an assembly drawing.
    let mut bodies = 0usize;
    let mut open: Vec<String> = Vec::new();
    let mut unowned: BTreeSet<String> = BTreeSet::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    let add_layer = |board: &mut Board, name: String, side, purpose| {
        let layer = board.layers.len();
        board.layers.push(Layer {
            name,
            kind: LayerKind::Other,
            side: Some(side),
            position: None,
            purpose: Some(purpose),
            pair: None,
            counts: None,
        });
        layer
    };
    for (name, side, file) in files {
        // The part an object names, when the board has one such part, on this side.
        let mut part = |fields: Option<&Fields>| {
            let refdes = fields.and_then(|f| f.first()).filter(|r| !r.is_empty());
            let found = refdes
                .and_then(|r| parts.get(r.as_str()).copied().flatten())
                .filter(|(_, s)| s == side);
            if found.is_none() {
                let shown = refdes.map_or("(no designator)", String::as_str);
                unowned.insert(shown.to_string());
            }
            found.map(|(i, _)| i).zip(refdes.cloned())
        };
        let chains = chains(&file.outlines);
        let kind = |chain: &Chain<'_>| chain.first.function.get(1).cloned().unwrap_or_default();
        let types = outline_types();
        let assembly = assembly_layer(board, *side);
        for (word, purpose, words) in &types {
            let mut layer = None;
            for chain in chains.iter().filter(|c| kind(c) == *word) {
                if outlines.saturating_add(pins) >= MAX_DRAWN {
                    over = over.saturating_add(1);
                    continue;
                }
                let owner = part(chain.first.part.as_ref()).map(|(_, refdes)| refdes);
                let body = *purpose == LayerPurpose::Body3D && owner.is_some();
                let layer = match assembly.filter(|_| body) {
                    Some(assembly) => {
                        bodies = bodies.saturating_add(1);
                        assembly
                    }
                    None => *layer.get_or_insert_with(|| {
                        add_layer(board, format!("{name} ({words})"), *side, purpose.clone())
                    }),
                };
                if !chain.closed() {
                    open.push(owner.clone().unwrap_or_else(|| "(no part)".into()));
                }
                outlines = outlines.saturating_add(1);
                board.graphics.push(Graphic::Path {
                    layer,
                    contour: chain.contour.clone(),
                    width: chain.first.width,
                    owner,
                });
            }
        }
        for chain in &chains {
            let kind = kind(chain);
            if !types.iter().any(|(word, _, _)| kind == *word) {
                let n = unknown.entry(kind).or_default();
                *n = n.saturating_add(1);
            }
        }
        let mut layer = None;
        for pad in &file.pads {
            let function = pad.function.as_ref().and_then(|f| f.first());
            if function.is_none_or(|f| f != "ComponentPin") {
                continue;
            }
            if outlines.saturating_add(pins) >= MAX_DRAWN {
                over = over.saturating_add(1);
                continue;
            }
            let layer = *layer.get_or_insert_with(|| {
                let purpose = LayerPurpose::Other("component pins".into());
                add_layer(board, format!("{name} (pins)"), *side, purpose)
            });
            pins = pins.saturating_add(1);
            let owner = part(pad.pin.as_ref());
            for area in file
                .objects
                .get(pad.object)
                .into_iter()
                .flat_map(|o| &o.areas)
            {
                board.graphics.push(Graphic::Area {
                    layer,
                    contour: area.outer.clone(),
                    holes: area.holes.clone(),
                    owner: owner.as_ref().map(|(_, refdes)| refdes.clone()),
                });
            }
            let (content, cut) = pad.pin.as_ref().map(pin_text).unwrap_or_default();
            shortened = shortened.saturating_add(usize::from(cut));
            if content.trim().is_empty() {
                continue;
            }
            let mirrored = *side == Side::Bottom;
            let beside = if mirrored { -PIN_TEXT } else { PIN_TEXT };
            board.texts.push(Text {
                knockout: false,
                knockout_margin: None,
                knockout_shape: None,
                knockout_frame: None,
                layer,
                at: shape::pt(pad.at.x + beside, pad.at.y),
                content,
                height: PIN_TEXT,
                width: None,
                rotation_deg: 0.0,
                mirrored,
                anchor: TextAnchor {
                    horizontal: HorizontalAnchor::Left,
                    vertical: VerticalAnchor::Center,
                },
                line_pitch: Some(KICAD_LINE_PITCH),
                wrap_width: None,
                font: TextFont::Stroke {
                    width: PIN_PEN,
                    font: StrokeFont::KiCad,
                },
                component: owner.map(|(i, _)| i),
            });
        }
    }
    if bodies > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{bodies} body outline(s) of parts in the component layers are drawn on the \
                 assembly drawing of their side"
            ),
        );
    }
    let own = outlines.saturating_sub(bodies);
    if own > 0 || pins > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{own} outline(s) and {pins} pin(s) of the component layers are drawn on \
                 layers of their own; a pin's number and function stand beside it in letters of \
                 {PIN_TEXT} mm, and its copper is no pad of the part unless the copper file says so"
            ),
        );
    }
    if shortened > 0 {
        notes.add(
            Severity::Dropped,
            format!(
                "{shortened} component pin label(s) were shortened to {MAX_PIN_TEXT} characters; \
                 the rest of their number and function was omitted"
            ),
        );
    }
    if !open.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "component outline(s) that do not end where they start, kept as they are drawn: {}",
                listed(&open)
            ),
        );
    }
    if !unowned.is_empty() {
        let names: Vec<String> = unowned.into_iter().collect();
        notes.add(
            Severity::Warning,
            format!(
                "outlines or pins of the component layers name no part, or none that is there \
                 once and on that side, so their tie to a part was omitted: {}",
                listed(&names)
            ),
        );
    }
    if !unknown.is_empty() {
        let kinds: Vec<String> = unknown
            .into_iter()
            .map(|(kind, n)| format!("\"{kind}\" ({n})"))
            .collect();
        notes.add(
            Severity::Dropped,
            format!(
                "component outline(s) of a type the Layer Format does not define were omitted: {}",
                listed(&kinds)
            ),
        );
    }
    if over > 0 {
        notes.add(
            Severity::Dropped,
            format!(
                "{over} outline(s) and pin(s) of the component layers past the first {MAX_DRAWN} \
                 were omitted"
            ),
        );
    }
}

#[cfg(test)]
#[path = "design_tests.rs"]
mod design_tests;
