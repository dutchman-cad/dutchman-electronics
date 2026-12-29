//! Deterministic KiCad 10 board output. Unsupported fields receive encode notes.
use dutchman_board_core::{Budget, Note, NoteMeter, Refusal, RefusalKind, Stage, WorkMeter};
use dutchman_board_model::{
    board_path, check, check_paths, copper_outside_stack, name_nets, object_path, path_step, Curve,
    CurveUse, Document, MergedRing, Point, LIBRARY_ATTRIBUTE,
};
use serde_json::Value;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

mod annotations;
mod colors;
mod copper_areas;
mod dimensions;
mod distances;
mod fit;
mod kept;
mod limits;
mod losses;
mod marks;
mod mask_settings;
mod models;
mod net_rules;
mod numbers;
mod pad_shapes;
mod project;
mod scan;
mod sizes;
mod track_ends;
mod unused_layers;
mod via_protection;
mod zone_rules;
pub use dutchman_board_model::{ModelFile, MODEL_FOLDER};
pub use project::{
    combine_notes, encode_project, encode_with_project, encode_with_project_and_models,
    CLASS_PRIORITY, DESIGN_RULES, EXTERNAL_FILLETS,
};
pub use zone_rules::encode_zone_rules;

/// A staged artifact and the additional encode losses.
#[derive(Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub notes: Vec<Note>,
}

/// Board collections whose objects are not written at all.
const NOT_WRITTEN: &[&str] = &["barcodes", "bodies", "dimensions", "frames", "tables"];

/// Checks the size of the output and of the loss report while they grow. A net name repeats on
/// every track, and a shared footprint repeats for every part, so a small document can ask for
/// far more output than it holds.
struct Growth<'a> {
    budget: &'a Budget,
    notes: NoteMeter,
    /// The smallest objects written so far.
    sizes: sizes::Sizes,
    /// The paths of the holes with named rings, in the order of the text.
    held: Vec<String>,
}

impl Growth<'_> {
    fn check(&mut self, output: &str, notes: &[Note]) -> Result<(), Refusal> {
        self.room(output.len())?;
        self.report(notes)
    }

    /// Checks that this many bytes of output are allowed.
    fn room(&self, bytes: usize) -> Result<(), Refusal> {
        let allowed = self.budget.max_output_bytes;
        self.budget
            .check("max_output_bytes", allowed, bytes as u64)?;
        Ok(())
    }

    /// Checks the loss report alone. A path repeats the ID of the board for every object that is
    /// left out, and those add nothing to the output.
    fn report(&mut self, notes: &[Note]) -> Result<(), Refusal> {
        self.notes.check(self.budget, notes)?;
        Ok(())
    }
}

fn refuse(message: &str) -> Refusal {
    Refusal::new(RefusalKind::Unsupported, "kicad.envelope", message)
}
fn dropped(notes: &mut Vec<Note>, path: &str) {
    notes.push(
        Note::new(
            "target.feature_dropped",
            Stage::Encode,
            dutchman_board_core::not_written("the KiCad board", path),
        )
        .with_path(path),
    );
}
/// What the note says of copper whose net the document does not know. It is the same for a pad, a
/// track, a via, a copper area, and a zone, so [`dutchman_board_core::gather`] makes one counted
/// note of them all, with the path of each. `scripts/kicad_acceptance.py` reads the start.
const UNKNOWN_NET: &str = "The original does not say which net this copper is on, so it has no \
     net in the KiCad board. Set one there if it needs one.";

/// Notes that the net at `net_path` is one that the document does not know. KiCad has no form
/// for that: a KiCad 10 file says a net or none.
fn unknown_net(notes: &mut Vec<Note>, net_path: String) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, UNKNOWN_NET).with_path(net_path));
}

/// Millimeters: corners of a new outline closer than this are one corner. KiCad 10.0.9 calls an
/// outline with a much shorter segment malformed.
const WELD: f64 = 0.001;

/// The corners of a closed loop without the segments that are too short to draw.
fn welded(corners: &[Point]) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::with_capacity(corners.len());
    for corner in corners {
        if kept
            .last()
            .is_none_or(|last| last.distance(*corner) >= WELD)
        {
            kept.push(*corner);
        }
    }
    let first = kept.first().copied().unwrap_or_default();
    while kept.len() > 1 && kept.last().is_some_and(|last| last.distance(first) < WELD) {
        kept.pop();
    }
    kept
}

/// The ends of a whole straight segment.
fn ends(used: &CurveUse) -> Option<(Point, Point)> {
    match used.curve {
        Curve::Line { start, end } if used.interval.is_none() => Some((start, end)),
        _ => None,
    }
}

/// Leaves out each straight segment of a contour that is shorter than [`WELD`], and moves the end
/// of a longer straight segment beside it, so that the contour stays closed. A short segment
/// between two curves stays. Returns the contour and how many segments were left out.
fn join_short_lines(contour: &[CurveUse], widths: &mut Vec<f64>) -> (Vec<CurveUse>, usize) {
    let mut out = contour.to_vec();
    let total = out.len();
    let mut joined: usize = 0;
    // The segments that stay move to the front as we go, so each one is moved once at most.
    let mut kept: usize = 0;
    for at in 0..total {
        let short = out
            .get(at)
            .filter(|_| total.saturating_sub(joined) > 3)
            .and_then(ends)
            .filter(|(a, b)| a.distance(*b) < WELD);
        let moved = short.is_some_and(|(a, b)| {
            // Those around it that still stand: the last one that stays, and the next one.
            let before = kept.checked_sub(1).unwrap_or(total.saturating_sub(1));
            let after = Some(at.saturating_add(1)).filter(|j| *j < total);
            let beside = [before, after.unwrap_or(0)];
            beside.into_iter().any(|j| {
                let Some(used) = out.get_mut(j) else {
                    return false;
                };
                if ends(used).is_none_or(|(start, end)| start.distance(end) < WELD) {
                    return false;
                }
                let Curve::Line { start, end } = &mut used.curve else {
                    return false;
                };
                for (from, to) in [(a, b), (b, a)] {
                    for point in [&mut *start, &mut *end] {
                        if point.distance(from) < WELD * 0.001 {
                            *point = to;
                            return true;
                        }
                    }
                }
                false
            })
        });
        if moved {
            joined = joined.saturating_add(1);
            continue;
        }
        out.swap(kept, at);
        if at < widths.len() {
            widths.swap(kept, at);
        }
        kept = kept.saturating_add(1);
    }
    out.truncate(kept);
    widths.truncate(kept);
    (out, joined)
}

/// Reports cut-outs that were cut into the outline, and the chords that took.
fn cut_notes(notes: &mut Vec<Note>, path: &str, deviation: Option<f64>) {
    let message = "Cut-outs that cross each other or the board edge are joined. The board keeps the same area";
    notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    if let Some(deviation) = deviation {
        // Rounded up, so that the stated number is never too small.
        let limit = (deviation * 1e6).ceil() / 1e6;
        let message = format!(
            "Circular arcs are written as chords at most {limit} mm from the true curve where the outline is joined"
        );
        let mut note = Note::new("geometry.approximated", Stage::Encode, message).with_path(path);
        note.method = Some("Uniform angular chords".into());
        note.error_bound = Some(limit);
        notes.push(note);
    }
}
fn meaningful(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => o.values().any(meaningful),
        _ => true,
    }
}
fn point(p: Point) -> String {
    format!(
        "{} {}",
        if p.x == 0.0 { 0.0 } else { p.x },
        if p.y == 0.0 { 0.0 } else { -p.y }
    )
}
fn curve(c: &CurveUse) -> Option<Vec<String>> {
    curve_with_ends(c, &mut |a, b| (a, b))
}

/// `curve`, with the ends of each line and arc as `ends` gives them.
fn curve_with_ends(
    c: &CurveUse,
    ends: &mut dyn FnMut(Point, Point) -> (Point, Point),
) -> Option<Vec<String>> {
    let (a, b) = c.effective_interval()?;
    let start = c.curve.point_at(a)?;
    let end = c.curve.point_at(b)?;
    match &c.curve {
        Curve::Line { .. } => {
            let (start, end) = ends(start, end);
            Some(vec![format!(
                "(gr_line (start {}) (end {})",
                point(start),
                point(end)
            )])
        }
        Curve::Circle { center, radius } if c.interval.is_none() => Some(vec![format!(
            "(gr_circle (center {}) (end {})",
            point(*center),
            point(Point::new(center.x + radius, center.y))
        )]),
        Curve::Arc { sweep, .. } | Curve::Circle { radius: sweep, .. } => {
            let sweep = if matches!(c.curve, Curve::Circle { .. }) {
                360.0 * (b - a)
            } else {
                *sweep * (b - a)
            };
            let parts = if sweep.abs() > numbers::HALF_TURN {
                2
            } else {
                1
            };
            let mut out = Vec::new();
            for i in 0..parts {
                let t = a + (b - a) * f64::from(i) / f64::from(parts);
                let u = a + (b - a) * f64::from(i + 1) / f64::from(parts);
                let (start, end) = ends(c.curve.point_at(t)?, c.curve.point_at(u)?);
                out.push(format!(
                    "(gr_arc (start {}) (mid {}) (end {})",
                    point(start),
                    point(c.curve.point_at((t + u) / 2.0)?),
                    point(end)
                ));
            }
            Some(out)
        }
        _ => None,
    }
}

/// The most copper layers a KiCad board has: `F.Cu`, `In1.Cu` to `In30.Cu`, and `B.Cu`.
const MAX_COPPER_LAYERS: usize = 32;

/// The copper layers in physical order, as layer ID and KiCad name. Empty unless the strata name
/// an even number of different copper layers, at most 32, from top to bottom. Layer order comes
/// from physical strata, never from map key order, and does not need their thicknesses.
fn copper_names(board: &dutchman_board_model::Board) -> Vec<(String, String)> {
    use dutchman_board_model::{LayerKind, Side};
    let copper: Vec<_> = board
        .stackup
        .iter()
        .flat_map(|stack| &stack.strata)
        .filter_map(|s| {
            let id = s.layer.as_ref()?;
            let layer = board.layers.get(id)?;
            (layer.kind == LayerKind::Copper).then_some((id, layer.side))
        })
        .collect();
    let last = copper.len().saturating_sub(1);
    let ordered = copper.iter().enumerate().all(|(i, (_, side))| {
        *side
            == match i {
                0 => Side::Top,
                i if i == last => Side::Bottom,
                _ => Side::Internal,
            }
    });
    let distinct: std::collections::BTreeSet<_> = copper.iter().map(|(id, _)| id).collect();
    // KiCad refuses a board with an odd number of copper layers.
    let countable =
        copper.len().is_multiple_of(2) && (2..=MAX_COPPER_LAYERS).contains(&copper.len());
    if !ordered || !countable || distinct.len() != copper.len() {
        return Vec::new();
    }
    copper
        .into_iter()
        .enumerate()
        .map(|(i, (id, _))| {
            let name = match i {
                0 => "F.Cu".to_string(),
                i if i == last => "B.Cu".to_string(),
                i => format!("In{i}.Cu"),
            };
            (id.clone(), name)
        })
        .collect()
}

/// The name each copper layer shows in KiCad, which its Gerber file names use, as the layer
/// table writes it after the layer's kind: by KiCad name, from the layer's `shown_name`
/// attribute. A name that is a layer name of KiCad's own, or that another layer shows already, is
/// left out.
fn shown_names<'a>(
    board: &dutchman_board_model::Board,
    copper: &'a [(String, String)],
) -> std::collections::BTreeMap<&'a str, String> {
    let mut taken = std::collections::BTreeSet::from(["Edge.Cuts"]);
    // One of these as a shown name would pass for a layer of the table, and give the stack a
    // line for a layer that the table does not have.
    for name in annotations::table_names() {
        taken.insert(name);
    }
    taken.extend(copper.iter().map(|(_, name)| name.as_str()));
    let mut shown = std::collections::BTreeMap::new();
    for (id, name) in copper {
        let own = board
            .layers
            .get(id)
            .and_then(|layer| layer.attributes.get("shown_name"));
        if let Some(own) = own.map(String::as_str) {
            if !own.is_empty() && !taken.contains(own) {
                shown.insert(name.as_str(), format!(" {}", quoted(own)));
                taken.insert(own);
            }
        }
    }
    shown
}

/// The line width of the board's edge: the outline layer's `outline_width` attribute, in mm, or
/// 0.1 when no layer states a usable one.
fn outline_width(board: &dutchman_board_model::Board) -> f64 {
    board
        .layers
        .values()
        .filter(|layer| layer.kind == dutchman_board_model::LayerKind::Outline)
        .filter_map(|layer| layer.attributes.get("outline_width"))
        .filter_map(|width| width.parse::<f64>().ok())
        .find(|width| *width > 0.0 && *width <= 100.0)
        .unwrap_or(0.1)
}

/// KiCad 10.0.9, run on lines we wrote, loads a width below half a nanometer as 0, and draws a
/// line that is not filled and has a width of 0 as one of 0.1 mm (`k10-zero-strokes-everywhere`).
/// It keeps a width of a nanometer.
const THINNEST: f64 = 0.000001;

/// The width that is written for a line, so that KiCad keeps a very thin one thin.
fn line_width(width: f64) -> f64 {
    width.max(THINNEST)
}

/// The note for an outline whose layer says that a line of it has no width. KiCad has no such line,
/// so it is drawn `drawn` mm wide.
fn outline_without_width(
    board: &dutchman_board_model::Board,
    path: &str,
    drawn: f64,
) -> Option<Note> {
    let none = |width: &str| {
        width
            .trim()
            .parse::<f64>()
            .is_ok_and(|width| (0.0..THINNEST / 2.0).contains(&width))
    };
    let paths: Vec<String> = board
        .layers
        .iter()
        .filter(|(_, layer)| layer.kind == dutchman_board_model::LayerKind::Outline)
        .flat_map(|(id, layer)| {
            ["outline_width", "outline_widths"]
                .into_iter()
                .filter(move |key| {
                    let said = layer.attributes.get(*key);
                    said.is_some_and(|said| said.split([';', ',']).any(none))
                })
                .map(move |key| format!("{path}/layers/{}/attributes/{key}", path_step(id)))
        })
        .collect();
    if paths.is_empty() {
        return None;
    }
    let message = format!(
        "The original draws the board's outline, or a part of it, with a line of no width. KiCad \
         has no such line, so the new file draws it {drawn} mm wide. The shape of the board is the \
         same"
    );
    let mut note = Note::new("geometry.approximated", Stage::Encode, message);
    note.count = paths.len() as u64;
    note.field_paths = paths;
    note.method = Some("Outline line width".into());
    note.error_bound = Some(drawn);
    Some(note)
}

/// The line widths of the outline's pieces, from the outline layer's `outline_widths` attribute:
/// one list for each contour of the first region, outer first. A width that is not usable reads as
/// `fallback`.
fn outline_widths(board: &dutchman_board_model::Board, fallback: f64) -> Vec<Vec<f64>> {
    let usable = |width: &str| {
        width
            .parse::<f64>()
            .ok()
            .filter(|width| *width > 0.0 && *width <= 100.0)
            .unwrap_or(fallback)
    };
    board
        .layers
        .values()
        .filter(|layer| layer.kind == dutchman_board_model::LayerKind::Outline)
        .find_map(|layer| layer.attributes.get("outline_widths"))
        .map(|lists| {
            lists
                .split(';')
                .map(|list| list.split(',').map(usable).collect())
                .collect()
        })
        .unwrap_or_default()
}

/// The name of a layer for a note, in quotes: its own, or its ID when it has none.
fn layer_label(board: &dutchman_board_model::Board, id: &str) -> String {
    let own = board.layers.get(id).and_then(|l| l.name.as_deref());
    format!("{:?}", own.unwrap_or(id))
}

/// Notes each inner copper layer that has copper and is not in the stack, with the objects on
/// it. Without a stack KiCad can have, every inner object has its own note.
fn outside_stack(
    board: &dutchman_board_model::Board,
    copper: &[(String, String)],
    path: &str,
    notes: &mut Vec<Note>,
) {
    if copper.is_empty() {
        return;
    }
    for (id, objects) in copper_outside_stack(board, path) {
        let count = objects.count();
        let note = Note::new(
            "target.feature_dropped",
            Stage::Encode,
            format!(
                "The stack of the board does not have the inner copper layer {}, so the copper of \
                 {count} object(s) on it is left out",
                layer_label(board, id)
            ),
        );
        notes.push(objects.note(note));
    }
}

fn stack(
    board: &dutchman_board_model::Board,
    copper: &[(String, String)],
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<String, Refusal> {
    use dutchman_board_model::{LayerKind, Side};
    let mut out = String::new();
    let Some(stack) = &board.stackup else {
        return Ok(out);
    };
    if let Some(thickness) = stack.nominal_thickness {
        out.push_str(&format!(
            "(general (thickness {}))\n",
            pad_shapes::num(thickness)
        ));
    }
    if copper.is_empty() {
        return Ok(out);
    }
    let mut names = std::collections::BTreeMap::new();
    let shown = shown_names(board, copper);
    out.push_str("(layers ");
    for (i, (id, name)) in copper.iter().enumerate() {
        // Copper has the even numbers: F.Cu 0, B.Cu 2, In1.Cu 4, In2.Cu 6, up to In30.Cu 62.
        let number = match i {
            0 => 0,
            i if i + 1 == copper.len() => 2,
            i => 2 * i + 2,
        };
        names.insert(id.clone(), name.clone());
        let own = shown.get(name.as_str()).map_or("", String::as_str);
        out.push_str(&format!("({number} \"{name}\" signal{own}) "));
    }
    for (id, layer) in &board.layers {
        if layer.kind == LayerKind::SolderMask {
            let name = match layer.side {
                Side::Top => Some("F.Mask"),
                Side::Bottom => Some("B.Mask"),
                _ => None,
            };
            if let Some(name) = name {
                names.insert(id.clone(), name.to_string());
            }
        }
    }
    out.push_str(&pad_shapes::mask_table(board));
    out.push_str("(25 \"Edge.Cuts\" user))\n");
    // The layer table stands without a physical stack: an unknown thickness is not made up.
    if stack.strata.iter().any(|s| s.thickness.is_none()) {
        return Ok(out);
    }
    if let Some(sheets) = sheets(board, stack, &names, growth, notes, path)? {
        out.push_str("(setup (stackup\n");
        for Sheet { name, strata } in sheets {
            out.push_str(&format!("(layer \"{name}\""));
            // A dielectric has one type for all of its sublayers: the first one's.
            let kind = strata
                .first()
                .filter(|_| name.starts_with("dielectric "))
                .and_then(|&(_, _, stratum)| stratum.dielectric_type.as_deref())
                .filter(|kind| matches!(*kind, "core" | "prepreg"));
            if let Some(usual) = usual_type(&name) {
                out.push_str(&format!(" (type \"{usual}\")"));
            }
            if let Some(kind) = kind {
                out.push_str(&format!(" (type \"{kind}\")"));
            }
            // Each further dielectric that touches the first one follows it as a sublayer.
            let mut between = "";
            for (i, thickness, stratum) in strata {
                let further = !between.is_empty();
                let values = losses::sheet(&name, further, kind, i, stratum, path, notes)?;
                // KiCad colors each sheet of a dielectric by itself.
                let color = stratum
                    .attributes
                    .get("color")
                    .filter(|c| name.starts_with("dielectric ") && !c.is_empty())
                    .map_or_else(String::new, |c| format!(" (color {})", quoted(c)));
                let lock = if stratum.locked == Some(true) {
                    " locked"
                } else {
                    ""
                };
                let thickness = pad_shapes::num(thickness);
                out.push_str(&format!(
                    "{between}{color} (thickness {thickness}{lock}){values}"
                ));
                between = " addsublayer";
                growth.report(notes)?;
            }
            out.push_str(")\n");
        }
        out.push_str("))\n");
    }
    Ok(out)
}

/// The `type` that KiCad gives a copper or solder mask line of the stack.
fn usual_type(name: &str) -> Option<&'static str> {
    match name {
        "F.Mask" => Some("Top Solder Mask"),
        "B.Mask" => Some("Bottom Solder Mask"),
        _ if name.ends_with(".Cu") => Some("copper"),
        _ => None,
    }
}

/// One layer of the written stack, and the strata it stands for with their places and
/// thicknesses. Only a dielectric has more than one.
struct Sheet<'a> {
    name: String,
    strata: Vec<(usize, f64, &'a dutchman_board_model::Stratum)>,
}

/// The sheets of the physical stack. `None`, with a note, when their
/// order is not one our boards show: at most one mask outside each outer copper layer, and one
/// dielectric between two copper layers. Dielectrics that touch are the sublayers of one.
fn sheets<'a>(
    board: &dutchman_board_model::Board,
    stack: &'a dutchman_board_model::Stackup,
    names: &std::collections::BTreeMap<String, String>,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<Option<Vec<Sheet<'a>>>, Refusal> {
    use dutchman_board_model::LayerKind;
    let mut sheets: Vec<Sheet> = Vec::new();
    // Whether the last sheet is a dielectric, so that another one may join it.
    let mut run = false;
    let mut dielectrics = 0;
    for (i, stratum) in stack.strata.iter().enumerate() {
        let Some(thickness) = stratum.thickness else {
            return Ok(None);
        };
        let layer = stratum.layer.as_ref();
        let kind = layer.and_then(|id| board.layers.get(id)).map(|l| l.kind);
        let above = sheets.last().map(|sheet| sheet.name.as_str());
        let fits = match layer.and_then(|id| names.get(id)) {
            Some(name) => {
                let fits = match name.as_str() {
                    "F.Mask" => above.is_none(),
                    "F.Cu" => matches!(above, None | Some("F.Mask")),
                    "B.Mask" => above == Some("B.Cu"),
                    _ => run,
                };
                run = false;
                sheets.push(Sheet {
                    name: name.clone(),
                    strata: vec![(i, thickness, stratum)],
                });
                fits
            }
            None if layer.is_none() || kind == Some(LayerKind::Dielectric) => {
                let fits = above.is_some_and(|name| name.ends_with(".Cu") && name != "B.Cu");
                if let (true, Some(sheet)) = (run, sheets.last_mut()) {
                    sheet.strata.push((i, thickness, stratum));
                    continue;
                }
                run = true;
                dielectrics += 1;
                sheets.push(Sheet {
                    name: format!("dielectric {dielectrics}"),
                    strata: vec![(i, thickness, stratum)],
                });
                fits
            }
            None => {
                dropped(notes, &format!("{path}/strata/{i}"));
                growth.report(notes)?;
                continue;
            }
        };
        if !fits {
            notes.push(
                Note::new(
                    "target.feature_dropped",
                    Stage::Encode,
                    "The layer stack with its materials and thicknesses is missing from the new \
                     file, because we cannot place one of its sheets. Set it up in KiCad",
                )
                .with_path(format!("{path}/strata/{i}")),
            );
            return Ok(None);
        }
    }
    Ok(Some(sheets))
}

// Quoting follows the existing KiCad reader's string escape vocabulary.
fn quoted(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}

/// The net token of a track or a via. KiCad 10.0.9 saves copper without a net with an empty name;
/// it has no other form for a net that is not known, so that state gets a note at `net`. `None`
/// when the board does not have the net.
fn net_token(
    board: &dutchman_board_model::Board,
    net: &dutchman_board_model::NetRef,
    notes: &mut Vec<Note>,
    path: &str,
) -> Option<String> {
    use dutchman_board_model::NetRef;
    let name = match net {
        NetRef::Net { id } => board.nets.get(id)?.net_name.as_str(),
        NetRef::Unconnected => "",
        NetRef::Unknown => {
            unknown_net(notes, format!("{path}/net"));
            ""
        }
    };
    Some(format!(" (net {})", quoted(name)))
}

/// The objects of a list in the order of the numbers that their IDs end with: `graphic-2` before
/// `graphic-10`. Our readers number objects in the order of their file, so a board that is
/// written, read, and written again comes out the same.
fn in_order<T>(objects: &std::collections::BTreeMap<String, T>) -> Vec<(&String, &T)> {
    fn key(id: &str) -> (&str, usize, &str) {
        let stem = id.trim_end_matches(|c: char| c.is_ascii_digit());
        let number = id.get(stem.len()..).unwrap_or_default();
        (stem, number.len(), number)
    }
    let mut all: Vec<_> = objects.iter().collect();
    all.sort_by(|a, b| key(a.0).cmp(&key(b.0)));
    all
}

fn routes(
    board: &dutchman_board_model::Board,
    copper: &[(String, String)],
    (growth, marks): (&mut Growth, &mut marks::Marks),
    (output, held): (&mut String, &mut std::collections::BTreeMap<String, String>),
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    use dutchman_board_model::{LayerKind, Side, Width};
    // There is no list of nets: KiCad 10 takes each name from the objects that carry it, and
    // refuses a file with a `net` line of its own.
    let mut met = std::collections::BTreeMap::<(String, String), track_ends::TrackEnds>::new();
    let mut waiting: usize = 0;
    for (id, route) in in_order(&board.routes) {
        growth.report(notes)?;
        let field = object_path(path, "routes", id);
        let layer = board
            .layers
            .get(&route.layer)
            .filter(|l| l.kind == LayerKind::Copper);
        let name = layer.and_then(|l| match l.side {
            Side::Top => Some("F.Cu".to_string()),
            Side::Bottom => Some("B.Cu".to_string()),
            Side::Internal => copper
                .iter()
                .find(|(id, _)| *id == route.layer)
                .map(|(_, name)| name.clone()),
            _ => None,
        });
        let (Some(name), Width::Fixed { width }) = (name, &route.width) else {
            dropped(notes, &field);
            continue;
        };
        let width = line_width(*width);
        // A line or arc of a part is a shape of its footprint, not a track.
        let part = annotations::owner(board, route.owner.as_ref());
        let turned = match part.and_then(|id| board.components.get(id)) {
            Some(component) => {
                let Some(path) = annotations::in_footprint(&component.placement, &route.path)
                else {
                    dropped(notes, &field);
                    continue;
                };
                Some(path)
            }
            None => None,
        };
        let mut geometry = Vec::new();
        let mut supported = true;
        // The token also tells which net the track is on; notes about it come below.
        let key = (name.clone(), format!("{:?}", route.net));
        let met = met.entry(key).or_default();
        let mut moved = false;
        let mut ends = |a: Point, b: Point| {
            let (c, d) = met.piece(a, b);
            moved |= c != a || d != b;
            (c, d)
        };
        for c in turned.as_ref().unwrap_or(&route.path) {
            // Full circles use two exact arcs rather than a drawing circle.
            let mut c = c.clone();
            if matches!(c.curve, Curve::Circle { .. }) && c.interval.is_none() {
                c.interval = Some([0.0, 1.0]);
            }
            // A footprint's shape keeps its own ends.
            let parts = match part {
                Some(_) => curve(&c),
                None => curve_with_ends(&c, &mut ends),
            };
            match parts {
                Some(parts) => geometry.extend(parts),
                None => supported = false,
            }
        }
        if !supported {
            dropped(notes, &field);
            continue;
        }
        let Some(net) = net_token(board, &route.net, notes, &field) else {
            dropped(notes, &field);
            continue;
        };
        if moved {
            let message = "KiCad joins two tracks only where their ends are the same point, so \
                           an end less than 0.001 mm from another of its net is written there";
            let mut note = Note::new("geometry.approximated", Stage::Encode, message)
                .with_path(format!("{field}/path"));
            note.method = Some("Joined track ends".into());
            note.error_bound = Some(0.001);
            notes.push(note);
        }
        if let Some(part) = part {
            // A shape states its net only when it has one.
            let net = match route.net {
                dutchman_board_model::NetRef::Net { .. } => net.as_str(),
                _ => "",
            };
            let text = held.entry(part.clone()).or_default();
            let from = text.len();
            for shape in geometry {
                let shape = shape.replacen("(gr_", "(fp_", 1);
                let before = text.len();
                text.push_str(&format!(
                    "{shape} (stroke (width {width}) (type default)) (layer {}){net})\n",
                    quoted(&name)
                ));
                // The text of all parts waits for them, so it counts together.
                waiting = waiting.saturating_add(text.len().saturating_sub(before));
                growth.room(output.len().saturating_add(waiting))?;
                growth.report(notes)?;
            }
            if route.locked == Some(true) {
                marks::lock(text, from);
            }
        } else {
            growth.sizes.track(width);
            let from = output.len();
            for piece in geometry {
                let piece = piece
                    .replacen("gr_line", "segment", 1)
                    .replacen("gr_arc", "arc", 1);
                output.push_str(&format!(
                    "{piece} (width {width}) (layer {}){net})\n",
                    quoted(&name)
                ));
                growth.check(output, notes)?;
            }
            let kind = dutchman_board_model::ObjectKind::Route;
            marks.stamp(output, from, kind, id, route.locked == Some(true));
        }
        // Report metadata and stroke semantics separately from preserved geometry.
        let mut value = scan::route(route).map_err(|_| refuse("Cannot inspect route"))?;
        if let Some(fields) = value.as_object_mut() {
            for key in ["net", "layer", "path", "width", "locked"] {
                fields.remove(key);
            }
            if part.is_some() {
                fields.remove("owner");
            }
            for (key, value) in fields {
                if meaningful(value) {
                    dropped(notes, &format!("{field}/{key}"));
                }
            }
        }
    }
    Ok(())
}

// Vias require known copper over their physical span: one circle, or none on some layers.
fn vias(
    board: &dutchman_board_model::Board,
    (copper, joins, mask_margin): (&[(String, String)], &unused_layers::Joins, f64),
    (growth, marks): (&mut Growth, &mut marks::Marks),
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    use dutchman_board_model::{
        DrillProfile, DrillSpan, LayerKind, LayerShape, Plating, Shape, Side, ViaType,
    };
    let mut unlike = Vec::new();
    let mut drawn = Vec::new();
    for (id, via) in in_order(&board.vias) {
        growth.report(notes)?;
        let field = object_path(path, "vias", id);
        let geometry = (|| {
            let span = via.span.as_ref()?;
            let start = copper.iter().position(|(id, _)| *id == span.start)?;
            let end = copper.iter().position(|(id, _)| *id == span.end)?;
            if start >= end {
                return None;
            }
            let full = start == 0 && end + 1 == copper.len();
            let token = match via.via_type {
                ViaType::Through if full => "",
                ViaType::Blind if !full && (start == 0 || end + 1 == copper.len()) => "blind ",
                ViaType::Buried if start > 0 && end + 1 < copper.len() => "buried ",
                ViaType::Micro => "micro ",
                _ => return None,
            };
            let (_, from) = copper.get(start)?;
            let (_, to) = copper.get(end)?;
            // An inner layer that is not in the stack is no part of the via.
            let outside = |id: &String| {
                let layer = board.layers.get(id);
                layer.is_some_and(|l| l.kind == LayerKind::Copper && l.side == Side::Internal)
                    && !copper.iter().any(|(listed, _)| listed == id)
            };
            let described = via.padstack.layers.keys().filter(|id| !outside(id));
            if described.count() != end - start + 1 {
                return None;
            }
            let mut size = None;
            let mut places = Vec::new();
            let mut sizes = Vec::new();
            for (layer, name) in copper.iter().skip(start).take(end - start + 1) {
                let shape = via.padstack.layers.get(layer)?;
                places.push(unused_layers::Place {
                    id: layer,
                    name,
                    ring: *shape != LayerShape::NoCopper,
                });
                let LayerShape::Shape {
                    shape: Shape::Circle { diameter },
                    offset,
                    ..
                } = shape
                else {
                    if *shape == LayerShape::NoCopper {
                        sizes.push(None);
                        continue;
                    }
                    return None;
                };
                if *offset != Point::default() {
                    return None;
                }
                sizes.push(Some(*diameter));
                size = size.or(Some(*diameter));
            }
            let [drill] = via.drills.as_slice() else {
                return None;
            };
            let DrillProfile::Round { diameter } = &drill.profile else {
                return None;
            };
            if drill.plating != Plating::Plated
                || drill.offset != Point::default()
                || !match &drill.span {
                    DrillSpan::Through => full,
                    DrillSpan::Layers { start, end } => *start == span.start && *end == span.end,
                    _ => false,
                }
            {
                return None;
            }
            Some((
                size,
                *diameter,
                token,
                (start, from),
                (end, to),
                (places, sizes),
            ))
        })();
        let Some((size, drill, token, (first, start), (last, end), (places, sizes))) = geometry
        else {
            dropped(notes, &field);
            continue;
        };
        let Some(net) = net_token(board, &via.net, notes, &field) else {
            dropped(notes, &field);
            continue;
        };
        let rings = format!("{field}/padstack/layers");
        // KiCad asks for a size even when no layer has a ring.
        let size = size.unwrap_or_else(|| {
            notes.push(
                Note::new(
                    "target.intent_flattened",
                    Stage::Encode,
                    "This via has no copper ring on any layer, so KiCad shows it only as wide \
                     as its hole",
                )
                .with_path(&rings),
            );
            drill
        });
        // Rings of more than one size are written layer by layer, a layer without a ring as
        // wide as the hole, as KiCad saves a `padstack` in the mode `custom`.
        let least = sizes.iter().flatten().copied().fold(size, f64::min);
        let by_layer = sizes.iter().flatten().any(|own| *own != size);
        let (at_front, unused) = if by_layer {
            let ring = |layer: usize| {
                let own = layer.checked_sub(first).and_then(|i| sizes.get(i));
                own.map_or(size, |own| own.unwrap_or(drill))
            };
            let entries: String = copper
                .iter()
                .enumerate()
                .filter(|(_, (_, name))| name.as_str() != "F.Cu")
                .map(|(i, (_, name))| format!(" (layer {} (size {}))", quoted(name), ring(i)))
                .collect();
            if sizes.iter().any(Option::is_none) && via.via_type != ViaType::Micro {
                growth.sizes.narrow_via(sizes::steps(drill));
            }
            (ring(0), format!(" (padstack (mode custom){entries})"))
        } else {
            let tokens = unused_layers::tokens(
                &places,
                joins,
                Some(&via.net),
                (&mut growth.held, &mut *notes),
                &rings,
            );
            (size, tokens)
        };
        growth.sizes.via(&sizes::WrittenVia {
            at: via.position,
            diameter: least,
            drill,
            from: first,
            to: last,
            micro: via.via_type == ViaType::Micro,
        });
        // Whether the span ends on the faces of the board, and with a ring there.
        let face = |reached: bool, place: Option<&unused_layers::Place>| mask_settings::Face {
            reached,
            ring: place.is_some_and(|p| p.ring),
        };
        let faces = [
            face(first == 0, places.first()),
            face(last + 1 == copper.len(), places.last()),
        ];
        let written = (faces, size);
        let (tenting, own) = mask_settings::via_tenting(
            board,
            via,
            written,
            mask_margin,
            &mut unlike,
            notes,
            &field,
        );
        let protection = via_protection::tokens(via);
        let from = output.len();
        output.push_str(&format!(
            "(via {token}(at {}) (size {at_front}) (drill {drill}) (layers \"{start}\" \"{end}\"){unused}{tenting}{protection}{net})\n",
            point(via.position)
        ));
        let kind = dutchman_board_model::ObjectKind::Via;
        marks.stamp(output, from, kind, id, via.locked == Some(true));
        for (layer, radius) in ["F.Mask", "B.Mask"].into_iter().zip(own.radius) {
            let Some(radius) = radius.filter(|r| *r > 0.0) else {
                continue;
            };
            let edge = Point {
                x: pad_shapes::num(via.position.x + radius),
                ..via.position
            };
            output.push_str(&format!(
                "(gr_circle (center {}) (end {}) (stroke (width 0) (type solid)) (fill yes) (layer \"{layer}\"))\n",
                point(via.position),
                point(edge)
            ));
        }
        drawn.extend(own.paths);
        growth.check(output, notes)?;
        // What else the via says, field by field.
        losses::via(via, &field, notes)?;
    }
    mask_settings::unlike_margins(unlike, mask_margin, notes);
    mask_settings::drawn_openings(drawn, notes);
    growth.report(notes)?;
    Ok(())
}

/// The note of a footprint whose name KiCad takes apart.
const LIBRARY_NAME: &str = "This footprint has a colon in its name. The new file holds the whole \
    name, but KiCad reads what is before the colon as the name of a library, so only the rest is \
    the name of the footprint there. Rename it there if you need the whole name";

/// Whether KiCad reads the start of a footprint's name as the name of a library. Our own KiCad
/// boards, such as `k10-one-resistor`, name each footprint by its library, a colon, and its name.
fn reads_as_library(name: Option<&str>) -> bool {
    name.is_some_and(|name| name.contains(':'))
}

// Footprint definitions are instantiated once for each component occurrence.
fn footprints(
    // `held` has the copper lines and shapes that each part holds in its footprint.
    (document, board, held): (
        &Document,
        &dutchman_board_model::Board,
        [std::collections::BTreeMap<String, String>; 2],
    ),
    layers: &pad_shapes::Layers,
    growth: &mut Growth,
    (annotations, variants, models, marks, kept): (
        &mut annotations::Writer,
        &fit::Variants,
        &mut models::Models,
        &mut marks::Marks,
        &kept::Kept,
    ),
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    use dutchman_board_model::Side;
    let budget = growth.budget;
    let mut meter = WorkMeter::new(budget);
    // The component classes of each part, by its ID.
    let mut classes = std::collections::BTreeMap::<&str, std::collections::BTreeSet<&str>>::new();
    for group in board.groups.values() {
        if let Some(name) = group.component_class() {
            meter.spend(group.members.len() as u64)?;
            for member in &group.members {
                classes.entry(member.id.as_str()).or_default().insert(name);
            }
        }
    }
    // The footprints whose name has a note already: more than one part may use one.
    let mut linked = std::collections::BTreeSet::<&str>::new();
    for (id, component) in in_order(&board.components) {
        growth.report(notes)?;
        let field = object_path(path, "components", id);
        let placement = &component.placement;
        let layer = match placement.side {
            Side::Top => "F.Cu",
            Side::Bottom => "B.Cu",
            _ => {
                dropped(notes, &field);
                continue;
            }
        };
        let Some(footprint) = board.footprints.get(&component.footprint) else {
            continue;
        };
        // A name that follows its own library is read whole.
        if !footprint.attributes.contains_key(LIBRARY_ATTRIBUTE)
            && reads_as_library(footprint.name.as_deref())
            && linked.insert(&component.footprint)
        {
            let name = object_path(path, "footprints", &component.footprint) + "/name";
            notes.push(
                Note::new("target.intent_flattened", Stage::Encode, LIBRARY_NAME).with_path(name),
            );
        }
        let from = output.len();
        let name = footprint.name.as_ref().unwrap_or(&component.footprint);
        let lib_id = match footprint.attributes.get(LIBRARY_ATTRIBUTE) {
            Some(library) => format!("{library}:{name}"),
            None => name.clone(),
        };
        output.push_str(&format!(
            "(footprint {} (layer {}) (at {} {})\n",
            quoted(&lib_id),
            quoted(layer),
            point(placement.position),
            placement.rotation
        ));
        annotations.fields(id, component, footprint, output, notes)?;
        // KiCad 10.0.9 saves a part's classes like this, sorted and each once.
        if let Some(names) = classes.get(id.as_str()) {
            output.push_str("(component_classes");
            for name in names {
                output.push_str(&format!(" (class {})", quoted(name)));
            }
            output.push_str(")\n");
        }
        fit::part(component, footprint, growth, output, notes, &field)?;
        marks::net_ties(
            &footprint.net_tie_pad_groups,
            output,
            notes,
            &object_path(path, "footprints", &component.footprint),
        );
        pad_shapes::write_pads(
            layers,
            component,
            &footprint.pads,
            (&mut *growth, &mut meter),
            output,
            notes,
            (path, id),
        )?;
        annotations.footprint(id, footprint, placement, output, notes)?;
        kept.write(Some(id), annotations, growth, output, notes)?;
        for shapes in &held {
            if let Some(text) = shapes.get(id) {
                output.push_str(text);
            }
        }
        variants.footprint(id, component, budget, output)?;
        models.part(document, component, growth, output, notes, &field)?;
        output.push_str(")\n");
        let kind = dutchman_board_model::ObjectKind::Component;
        marks.stamp(output, from, kind, id, component.locked == Some(true));
        growth.check(output, notes)?;
    }
    Ok(())
}

/// Validates and stages one board. Strict mode refuses any inherited or additional loss.
/// No project file ([`encode_project`] returns it), resource loading, or destination I/O is performed.
///
/// The board alone has no 3D models: when its parts have some, one note counts them. Use
/// [`encode_with_models`] to get the model files too.
pub fn encode(document: &Document, budget: &Budget, strict: bool) -> Result<Encoded, Refusal> {
    write_board(document, budget, strict, false).map(|(encoded, _, _)| encoded)
}

/// The settings that a document calls applied to each object and its KiCad board keeps as its own.
/// What the document says is read once, at the first note that asks, however many notes there are.
pub struct SharedSettings<'a> {
    document: &'a Document,
    /// Whether every board keeps the mask expansion and the paste margin of its rule.
    rules: OnceCell<(bool, bool)>,
    /// How many dimensions are written, and how many of them point at their text.
    dimensions: OnceCell<(usize, usize)>,
    /// The messages that the title block, the variants, the pictures, the tables, and the barcodes
    /// of the board answer.
    kept: OnceCell<BTreeSet<String>>,
}

impl<'a> SharedSettings<'a> {
    pub fn new(document: &'a Document) -> SharedSettings<'a> {
        SharedSettings {
            document,
            rules: OnceCell::new(),
            dimensions: OnceCell::new(),
            kept: OnceCell::new(),
        }
    }

    /// Whether the KiCad board keeps the setting that this note of the document calls applied or
    /// flattened. A caller leaves such a note out of the report of that board.
    pub fn keeps(&self, note: &Note) -> bool {
        let rules = || {
            *self
                .rules
                .get_or_init(|| pad_shapes::board_rules(self.document))
        };
        let drawn = || {
            *self
                .dimensions
                .get_or_init(|| dimensions::counts(self.document))
        };
        pad_shapes::keeps_the_rule(note, rules)
            || dimensions::keeps_the_link(note, drawn)
            || self
                .kept
                .get_or_init(|| kept::answers(self.document))
                .contains(&note.message)
    }
}

/// [`SharedSettings::keeps`] for one note.
pub fn keeps_shared_setting(document: &Document, note: &Note) -> bool {
    SharedSettings::new(document).keeps(note)
}

/// The board of [`encode`] with its parts' 3D models, and the STEP files it links. The caller
/// writes each file at its path, which starts at the folder of the board.
pub fn encode_with_models(
    document: &Document,
    budget: &Budget,
    strict: bool,
) -> Result<(Encoded, Vec<ModelFile>), Refusal> {
    write_board(document, budget, strict, true).map(|(encoded, _, files)| (encoded, files))
}

/// The name a net has in the file: a NUL would end it.
fn without_nul(name: &str) -> String {
    name.replace('\0', "\u{fffd}")
}

/// The document with the NULs already replaced in each net name that would then be the name of
/// another net, so that [`name_nets`] tells the two apart. The other names are replaced with
/// the rest of the file.
fn nets_apart(document: &Document) -> Cow<'_, Document> {
    let mut apart = Cow::Borrowed(document);
    for (id, board) in &document.boards {
        let mut names: BTreeMap<String, usize> = BTreeMap::new();
        for net in board.nets.values() {
            let count = names.entry(without_nul(&net.net_name)).or_default();
            *count = count.saturating_add(1);
        }
        for (net_id, net) in &board.nets {
            let written = without_nul(&net.net_name);
            if written == net.net_name || names.get(&written).is_none_or(|&count| count < 2) {
                continue;
            }
            let own = apart.to_mut().boards.get_mut(id);
            if let Some(own) = own.and_then(|board| board.nets.get_mut(net_id)) {
                own.net_name = written;
            }
        }
    }
    apart
}

/// The paths of the net and layer names that hold a NUL.
fn paths_of_nul_names(document: &Document) -> Vec<String> {
    let mut paths = Vec::new();
    for (id, board) in &document.boards {
        let id = path_step(id);
        for (net_id, net) in &board.nets {
            if net.net_name.contains('\0') {
                let net_id = path_step(net_id);
                paths.push(format!("/boards/{id}/nets/{net_id}/net_name"));
            }
        }
        for (layer_id, layer) in &board.layers {
            if layer
                .name
                .as_deref()
                .is_some_and(|name| name.contains('\0'))
            {
                let layer_id = path_step(layer_id);
                paths.push(format!("/boards/{id}/layers/{layer_id}/name"));
            }
        }
    }
    paths
}

/// The board, the smallest objects in it, and with `with_models` the model files it links.
fn write_board(
    document: &Document,
    budget: &Budget,
    strict: bool,
    with_models: bool,
) -> Result<(Encoded, sizes::Sizes, Vec<ModelFile>), Refusal> {
    let checked = check(document, budget)?;
    if !checked.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "check.invalid",
            "Invalid neutral document",
        ));
    }
    if document.boards.len() != 1 {
        return Err(refuse("Select exactly one board"));
    }
    check_paths(document, budget)?;
    limits::kept(document, budget)?;
    // KiCad knows a net by its name only, so every net that is written needs one of its own.
    let nul_names = paths_of_nul_names(document);
    let apart = nets_apart(document);
    let (named, renamed) = name_nets(&apart);
    let (named, unruled) = copper_areas::without_lost_rules(named, budget)?;
    let document: &Document = &named;
    let (id, board) = document
        .boards
        .iter()
        .next()
        .ok_or_else(|| refuse("Missing board"))?;
    let mut notes: Vec<Note> = renamed.into_iter().collect();
    let mut growth = Growth {
        budget,
        notes: NoteMeter::default(),
        sizes: sizes::Sizes::default(),
        held: Vec::new(),
    };
    // Report every excluded field, including metadata; no native opaque data is replayed.
    scan::document(document, &mut notes);
    losses::document(document, &mut growth, &mut notes)?;
    let at = board_path(id);
    let copper = copper_names(board);
    for (key, value) in scan::unwritten(board) {
        let value = value.map_err(|_| refuse("Cannot inspect board"))?;
        if !meaningful(&value) {
            continue;
        }
        let path = format!("{at}/{key}");
        dropped(&mut notes, &path);
        // Whole objects left out are named one by one.
        match &value {
            Value::Object(objects) if NOT_WRITTEN.contains(&key) => {
                for object in objects.keys() {
                    dropped(&mut notes, &object_path(&at, key, object));
                    growth.report(&notes)?;
                }
            }
            Value::Array(objects) if NOT_WRITTEN.contains(&key) => {
                for i in 0..objects.len() {
                    dropped(&mut notes, &format!("{path}/{i}"));
                    growth.report(&notes)?;
                }
            }
            _ => {}
        }
    }
    outside_stack(board, &copper, &at, &mut notes);
    growth.report(&notes)?;
    let stack_output = stack(
        board,
        &copper,
        &mut growth,
        &mut notes,
        &format!("{at}/stackup"),
    )?;
    let stack_written = stack_output.contains("(setup (stackup\n");
    let mut finish = None;
    if stack_written {
        let path = format!("{at}/stackup");
        finish = losses::finish_and_heights(board, &copper, &path, &mut notes);
    } else {
        losses::no_stack(board, &copper, &at, &mut notes);
    }
    growth.report(&notes)?;
    let mut output = String::from("(kicad_pcb (version 20260206) (generator \"neutral\")\n");
    if !stack_output.contains("(layers") {
        let shown = shown_names(board, &copper);
        let front = shown.get("F.Cu").map_or("", String::as_str);
        let back = shown.get("B.Cu").map_or("", String::as_str);
        output.push_str(&format!(
            "(layers (0 \"F.Cu\" signal{front}) (2 \"B.Cu\" signal{back}) {}(25 \"Edge.Cuts\" user))\n",
            pad_shapes::mask_table(board)
        ));
    }
    output.push_str(&stack_output);
    let kept = kept::Kept::read(document, board, &mut notes);
    growth.report(&notes)?;
    let variants = fit::Variants::write(
        board,
        &kept.variants,
        &mut growth,
        &mut output,
        &mut notes,
        &at,
    )?;
    let layers = pad_shapes::Layers::new(board, &copper, budget)?;
    let mut marks = marks::Marks::new(board, budget)?;
    let mut lines = std::collections::BTreeMap::new();
    routes(
        board,
        &copper,
        (&mut growth, &mut marks),
        (&mut output, &mut lines),
        &mut notes,
        &at,
    )?;
    let mut annotations =
        annotations::Writer::new((board, kept.layers()), &copper, budget, at.clone());
    let mut models = models::Models::new(with_models);
    let areas = copper_areas::footprint_shapes(board, &copper, budget, &mut notes, &at)?;
    footprints(
        (document, board, [lines, areas]),
        &layers,
        &mut growth,
        (&mut annotations, &variants, &mut models, &mut marks, &kept),
        &mut output,
        &mut notes,
        &at,
    )?;
    pad_shapes::write_board_drills(&layers, &mut growth, &mut output, &mut notes, &at)?;
    vias(
        board,
        (copper.as_slice(), layers.joins(), layers.mask_margin()),
        (&mut growth, &mut marks),
        &mut output,
        &mut notes,
        &at,
    )?;
    let shapes = copper_areas::write(
        board,
        &copper,
        budget,
        (&mut output, &mut marks),
        &mut notes,
        &at,
        (layers.kept_angles(), &unruled),
    )?;
    let written = dimensions::dimensions(document, board);
    annotations.board(
        (&written, &kept.tables),
        &mut marks,
        &mut output,
        &mut notes,
    )?;
    kept.write(None, &annotations, &mut growth, &mut output, &mut notes)?;
    models.use_files(&kept.files);
    annotations.list_layers(&mut output);
    if stack_written {
        colors::list_layers(board, &mut output);
    }
    annotations::complete_stack(&mut output, &mut notes, &at);
    colors::write_materials(board, &mut output, &mut notes, &at);
    colors::write(board, &mut output, &mut notes, &at);
    // All copper is written, so we know what needs the named rings.
    let mut meter = WorkMeter::new(budget);
    let settled = distances::settle(&mut output, &growth.held, &mut notes, &mut meter)?;
    if let Some(size) = settled.narrow_via {
        growth.sizes.narrow_via(size);
    }
    distances::note_lone_copper(&output, board, &shapes, budget, &mut notes, &at);
    growth.check(&output, &notes)?;
    if let Some(finish) = finish {
        losses::write_finish(&mut output, &finish);
    }
    losses::write_marks(board, &mut output, &mut notes, &at);
    mask_settings::write_board_margin(&mut output, layers.mask_margin(), layers.paste_rule());
    if let Some(title) = kept::title_block(document, board) {
        // Where our boards have it: before the layer table.
        if let Some(at) = output.find("(layers ") {
            output.insert_str(at, &title);
        }
    }
    losses::board(
        board,
        &copper,
        &annotations,
        stack_written,
        &output,
        &mut growth,
        &mut notes,
        &at,
    )?;
    let common_width = outline_width(board);
    let own_widths = outline_widths(board, common_width);
    if !board.boundary.is_empty() {
        let path = board_path(id);
        notes.extend(outline_without_width(board, &path, common_width));
    }
    let mut outline_meter = WorkMeter::new(budget);
    for (i, region) in board.boundary.iter().enumerate() {
        let contours: Vec<_> = std::iter::once(&region.outer)
            .chain(region.holes.iter())
            .collect();
        // Each piece with its line width.
        let mut geometry: Vec<(String, f64)> = Vec::new();
        // The lists are those of the first region, one for each of its contours.
        let listed = i == 0 && !own_widths.is_empty();
        let mut unmatched = i > 0 && !own_widths.is_empty();
        let mut supported = region.fill_rule.is_none();
        let cut = copper_areas::cut(region, &mut outline_meter)?;
        // The places of the contours that are written as they are.
        let kept: Vec<usize> = match &cut {
            Some(cut) => cut
                .loops
                .iter()
                .filter_map(|ring| match ring {
                    MergedRing::Input(place) => Some(*place),
                    MergedRing::Traced(_) => None,
                })
                .collect(),
            None => (0..contours.len()).collect(),
        };
        for (place, contour) in kept.iter().filter_map(|k| Some((*k, *contours.get(*k)?))) {
            let mut widths = own_widths
                .get(place)
                .filter(|widths| listed && widths.len() == contour.len())
                .cloned()
                .unwrap_or_default();
            unmatched |= listed && widths.is_empty() && !contour.is_empty();
            let (contour, joined) = join_short_lines(contour, &mut widths);
            if joined > 0 {
                let message = format!(
                    "{joined} outline segment(s) shorter than {WELD} mm are left out and the line \
                     beside each is moved to close the gap; KiCad calls such an outline malformed"
                );
                let path = format!("{at}/boundary/{i}");
                notes.push(
                    Note::new("target.intent_flattened", Stage::Encode, message).with_path(path),
                );
            }
            for (at, c) in contour.iter().enumerate() {
                let width = widths.get(at).copied().unwrap_or(common_width);
                let mut c = c.clone();
                // KiCad 10.0.9 reports copper that is near a circle on the edge layer, and inside it,
                // as touching it. So a round board gets two half circles. A cut-out stays a circle.
                if place == 0 && matches!(c.curve, Curve::Circle { .. }) && c.interval.is_none() {
                    c.interval = Some([0.0, 1.0]);
                }
                // A reversed piece is written the way the outline goes. A reader that follows
                // the first line of the file then gets the same outline, and writes it the same.
                let parts = if c.reversed {
                    curve_with_ends(&c, &mut |a, b| (b, a)).map(|mut parts| {
                        parts.reverse();
                        parts
                    })
                } else {
                    curve(&c)
                };
                match parts {
                    Some(parts) => geometry.extend(parts.into_iter().map(|part| (part, width))),
                    None => supported = false,
                }
            }
        }
        if let Some(cut) = &cut {
            for ring in &cut.loops {
                if let MergedRing::Traced(corners) = ring {
                    let corners = welded(corners);
                    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                        let (a, b) = (point(*a), point(*b));
                        unmatched |= !own_widths.is_empty();
                        let line = format!("(gr_line (start {a}) (end {b})");
                        geometry.push((line, common_width));
                    }
                }
            }
            supported &= !cut.loops.is_empty();
            if supported {
                let path = format!("{at}/boundary/{i}/holes");
                cut_notes(&mut notes, &path, cut.deviation);
            }
        }
        if supported {
            if unmatched {
                let message = "The own line widths of some outline pieces were omitted; they are \
                               drawn at the outline's one width";
                let path = format!("{at}/boundary/{i}");
                notes.push(
                    Note::new("target.feature_dropped", Stage::Encode, message).with_path(path),
                );
            }
            for (part, width) in geometry {
                let width = line_width(width);
                output.push_str(&part);
                output.push_str(&format!(
                    " (stroke (width {width}) (type default)) (layer \"Edge.Cuts\"))\n"
                ));
            }
        } else {
            dropped(&mut notes, &format!("{at}/boundary/{i}"));
        }
        growth.check(&output, &notes)?;
    }
    let files = models.finish(document, &mut growth, &output, &mut notes)?;
    marks.groups(board, &mut growth, &mut output, &mut notes, &at)?;
    pad_shapes::count_inherited(&mut notes);
    // KiCad 10.0.9 ends a net name at a NUL, which can join two nets.
    if output.contains('\0') {
        output = output.replace('\0', "\u{fffd}");
        let note = Note::new(
            "target.intent_flattened",
            Stage::Encode,
            "KiCad 10.0.9 cuts a name off at a NUL character, so each one in a name or a text is \
             written as the replacement character U+FFFD",
        );
        notes.push(losses::with_nul(board, &at, nul_names)?.note(note));
    }
    if strict
        && (notes
            .iter()
            .chain(document.notes.iter())
            .any(|n| n.severity != dutchman_board_core::Severity::Info))
    {
        return Err(refuse("Strict mode refuses encode or inherited losses"));
    }
    output.push_str(")\n");
    growth.check(&output, &notes)?;
    let encoded = Encoded {
        bytes: numbers::settle(&output, budget)?.into_bytes(),
        notes: dutchman_board_core::gather(notes),
    };
    Ok((encoded, growth.sizes, files))
}
