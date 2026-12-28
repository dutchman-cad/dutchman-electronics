//! Fills the board model from a parsed `.kicad_pcb`.
//!
//! Everything here follows KiCad's published file-format documentation (see README.md for the
//! pages) and our own test boards. Lengths in the file are millimeters with Y pointing down; the
//! model has Y pointing up, so every Y changes sign here and nowhere else.
//!
//! Pad drills follow the documentation's "Pad Drill Definition"
//! (https://dev-docs.kicad.org/en/file-formats/sexpr-intro/#_pad_drill_definition):
//! `(drill [oval] DIAMETER [WIDTH] [(offset X Y)])`. An oval drill is a slot, its DIAMETER along
//! the pad's x axis and its WIDTH along its y axis; a drill offset leaves the hole at the pad's
//! position and moves the copper. Both are checked against KiCad on `k10-oval-drills`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use board_model::{
    Board, Contour, CopperItem, Dimension, EmbeddedFont, EmbeddedModel, Graphic, Hole,
    HorizontalAnchor, Layer, LayerKind, LineStyle, MarkedItem, MaskOpening, ModelRef, ModelSource,
    NetClass, Note, PadPaste, PadShape, PadZone, PartClass, PartFields, Placement, Point, Pour,
    PourFill, PourSettings, ReadOutcome, Segment, Severity, Side, StackPosition, Text, TextAnchor,
    TextFont, Variant, VariantValue, VerticalAnchor, ZoneSettings, KICAD_LINE_PITCH,
};

use board_model::kept::{KeptNotes, VariantPart};

use crate::copies::Copies;
use crate::geom::{arc_through, circle_segment, place, pts_contour, split_fill, FillPiece, Frame};
use crate::kept::{Keeper, Kind};
use crate::marks::{Collector, Lengths};
use crate::outline;
use crate::padshape;
use crate::sexpr::Node;
use crate::text_vars::{Fields, Resolver, Scope, Variables};
use crate::zones;

pub(crate) mod layer_list;

/// The notes for hidden 3D models: links, which a target that keeps links writes all the same,
/// and the others.
const HIDDEN_LINK: &str = "hidden 3D model(s) were omitted, as KiCad hides them";
const HIDDEN_HELD: &str =
    "hidden 3D model(s) that the board holds, or that belong to no part, were omitted, as KiCad \
     hides them";
/// The name the model gives the one layer that through-hole pads sit on.
const ALL_COPPER: &str = "*.Cu";

/// The most component classes read from one board, the most parts they hold together, and the
/// longest name.
const MAX_PART_CLASSES: usize = 10_000;
const MAX_CLASS_MEMBERS: usize = 200_000;
const MAX_CLASS_NAME_BYTES: usize = 1_024;

/// The most different details that one note lists.
const MAX_DETAILS: usize = 1_000;
/// The most notes about zones without copper, each for one net and its layers, and the most layers
/// one of them names (KiCad has 32 copper layers).
const MAX_UNFILLED: usize = 1_000;
const MAX_UNFILLED_LAYERS: usize = 32;

/// What the reader counted and could not use, turned into notes at the end.
#[derive(Default)]
pub(crate) struct Tally {
    counts: BTreeMap<(u8, String), usize>,
    /// The details of a note, and how many came after [`MAX_DETAILS`] of them.
    details: BTreeMap<String, (BTreeSet<String>, usize)>,
}

/// The most things one note names one by one.
const MAX_NAMED: usize = 20;

/// The start of a name from the file, for a note.
fn short(name: &str) -> String {
    let mut out: String = name.chars().take(40).collect();
    if out.len() < name.len() {
        out.push_str("...");
    }
    out
}

impl Tally {
    pub(crate) fn add(&mut self, severity: Severity, what: impl Into<String>) {
        self.add_many(severity, what, 1);
    }

    fn add_many(&mut self, severity: Severity, what: impl Into<String>, count: usize) {
        let rank = match severity {
            Severity::Dropped => 0,
            Severity::Warning => 1,
            Severity::Info => 2,
        };
        let n = self.counts.entry((rank, what.into())).or_default();
        *n = n.saturating_add(count);
    }

    pub(crate) fn field(&mut self, category: &str, detail: String) {
        self.add(Severity::Info, category);
        let (listed, more) = self.details.entry(category.into()).or_default();
        if listed.len() < MAX_DETAILS {
            listed.insert(detail);
        } else if !listed.contains(&detail) {
            *more = more.saturating_add(1);
        }
    }

    /// Counts one of `category` and names it in the note. The note names the first few, and says
    /// when there are more.
    fn named(&mut self, severity: Severity, category: &str, name: String) {
        self.add(severity, category);
        let (names, _) = self.details.entry(category.into()).or_default();
        if names.len() < MAX_NAMED {
            names.insert(name);
        } else if !names.contains(&name) {
            names.insert("still more".into());
        }
    }

    /// The messages of the notes that the kept things in `kept` answer whole: as many as the note
    /// counts.
    fn answered(&self, kept: Option<&BTreeMap<String, usize>>) -> BTreeSet<String> {
        self.counts
            .iter()
            .filter(|((_, what), count)| {
                kept.and_then(|k| k.get(what)) == Some(*count) && !self.details.contains_key(what)
            })
            .map(|((_, what), count)| format!("{count} {what}"))
            .collect()
    }

    fn into_notes(self) -> Vec<Note> {
        let details = self.details;
        self.counts
            .into_iter()
            .map(|((rank, what), n)| Note {
                severity: match rank {
                    0 => Severity::Dropped,
                    1 => Severity::Warning,
                    _ => Severity::Info,
                },
                message: if what.starts_with("the stack-up adds up to") {
                    what
                } else {
                    format!(
                        "{n} {what}{}",
                        details
                            .get(&what)
                            .map(|(listed, more)| {
                                let listed: Vec<&str> = listed.iter().map(String::as_str).collect();
                                let more = match more {
                                    0 => String::new(),
                                    more => format!("; and {more} more, omitted from this list"),
                                };
                                format!(": {}{more}", listed.join("; "))
                            })
                            .unwrap_or_default()
                    )
                },
            })
            .collect()
    }
}

/// Count editor and electrical data separately from the geometry it accompanies.
fn audit_metadata(node: &Node, tally: &mut Tally) {
    // A copper zone's lock is read with the zone.
    let zone = node.head() == Some("zone") && node.child("keepout").is_none();
    // A locked sheet thickness of the stack is read with the stack.
    let sheet = node.head() == Some("thickness");
    if !zone && !sheet && crate::marks::locked(node) {
        tally.add(
            Severity::Info,
            "locked flag(s) (editor state is not retained)",
        );
    }
    if node.head() == Some("net_tie_pad_groups") {
        for _ in node.args() {
            tally.add(
                Severity::Info,
                "net-tie pad group(s) (electrical grouping is not retained)",
            );
        }
    }
    // Per-via protection is read; the board's own defaults are not.
    if node.head() == Some("setup") {
        for item in node.args() {
            let yes = |n: &Node| n.str_at(0) == Some("yes");
            let on = yes(item)
                || ["front", "back"]
                    .iter()
                    .any(|s| item.child(s).is_some_and(yes));
            if let (Some(h @ ("filling" | "capping" | "covering" | "plugging")), true) =
                (item.head(), on)
            {
                tally.field(
                    "board default(s) that turn on via protection (only each via's own settings are read)",
                    h.to_string(),
                );
            }
        }
        if node
            .child("allow_soldermask_bridges_in_footprints")
            .is_some_and(|n| n.str_at(0) == Some("yes"))
        {
            tally.add(
                Severity::Info,
                "board setting(s) that allow solder mask bridges inside footprints (not modeled)",
            );
        }
    }
    // Where the zone settings of pads, footprints, and zones are, which are read.
    let head = node.head();
    for item in node.args() {
        match item.head() {
            Some("clearance" | "zone_connect")
                if matches!(head, Some("pad" | "footprint" | "module" | "connect_pads")) => {}
            Some("thermal_bridge_angle" | "thermal_gap")
                if matches!(head, Some("pad" | "fill")) => {}
            Some("solder_paste_margin_ratio")
                if matches!(head, Some("pad" | "footprint" | "module")) => {}
            Some(
                "thermal_bridge_angle"
                | "pinfunction"
                | "pintype"
                | "die_length"
                | "solder_paste_margin_ratio"
                | "clearance"
                | "zone_connect"
                | "thermal_width"
                | "thermal_gap"
                | "teardrops",
            ) => tally.add(
                Severity::Info,
                format!(
                    "{} field(s) (source metadata is not retained)",
                    item.head().unwrap_or_default()
                ),
            ),
            Some("remove_unused_layers")
                if item.args().is_empty() || item.str_at(0) == Some("yes") =>
            {
                tally.add(
                    Severity::Dropped,
                    "via(s) and pad(s) that remove unused copper rings: the removal is omitted, so each is read with a ring on every layer it joins",
                )
            }
            Some("duplicate_pad_numbers_are_jumpers")
                if matches!(node.head(), Some("footprint" | "module"))
                    && item.str_at(0) != Some("no") =>
            {
                // "no" is what a footprint without the setting has, so nothing is lost.
                tally.add(
                    Severity::Info,
                    format!(
                        "{} footprint setting(s) (source metadata is not retained)",
                        item.head().unwrap_or_default()
                    ),
                )
            }
            _ => {}
        }
        if item.head().is_some() {
            audit_metadata(item, tally);
        }
    }
}

/// Whether KiCad's name of a layer is one of notes for people: assembly drawings, courtyards,
/// glue, comments, drawings, eco, margin, and the designer's own layers.
fn annotation_layer(name: &str) -> bool {
    matches!(
        name,
        "F.Fab"
            | "B.Fab"
            | "F.CrtYd"
            | "B.CrtYd"
            | "Cmts.User"
            | "Dwgs.User"
            | "Eco1.User"
            | "Eco2.User"
            | "Margin"
            | "F.Adhes"
            | "B.Adhes"
    ) || name
        .strip_prefix("User.")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Which face and kind a canonical layer name has.
fn classify(name: &str) -> (LayerKind, Option<Side>) {
    let side = if name.starts_with("F.") {
        Some(Side::Top)
    } else if name.starts_with("B.") {
        Some(Side::Bottom)
    } else {
        None
    };
    let kind = if name.ends_with(".Cu") {
        LayerKind::Copper
    } else if name.ends_with(".SilkS") {
        LayerKind::Silkscreen
    } else if name.ends_with(".Mask") {
        LayerKind::SolderMask
    } else if name.ends_with(".Paste") {
        LayerKind::Paste
    } else if name == "Edge.Cuts" {
        LayerKind::Outline
    } else {
        LayerKind::Other
    };
    (kind, side)
}

/// Where a layer sits in the stack, top face first.
fn stack_rank(name: &str, file_order: usize) -> usize {
    match name {
        "F.SilkS" => 0,
        "F.Paste" => 1,
        "F.Mask" => 2,
        "F.Cu" => 3,
        "B.Cu" => 100,
        "B.Mask" => 101,
        "B.Paste" => 102,
        "B.SilkS" => 103,
        _ => match name
            .strip_prefix("In")
            .and_then(|r| r.strip_suffix(".Cu"))
            .and_then(|n| n.parse::<usize>().ok())
        {
            Some(n) => 10 + n.min(80),
            None => 200 + file_order,
        },
    }
}

const DRAWN_SOLID: &str = "drawing item(s) with a dashed or dotted stroke were drawn solid";

/// The pattern a stroke's `type` names, as KiCad's published format lists them. `None` for any
/// other word.
fn line_style(word: &str) -> Option<LineStyle> {
    match word {
        "dash" => Some(LineStyle::Dashed),
        "dot" => Some(LineStyle::Dotted),
        "dash_dot" => Some(LineStyle::DashDot),
        "dash_dot_dot" => Some(LineStyle::DashDotDot),
        _ => None,
    }
}

/// Notes the board's `generated` items, which the published format does not describe. In openly
/// licensed boards we measured, one of type `tuning_pattern` names segments and arcs of the board
/// as its `members`. Those are read as ordinary tracks, and the note says the copper is kept only
/// when every member of the item at hand is a track of its board.
fn generated_notes(root: &Node, generated: &[&Node], tally: &mut Tally) {
    if generated.is_empty() {
        return;
    }
    let tracks: BTreeSet<&str> = root
        .args()
        .iter()
        .filter(|n| matches!(n.head(), Some("segment" | "arc" | "via")))
        .filter_map(|n| n.child("uuid")?.str_at(0))
        .collect();
    for item in generated {
        let kind = item
            .child("type")
            .and_then(|t| t.str_at(0))
            .unwrap_or("unnamed");
        let members = item.child("members").map_or(&[][..], Node::args);
        if kind == "tuning_pattern"
            && !members.is_empty()
            && members
                .iter()
                .all(|m| m.text().is_some_and(|id| tracks.contains(id)))
        {
            tally.add(
                Severity::Info,
                "length-tuning pattern(s) (\"generated\") omitted as patterns: their copper is \
                 kept as ordinary tracks, which cannot be tuned again as one",
            );
        } else {
            tally.add(
                Severity::Dropped,
                format!(
                    "object(s) made by an editor tool (\"generated\", type \"{kind}\") omitted"
                ),
            );
        }
    }
}

/// One face's shape of a pad: its plain shape and size, and its own outline when it is not a
/// plain shape (contours in the pad's frame, Y up).
struct PadBack {
    shape: PadShape,
    size_x: f64,
    size_y: f64,
    polygon: Option<Vec<Contour>>,
}

impl PadBack {
    /// The shape as contours in the pad's frame: its own outline, or the plain shape's.
    fn contours(&self) -> Vec<Contour> {
        if let Some(p) = &self.polygon {
            return p.clone();
        }
        vec![plain_outline(self.shape, self.size_x, self.size_y)]
    }
}

/// What a drawn item belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawnAs {
    /// A drawing of the board's own.
    Board,
    /// A drawing in a footprint.
    Footprint,
    /// A line that this reader makes for a table or a dimension. It keeps the width it is given.
    Made,
}

/// A piece of text's position in the file's terms.
struct TextSpot {
    x: f64,
    y: f64,
    angle: f64,
}

/// The angle a footprint's text is drawn at: KiCad keeps it readable, so an angle in (90, 270]
/// (taken modulo 360) is turned a half turn, to one in (-90, 90]. An angle that is not a finite
/// number is left as it is.
fn upright_angle(angle: f64) -> f64 {
    let a = angle.rem_euclid(360.0);
    if a > 90.0 && a <= 270.0 {
        a - 180.0
    } else {
        angle
    }
}

/// The file version whose pads and zones say that they are on no net by having no `net` token.
/// Measured on our own boards: KiCad's ODB++ export of `k10-one-resistor` lists its two pads, which
/// have no token, under `NET $NONE$` (`crates/odbpp/tests/boards/k10-one-resistor`), and
/// `k10-footprint-zone.README.txt` gives the zone without a token no net. In the same version,
/// `k10-copper-nets` shows that a shape drawn on the board without a token is on no net, and that
/// KiCad writes a track or via without a net as `(net "")`. No board of ours shows it for another
/// version, for a track or via without the token, or for a shape drawn in a footprint.
const STATED_NETS_VERSION: &str = "20260206";

/// What KiCad 10 draws for a width of 0 on a custom pad primitive that it does not fill: its own
/// gerber export of `k10-pad-strokes` (see its README.txt).
const PAD_ZERO_WIDTH: f64 = 0.1;
/// What KiCad 10.0.9 gives a drawing that has no width and no fill, on every layer, on the board and
/// in a footprint: `k10-zero-strokes-everywhere` was written without a width and saved with 0.1.
const DRAWN_ZERO_WIDTH: f64 = 0.1;
/// KiCad 10.0.9 keeps the width 0 of a table's lines and plots them with an aperture of 0, and it
/// keeps that of a text box's border and plots none (`k10-zero-strokes-everywhere`).
const TABLE_NO_WIDTH: &str =
    "table border segment(s) of zero width omitted: KiCad plots nothing you can see for them";
const TEXT_BOX_NO_WIDTH: &str =
    "text box border(s) of zero width omitted: KiCad plots nothing for them";
/// KiCad 10.0.9 keeps the width 0 of a track and plots it with an aperture of 0
/// (`k10-zero-strokes`): it makes no copper.
const NO_WIDTH: &str =
    "track(s) and track arc(s) of zero width omitted: KiCad plots no copper for them";

const PAD_PIECES_FULL: &str =
    "custom pad primitive(s) past 4096 contours in one pad (omitted from the pad)";

/// The most straight pieces that the curves of one board may become. A curve of a hundred bytes
/// can become 4096 of them.
const MAX_CURVE_PIECES: usize = 4_000_000;
const CURVES_FULL: &str =
    "curve(s) past the 4,000,000 straight pieces we draw for one board (omitted)";
/// The most straight pieces that the curves of all custom pads of one board may become. Each is
/// kept as a contour of its own, on every layer the pad's shape is read for.
const MAX_PAD_CURVE_PIECES: usize = 500_000;
const PAD_CURVES_FULL: &str =
    "custom pad curve(s) past the 500,000 straight pieces we draw in the pads of one board \
     (omitted)";

/// The most straight and round pieces that the pads' own outlines of one board may have, counted
/// for every copper layer that gets a copy: a pad may give one outline of thousands of pieces to
/// each inner layer, and lie on each of them.
const MAX_PAD_PIECES: usize = 4_000_000;
const PAD_PIECES_SPENT: &str =
    "pad(s) past the 4,000,000 outline pieces we keep for the pads of one board (omitted from \
     that layer)";
const PAD_STACKS_SPENT: &str =
    "inner layer shape(s) of pads past the 4,000,000 outline pieces we keep for the pads of one \
     board (omitted)";

/// How many pieces the contours have together.
fn piece_count(contours: &[Contour]) -> usize {
    contours
        .iter()
        .fold(0, |sum, c| sum.saturating_add(c.segments.len()))
}

/// The curve that `draw` makes, its pieces taken from `left`. `None` when they do not fit; after
/// that nothing more is drawn, so that a file full of curves costs no more work.
fn with_room(left: &mut usize, draw: impl FnOnce() -> Option<Contour>) -> Option<Option<Contour>> {
    if *left == 0 {
        return None;
    }
    let drawn = draw();
    let pieces = drawn.as_ref().map_or(0, |c| c.segments.len());
    match left.checked_sub(pieces) {
        Some(rest) => {
            *left = rest;
            Some(drawn)
        }
        None => {
            *left = 0;
            None
        }
    }
}

struct Reader {
    /// What the footprints' data fields could not keep as it is.
    part_fields: PartFields,
    step: bool,
    /// Also read the drawings and texts that people read and the board does not show (see
    /// [`annotation_layer`]).
    design: bool,
    /// A board of KiCad 4 or 5 (see `kicad5.rs`).
    old: bool,
    /// What is left for widening the zone fills of an old board.
    widening: crate::kicad5::Widening,
    /// What the board's barcodes may still cost.
    barcode_budget: crate::barcode::Budget,
    /// The dimensions that can be written again.
    dimensions: Vec<Dimension>,
    /// What else a read that keeps a design keeps (see [`Board::kept`]).
    kept: Keeper,
    /// What is left of [`MAX_CURVE_PIECES`].
    curve_budget: usize,
    /// What is left of [`MAX_PAD_CURVE_PIECES`].
    pad_curve_budget: usize,
    /// What is left of [`MAX_PAD_PIECES`].
    pad_pieces: usize,
    /// What the copies of shared names may still take.
    copies: Copies,
    /// Whether the file says of every piece of copper read so far which net it is on.
    nets_stated: bool,
    layers: Vec<Layer>,
    by_name: HashMap<String, usize>,
    mapped_layers: HashSet<usize>,
    /// The layers that a layer mapping gives another role once a design is read (see [`leaves`]).
    leaving: BTreeSet<usize>,
    nets: HashMap<i64, String>,
    tally: Tally,
    copper: Vec<CopperItem>,
    keepouts: Vec<board_model::Keepout>,
    graphics: Vec<Graphic>,
    /// The patterns of the lines in `graphics` that are not solid, by their index.
    line_styles: BTreeMap<usize, LineStyle>,
    texts: Vec<Text>,
    components: Vec<Placement>,
    /// Each outline piece with the line width of its drawing, in mm; 0 when it states none.
    edge_open: Vec<(Segment, f64)>,
    edge_pads: Vec<Point>,
    edge_closed: Vec<outline::Closed>,
    /// How many outline drawings have each stroke width, in nanometers.
    edge_widths: BTreeMap<i64, usize>,
    /// Which sides' vias the board covers with solder mask unless a via says otherwise
    /// (`(setup (tenting ...))`): top, bottom. `None` when the setup does not say.
    default_tenting: Option<[bool; 2]>,
    /// The fonts the board embeds, and the ones texts use (handed over, each once).
    embedded: Vec<crate::fonts::Embedded>,
    fonts_used: Vec<EmbeddedFont>,
    fonts_unused: Vec<bool>,
    /// The 3D models the board's own `embedded_files` list holds, what is left of the unpacking
    /// budget, and the models footprints linked to (each once, by id).
    board_models: Vec<crate::embedded_models::File>,
    model_budget: usize,
    models_used: Vec<EmbeddedModel>,
    model_ids: HashSet<String>,
    /// The models of the stand-ins for 3D bodies that belong to no part.
    free_models: Vec<ModelRef>,
    /// Each footprint's fields as stored, for the text variables.
    fields: Vec<Fields>,
    /// For each text in `texts`: its stored string, the footprint it belongs to (an index into
    /// `fields`) and the name KiCad shows for its layer.
    sources: Vec<(String, Option<usize>, String)>,
    /// Openings drawn on F.Mask and B.Mask.
    mask_openings: Vec<MaskOpening>,
    /// What the shapes of the footprint being read put on copper and the solder mask.
    part_shapes: Vec<MarkedItem>,
    /// What the locked items of the footprint being read became, and how many lock flags of the
    /// file they answer.
    part_locks: (Vec<MarkedItem>, usize),
    /// The openings that are filled circles without a stroke: the index in `mask_openings`, the
    /// side, the middle, and the radius. One of them over a via may be that via's opening.
    mask_discs: Vec<(usize, Side, Point, f64)>,
    /// Canonical layer name -> the name KiCad shows for it (the layer table's user name).
    shown_layer_names: HashMap<String, String>,
    /// Each footprint's `(variant ...)` entries, in the file's order.
    variant_entries: Vec<FootprintVariant>,
    /// The solder paste margin and ratio that the board's setup states.
    board_paste: PasteSettings,
    /// The board's solder mask expansion, for an opening that is drawn here.
    board_mask: f64,
    /// See [`Board::via_rings`].
    via_rings: BTreeMap<usize, Vec<(usize, f64)>>,
    /// The component classes by name, each with its parts as indexes into `components`.
    part_classes: BTreeMap<String, BTreeSet<usize>>,
    /// How many parts all classes hold together.
    class_members: usize,
    /// The solder paste of pads, by index into `copper` (see [`Board::pad_paste`] and
    /// [`Board::hole_paste`]).
    pad_paste: std::collections::BTreeMap<usize, PadPaste>,
    hole_paste: std::collections::BTreeMap<usize, [Option<PadPaste>; 2]>,
    /// The pads that take their footprint's mask margin or paste setting (see
    /// [`Board::footprint_mask`] and [`Board::footprint_paste`]).
    footprint_mask: BTreeSet<usize>,
    footprint_paste: BTreeSet<usize>,
    /// See [`Board::further_layers`].
    further_layers: BTreeSet<usize>,
    /// See [`Board::outer_pads`].
    outer_pads: BTreeSet<usize>,
    /// The zones kept whole, and their settings by index into `pours`.
    pours: Vec<Pour>,
    pour_settings: BTreeMap<usize, PourSettings>,
    /// What the footprint being read says about zones, and each pad's own or inherited
    /// settings by index into `copper`.
    footprint_zone: PadZone,
    pad_zones: BTreeMap<usize, PadZone>,
    /// Zones that could not be kept whole, by why, and the kept zones of footprints.
    zones_left: zones::Left,
    /// Copper zones without copper, by what and where they are and whether they are kept.
    unfilled: BTreeMap<(String, bool, bool), usize>,
    /// The nets of the zones whose fill is not in the file.
    unfilled_nets: BTreeSet<String>,
    footprint_pours: usize,
}

/// The solder paste margin, in mm, and margin ratio that a pad, a footprint, or the board's setup
/// states.
#[derive(Clone, Copy, Default)]
struct PasteSettings {
    margin: Option<f64>,
    ratio: Option<f64>,
}

impl PasteSettings {
    fn read(node: Option<&Node>, margin: &str, ratios: &[&str]) -> Self {
        let value = |name: &str| {
            node.and_then(|n| n.child(name))
                .and_then(|c| c.num(0))
                .filter(|v| v.is_finite())
        };
        PasteSettings {
            margin: value(margin),
            ratio: ratios.iter().copied().find_map(value),
        }
    }
}

/// Replaces each margin ratio of a named face with the pad's own margin in millimeters, the ratio
/// being of `width`, rounded to KiCad's 1 nm. True when a named face had one.
fn resolve_ratio(faces: &mut [(bool, Option<PadPaste>); 2], width: f64) -> bool {
    let mut found = false;
    for (named, stated) in faces {
        if let Some(PadPaste::Scaled {
            expansion, ratio, ..
        }) = *stated
        {
            let margin = ((expansion + ratio * width) * 1e6).round() / 1e6;
            *stated = Some(PadPaste::Own(margin));
            found |= *named;
        }
    }
    found
}

/// What one footprint's `(variant ...)` entry changes in one board variant (`k10-dnp`): KiCad
/// writes only what differs from the footprint's own flags and fields.
struct FootprintVariant {
    /// The place of the footprint in `components`.
    component: usize,
    /// What else the entry says.
    details: VariantPart,
    /// The variant's name, as the board's `(variants ...)` list gives it.
    variant: String,
    designator: String,
    /// Whether the footprint itself is marked do-not-populate.
    board_dnp: bool,
    /// `(dnp yes)` or `(dnp no)` in the variant, when given.
    dnp: Option<bool>,
    /// The `Value` field in the variant, when given.
    value: Option<String>,
}

/// The sides a `(tenting ...)` list covers: top, bottom. KiCad 9 writes the sides it covers as
/// bare words (`(tenting front back)`, or `(tenting none)`); KiCad 10 writes
/// `(tenting (front yes) (back no))`.
fn tenting_sides(n: &Node) -> [bool; 2] {
    [n.is_yes("front"), n.is_yes("back")]
}

/// Whether the board's setup tents its vias: top, bottom. KiCad 9 and 10 write `(tenting ...)`.
/// KiCad 6 to 8 write the plot setting `viasonmask`, which opens the mask on the vias of both sides
/// when it is set. `None` when the setup says neither.
fn setup_tenting(setup: &Node) -> Option<[bool; 2]> {
    if let Some(tenting) = setup.child("tenting") {
        return Some(tenting_sides(tenting));
    }
    let open = setup.child("pcbplotparams")?.child("viasonmask")?;
    match open.str_at(0)? {
        "true" | "yes" => Some([false, false]),
        "false" | "no" => Some([true, true]),
        _ => None,
    }
}

/// Whether a footprint is no part of the design and only holds pads: it has the field that says
/// so, it stays out of the bill of materials and the position files, it shows no text, and it has
/// nothing else of its own. These are the marks that our writer of the neutral format puts there.
/// A footprint with anything more is read as a part.
fn holds_pads_of_no_part(fp: &Node) -> bool {
    stands_in(fp, "pads_of_no_part", "pad")
}

/// The same for a footprint that only holds 3D models that belong to no part. It also stands
/// where our writer puts it, on top at the origin and not turned, so that a model's offset is
/// its place on the board. A moved one is read as a part.
fn holds_bodies_of_no_part(fp: &Node) -> bool {
    let at_origin = fp
        .child("at")
        .is_some_and(|at| (0..3).all(|i| at.num(i).unwrap_or(0.0) == 0.0));
    let on_top = fp.child("layer").and_then(|l| l.str_at(0)) == Some("F.Cu");
    at_origin && on_top && stands_in(fp, "bodies_of_no_part", "model")
}

/// Whether a footprint says that it `holds` this, has the marks of no part, and has nothing of
/// its own but items of the kind `held`.
fn stands_in(fp: &Node, holds: &str, held: &str) -> bool {
    let says_so = fp
        .children("property")
        .any(|p| p.str_at(0) == Some("holds") && p.str_at(1) == Some(holds));
    let marked = |word: &str| {
        fp.child("attr")
            .is_some_and(|a| a.args().iter().any(|k| k.text() == Some(word)))
    };
    says_so
        && marked("exclude_from_bom")
        && marked("exclude_from_pos_files")
        && fp
            .children("property")
            // A field without a word shows nothing, hidden or not.
            .all(|p| p.str_at(1) == Some("") || p.has_flag("hide") || p.is_yes("hide"))
        && fp.args().iter().filter_map(Node::head).all(|head| {
            head == held
                || matches!(
                    head,
                    "property"
                        | "at"
                        | "layer"
                        | "attr"
                        | "uuid"
                        | "tstamp"
                        | "locked"
                        | "embedded_fonts"
                        | "duplicate_pad_numbers_are_jumpers"
                )
        })
}

/// What a drawn shape is, in Y-up board coordinates.
#[derive(Clone)]
enum Shape {
    Line(Point, Point),
    Arc(crate::geom::Arc3),
    Circle(Point, f64),
    /// A closed outline (polygons and rectangles).
    Poly(Contour),
    /// Open, bounded approximation of a cubic curve.
    Open(Contour),
}

/// Closed text-box borders have square inner corners, unlike separately capped
/// lines. Our STEP export measures the outer arc endpoints half a polygon step
/// from each tangent (0.147118 mm reach for a 0.15 mm radius).
fn text_box_border(
    origin: Point,
    u: Point,
    v: Point,
    width: f64,
    height: f64,
    pen: f64,
) -> (Contour, Vec<Contour>) {
    let h = pen / 2.0;
    let place = |x: f64, y: f64| Point {
        x: origin.x + x * u.x + y * v.x,
        y: origin.y + x * u.y + y * v.y,
    };
    let outer = padshape::rounded_chamfered_rect(
        width + pen,
        height + pen,
        h,
        0.0,
        padshape::Corners::default(),
    );
    let contour = padshape::placed(
        &outer,
        place(width / 2.0, height / 2.0),
        u.y.atan2(u.x).to_degrees(),
    );
    let holes = if width > pen && height > pen {
        vec![outline::polygon(&[
            place(h, h),
            place(width - h, h),
            place(width - h, height - h),
            place(h, height - h),
        ])]
    } else {
        Vec::new()
    };
    (contour, holes)
}

impl Reader {
    fn lengths(&self) -> Lengths {
        Lengths {
            components: self.components.len(),
            copper: self.copper.len(),
            graphics: self.graphics.len(),
            texts: self.texts.len(),
            mask_openings: self.mask_openings.len(),
            keepouts: self.keepouts.len(),
            pours: self.pours.len(),
        }
    }

    /// The layer that an item names in the form `(layer "NAME")`.
    fn named_layer(&self, item: &Node) -> Option<usize> {
        self.layer_index(item.child("layer")?.str_at(0)?)
    }

    fn layer_index(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    /// Whether this read keeps what is drawn on this layer of notes for people.
    fn annotates(&self, layer: usize) -> bool {
        self.design
            && self
                .layers
                .get(layer)
                .is_some_and(|l| l.kind == LayerKind::Other && annotation_layer(&l.name))
            || self.leaving.contains(&layer)
                && self
                    .layers
                    .get(layer)
                    .is_some_and(|l| l.kind == LayerKind::Other)
    }

    fn all_copper(&mut self) -> usize {
        if let Some(i) = self.layer_index(ALL_COPPER) {
            return i;
        }
        self.layers.push(Layer {
            name: ALL_COPPER.into(),
            kind: LayerKind::Copper,
            side: None,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        let i = self.layers.len() - 1;
        self.by_name.insert(ALL_COPPER.into(), i);
        i
    }

    fn net_name(&self, node: &Node) -> Option<String> {
        let net = node.child("net")?;
        let arg = net.args().first()?;
        let name = match arg.number() {
            Some(n) => self.nets.get(&(n as i64)).map(String::as_str),
            None => arg.text(),
        };
        self.copies.some(name.filter(|s| !s.is_empty()))
    }

    /// The net of a piece of copper, noting whether the file states it. `absent_is_none`: for this
    /// kind of item a missing `net` token says "no net" (see [`STATED_NETS_VERSION`]).
    fn stated_net(&mut self, node: &Node, absent_is_none: bool) -> Option<String> {
        let net = self.net_name(node);
        // KiCad writes a track or via without a net as `(net "")`, and drops that token from a
        // pad (measured on `k10-copper-nets`), so an empty name says "no net".
        let empty = node
            .child("net")
            .and_then(|n| n.args().first())
            .and_then(|a| a.text())
            == Some("");
        if net.is_none() && !empty && (!absent_is_none || node.child("net").is_some()) {
            self.nets_stated = false;
        }
        // A number that the board's list of nets does not have loses the net.
        let unlisted = net.is_none()
            && node
                .child("net")
                .and_then(|n| n.args().first())
                .and_then(|a| a.number())
                .is_some_and(|n| n != 0.0 && !self.nets.contains_key(&(n as i64)));
        if unlisted {
            self.tally.add(
                Severity::Dropped,
                "net number(s) that the board does not list: the nets of that copper were omitted",
            );
        }
        net
    }

    // -----------------------------------------------------------------------------------------
    // Drawn shapes
    // -----------------------------------------------------------------------------------------

    /// The shape a `gr_*` or `fp_*` item draws, placed with `frame`. `None` when the numbers are
    /// unusable.
    fn shape(&mut self, kind: &str, n: &Node, f: &Frame) -> Option<Shape> {
        match kind {
            "line" => Some(Shape::Line(
                place(f, n.child("start")?)?,
                place(f, n.child("end")?)?,
            )),
            "arc" => {
                let s = place(f, n.child("start")?)?;
                let m = place(f, n.child("mid")?)?;
                let e = place(f, n.child("end")?)?;
                match arc_through(s, m, e) {
                    Some(a) => Some(Shape::Arc(a)),
                    None => {
                        self.tally.add(
                            Severity::Warning,
                            "arc(s) with all three points on one line were read as lines",
                        );
                        Some(Shape::Line(s, e))
                    }
                }
            }
            "circle" => {
                let c = place(f, n.child("center")?)?;
                let e = place(f, n.child("end")?)?;
                let r = crate::geom::dist(c, e);
                (r > 0.0).then_some(Shape::Circle(c, r))
            }
            "rect" => {
                let a = n.child("start")?.pair()?;
                let b = n.child("end")?.pair()?;
                if let Some(radius) = n.child("radius") {
                    let radius = radius.num(0).filter(|r| *r >= 0.0)?;
                    if radius > 0.0 {
                        let c = padshape::rounded_chamfered_rect(
                            (b.0 - a.0).abs(),
                            (b.1 - a.1).abs(),
                            radius,
                            0.0,
                            padshape::Corners::default(),
                        );
                        let center = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                        return Some(Shape::Poly(crate::geom::in_frame(&c, center, f)));
                    }
                }
                let corners =
                    [(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)].map(|(x, y)| f.point(x, y));
                Some(Shape::Poly(outline::polygon(&corners)))
            }
            "poly" => Some(Shape::Poly(pts_contour(f, n.child("pts")?)?)),
            "curve" => {
                let points: Option<Vec<_>> = n
                    .child("pts")?
                    .children("xy")
                    .take(5)
                    .map(|p| place(f, p))
                    .collect();
                let points = points?;
                let [a, b, c, d] = points.as_slice() else {
                    return None;
                };
                let contour = self.curve(|| crate::geom::bezier(*a, *b, *c, *d))?;
                self.tally.add(
                    Severity::Info,
                    "Bezier curve(s) approximated by measured STEP curvature chords (singular curves use a 0.001 mm control-hull bound)",
                );
                Some(Shape::Open(contour))
            }
            _ => None,
        }
    }

    /// The straight pieces that `draw` makes of a curve, while the board has room for them.
    fn curve(&mut self, draw: impl FnOnce() -> Option<Contour>) -> Option<Contour> {
        let drawn = with_room(&mut self.curve_budget, draw);
        if drawn.is_none() {
            self.tally.add(Severity::Dropped, CURVES_FULL);
        }
        drawn.flatten()
    }

    /// The line width of an item: 0 when it names none, `None` when it names one that cannot be
    /// read (a number beyond the sane range, or negative), so the item is dropped.
    fn stroke_width(n: &Node) -> Option<f64> {
        match n
            .child("stroke")
            .and_then(|s| s.child("width"))
            .or_else(|| n.child("width"))
        {
            None => Some(0.0),
            Some(w) => w.num(0).filter(|w| *w >= 0.0),
        }
    }

    /// The width of a drawing's line, and whether its area is filled, as KiCad 10.0.9 loads the two
    /// (`k10-zero-strokes-everywhere`). They depend on each other only where the width is 0 or not
    /// stated: a closed shape that says nothing of a fill is then filled, but for a polygon on
    /// `Edge.Cuts`, and what is not filled is drawn [`DRAWN_ZERO_WIDTH`] wide.
    fn line_and_fill(kind: &str, n: &Node, layer: &str, drawn_as: DrawnAs) -> (Option<f64>, bool) {
        let width = Self::stroke_width(n);
        let word = n.child("fill").and_then(|x| x.str_at(0));
        let filled = matches!(word, Some("yes" | "solid")) || n.is_yes("fill");
        if width != Some(0.0) || filled || drawn_as == DrawnAs::Made {
            return (width, filled);
        }
        let closed = matches!(kind, "circle" | "rect" | "poly");
        let silent = n.child("fill").is_none();
        if closed && silent && !(kind == "poly" && layer == "Edge.Cuts") {
            return (width, true);
        }
        // Another word for a fill is in none of our boards, so its width stays as stated.
        let unfilled = silent || matches!(word, Some("no" | "none"));
        (unfilled.then_some(DRAWN_ZERO_WIDTH).or(width), false)
    }

    /// Whether the item's line width is below zero by no more than a few of KiCad's steps of
    /// one nanometer.
    fn width_is_rounding(n: &Node) -> bool {
        n.child("stroke")
            .and_then(|s| s.child("width"))
            .or_else(|| n.child("width"))
            .and_then(|w| w.num(0))
            .is_some_and(|w| (-0.000_01..0.0).contains(&w))
    }

    /// Remembers what one shape of a footprint added, after the lists were this long, so that a
    /// read that keeps a design can say which part it belongs to.
    fn keep_part_shapes(&mut self, (copper, openings): (usize, usize), drawings: usize) {
        let copper = (copper..self.copper.len()).map(MarkedItem::Copper);
        self.part_shapes.extend(copper);
        let openings = (openings..self.mask_openings.len()).map(MarkedItem::MaskOpening);
        self.part_shapes.extend(openings);
        // A drawing on silkscreen or another drawn layer already names its owner.
        for index in drawings..self.graphics.len() {
            let on_copper = self.graphics.get(index).is_some_and(|graphic| {
                let layer = match graphic {
                    Graphic::Line { layer, .. }
                    | Graphic::Arc { layer, .. }
                    | Graphic::Path { layer, .. }
                    | Graphic::Area { layer, .. } => *layer,
                };
                self.layers
                    .get(layer)
                    .is_some_and(|l| l.kind == LayerKind::Copper)
            });
            if on_copper {
                self.part_shapes.push(MarkedItem::Graphic(index));
            }
        }
    }

    /// Takes a closed drawing on the board's edge layer, at its place among the open ones.
    fn closed_edge(&mut self, contour: Contour, width: f64) {
        self.edge_closed.push(outline::Closed {
            contour,
            width,
            after: self.edge_open.len(),
        });
    }

    /// Remembers the lock of one item of a footprint, after the lists were `before` long.
    fn keep_part_lock(&mut self, item: &Node, before: Lengths) {
        if !crate::marks::locked(item) {
            return;
        }
        let added = crate::marks::added(item, before, self.lengths());
        if !added.is_empty() {
            let (items, flags) = &mut self.part_locks;
            items.extend(added);
            *flags = flags.saturating_add(crate::marks::flags(item));
        }
    }

    /// One `gr_*` / `fp_*` shape item.
    fn graphic_item(
        &mut self,
        kind: &str,
        n: &Node,
        f: &Frame,
        owner: Option<&str>,
        drawn_as: DrawnAs,
    ) {
        if !matches!(kind, "line" | "arc" | "circle" | "rect" | "poly" | "curve") {
            self.tally.add(
                Severity::Dropped,
                format!("drawing item(s) of kind \"{kind}\" (omitted)"),
            );
            return;
        }
        let Some((layer_name, mask)) = Self::item_layers(n) else {
            self.tally
                .add(Severity::Dropped, "drawing item(s) without a layer");
            return;
        };
        let Some(shape) = self.shape(kind, n, f) else {
            self.tally
                .add(Severity::Dropped, "drawing item(s) with unreadable numbers");
            return;
        };
        let pattern = n
            .child("stroke")
            .and_then(|s| s.child("type"))
            .and_then(|t| t.str_at(0))
            .filter(|t| !matches!(*t, "default" | "solid"));
        let (stated, filled) = Self::line_and_fill(kind, n, layer_name, drawn_as);
        if layer_name == "Edge.Cuts" {
            if pattern.is_some() {
                self.tally.add(Severity::Warning, DRAWN_SOLID);
            }
            let own_width = stated.unwrap_or(0.0);
            if let Some(width) = stated.filter(|w| *w > 0.0) {
                // In whole nanometers, KiCad's own unit, so that equal widths are one.
                let count = self
                    .edge_widths
                    .entry((width * 1e6).round() as i64)
                    .or_default();
                *count = count.saturating_add(1);
            }
            match shape {
                Shape::Line(a, b) => self
                    .edge_open
                    .push((Segment::Line { from: a, to: b }, own_width)),
                Shape::Arc(a) => self.edge_open.push((a.segment(), own_width)),
                Shape::Circle(c, r) => self.closed_edge(circle_contour(c, r), own_width),
                Shape::Poly(c) => self.closed_edge(c, own_width),
                Shape::Open(c) => self
                    .edge_open
                    .extend(c.segments.into_iter().map(|s| (s, own_width))),
            }
            return;
        }
        let Some(layer) = self.layer_index(layer_name) else {
            self.tally.add(
                Severity::Dropped,
                "drawing item(s) on a layer the board does not list",
            );
            return;
        };
        let kind_of = self.layers.get(layer).map(|l| l.kind);
        let drawn = self.drawn();
        // Some boards give a filled shape a width a nanometer below zero. Its area is stated in
        // full all the same, so it has no border; any other such item cannot be drawn.
        let area = filled && matches!(shape, Shape::Circle(..) | Shape::Poly(_));
        let Some(width) = stated.or_else(|| (area && Self::width_is_rounding(n)).then_some(0.0))
        else {
            self.tally
                .add(Severity::Dropped, "drawing item(s) with unreadable numbers");
            return;
        };
        // A read for a package or a picture draws paste only when a layer mapping asks for it.
        let paste = !self.step || self.mapped_layers.contains(&layer);
        let noted = self.annotates(layer);
        match kind_of {
            Some(LayerKind::Silkscreen | LayerKind::Paste | LayerKind::Other)
                if kind_of == Some(LayerKind::Silkscreen)
                    || (kind_of == Some(LayerKind::Paste) && paste)
                    || noted => {
                let owner = self.copies.some(owner);
                // A filled circle or polygon (rectangles are polygons) is an area, with its
                // stroke drawn round its edge when it has one, as on copper; any other shape is
                // its stroke alone.
                let area = match (&shape, filled) {
                    (Shape::Circle(center, radius), true) => Some(Contour {
                        segments: vec![circle_segment(*center, *radius)],
                    }),
                    (Shape::Poly(c), true) => Some(c.clone()),
                    _ => None,
                };
                let stroke = area.is_none() || width > 0.0;
                if let Some(contour) = area {
                    self.graphics.push(Graphic::Area {
                        layer,
                        contour,
                        holes: Vec::new(),
                        owner: self.copies.some(owner.as_ref()),
                    });
                }
                if stroke {
                    self.silk_shape(layer, shape, width, owner);
                }
            }
            Some(LayerKind::Copper) => {
                // A path that stays artwork is not copper, so its net does not count.
                let net = match shape {
                    Shape::Open(_) => None,
                    _ => self.stated_net(n, drawn_as == DrawnAs::Board),
                };
                self.open_over(n, mask, &shape, width, filled);
                self.copper_shape(layer, shape, width, filled, net)
            }
            Some(LayerKind::SolderMask) => {
                match self.layers.get(layer).and_then(|l| l.side) {
                    Some(side) => self.mask_shape(side, shape, width, filled),
                    None => self.tally.add(
                        Severity::Dropped,
                        format!("drawing item(s) on layer {layer_name} (a mask layer of no side)"),
                    ),
                }
            }
            _ => self.tally.add(
                Severity::Dropped,
                format!("drawing item(s) on layer {layer_name} (only silkscreen, copper, and the outline are read)"),
            ),
        }
        if let Some(pattern) = pattern {
            // A curve is kept as short chords, each of which would start its pattern again.
            let style = line_style(pattern).filter(|_| !self.step && kind != "curve");
            self.keep_line_style(style, drawn);
        }
    }

    /// How much has been drawn: drawings, copper, and mask openings.
    fn drawn(&self) -> (usize, usize) {
        let other = self
            .copper
            .len()
            .saturating_add(self.mask_openings.len())
            .saturating_add(self.mask_discs.len());
        (self.graphics.len(), other)
    }

    /// Gives the lines drawn since `before` their pattern. Copper and mask openings have none,
    /// so a note says when some part of the item is solid for that reason, or because `style` is
    /// `None`.
    fn keep_line_style(&mut self, style: Option<LineStyle>, before: (usize, usize)) {
        let mut solid = self.drawn().1 > before.1;
        for (i, graphic) in self.graphics.iter().enumerate().skip(before.0) {
            if matches!(graphic, Graphic::Area { .. }) {
                continue;
            }
            match style {
                Some(style) => {
                    self.line_styles.insert(i, style);
                }
                None => solid = true,
            }
        }
        if solid {
            self.tally.add(Severity::Warning, DRAWN_SOLID);
        }
    }

    /// An alignment target, as KiCad 10.0.9 plots it (`k10-targets`): a circle and two lines of
    /// the target's line width. A `plus` has lines along the axes as long as its size, and a circle
    /// of a third of its size in radius; an `x` has the diagonals of the square of its size, and a
    /// circle of half its size in radius. KiCad's board outline does not include a target on
    /// `Edge.Cuts`: its STEP export cuts nothing there.
    fn target(&mut self, n: &Node) {
        let plus = match n.str_at(0) {
            Some("plus") => Some(true),
            Some("x") => Some(false),
            _ => None,
        };
        let value = |name: &str| {
            n.child(name)
                .and_then(|c| c.num(0))
                .filter(|v| *v > 0.0 && *v <= 10_000.0)
        };
        let center = n.child("at").and_then(|at| place(&Frame::IDENTITY, at));
        let (Some(plus), Some(center), Some(size), Some(width)) =
            (plus, center, value("size"), value("width"))
        else {
            self.tally
                .add(Severity::Dropped, "drawing item(s) with unreadable numbers");
            return;
        };
        let Some(layer_name) = n.child("layer").and_then(|l| l.str_at(0)) else {
            self.tally
                .add(Severity::Dropped, "drawing item(s) without a layer");
            return;
        };
        if layer_name == "Edge.Cuts" {
            self.tally.add(
                Severity::Dropped,
                "target(s) on Edge.Cuts were omitted from the outline: KiCad 10 draws them but cuts nothing along them",
            );
            return;
        }
        let Some(layer) = self.layer_index(layer_name) else {
            self.tally.add(
                Severity::Dropped,
                "drawing item(s) on a layer the board does not list",
            );
            return;
        };
        let half = size / 2.0;
        let point = |x: f64, y: f64| Point {
            x: center.x + x,
            y: center.y + y,
        };
        let (radius, ends) = if plus {
            (
                size / 3.0,
                [
                    (point(-half, 0.0), point(half, 0.0)),
                    (point(0.0, -half), point(0.0, half)),
                ],
            )
        } else {
            (
                half,
                [
                    (point(-half, -half), point(half, half)),
                    (point(-half, half), point(half, -half)),
                ],
            )
        };
        let mut shapes = vec![Shape::Circle(center, radius)];
        shapes.extend(ends.map(|(a, b)| Shape::Line(a, b)));
        for shape in shapes {
            match self.layers.get(layer).map(|l| (l.kind, l.side)) {
                Some((LayerKind::Silkscreen | LayerKind::Paste, _)) => {
                    self.silk_shape(layer, shape, width, None)
                }
                Some((LayerKind::Other, _)) if self.annotates(layer) => {
                    self.silk_shape(layer, shape, width, None)
                }
                Some((LayerKind::Copper, _)) => self.copper_shape(layer, shape, width, false, None),
                Some((LayerKind::SolderMask, Some(side))) => {
                    self.mask_shape(side, shape, width, false)
                }
                _ => {
                    self.tally.add(
                        Severity::Dropped,
                        format!("drawing item(s) on layer {layer_name} (only silkscreen, copper, and the outline are read)"),
                    );
                    return;
                }
            }
        }
    }

    /// KiCad has no mask margin on a via. A via that is tented on a side, with a filled circle
    /// about its middle on the mask layer of that side, is open there, as far as the circle
    /// reaches. We read the two as one: the via's own opening.
    /// Returns the places, in the list of openings before this, of those that became a via's.
    fn via_openings(&mut self) -> BTreeSet<usize> {
        if self.mask_discs.is_empty() {
            return BTreeSet::new();
        }
        // The vias by their middle, to a nanometer. More of them at one place than this have no
        // further layers to join.
        const AT_ONE_PLACE: usize = 16;
        let key = |p: Point| ((p.x * 1e6).round() as i64, (p.y * 1e6).round() as i64);
        let mut places: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for (i, item) in self.copper.iter().enumerate() {
            if let CopperItem::Via { at, .. } = item {
                let vias = places.entry(key(*at)).or_default();
                if vias.len() < AT_ONE_PLACE {
                    vias.push(i);
                }
            }
        }
        let mut taken = BTreeSet::new();
        for (index, side, center, radius) in std::mem::take(&mut self.mask_discs) {
            let face = usize::from(side == Side::Bottom);
            for i in places.get(&key(center)).into_iter().flatten() {
                let Some(CopperItem::Via {
                    diameter,
                    tented,
                    mask_expansion,
                    layers,
                    ..
                }) = self.copper.get_mut(*i)
                else {
                    continue;
                };
                let on = |l: usize| self.layers.get(l).and_then(|l| l.side) == Some(side);
                let reaches = layers.is_none_or(|(a, z)| on(a) || on(z));
                let sides = (tented.get_mut(face), mask_expansion.get_mut(face));
                let (Some(covered), Some(expansion)) = sides else {
                    continue;
                };
                if reaches && *covered == Some(true) {
                    *covered = Some(false);
                    *expansion = Some(((radius - *diameter / 2.0) * 1e6).round() / 1e6);
                    taken.insert(index);
                    break;
                }
            }
        }
        let mut index = 0_usize;
        self.mask_openings.retain(|_| {
            let kept = !taken.contains(&index);
            index = index.saturating_add(1);
            kept
        });
        taken
    }

    fn silk_shape(&mut self, layer: usize, shape: Shape, width: f64, owner: Option<String>) {
        match shape {
            Shape::Line(from, to) => self.graphics.push(Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            }),
            Shape::Arc(a) => {
                let (start_deg, end_deg) = a.ccw_angles();
                self.graphics.push(Graphic::Arc {
                    layer,
                    center: a.center,
                    radius: a.radius,
                    start_deg,
                    end_deg,
                    width,
                    owner,
                });
            }
            Shape::Circle(center, radius) => self.graphics.push(Graphic::Arc {
                layer,
                center,
                radius,
                start_deg: 0.0,
                end_deg: 0.0,
                width,
                owner,
            }),
            Shape::Open(contour) => self.graphics.push(Graphic::Path {
                layer,
                contour,
                width,
                owner,
            }),
            Shape::Poly(c) => {
                for s in &c.segments {
                    match *s {
                        Segment::Line { from, to } => self.graphics.push(Graphic::Line {
                            layer,
                            from,
                            to,
                            width,
                            owner: self.copies.some(owner.as_ref()),
                        }),
                        Segment::Arc {
                            center,
                            radius,
                            start_deg,
                            end_deg,
                            clockwise,
                        } => {
                            let (start_deg, end_deg) = if clockwise {
                                (end_deg, start_deg)
                            } else {
                                (start_deg, end_deg)
                            };
                            self.graphics.push(Graphic::Arc {
                                layer,
                                center,
                                radius,
                                start_deg,
                                end_deg,
                                width,
                                owner: self.copies.some(owner.as_ref()),
                            });
                        }
                    }
                }
            }
        }
    }

    /// A shape drawn on copper. A filled circle or polygon (rectangles are polygons) is a copper
    /// region, with its stroke drawn round its edge when it has one (KiCad's copper is the fill
    /// and the stroke together); any other shape is its stroke alone.
    fn copper_shape(
        &mut self,
        layer: usize,
        shape: Shape,
        width: f64,
        filled: bool,
        net: Option<String>,
    ) {
        match shape {
            Shape::Open(contour) => self.graphics.push(Graphic::Path {
                layer,
                contour,
                width,
                owner: None,
            }),
            Shape::Line(from, to) => self.copper.push(CopperItem::Track {
                layer,
                from,
                to,
                width,
                net: self.copies.some(net.as_ref()),
            }),
            Shape::Arc(a) => {
                let (start_deg, end_deg) = a.ccw_angles();
                self.copper.push(CopperItem::TrackArc {
                    layer,
                    center: a.center,
                    radius: a.radius,
                    start_deg,
                    end_deg,
                    width,
                    net: self.copies.some(net.as_ref()),
                });
            }
            Shape::Circle(center, radius) => {
                if filled {
                    self.copper.push(CopperItem::Region {
                        layer,
                        contour: Contour {
                            segments: vec![circle_segment(center, radius)],
                        },
                        holes: Vec::new(),
                        net: self.copies.some(net.as_ref()),
                    });
                }
                if !filled || width > 0.0 {
                    self.copper.push(CopperItem::TrackArc {
                        layer,
                        center,
                        radius,
                        start_deg: 0.0,
                        end_deg: 0.0,
                        width,
                        net: self.copies.some(net.as_ref()),
                    });
                }
            }
            Shape::Poly(c) => {
                if !filled || width > 0.0 {
                    self.copper_edge(layer, &c, width, &net);
                }
                if filled {
                    self.copper.push(CopperItem::Region {
                        layer,
                        contour: c,
                        holes: Vec::new(),
                        net: self.copies.some(net.as_ref()),
                    });
                }
            }
        }
    }

    /// A shape drawn on a solder mask layer: an opening in that side's mask. A filled circle or
    /// polygon opens its area; its stroke, and the stroke of any other shape, opens the band the
    /// stroke covers (with round ends, as KiCad draws a stroke). The pieces overlap and are
    /// joined where the mask is cut.
    fn mask_shape(&mut self, side: Side, shape: Shape, width: f64, filled: bool) {
        let filled = filled && !matches!(shape, Shape::Open(_));
        let h = width / 2.0;
        let mut pieces: Vec<(Contour, Vec<Contour>)> = Vec::new();
        let mut too_thick = 0usize;
        match shape {
            Shape::Line(a, b) => {
                if h > 0.0 {
                    pieces.push((stadium(a, b, h), Vec::new()));
                }
            }
            Shape::Arc(a) => {
                if h > 0.0 {
                    let (start, end) = a.ccw_angles();
                    match arc_band(a.center, a.radius, start, end, h) {
                        Some(c) => pieces.push((c, Vec::new())),
                        None => too_thick += 1,
                    }
                }
            }
            Shape::Circle(center, radius) => {
                if filled {
                    if h == 0.0 {
                        let index = self.mask_openings.len();
                        self.mask_discs.push((index, side, center, radius));
                    }
                    pieces.push((circle_contour(center, radius + h), Vec::new()));
                } else if h > 0.0 {
                    let holes = if radius > h {
                        vec![circle_contour(center, radius - h)]
                    } else {
                        Vec::new()
                    };
                    pieces.push((circle_contour(center, radius + h), holes));
                }
            }
            Shape::Poly(c) | Shape::Open(c) => {
                if h > 0.0 {
                    for seg in &c.segments {
                        match *seg {
                            Segment::Line { from, to } => {
                                pieces.push((stadium(from, to, h), Vec::new()))
                            }
                            Segment::Arc {
                                center,
                                radius,
                                start_deg,
                                end_deg,
                                clockwise,
                            } => {
                                let (start, end) = if clockwise {
                                    (end_deg, start_deg)
                                } else {
                                    (start_deg, end_deg)
                                };
                                match arc_band(center, radius, start, end, h) {
                                    Some(band) => pieces.push((band, Vec::new())),
                                    None => too_thick += 1,
                                }
                            }
                        }
                    }
                }
                if filled {
                    pieces.push((c, Vec::new()));
                }
            }
        }
        if h == 0.0 && pieces.is_empty() {
            self.tally.add(
                Severity::Dropped,
                format!("drawing item(s) of zero width on the {side:?} solder mask omitted"),
            );
        }
        for (contour, holes) in pieces {
            self.mask_openings.push(MaskOpening {
                side,
                contour,
                holes,
            });
        }
        for _ in 0..too_thick {
            self.tally.add(
                Severity::Dropped,
                "arc(s) on a mask layer whose stroke is wider than their diameter (omitted)",
            );
        }
    }

    /// The edge of a polygon drawn on copper as tracks and track arcs of `width`, on `net`.
    fn copper_edge(&mut self, layer: usize, c: &Contour, width: f64, net: &Option<String>) {
        for s in &c.segments {
            match *s {
                Segment::Line { from, to } => self.copper.push(CopperItem::Track {
                    layer,
                    from,
                    to,
                    width,
                    net: self.copies.some(net.as_ref()),
                }),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise,
                } => {
                    // A track arc runs counter-clockwise from its start to its end.
                    let (start_deg, end_deg) = if clockwise {
                        (end_deg, start_deg)
                    } else {
                        (start_deg, end_deg)
                    };
                    self.copper.push(CopperItem::TrackArc {
                        layer,
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        width,
                        net: self.copies.some(net.as_ref()),
                    });
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Texts
    // -----------------------------------------------------------------------------------------

    /// Adds a text as stored; its text variables are filled in once the whole board is read.
    /// `owner` is the footprint it belongs to (an index into `fields`).
    fn text(
        &mut self,
        content: &str,
        node: &Node,
        spot: TextSpot,
        frame: &Frame,
        owner: Option<usize>,
    ) {
        if node.has_flag("hide") || node.is_yes("hide") {
            self.tally
                .add(Severity::Info, "hidden text(s) were not drawn");
            return;
        }
        if content.trim().is_empty() {
            self.tally
                .add(Severity::Info, "empty text(s) were not drawn");
            return;
        }
        let Some(layer_name) = node.child("layer").and_then(|l| l.str_at(0)) else {
            self.tally.add(Severity::Dropped, "text(s) without a layer");
            return;
        };
        let Some(layer) = self.layer_index(layer_name) else {
            self.tally.add(
                Severity::Dropped,
                "text(s) on a layer the board does not list",
            );
            return;
        };
        // As with drawings, a read for a package or a picture takes paste only when a layer
        // mapping asks for it.
        let supported = match self.layers.get(layer).map(|l| l.kind) {
            Some(LayerKind::Silkscreen | LayerKind::Copper | LayerKind::SolderMask) => true,
            Some(LayerKind::Paste) => !self.step || self.mapped_layers.contains(&layer),
            _ => self.annotates(layer),
        };
        if !supported {
            self.tally.add(
                Severity::Dropped,
                format!(
                    "text(s) on layer {layer_name} (only silkscreen and copper texts are read)"
                ),
            );
            return;
        }
        let effects = node.child("effects");
        let font = effects.and_then(|e| e.child("font"));
        let size = font.and_then(|f| f.child("size"));
        let stated_height = size.and_then(|s| s.num(0)).filter(|h| *h > 0.0);
        if size.is_some() && stated_height.is_none() {
            self.tally.add(
                Severity::Warning,
                "text(s) with an unreadable size were drawn 1 mm high",
            );
        }
        let height = stated_height.unwrap_or(1.0);
        // `(size HEIGHT WIDTH)`: our board k10-text-width shows which is which.
        let width = font
            .and_then(|f| f.child("size"))
            .and_then(|s| s.num(1))
            .filter(|w| *w > 0.0 && (*w - height).abs() > 1e-9);
        let (bold, italic) =
            font.map_or((false, false), |f| (f.is_yes("bold"), f.is_yes("italic")));
        // Preserve the file thickness for placement; the renderer clamps only the pen.
        // Zero requests the font default pen while retaining zero layout thickness.
        // Our CC0 STEP sweep distinguishes this from an explicit size/8 or size/5.
        let thickness = font
            .and_then(|f| f.child("thickness"))
            .and_then(|t| t.num(0))
            .filter(|t| *t > 0.0)
            .unwrap_or(0.0);
        let mut text_font = TextFont::Stroke {
            width: thickness,
            font: match (bold, italic) {
                (false, false) => board_model::StrokeFont::KiCad,
                (true, false) => board_model::StrokeFont::KiCadBold,
                (false, true) => board_model::StrokeFont::KiCadItalic,
                (true, true) => board_model::StrokeFont::KiCadBoldItalic,
            },
        };
        if let Some(face) = font.and_then(|f| f.child("face")).and_then(|f| f.str_at(0)) {
            if face != "KiCad Font" {
                text_font =
                    self.embedded_font(face, bold, italic)
                        .unwrap_or_else(|| TextFont::TrueType {
                            name: face.to_owned(),
                            bold,
                            italic,
                        });
            }
        }
        let justify = effects.and_then(|e| e.child("justify"));
        let has = |w: &str| justify.is_some_and(|j| j.has_flag(w));
        let mirrored = has("mirror");
        // KiCad anchors a text by the middle of its box unless told otherwise, each line
        // justified on its own; the model carries the justification and the overlay resolves it
        // from the letters it draws. For a mirrored text it is in the text's own frame (the end
        // its letters start from), as the Gerber export shows.
        let anchor = TextAnchor {
            horizontal: if has("left") {
                HorizontalAnchor::Left
            } else if has("right") {
                HorizontalAnchor::Right
            } else {
                HorizontalAnchor::Center
            },
            vertical: if has("top") {
                VerticalAnchor::Top
            } else if has("bottom") {
                VerticalAnchor::Bottom
            } else {
                VerticalAnchor::Center
            },
        };
        // KiCad spaces the lines of an outline font by this value, and those of its stroke
        // font not.
        let spacing = node
            .child("effects")
            .and_then(|e| e.child("font"))
            .filter(|_| matches!(text_font, TextFont::TrueType { .. }))
            .and_then(|f| f.child("line_spacing"))
            .and_then(|s| s.num(0))
            .filter(|s| *s > 0.0 && *s <= 100.0);
        let line_pitch = Some(KICAD_LINE_PITCH * spacing.unwrap_or(1.0));
        // A footprint's text is drawn readable: KiCad's STEP export turns one whose angle lies in
        // (90, 270] a half turn about its anchor, justification unchanged. A board text is drawn
        // at its angle as stored, and so is a footprint text with `(unlocked yes)`
        // (docs/kicad-text-metrics.md, "Footprint texts read upright").
        let rotation_deg = if owner.is_some() && !node.is_yes("unlocked") {
            upright_angle(spot.angle)
        } else {
            spot.angle
        };
        let at = frame.point(spot.x, spot.y);
        self.texts.push(Text {
            layer,
            at,
            content: content.to_string(),
            height,
            width,
            rotation_deg,
            mirrored,
            anchor,
            line_pitch,
            wrap_width: None,
            font: text_font,
            knockout_shape: None,
            knockout_frame: None,
            knockout: node.child("layer").is_some_and(|l| l.has_flag("knockout"))
                || node.is_yes("knockout"),
            knockout_margin: None,
            // A footprint's text stays with its part in a conversion. A package keeps it loose:
            // there a part that is not fitted takes its texts with it, and KiCad still prints
            // the silkscreen of such a part.
            component: owner.filter(|_| !self.step),
        });
        let shown = self.shown_layer_names.get(layer_name);
        let shown = self.copies.of(shown.map_or(layer_name, String::as_str));
        self.sources.push((content.to_string(), owner, shown));
    }

    fn lost_text(&mut self) {
        self.tally.add(
            Severity::Dropped,
            "text(s) with an unreadable position or content (omitted)",
        );
    }

    fn barcode(&mut self, node: &Node) {
        let Some(layer_name) = node.child("layer").and_then(|l| l.str_at(0)) else {
            self.tally
                .add(Severity::Dropped, "barcode(s) without a layer");
            return;
        };
        let Some(layer) = self.layer_index(layer_name) else {
            self.tally
                .add(Severity::Dropped, "barcode(s) on an unknown layer");
            return;
        };
        if !matches!(
            self.layers.get(layer).map(|l| (l.kind, l.side)),
            Some((LayerKind::Silkscreen | LayerKind::Copper, _))
                | Some((LayerKind::SolderMask, Some(_)))
        ) {
            let words = "barcode(s) on an unsupported layer";
            self.tally.add(Severity::Dropped, words);
            self.kept.barcode(node, Some(layer), None, words);
            return;
        }
        let mirrored = self
            .layers
            .get(layer)
            .is_some_and(|l| l.side == Some(Side::Bottom));
        let barcode = match crate::barcode::read(node, mirrored, &mut self.barcode_budget) {
            Ok(b) => b,
            Err(message) => {
                self.tally.add(Severity::Dropped, message);
                self.kept.barcode(node, Some(layer), None, message);
                return;
            }
        };
        let symbol_bounds = outline::polygon(&[
            barcode
                .frame
                .point(-barcode.width / 2.0, -barcode.height / 2.0),
            barcode
                .frame
                .point(barcode.width / 2.0, -barcode.height / 2.0),
            barcode
                .frame
                .point(barcode.width / 2.0, barcode.height / 2.0),
            barcode
                .frame
                .point(-barcode.width / 2.0, barcode.height / 2.0),
        ]);
        let modules = if barcode.knockout {
            Vec::new()
        } else {
            barcode.modules.clone()
        };
        for contour in modules {
            match self.layers.get(layer).map(|l| (l.kind, l.side)) {
                Some((LayerKind::Silkscreen, _)) => self.graphics.push(Graphic::Area {
                    layer,
                    contour,
                    holes: Vec::new(),
                    owner: None,
                }),
                Some((LayerKind::Copper, _)) => {
                    // We have no test board that says which net a barcode on copper is on.
                    self.nets_stated = false;
                    self.copper_shape(layer, Shape::Poly(contour), 0.0, true, None)
                }
                Some((LayerKind::SolderMask, Some(side))) => {
                    self.mask_shape(side, Shape::Poly(contour), 0.0, true)
                }
                _ => {
                    self.tally
                        .add(Severity::Dropped, "barcode(s) on an unsupported layer");
                    return;
                }
            }
        }
        if barcode.show_text || barcode.knockout {
            // Measured default-pen caption anchor: 1 mm below the symbol,
            // plus 0.761848 mm at the stored 1.27 mm text height.
            let at = barcode.frame.point(
                0.0,
                barcode.height / 2.0 + 1.0 + barcode.text_height * 0.59988,
            );
            let content = if barcode.show_text {
                barcode.text
            } else {
                String::new()
            };
            self.sources
                .push((content.clone(), None, layer_name.to_string()));
            self.texts.push(Text {
                layer,
                at,
                content,
                height: barcode.text_height,
                width: None,
                rotation_deg: barcode.angle,
                mirrored,
                anchor: TextAnchor {
                    horizontal: HorizontalAnchor::Center,
                    vertical: VerticalAnchor::Center,
                },
                line_pitch: Some(KICAD_LINE_PITCH),
                wrap_width: None,
                font: TextFont::Stroke {
                    width: 0.0,
                    font: board_model::StrokeFont::KiCad,
                },
                knockout: barcode.knockout,
                knockout_margin: None,
                knockout_frame: None,
                knockout_shape: barcode.knockout.then_some(board_model::TextKnockout {
                    bounds: symbol_bounds,
                    holes: barcode.modules,
                    margin: barcode.height / 10.0,
                }),
                component: None,
            });
        }
    }

    /// Dimension reference geometry comes from the saved CC0 k10-dims-tables points
    /// and styles. STEP has its own omission policy at the dispatch boundary.
    fn dimension(&mut self, node: &Node) {
        // KiCad 4 and 5 saved each line of a dimension, and no type.
        let saved = self.old && node.child("type").is_none();
        let lines = if saved {
            crate::dimensions::saved_lines(node)
        } else {
            crate::dimensions::lines(node)
        };
        let Some(lines) = lines else {
            self.tally.add(
                Severity::Dropped,
                "dimension(s) with unsupported styles or unreadable geometry",
            );
            return;
        };
        let Some(layer) = node.child("layer") else {
            self.tally
                .add(Severity::Dropped, "dimension(s) without a layer");
            return;
        };
        let (first_graphic, first_copper, first_mask, first_text) = (
            self.graphics.len(),
            self.copper.len(),
            self.mask_openings.len(),
            self.texts.len(),
        );
        let strokes = lines.len();
        for (a, b, width) in lines {
            let number = |v: f64| Node::Atom(v.to_string().into());
            let line = Node::List(vec![
                Node::Atom("gr_line".into()),
                Node::List(vec![Node::Atom("start".into()), number(a.0), number(a.1)]),
                Node::List(vec![Node::Atom("end".into()), number(b.0), number(b.1)]),
                Node::List(vec![Node::Atom("width".into()), number(width)]),
                layer.clone(),
            ]);
            self.graphic_item("line", &line, &Frame::IDENTITY, None, DrawnAs::Made);
        }
        let drawn_graphics = self.graphics.len();
        if let Some(text) = node.child("gr_text") {
            if let (Some(content), Some(spot)) = (text.str_at(0), Self::text_spot(text)) {
                self.text(content, text, spot, &Frame::IDENTITY, None);
            } else {
                self.tally.add(
                    Severity::Dropped,
                    "dimension text(s) with unreadable positions",
                );
            }
        }
        if saved {
            self.tally.add(
                Severity::Info,
                "KiCad 5 dimension(s) drawn from their saved lines and text; KiCad 6 and newer compute a dimension again and may draw or word it otherwise",
            );
            return;
        }
        if drawn_graphics == first_graphic
            && self.copper.len() == first_copper
            && self.mask_openings.len() == first_mask
        {
            return;
        }
        // A dimension can be written again when all of it is in drawings and texts.
        let layer_index = layer.str_at(0).and_then(|name| self.layer_index(name));
        let record = layer_index.and_then(|index| {
            let drawing = self.layers.get(index).map(|l| l.kind) == Some(LayerKind::Silkscreen)
                || self.annotates(index);
            let text = (self.texts.len() > first_text).then_some(first_text);
            let complete = drawing
                && drawn_graphics.checked_sub(first_graphic) == Some(strokes)
                && (text.is_some() || node.child("gr_text").is_none());
            let mut record = complete
                .then(|| crate::dimensions::record(node, |x, y| Frame::IDENTITY.point(x, y)))
                .flatten()?;
            record.layer = index;
            record.graphics = (first_graphic..drawn_graphics).collect();
            record.text = text;
            Some(record)
        });
        let pointing = matches!(
            node.child("type").and_then(|n| n.str_at(0)),
            Some("radial" | "leader")
        );
        let (follows, connector) = if record.is_some() {
            (
                "dimension(s) are drawn as lines, arrows, and text that do not follow the board when it changes",
                "radial and leader dimension(s) are drawn without the line to their text and without a frame around it (omitted)",
            )
        } else {
            (
                "dimension(s) on copper, mask, or other layers are now fixed shapes that do not follow the board when it changes",
                "radial and leader dimension(s) on copper, mask, or other layers lost the line to their text and any frame around it (omitted)",
            )
        };
        self.tally.add(Severity::Warning, follows);
        if pointing {
            self.tally.add(Severity::Dropped, connector);
        }
        self.dimensions.extend(record);
    }

    /// Tables saved by our CC0 KiCad 10 probe: cells give their own bounds.
    fn table(&mut self, node: &Node) {
        // Each line and each cell gets a copy, so only what they read is kept.
        let layer = node.child("layer").and_then(|layer| {
            let name = layer.str_at(0).filter(|n| self.layer_index(n).is_some())?;
            let mut items = vec![Node::Atom("layer".into()), Node::Str(name.into())];
            if layer.has_flag("knockout") {
                items.push(Node::Atom("knockout".into()));
            }
            Some(Node::List(items))
        });
        let Some(layer) = layer else {
            self.tally.add(
                Severity::Dropped,
                "table(s) without a layer of the board (omitted)",
            );
            return;
        };
        let Some(cells) = node.child("cells") else {
            self.tally.add(Severity::Dropped, "table(s) without cells");
            return;
        };
        let cells: Vec<_> = cells.children("table_cell").collect();
        let bounds: Vec<_> = cells
            .iter()
            .filter_map(|c| Some((c.child("start")?.pair()?, c.child("end")?.pair()?)))
            .collect();
        if bounds.len() != cells.len() || bounds.is_empty() {
            self.tally
                .add(Severity::Dropped, "table(s) with unreadable cell bounds");
            return;
        }
        let xmin = bounds
            .iter()
            .map(|(a, b)| a.0.min(b.0))
            .fold(f64::INFINITY, f64::min);
        let xmax = bounds
            .iter()
            .map(|(a, b)| a.0.max(b.0))
            .fold(f64::NEG_INFINITY, f64::max);
        let ymin = bounds
            .iter()
            .map(|(a, b)| a.1.min(b.1))
            .fold(f64::INFINITY, f64::min);
        let ymax = bounds
            .iter()
            .map(|(a, b)| a.1.max(b.1))
            .fold(f64::NEG_INFINITY, f64::max);
        let border = node.child("border");
        let separators = node.child("separators");
        let header_y = node
            .child("row_heights")
            .and_then(|n| n.num(0))
            .map(|h| ymin + h);
        const PATTERNED: &str = "table stroke(s) with a non-solid style were drawn solid";
        let mut patterned = 0usize;
        for style in [border, separators].into_iter().flatten() {
            if style
                .child("stroke")
                .and_then(|n| n.child("type"))
                .and_then(|n| n.str_at(0))
                .is_some_and(|t| !matches!(t, "default" | "solid"))
            {
                patterned = patterned.saturating_add(1);
                self.tally.add(Severity::Warning, PATTERNED);
            }
        }
        let start = self.lengths();
        let (mut whole, mut texts) = (true, 0usize);
        let mut flat = 0usize;
        let mut edges = std::collections::BTreeSet::new();
        for (cell, (a, b)) in cells.iter().zip(bounds) {
            let left = a.0.min(b.0);
            let right = a.0.max(b.0);
            let top = a.1.min(b.1);
            let bottom = a.1.max(b.1);
            // A cell that a merged one covers says `(span 0 0)`. KiCad 10.0.9 draws no line
            // round it (a table of our own with two cells merged, exported to Gerber).
            let covered = cell.child("span").and_then(Node::pair) == Some((0.0, 0.0));
            let sides = [
                (left, top, right, top, top == ymin, true),
                (left, bottom, right, bottom, bottom == ymax, true),
                (left, top, left, bottom, left == xmin, false),
                (right, top, right, bottom, right == xmax, false),
            ];
            for (x1, y1, x2, y2, external, horizontal) in sides.into_iter().filter(|_| !covered) {
                let header = !external
                    && horizontal
                    && header_y == Some(y1)
                    && border.is_some_and(|n| n.is_yes("header"));
                let style = if external || header {
                    border
                } else {
                    separators
                };
                let flag = if header {
                    "header"
                } else if external {
                    "external"
                } else if horizontal {
                    "rows"
                } else {
                    "cols"
                };
                if !style.is_some_and(|n| n.is_yes(flag)) {
                    continue;
                }
                let Some(width) = style.and_then(Self::stroke_width) else {
                    self.tally.add(
                        Severity::Dropped,
                        "table border segment(s) with unreadable widths",
                    );
                    continue;
                };
                if !edges.insert((
                    x1.to_bits(),
                    y1.to_bits(),
                    x2.to_bits(),
                    y2.to_bits(),
                    width.to_bits(),
                )) {
                    continue;
                }
                if width == 0.0 {
                    self.tally.add(Severity::Info, TABLE_NO_WIDTH);
                    flat = flat.saturating_add(1);
                    continue;
                }
                let number = |v: f64| Node::Atom(v.to_string().into());
                let line = Node::List(vec![
                    Node::Atom("gr_line".into()),
                    Node::List(vec![Node::Atom("start".into()), number(x1), number(y1)]),
                    Node::List(vec![Node::Atom("end".into()), number(x2), number(y2)]),
                    Node::List(vec![Node::Atom("width".into()), number(width)]),
                    layer.clone(),
                ]);
                self.graphic_item("line", &line, &Frame::IDENTITY, None, DrawnAs::Made);
            }
            if cell.str_at(0).is_none() {
                self.tally
                    .add(Severity::Dropped, "table cell(s) without readable text");
                continue;
            }
            // A cell is a text box without a border: it wraps and turns as one does.
            let mut cell_node = (*cell).clone();
            if let Node::List(items) = &mut cell_node {
                items.retain(|n| n.head() != Some("layer"));
                items.push(layer.clone());
                if cell.child("margins").is_none() {
                    let half = || Node::Atom("0.5".into());
                    items.push(Node::List(vec![
                        Node::Atom("margins".into()),
                        half(),
                        half(),
                        half(),
                        half(),
                    ]));
                }
            }
            if self
                .read_text_box(&cell_node, &Frame::IDENTITY, None, None)
                .is_none()
            {
                whole = false;
                self.tally.add(
                    Severity::Dropped,
                    "table cell(s) with invalid corners or margins (their text is omitted)",
                );
            } else if cell.str_at(0).is_some_and(|text| !text.trim().is_empty()) {
                // A text without letters is not drawn.
                texts = texts.saturating_add(1);
            }
        }
        if !self.kept.on() {
            return;
        }
        // It is a table again only when all that draws it is among the drawings and texts.
        let end = self.lengths();
        let drawn = end.graphics.checked_sub(start.graphics) == Some(edges.len())
            && end.texts.checked_sub(start.texts) == Some(texts)
            && (end.copper, end.mask_openings) == (start.copper, start.mask_openings);
        let parts = (
            (start.graphics..end.graphics).collect(),
            (start.texts..end.texts).collect(),
        );
        let index = self.named_layer(node).filter(|_| whole && drawn);
        let kept = index.is_some_and(|index| {
            let said = [(patterned, PATTERNED), (flat, TABLE_NO_WIDTH)];
            self.kept.table(node, index, parts, said)
        });
        if !kept {
            self.tally.add(
                Severity::Info,
                "table(s) with a setting that we do not know, or on a layer without drawings, are \
                 now single lines and texts: their columns, rows, and merged cells are omitted",
            );
        }
    }

    /// The embedded font a text's `face` names, in the style the text asks for or else the
    /// closest the board has, handed over once.
    fn embedded_font(&mut self, face: &str, bold: bool, italic: bool) -> Option<TextFont> {
        let exact = self
            .embedded
            .iter()
            .position(|e| e.answers_to(face) && e.font.bold == bold && e.font.italic == italic);
        let synthetic = italic
            .then(|| {
                self.embedded
                    .iter()
                    .position(|e| e.answers_to(face) && e.font.bold == bold && !e.font.italic)
            })
            .flatten();
        let i = exact
            .or(synthetic)
            .or_else(|| self.embedded.iter().position(|e| e.answers_to(face)))?;
        let e = self.embedded.get(i)?;
        if exact.is_none() && synthetic.is_none() {
            let face_name = if e.font.style.is_empty() {
                "embedded".to_string()
            } else {
                format!("embedded {}", e.font.style)
            };
            self.tally.add(
                Severity::Warning,
                format!(
                    "text(s) set in the font \"{face}\" in a style the board does not embed were drawn in the {face_name} face"
                ),
            );
        }
        if exact.is_none() && synthetic.is_some() {
            self.tally.add(Severity::Info, format!(
                "text(s) set in the font \"{face}\" use a synthetic oblique of the embedded upright face"
            ));
        }
        // The font is named by its own family, not by the spelling the text used, so a font that
        // texts call by several names is handed over once.
        let tf = TextFont::TrueType {
            name: self.copies.of(&e.font.family),
            bold: e.font.bold,
            italic: e.font.italic || synthetic.is_some() && exact.is_none(),
        };
        if self.fonts_unused.get(i).copied().unwrap_or(false) {
            self.fonts_used.push(e.font.clone());
            if let Some(flag) = self.fonts_unused.get_mut(i) {
                *flag = false;
            }
        }
        Some(tf)
    }

    /// Geometry from our CC0 k10-text-box, saved by KiCad 10.0.8.
    fn text_box(&mut self, n: &Node, f: &Frame, owner: Option<usize>, name: Option<&str>) {
        if self.read_text_box(n, f, owner, name).is_none() {
            self.tally.add(
                Severity::Dropped,
                "text box(es) with invalid corners, margins, or stroke",
            );
        }
    }

    fn read_text_box(
        &mut self,
        n: &Node,
        f: &Frame,
        owner: Option<usize>,
        name: Option<&str>,
    ) -> Option<()> {
        let mut points: Vec<Point> = if let Some(pts) = n.child("pts") {
            pts.children("xy")
                .take(5)
                .map(|p| place(f, p))
                .collect::<Option<_>>()?
        } else {
            let (x0, y0) = n.child("start")?.pair()?;
            let (x1, y1) = n.child("end")?.pair()?;
            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                .map(|(x, y)| f.point(x, y))
                .to_vec()
        };
        // `(start)` and `(end)` name the box before its text is turned: KiCad 10.0.9 keeps
        // the box there and turns the text in it by `angle`, margins and all. A box at another
        // angle is saved with its four `pts`.
        if n.child("pts").is_none() {
            let angle = match n.child("angle") {
                Some(a) => a.num(0)?.rem_euclid(360.0),
                None => 0.0,
            };
            let quarters = (angle / 90.0).round();
            if (angle - quarters * 90.0).abs() > 1e-6 {
                self.tally.add(
                    Severity::Dropped,
                    "text box(es) at an angle without the corners of that angle: the turn is omitted",
                );
            } else if points.len() == 4 {
                points.rotate_right(quarters as usize % 4);
            }
        }
        let [a, b, c, d] = points.as_slice() else {
            return None;
        };
        let width = crate::geom::dist(*a, *b);
        let height = crate::geom::dist(*a, *d);
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let u = Point {
            x: (b.x - a.x) / width,
            y: (b.y - a.y) / width,
        };
        let v = Point {
            x: (d.x - a.x) / height,
            y: (d.y - a.y) / height,
        };
        if (u.x * v.x + u.y * v.y).abs() > 1e-6
            || (c.x - b.x - d.x + a.x).abs() > 0.001
            || (c.y - b.y - d.y + a.y).abs() > 0.001
        {
            return None;
        }
        let margins = n.child("margins")?;
        let [left, top, right, bottom] = [0, 1, 2, 3].map(|i| margins.num(i).filter(|v| *v >= 0.0));
        let (left, top, right, bottom) = (left?, top?, right?, bottom?);
        if left + right >= width || top + bottom >= height {
            return None;
        }
        let spacing = match n
            .child("effects")
            .and_then(|e| e.child("font"))
            .and_then(|f| f.child("line_spacing"))
        {
            Some(s) => s.num(0).filter(|s| *s > 0.0 && *s <= 100.0)?,
            None => 1.0,
        };
        let pen = Self::stroke_width(n)?;
        let layer_name = n.child("layer")?.str_at(0)?;
        let layer = self.layer_index(layer_name)?;
        let contour = outline::polygon(&points);
        let border = n.is_yes("border");
        // Native text-box backgrounds are knockout text, not a separate fill token.
        if n.child("fill").is_some() {
            self.tally.add(
                Severity::Dropped,
                "text box fill token(s) not accepted by KiCad",
            );
        }
        if border && pen == 0.0 {
            self.tally.add(Severity::Info, TEXT_BOX_NO_WIDTH);
        } else if border {
            let shape = Shape::Poly(contour);
            let kind = self.layers.get(layer)?.kind;
            match kind {
                _ if kind == LayerKind::Silkscreen || self.annotates(layer) => {
                    let (contour, holes) = text_box_border(*a, u, v, width, height, pen);
                    self.graphics.push(Graphic::Area {
                        layer,
                        contour,
                        holes,
                        owner: self.copies.some(name),
                    });
                }
                LayerKind::Copper => {
                    // Nor which net the border of a text box is on.
                    self.nets_stated = false;
                    self.copper_shape(layer, shape, pen, false, None)
                }
                _ => self.tally.add(
                    Severity::Dropped,
                    "text box border(s) on an unsupported layer",
                ),
            }
        }
        if let Some(stroke) = n
            .child("stroke")
            .and_then(|s| s.child("type"))
            .and_then(|s| s.str_at(0))
        {
            if !matches!(stroke, "default" | "solid") {
                self.tally.add(
                    Severity::Warning,
                    "text box border(s) drawn solid instead of patterned",
                );
            }
        }
        let justify = n.child("effects").and_then(|e| e.child("justify"));
        let has = |s| justify.is_some_and(|j| j.has_flag(s));
        // Our STEP probes with border widths 0, 0.3 and 0.6 mm place start/end
        // boxes half the stored border width outward at left/right justification,
        // even with the border disabled. The rotated pts box has no such shift.
        let side_offset = if n.child("pts").is_none() {
            pen / 2.0
        } else {
            0.0
        };
        let x = if has("left") {
            left - side_offset
        } else if has("right") {
            width - right + side_offset
        } else {
            (width + left - right) / 2.0
        };
        let y = if has("top") {
            top
        } else if has("bottom") {
            height - bottom
        } else {
            (height + top - bottom) / 2.0
        };
        let at = Point {
            x: a.x + x * u.x + y * v.x,
            y: a.y + x * u.y + y * v.y,
        };
        let angle = u.y.atan2(u.x).to_degrees();
        let before = self.texts.len();
        self.text(
            n.str_at(0)?,
            n,
            TextSpot {
                x: at.x,
                y: -at.y,
                angle,
            },
            &Frame::IDENTITY,
            owner,
        );
        if let Some(text) = self.texts.get_mut(before) {
            text.rotation_deg = angle;
            if text.knockout {
                text.knockout_frame = Some(outline::polygon(&points));
            }
            text.wrap_width = Some(width - left - right);
            text.line_pitch = Some(KICAD_LINE_PITCH * spacing);
        }
        Some(())
    }

    fn text_spot(node: &Node) -> Option<TextSpot> {
        let at = node.child("at")?;
        Some(TextSpot {
            x: at.num(0)?,
            y: at.num(1)?,
            angle: at.num(2).unwrap_or(0.0),
        })
    }

    // -----------------------------------------------------------------------------------------
    // Copper
    // -----------------------------------------------------------------------------------------

    /// The layer of a track or drawing, and the sides where it also opens the solder mask.
    /// KiCad saves such an item with `(layers "F.Cu" "F.Mask")` in place of `(layer ...)`.
    fn item_layers(n: &Node) -> Option<(&str, [bool; 2])> {
        if let Some(name) = n.child("layer").and_then(|l| l.str_at(0)) {
            return Some((name, [false; 2]));
        }
        let names = n.child("layers")?.args();
        let named = |side: &str| {
            names
                .iter()
                .filter_map(Node::text)
                .any(|l| l == side || l == "*.Mask")
        };
        let copper = names
            .iter()
            .filter_map(Node::text)
            .find(|l| l.ends_with(".Cu"))?;
        Some((copper, ["F.Mask", "B.Mask"].map(named)))
    }

    /// The mask openings over a track or a filled or stroked copper shape that names a mask
    /// layer: KiCad 10.0.9 plots its shape wider by the item's `solder_mask_margin` on each
    /// side, else by the board's (our own lines and arcs, exported to Gerber).
    fn open_over(&mut self, n: &Node, faces: [bool; 2], shape: &Shape, width: f64, filled: bool) {
        let margin = n
            .child("solder_mask_margin")
            .and_then(|m| m.num(0))
            .filter(|m| m.is_finite())
            .unwrap_or(self.board_mask);
        let width = (width + 2.0 * margin).max(0.0);
        for (open, side) in faces.into_iter().zip([Side::Top, Side::Bottom]) {
            if open {
                self.mask_shape(side, shape.clone(), width, filled);
            }
        }
    }

    fn segment(&mut self, n: &Node) {
        let (Some(a), Some(b), Some((layer_name, mask))) = (
            n.child("start").and_then(Node::pair),
            n.child("end").and_then(Node::pair),
            Self::item_layers(n),
        ) else {
            self.tally
                .add(Severity::Dropped, "track(s) with unreadable numbers");
            return;
        };
        let Some(layer) = self.layer_index(layer_name) else {
            self.tally.add(
                Severity::Dropped,
                "track(s) on a layer the board does not list",
            );
            return;
        };
        let Some(width) = Self::stroke_width(n) else {
            self.tally
                .add(Severity::Dropped, "track(s) with unreadable numbers");
            return;
        };
        let f = Frame::IDENTITY;
        let (from, to) = (f.point(a.0, a.1), f.point(b.0, b.1));
        self.open_over(n, mask, &Shape::Line(from, to), width, false);
        if width == 0.0 {
            self.tally.add(Severity::Dropped, NO_WIDTH);
            return;
        }
        let net = self.stated_net(n, false);
        self.copper.push(CopperItem::Track {
            layer,
            from,
            to,
            width,
            net,
        });
    }

    /// A track arc. One whose three points are the same is a dot of its width, as KiCad 10.0.9
    /// plots it (`k10-zero-strokes`).
    fn track_arc(&mut self, n: &Node) {
        let f = Frame::IDENTITY;
        let pts = (
            n.child("start").and_then(|c| place(&f, c)),
            n.child("mid").and_then(|c| place(&f, c)),
            n.child("end").and_then(|c| place(&f, c)),
            Self::item_layers(n),
        );
        let (Some(s), Some(m), Some(e), Some((layer_name, mask))) = pts else {
            self.tally
                .add(Severity::Dropped, "track arc(s) with unreadable numbers");
            return;
        };
        let Some(layer) = self.layer_index(layer_name) else {
            self.tally.add(
                Severity::Dropped,
                "track arc(s) on a layer the board does not list",
            );
            return;
        };
        let Some(width) = Self::stroke_width(n) else {
            self.tally
                .add(Severity::Dropped, "track arc(s) with unreadable numbers");
            return;
        };
        let arc = arc_through(s, m, e);
        let shape = arc.map_or(Shape::Line(s, e), Shape::Arc);
        self.open_over(n, mask, &shape, width, false);
        if width == 0.0 {
            self.tally.add(Severity::Dropped, NO_WIDTH);
            return;
        }
        if arc.is_none() && (s != m || m != e) {
            self.tally.add(
                Severity::Warning,
                "track arc(s) with all three points on one line were read as straight tracks",
            );
        }
        let net = self.stated_net(n, false);
        match arc {
            Some(a) => {
                let (start_deg, end_deg) = a.ccw_angles();
                self.copper.push(CopperItem::TrackArc {
                    layer,
                    center: a.center,
                    radius: a.radius,
                    start_deg,
                    end_deg,
                    width,
                    net,
                });
            }
            None => self.copper.push(CopperItem::Track {
                layer,
                from: s,
                to: e,
                width,
                net,
            }),
        }
    }

    fn via(&mut self, n: &Node) {
        let (Some(at), Some(size), Some(drill)) = (
            n.child("at").and_then(Node::pair),
            n.child("size").and_then(|s| s.num(0)),
            n.child("drill").and_then(|s| s.num(0)),
        ) else {
            self.tally
                .add(Severity::Dropped, "via(s) with unreadable numbers");
            return;
        };
        self.lost_machining(n);
        // A blind, buried, or micro via joins only the layers it names; any other via runs
        // through the whole board whatever it lists.
        let layers = layer_list::via_span(n, &self.layers);
        if (n.has_flag("blind") || n.has_flag("micro")) && layers.is_none() {
            self.tally.add(
                Severity::Warning,
                "blind or micro via(s) whose layers are not two different copper layers of \
                 the board were read as through vias",
            );
        } else if n.has_flag("buried") && layers.is_none() {
            self.tally.add(
                Severity::Warning,
                "buried via(s) whose layers are not two different copper layers of the board \
                 were read as through vias",
            );
        }
        if n.child("tenting")
            .is_some_and(|flags| flags.child("front").is_none() && flags.child("back").is_none())
        {
            self.tally.add(
                Severity::Info,
                "legacy via tenting overrides drawn covered, matching KiCad 10 STEP",
            );
        }
        // The via's own `(tenting ...)`, else the board's default; `None` when neither says.
        let tented = n
            .child("tenting")
            .map(|flags| {
                // KiCad 10 STEP honors nested side overrides only. Legacy bare
                // words (including `none`) leave both sides covered. A side that says `none`
                // follows the board (`vias_without_a_word_follow_the_board`).
                let [front, back] = self.default_tenting.unwrap_or([true, true]);
                [("front", front), ("back", back)].map(|(side, of_board)| {
                    match flags.child(side).and_then(|n| n.str_at(0)) {
                        Some("no") => false,
                        Some("none") => of_board,
                        _ => true,
                    }
                })
            })
            .or(self.default_tenting)
            .map_or([None, None], |[front, back]| [Some(front), Some(back)]);
        let flag = |node: Option<&Node>| match node.and_then(|n| n.str_at(0)) {
            Some("yes") => Some(true),
            Some("no") => Some(false),
            _ => None,
        };
        // Each side of a via's own `(covering ...)` and `(plugging ...)` (`k10-via-protection`).
        let sides = |what: &str| {
            ["front", "back"].map(|side| flag(n.child(what).and_then(|p| p.child(side))))
        };
        let protection = board_model::ViaProtection {
            filled: flag(n.child("filling")),
            capped: flag(n.child("capping")),
            plugged: sides("plugging"),
            covered: sides("covering"),
        };
        let net = self.stated_net(n, false);
        let rings = self.rings_of(n, layers, size);
        if !rings.is_empty() {
            self.via_rings.insert(self.copper.len(), rings);
        }
        self.edge_pads.push(Frame::IDENTITY.point(at.0, at.1));
        self.copper.push(CopperItem::Via {
            protection,
            net,
            at: Frame::IDENTITY.point(at.0, at.1),
            diameter: size,
            drill,
            tented,
            mask_expansion: [None, None],
            layers,
        });
    }

    /// The copper layers where a via's `padstack` gives its ring a size other than `size`, the
    /// via's own, which is the size on `F.Cu`. In the mode `front_inner_back` the entry `Inner`
    /// stands for every inner layer; in the mode `custom` each entry names its layer. KiCad saves
    /// both forms, and our writer gives `custom`, with the drill's size where there is no ring.
    fn rings_of(
        &mut self,
        via: &Node,
        span: Option<(usize, usize)>,
        size: f64,
    ) -> Vec<(usize, f64)> {
        let Some(stack) = via.child("padstack") else {
            return Vec::new();
        };
        let by_group = match stack.child("mode").and_then(|m| m.str_at(0)) {
            Some("front_inner_back") => true,
            Some("custom") => false,
            _ => return Vec::new(),
        };
        let mut entries: BTreeMap<&str, f64> = BTreeMap::new();
        for entry in stack.children("layer") {
            let size = entry.child("size").and_then(|s| s.num(0));
            match (entry.str_at(0), size.filter(|d| d.is_finite() && *d >= 0.0)) {
                (Some(name), Some(size)) => {
                    entries.insert(name, size);
                }
                _ => self.tally.add(
                    Severity::Dropped,
                    "via stack layer(s) with an unreadable size (omitted; the via's own size is used)",
                ),
            }
        }
        let mut rings: Vec<(usize, f64)> = self
            .by_name
            .iter()
            .filter(|(name, _)| name.ends_with(".Cu") && *name != "F.Cu" && *name != ALL_COPPER)
            .filter(|(_, layer)| span.is_none_or(|(a, z)| (a..=z).contains(*layer)))
            .filter_map(|(name, &layer)| {
                let key = if by_group && name != "B.Cu" {
                    "Inner"
                } else {
                    name.as_str()
                };
                let own = *entries.get(key)?;
                ((own - size).abs() > 1e-9).then_some((layer, own))
            })
            .collect();
        rings.sort_by_key(|(layer, _)| *layer);
        rings
    }

    /// What a pad states beside its copper, mask, and paste, and is not read: an offset in one
    /// layer of its stack, and layers of other kinds that it names.
    fn lost_pad_settings(&mut self, pad: &Node) {
        let off = |entry: &Node| {
            entry
                .child("offset")
                .and_then(Node::pair)
                .is_some_and(|(x, y)| x.abs() > 1e-9 || y.abs() > 1e-9)
        };
        if pad
            .child("padstack")
            .is_some_and(|stack| stack.children("layer").any(off))
        {
            self.tally.add(
                Severity::Dropped,
                "pad(s) with an offset in one layer of their stack (omitted: that layer is centered as the others)",
            );
        }
        let names: Vec<&str> = if self.leaving.is_empty() {
            Vec::new()
        } else {
            self.layers.iter().map(|l| l.name.as_str()).collect()
        };
        // `draw_leaving` draws the pad there.
        let drawn = |name: &str| {
            let on = layer_list::expand(name, &names);
            !on.is_empty()
                && on.iter().all(|name| {
                    self.layer_index(name)
                        .is_some_and(|i| self.leaving.contains(&i))
                })
        };
        let other = |name: &str| {
            !(name.ends_with(".Cu") || name.ends_with(".Mask") || name.ends_with(".Paste"))
                && !drawn(name)
                && !self
                    .layer_index(name)
                    .is_some_and(|i| self.mapped_layers.contains(&i))
        };
        let named = pad.child("layers").map(Node::args).unwrap_or(&[]);
        if named.iter().filter_map(Node::text).any(other) {
            self.tally.add(
                Severity::Dropped,
                "pad(s) that also name layers other than copper, mask, and paste (those layers are omitted)",
            );
        }
    }

    /// The second drilling that a via or a drilled pad states, which the board has no place for.
    fn lost_machining(&mut self, n: &Node) {
        for name in ["backdrill", "front_post_machining", "back_post_machining"] {
            if n.child(name).is_some() {
                self.tally.add(
                    Severity::Dropped,
                    format!(
                        "hole(s) with a `{name}` setting (omitted: the hole is read without it)"
                    ),
                );
            }
        }
    }

    /// A rule area: its outline, its layers, and its five settings, as the file says. `owner` is
    /// the part whose footprint holds it.
    fn keepout(&mut self, zone: &Node, rules: &Node, owner: Option<&str>) {
        let mut outlines = zone.children("polygon");
        let (first, more) = (outlines.next(), outlines.next());
        let contour = first
            .filter(|_| more.is_none())
            .and_then(|p| p.child("pts"))
            .and_then(|p| pts_contour(&Frame::IDENTITY, p));
        let Some(contour) = contour else {
            self.tally.add(
                Severity::Dropped,
                "keep-out zone(s) without one readable outline left out",
            );
            return;
        };
        // Each name once: a name can stand for every layer of the board.
        let names: BTreeSet<&str> = ["layer", "layers"]
            .iter()
            .filter_map(|key| zone.child(key))
            .flat_map(|l| l.args().iter().filter_map(Node::text))
            .collect();
        let mut layers = BTreeSet::new();
        let mut other_layer = false;
        // `F&B.Cu` and `*.Cu` stand for several layers.
        let mut each: Vec<&str> = Vec::new();
        for &name in &names {
            match name {
                "F&B.Cu" => each.extend(["F.Cu", "B.Cu"]),
                "*.Cu" => layers.extend(
                    self.layers
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.kind == LayerKind::Copper && l.name != ALL_COPPER)
                        .map(|(i, _)| i),
                ),
                _ => each.push(name),
            }
        }
        for name in each {
            let copper = self
                .layer_index(name)
                .filter(|&i| self.layers.get(i).map(|l| l.kind) == Some(LayerKind::Copper));
            other_layer |= copper.is_none();
            layers.extend(copper);
        }
        if other_layer {
            self.tally.add(
                Severity::Dropped,
                "keep-out zone layer(s) that are not copper layers of the board left out",
            );
        }
        if layers.is_empty() && !names.is_empty() {
            return;
        }
        let mut setting = |key: &str| {
            let value = rules.child(key)?;
            match value.str_at(0) {
                Some("not_allowed") => Some(true),
                Some("allowed") => Some(false),
                _ => {
                    self.tally.add(
                        Severity::Warning,
                        "keep-out zone setting(s) that are neither allowed nor not_allowed; read \
                         as not stated",
                    );
                    None
                }
            }
        };
        let keepout = board_model::Keepout {
            tracks: setting("tracks"),
            vias: setting("vias"),
            pads: setting("pads"),
            pours: setting("copperpour"),
            parts: setting("footprints"),
            contour,
            holes: Vec::new(),
            layers: layers.into_iter().collect(),
            owner: owner.map(str::to_string),
            // `(name "area")`, as in k10-zone-layers.
            name: zone
                .child("name")
                .and_then(|n| n.str_at(0))
                .filter(|name| !name.is_empty())
                .map(str::to_string),
        };
        let unread = zone.args().iter().filter_map(Node::head).any(|head| {
            !matches!(
                head,
                "layer"
                    | "layers"
                    | "name"
                    | "uuid"
                    | "tstamp"
                    | "hatch"
                    | "connect_pads"
                    | "min_thickness"
                    | "filled_areas_thickness"
                    | "keepout"
                    | "placement"
                    | "fill"
                    | "polygon"
                    | "priority"
                    | "locked"
                    | "net"
                    | "net_name"
            )
        });
        if unread {
            self.tally.add(
                Severity::Info,
                "keep-out zone(s) with another setting that is not kept",
            );
        }
        // Our boards store `(enabled no)`; anything else may place parts, which we do not read.
        let places = zone
            .child("placement")
            .and_then(|p| p.child("enabled"))
            .is_some_and(|e| e.str_at(0) != Some("no"));
        if places {
            self.tally.add(
                Severity::Dropped,
                "keep-out zone placement setting(s) (only what is kept out is read)",
            );
        }
        self.keepouts.push(keepout);
    }

    fn zone(&mut self, n: &Node, owner: Option<&str>) {
        if let Some(rules) = n.child("keepout") {
            // A package shows a finished board, which has no rule areas.
            if self.step {
                self.tally
                    .add(Severity::Dropped, "keep-out zone(s) (they hold no copper)");
            } else {
                self.keepout(n, rules, owner);
            }
            return;
        }
        let net = self.stated_net(n, true);
        let mut filled = 0usize;
        // The layers of the board that have a saved fill, whether we read it or not. Only those: a
        // file may name any number of others.
        let mut with_fill: BTreeSet<&str> = BTreeSet::new();
        let first = self.copper.len();
        // A saved fill that could be copper and that we could not read.
        let mut lost_fill = false;
        for fp in n.children("filled_polygon") {
            let Some(layer_name) = fp
                .child("layer")
                .or_else(|| n.child("layer"))
                .and_then(|l| l.str_at(0))
            else {
                self.tally
                    .add(Severity::Dropped, "zone fill(s) without a layer");
                lost_fill = true;
                continue;
            };
            let Some(layer) = self.layer_index(layer_name) else {
                self.tally.add(
                    Severity::Dropped,
                    "zone fill(s) on a layer the board does not list",
                );
                lost_fill = true;
                continue;
            };
            with_fill.insert(layer_name);
            // A fill on the mask or the silkscreen is a drawn area of that layer: on the mask it
            // is an opening, which lays copper bare.
            let (kind, side) = match self.layers.get(layer) {
                Some(l) => (Some(l.kind), l.side),
                None => (None, None),
            };
            let opening = side.filter(|_| kind == Some(LayerKind::SolderMask));
            let drawn = kind == Some(LayerKind::Silkscreen) || opening.is_some();
            if kind != Some(LayerKind::Copper) && !drawn {
                self.tally.add(
                    Severity::Dropped,
                    format!(
                        "zone fill(s) on layer {layer_name} (only copper, mask, and silkscreen \
                         zones are read)"
                    ),
                );
                continue;
            }
            let Some(split) = fp
                .child("pts")
                .and_then(|p| split_fill(&Frame::IDENTITY, p))
            else {
                self.tally.add(
                    Severity::Dropped,
                    "zone fill piece(s) with unreadable points",
                );
                lost_fill |= kind == Some(LayerKind::Copper);
                continue;
            };
            if let Some(why) = split.kept_whole {
                self.tally.add(
                    Severity::Warning,
                    format!("zone fill(s) kept as the one contour KiCad wrote, because the fill {why} (their holes are not cut out)"),
                );
            }
            if split.orphan_holes > 0 {
                for _ in 0..split.orphan_holes {
                    self.tally.add(
                        Severity::Warning,
                        "hole(s) of a zone fill inside none of its copper pieces were omitted",
                    );
                }
            }
            let whole = split.kept_whole.is_some();
            for piece in split.pieces {
                for (contour, holes) in self.widened(n, piece, whole) {
                    if let Some(side) = opening {
                        self.mask_openings.push(MaskOpening {
                            side,
                            contour,
                            holes,
                        });
                        continue;
                    }
                    if drawn {
                        self.graphics.push(Graphic::Area {
                            layer,
                            contour,
                            holes,
                            owner: self.copies.some(owner),
                        });
                        continue;
                    }
                    filled += 1;
                    self.copper.push(CopperItem::Region {
                        layer,
                        contour,
                        holes,
                        net: self.copies.some(net.as_ref()),
                    });
                }
            }
        }
        let names: Vec<&str> = ["layer", "layers"]
            .iter()
            .filter_map(|key| n.child(key))
            .flat_map(|l| l.args().iter().filter_map(Node::text))
            .collect();
        for name in &names {
            // `*.Mask` stands for the mask of both sides.
            let has_fill = match name.strip_prefix('*') {
                Some(side) => with_fill.iter().any(|l| l.ends_with(side)),
                None => with_fill.contains(name),
            };
            if !has_fill && !name.ends_with(".Cu") {
                self.tally.add(
                    Severity::Dropped,
                    format!("zone(s) on layer {name} with no filled area in the file were omitted"),
                );
            }
        }
        let kept = self.pour(n, self.copies.some(net.as_ref()), first..self.copper.len());
        let copper = self.copper_layers_named(&names);
        // A zone on a mask or silkscreen layer has its note above.
        if filled == 0
            && copper.is_empty()
            && n.child("filled_polygon").is_none()
            && names.iter().all(|name| name.ends_with(".Cu"))
        {
            self.tally.add(
                Severity::Dropped,
                "zone(s) on no copper layer of the board were omitted",
            );
        }
        if filled == 0 && !copper.is_empty() {
            // KiCad 10.0.9 saves a zone it never filled as `(fill …)`, and a zone it filled as
            // `(fill yes …)`, also when nothing was left (`k10-zone-unfilled`).
            let left_empty =
                !lost_fill && !self.old && n.child("fill").is_some_and(|f| f.has_flag("yes"));
            if !left_empty {
                self.unfilled_nets.extend(net.clone());
            }
            let why = if lost_fill {
                ""
            } else if self.old {
                ", saved without a fill"
            } else if left_empty {
                ", left empty by KiCad's fill, for lack of room or of anything of the net to reach"
            } else {
                ", never filled"
            };
            let mut named: Vec<&str> = copper
                .iter()
                .take(MAX_UNFILLED_LAYERS)
                .filter_map(|i| self.layers.get(*i).map(|l| l.name.as_str()))
                .collect();
            if copper.len() > MAX_UNFILLED_LAYERS {
                named.push("more");
            }
            let what = format!(
                "on {}, layer {}{why}",
                net.as_ref()
                    .map_or_else(|| "no net".to_string(), |net| format!("net {net}")),
                named.join(" and ")
            );
            let mut key = (what, kept, lost_fill);
            if self.unfilled.len() >= MAX_UNFILLED && !self.unfilled.contains_key(&key) {
                key.0 = format!("on more nets and layers, whose names are omitted here{why}");
            }
            let count = self.unfilled.entry(key).or_default();
            *count = count.saturating_add(1);
        }
    }

    /// One piece of a zone's saved fill as the copper it stands for. A zone of KiCad 4 or 5
    /// saves the middle of the pen that draws its edge, unless it says
    /// `(filled_areas_thickness no)`, so its copper reaches half the minimum width further.
    /// A piece we cannot widen is kept as saved, with a warning. `whole`: its holes are not
    /// separated.
    fn widened(
        &mut self,
        zone: &Node,
        piece: FillPiece,
        whole: bool,
    ) -> Vec<(Contour, Vec<Contour>)> {
        let as_saved = |piece: FillPiece| vec![(piece.outer, piece.holes)];
        let final_outline = zone
            .child("filled_areas_thickness")
            .is_some_and(|t| t.str_at(0) == Some("no"));
        if !self.old || final_outline {
            return as_saved(piece);
        }
        let half = zone
            .child("min_thickness")
            .and_then(|t| t.num(0))
            .map(|t| t / 2.0);
        let grown = half.filter(|_| !whole).and_then(|half| {
            self.widening
                .allows(&piece.outer, &piece.holes, half)
                .then(|| crate::kicad5::grow(&piece.outer, &piece.holes, half))?
        });
        match grown {
            Some(pieces) => pieces,
            None => {
                self.tally.add(
                    Severity::Warning,
                    "KiCad 5 zone fill piece(s) kept as saved: the half of the minimum width that their edge adds is omitted",
                );
                as_saved(piece)
            }
        }
    }

    /// The copper layers that a zone's layer names stand for, as indexes into `layers`.
    fn copper_layers_named(&self, names: &[&str]) -> BTreeSet<usize> {
        let mut layers = BTreeSet::new();
        // Each name once: `*.Cu` stands for every layer of the board.
        let names: BTreeSet<&str> = names.iter().copied().collect();
        for name in names {
            let named = |l: &Layer| {
                l.kind == LayerKind::Copper
                    && l.name != ALL_COPPER
                    && match name {
                        ALL_COPPER => true,
                        "F&B.Cu" => matches!(l.name.as_str(), "F.Cu" | "B.Cu"),
                        other => l.name == other,
                    }
            };
            layers.extend(
                self.layers
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| named(l))
                    .map(|(i, _)| i),
            );
        }
        layers
    }

    /// Keeps a copper zone as a pour with its settings. `copper` holds its saved fill. Whether it
    /// was kept.
    fn pour(&mut self, n: &Node, net: Option<String>, copper: std::ops::Range<usize>) -> bool {
        let names: Vec<&str> = ["layer", "layers"]
            .iter()
            .filter_map(|key| n.child(key))
            .flat_map(|l| l.args().iter().filter_map(Node::text))
            .collect();
        let layers = self.copper_layers_named(&names);
        // A zone on silk or mask is no pour of copper: its fill is a drawing.
        if layers.is_empty() {
            return false;
        }
        match zones::settings(n) {
            Ok(found) => {
                self.pour_settings.insert(self.pours.len(), found.more);
                self.pours.push(Pour {
                    outline: found.outline,
                    layers,
                    net,
                    fill: PourFill::Solid,
                    copper: copper.collect(),
                    clearance: Some(found.clearance),
                    thermal: Some(found.thermal),
                    min_width: Some(found.min_width),
                    islands: Some(found.islands),
                    priority: Some(found.priority),
                });
                true
            }
            Err(why) => {
                let count = self.zones_left.entry(why).or_default();
                *count = count.saturating_add(1);
                false
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Footprints
    // -----------------------------------------------------------------------------------------

    fn footprint(&mut self, fp: &Node) {
        self.part_shapes.clear();
        self.part_locks = Default::default();
        let at = fp.child("at");
        let (Some(x), Some(y)) = (at.and_then(|a| a.num(0)), at.and_then(|a| a.num(1))) else {
            self.tally.add(
                Severity::Dropped,
                "footprint(s) without a readable position",
            );
            return;
        };
        let angle = at.and_then(|a| a.num(2)).unwrap_or(0.0);
        let frame = Frame::new(x, y, angle);
        let bottom = fp.child("layer").and_then(|l| l.str_at(0)) == Some("B.Cu");
        let designator = fp
            .children("property")
            .find(|p| p.str_at(0) == Some("Reference"))
            .and_then(|p| p.str_at(1))
            .or_else(|| {
                fp.children("fp_text")
                    .find(|t| t.str_at(0) == Some("reference"))
                    .and_then(|t| t.str_at(1))
            })
            .unwrap_or("")
            .to_string();
        let owner = (!designator.is_empty()).then_some(designator.as_str());
        let mut fields: Vec<(String, String)> = fp
            .children("property")
            .filter_map(|p| Some((p.str_at(0)?.to_string(), p.str_at(1)?.to_string())))
            .collect();
        if !fields.iter().any(|(n, _)| n == "Reference") {
            fields.push(("Reference".into(), designator.clone()));
        }
        if !fields.iter().any(|(n, _)| n == "Value") {
            let value = fp
                .children("fp_text")
                .find(|t| t.str_at(0) == Some("value"))
                .and_then(|t| t.str_at(1));
            if let Some(value) = value {
                fields.push(("Value".into(), value.to_string()));
            }
        }
        // The part's comment is its Value field, as stored (`k10-dnp`: "10k").
        let comment = fields
            .iter()
            .find(|(n, _)| n == "Value")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let fields_at = self.fields.len();
        self.fields.push(Fields {
            reference: designator.clone(),
            fields,
        });
        // `solder_mask_margin`: how far the mask opens past a pad's edge. A pad's own value wins
        // over its footprint's; both sides of the pad get it.
        let footprint_margin = fp
            .child("solder_mask_margin")
            .and_then(|m| m.num(0))
            .filter(|m| m.is_finite());
        let footprint_paste = PasteSettings::read(
            Some(fp),
            "solder_paste_margin",
            &["solder_paste_margin_ratio", "solder_paste_ratio"],
        );
        self.footprint_zone = zones::pad_zone(fp);
        if holds_bodies_of_no_part(fp) {
            // The footprint is there only to hold its models, so they have no part.
            self.fields.pop();
            self.bodies_of_no_part(fp);
            return;
        }
        if holds_pads_of_no_part(fp) {
            // The footprint is there only to hold its pads, so they have no part.
            self.fields.pop();
            for pad in fp.children("pad") {
                let before = self.lengths();
                self.pad(pad, &frame, None, (footprint_margin, footprint_paste));
                self.keep_part_lock(pad, before);
            }
            return;
        }
        let lib_id = fp.str_at(0).unwrap_or("");
        // The name follows the last colon; what stands before it is the library, which may be
        // empty and may hold colons itself. Both are kept, so `library:name` can be written again.
        let (footprint_library, name) = match lib_id.rsplit_once(':') {
            Some((library, name)) => (Some(library.to_string()), name.to_string()),
            None => (None, lib_id.to_string()),
        };

        for item in fp.args() {
            let Some(head) = item.head() else { continue };
            let (start, placed) = (self.lengths(), self.kept.placed());
            match head {
                "pad" => self.pad(item, &frame, owner, (footprint_margin, footprint_paste)),
                "property" => {
                    // Every field that is shown is a text, through the same path as any other;
                    // hidden fields retain their values for text resolution, without ink.
                    let hidden = item.has_flag("hide") || item.is_yes("hide");
                    match (Self::text_spot(item), item.str_at(1)) {
                        (Some(spot), Some(text)) if !hidden => {
                            self.text(text, item, spot, &frame, Some(fields_at));
                        }
                        // A field without any position is data only, as KiCad 6 and 7 save some.
                        (None, _) if !hidden && item.child("at").is_some() => self.lost_text(),
                        _ => {}
                    }
                }
                // The part keeps its designator and value, so a hidden text of one loses nothing,
                // as with a hidden field.
                "fp_text"
                    if matches!(item.str_at(0), Some("reference" | "value"))
                        && (item.has_flag("hide") || item.is_yes("hide")) => {}
                "fp_text" => match (Self::text_spot(item), item.str_at(1)) {
                    (Some(spot), Some(text)) => {
                        self.text(text, item, spot, &frame, Some(fields_at));
                    }
                    _ if item.has_flag("hide") || item.is_yes("hide") => {}
                    _ => self.lost_text(),
                },
                h if h.starts_with("fp_") => {
                    let kind = h.trim_start_matches("fp_");
                    let before = (self.copper.len(), self.mask_openings.len());
                    let drawings = self.graphics.len();
                    if kind == "text_box" {
                        self.text_box(item, &frame, Some(fields_at), owner);
                    } else {
                        self.graphic_item(kind, item, &frame, owner, DrawnAs::Footprint);
                    }
                    self.keep_part_shapes(before, drawings);
                    // Copper and mask shapes of the board have no part of their own.
                    if !self.step && (self.copper.len(), self.mask_openings.len()) != before {
                        self.tally.add(
                            Severity::Dropped,
                            "footprint shape(s) on copper or the solder mask are shapes of the board now: their tie to the part is omitted, so moving the part does not move them",
                        );
                    }
                }
                // KiCad writes a footprint's zones, outline and fill, in board coordinates, as it
                // does the board's own (k10-footprint-zone).
                "zone" if self.step && item.child("keepout").is_none() => self.tally.add(
                    Severity::Dropped,
                    "footprint zone(s) omitted to match KiCad STEP export",
                ),
                "zone" => {
                    let before = self.pours.len();
                    self.zone(item, owner);
                    if self.pours.len() > before {
                        self.footprint_pours = self.footprint_pours.saturating_add(1);
                    }
                }
                // Read below, when the part has its place in `components`.
                "component_classes"
                | "at"
                | "layer"
                | "model"
                | "attr"
                | "variant"
                | "solder_mask_margin"
                | "net_tie_pad_groups"
                | "duplicate_pad_numbers_are_jumpers"
                | "embedded_fonts"
                | "locked"
                | "uuid"
                | "tstamp"
                // KiCad 6 and 7 footprint bookkeeping: an edit time, a placed flag, and
                // auto-placer weights. None of them changes what the footprint is.
                | "tedit"
                | "placed"
                | "autoplace_cost90"
                | "autoplace_cost180"
                | "path"
                | "sheetname"
                | "sheetfile"
                | "descr"
                | "tags"
                | "solder_paste_margin"
                | "solder_paste_margin_ratio"
                | "solder_paste_ratio"
                | "clearance"
                | "zone_connect"
                | "thermal_width"
                | "thermal_gap" => {}
                // The models in it are read below. A footprint's other files are not.
                "embedded_files" => {
                    for file in item.children("file") {
                        let is_model =
                            file.child("type").and_then(|t| t.str_at(0)) == Some("model");
                        if !is_model && file.child("data").is_some() {
                            self.tally.add(
                                Severity::Dropped,
                                "embedded file(s) in footprints that are not 3D models (omitted)",
                            );
                        }
                    }
                }
                "units" => self.tally.add(
                    Severity::Info,
                    "footprint list(s) of the schematic symbol's unit names and pins (\"units\") \
                     omitted: it draws nothing on the board",
                ),
                "group" => self.tally.add(
                    Severity::Info,
                    "editor group(s) in footprints (\"group\") omitted: the items in them are \
                     read one by one",
                ),
                // Its points are board coordinates, as a footprint's zones are.
                "dimension" if !self.step => {
                    self.tally.add(
                        Severity::Info,
                        "dimension(s) of footprints are now of the board: moving a footprint does \
                         not move them",
                    );
                    self.dimension(item);
                }
                "dimension" => self.tally.add(
                    Severity::Dropped,
                    "dimension(s) drawn inside footprints (\"dimension\") omitted: their lines and \
                     text are not in the result",
                ),
                "image" => {
                    let layer = self.named_layer(item);
                    let part = Some(self.components.len());
                    let words = "picture(s) placed in footprints (\"image\") omitted";
                    let words = self.kept.picture(item, layer, part, words);
                    self.tally.add(Severity::Dropped, words);
                }
                "barcode" => {
                    let layer = self.named_layer(item);
                    let part = Some(self.components.len());
                    let words = "footprint item(s) of kind \"barcode\" (omitted)";
                    self.kept.barcode(item, layer, part, words);
                    self.tally.add(Severity::Dropped, words);
                }
                other => self.tally.add(
                    Severity::Dropped,
                    format!("footprint item(s) of kind \"{other}\" (omitted)"),
                ),
            }
            self.keep_part_lock(item, start);
            if self.kept.placed() > placed && crate::marks::locked(item) {
                let flags = &mut self.part_locks.1;
                *flags = flags.saturating_add(crate::marks::flags(item));
            }
        }

        let hidden = |m: &Node| m.has_flag("hide") || m.is_yes("hide");
        let models_hidden =
            fp.children("model").next().is_some() && fp.children("model").all(hidden);
        let first_model_file = fp
            .children("model")
            .next()
            .and_then(|first| first.args().first())
            .and_then(|a| a.text());
        let mut local_notes = Vec::new();
        let local_models = crate::embedded_models::read(
            fp,
            &self.board_models,
            &mut self.model_budget,
            &mut local_notes,
        );
        for n in local_notes {
            self.tally.add(n.severity, n.message);
        }
        let footprint_index = self.components.len();
        let mut models = Vec::new();
        let mut hidden_models = Vec::new();
        if let Some(file) =
            first_model_file.filter(|f| !f.starts_with(crate::embedded_models::PREFIX))
        {
            self.tally.add_many(
                Severity::Info,
                format!("3D model file(s) named by the board, not stored in it: first {file}"),
                fp.children("model").count(),
            );
        }
        for m in fp.children("model") {
            if hidden(m) {
                match self.hidden_model(m, &local_models, footprint_index) {
                    Some(link) if hidden_models.len() < 64 => hidden_models.push(link),
                    Some(_) => self.tally.add(
                        Severity::Dropped,
                        "3D model reference(s) past the 64 read for each footprint",
                    ),
                    None => {}
                }
            } else if models.len() < 64 {
                if let Some(model) = self.model(m, &local_models, footprint_index) {
                    models.push(model);
                }
            } else {
                self.tally.add(
                    Severity::Dropped,
                    "3D model reference(s) past the 64 read for each footprint",
                );
            }
        }
        // KiCad's do-not-populate flag: `dnp` among the footprint's `attr` keywords
        // (`(attr smd dnp)`, `k10-dnp`'s R2). `exclude_from_pos_files`, `exclude_from_bom` and
        // `board_only` (R3 to R5) leave the part fitted.
        let fitted = !fp
            .child("attr")
            .is_some_and(|a| a.args().iter().any(|k| k.text() == Some("dnp")));
        if fp.child("attr").is_some_and(|a| {
            a.args().iter().any(|k| {
                matches!(
                    k.text(),
                    Some("exclude_from_bom" | "exclude_from_pos_files" | "board_only")
                )
            })
        }) {
            self.tally.add(
                Severity::Info,
                "footprint(s) marked out of the bill of materials, the position files, or the schematic (the marks are not retained)",
            );
        }
        let words = fp.child("attr").map_or(&[][..], Node::args);
        if words.iter().any(|k| {
            matches!(
                k.text(),
                Some("allow_missing_courtyard" | "allow_soldermask_bridges")
            )
        }) {
            self.tally.add(
                Severity::Info,
                "footprint(s) marked to pass a design check without a courtyard or with bridged \
                 mask openings (the marks are not retained)",
            );
        }
        for word in words.iter().filter_map(Node::text) {
            // `virtual` is the KiCad 5 word, which `kicad5.rs` turns into the two exclusions.
            if !matches!(
                word,
                "smd"
                    | "through_hole"
                    | "virtual"
                    | "dnp"
                    | "board_only"
                    | "exclude_from_bom"
                    | "exclude_from_pos_files"
                    | "allow_missing_courtyard"
                    | "allow_soldermask_bridges"
            ) {
                let word: String = word.chars().take(40).collect();
                self.tally.add(
                    Severity::Dropped,
                    format!("footprint mark(s) \"{word}\" that we do not know (omitted)"),
                );
            }
        }
        self.footprint_variants(fp, &designator, !fitted);
        let (properties, source_kind) = self.data_fields(fp);
        self.footprint_classes(fp, footprint_index);
        let pos = frame.point(0.0, 0.0);
        self.components.push(Placement {
            designator,
            footprint: name,
            at: pos,
            rotation_deg: angle,
            side: if bottom { Side::Bottom } else { Side::Top },
            models,
            models_hidden,
            footprint_library,
            hidden_models,
            source_kind,
            comment,
            fitted,
            height: None,
            properties,
        });
    }

    /// A footprint's data fields, and the kind of part that our writer put in its hidden
    /// `source_kind` field. The published format states a field as `(property "KEY" "VALUE")`;
    /// KiCad 6 and 7 write no more for one that they do not draw, and KiCad 8 and later add its
    /// place. `Reference` and `Value` are the part's name and value, and `Footprint` is KiCad's
    /// own name for the footprint: KiCad 10.0.9 drops a field of that name when it saves.
    ///
    /// In the form without a place, KiCad's own words about the sheet and the symbol are no
    /// fields: KiCad 10.0.9 saves the sheet's name and file and the filters as items of their
    /// own, drops the keywords and the lock, and saves `ki_description` as `Description`. Our
    /// writer's marks of a footprint that is no part are no fields either.
    fn data_fields(&mut self, fp: &Node) -> (BTreeMap<String, String>, String) {
        let mut fields = BTreeMap::new();
        let mut source_kind = String::new();
        let described = fp
            .children("property")
            .any(|p| p.str_at(0) == Some("Description"));
        for p in fp.children("property") {
            let (Some(mut name), Some(value)) = (p.str_at(0), p.str_at(1)) else {
                continue;
            };
            let plain = p.child("at").is_none();
            let hidden = p.has_flag("hide") || p.is_yes("hide");
            match name {
                "Reference" | "Value" | "Footprint" => continue,
                "Sheetfile" | "Sheetname" | "Sheet file" | "Sheet name" | "ki_keywords"
                | "ki_fp_filters" | "ki_locked"
                    if plain =>
                {
                    continue
                }
                "ki_description" if plain && !described => name = "Description",
                "holds" if matches!(value, "pads_of_no_part" | "bodies_of_no_part") => continue,
                "source_kind" if hidden && value.len() <= 256 => {
                    source_kind = value.to_string();
                    continue;
                }
                _ => {}
            }
            // A field that KiCad draws is read as a text, without the field's name.
            if !hidden && !plain && !value.is_empty() {
                self.tally.add(
                    Severity::Dropped,
                    "shown footprint field(s) besides Reference and Value are kept as fields: where one is drawn, it is plain text, and its link to the field is omitted",
                );
            }
            self.part_fields.add(&mut fields, name, value);
        }
        (fields, source_kind)
    }

    /// Reads the models of a stand-in footprint as bodies of no part. It stands at the board's
    /// origin, on top and not turned, so each model's place is its place on the board.
    fn bodies_of_no_part(&mut self, fp: &Node) {
        let hidden = |m: &Node| m.has_flag("hide") || m.is_yes("hide");
        let mut local_notes = Vec::new();
        let local_models = crate::embedded_models::read(
            fp,
            &self.board_models,
            &mut self.model_budget,
            &mut local_notes,
        );
        for n in local_notes {
            self.tally.add(n.severity, n.message);
        }
        for (i, m) in fp.children("model").enumerate() {
            if i >= 64 {
                self.tally.add(
                    Severity::Dropped,
                    "3D model reference(s) past the 64 read for each footprint",
                );
                continue;
            }
            // No part has this index, so the file of a stand-in's own list gets an id of its
            // own.
            let index = usize::MAX.saturating_sub(self.free_models.len());
            if hidden(m) {
                self.tally.add(Severity::Info, HIDDEN_HELD);
                continue;
            }
            if let Some(model) = self.model(m, &local_models, index) {
                self.free_models.push(model);
            }
        }
    }

    /// Keeps a footprint's `(component_classes (class "power") ...)`: the classes of the part at
    /// `part` in `components`. KiCad 10.0.9 saves them in this form (`component-classes`).
    fn footprint_classes(&mut self, fp: &Node, part: usize) {
        for item in fp.children("component_classes").flat_map(|c| c.args()) {
            let name = (item.head() == Some("class"))
                .then(|| item.str_at(0))
                .flatten()
                .filter(|name| !name.is_empty() && name.len() <= MAX_CLASS_NAME_BYTES);
            let Some(name) = name else {
                self.tally.add(
                    Severity::Dropped,
                    "component class entries without a name we can read (omitted)",
                );
                continue;
            };
            let full = self.class_members >= MAX_CLASS_MEMBERS
                || (self.part_classes.len() >= MAX_PART_CLASSES
                    && !self.part_classes.contains_key(name));
            if full {
                self.tally.add(
                    Severity::Dropped,
                    "component class entries past the limit (omitted)",
                );
                continue;
            }
            if (self.part_classes.entry(name.to_string()).or_default()).insert(part) {
                self.class_members = self.class_members.saturating_add(1);
            }
        }
    }

    /// Keeps a footprint's `(variant (name "LITE") (dnp yes) (field (name "Value") (value "1k")))`
    /// entries (`k10-dnp`). Other settings in an entry, and fields other than `Value`, get a note.
    fn footprint_variants(&mut self, fp: &Node, designator: &str, board_dnp: bool) {
        for entry in fp.children("variant") {
            let Some(variant) = entry.child("name").and_then(|n| n.str_at(0)) else {
                self.tally.add(
                    Severity::Warning,
                    "footprint variant entr(ies) without a name (omitted)",
                );
                continue;
            };
            let mut found = FootprintVariant {
                component: self.components.len(),
                details: VariantPart::default(),
                variant: variant.to_string(),
                designator: self.copies.of(designator),
                board_dnp,
                dnp: None,
                value: None,
            };
            for item in entry.args() {
                match item.head() {
                    Some("name") => {}
                    Some("dnp") => match item.str_at(0) {
                        Some("yes") => found.dnp = Some(true),
                        Some("no") => found.dnp = Some(false),
                        _ => self.tally.add(
                            Severity::Warning,
                            "footprint variant do-not-populate setting(s) that are neither yes \
                             nor no (omitted)",
                        ),
                    },
                    Some("field") => {
                        let name = item.child("name").and_then(|n| n.str_at(0));
                        let value = item.child("value").and_then(|n| n.str_at(0));
                        match (name, value) {
                            (Some("Value"), Some(value)) => found.value = Some(value.to_string()),
                            (name, value) => {
                                let words = format!(
                                    "footprint variant field(s) {} (omitted; only the Value is retained)",
                                    name.unwrap_or("without a name")
                                );
                                if let (Some(name), Some(value)) = (name, value) {
                                    let details = &mut found.details;
                                    self.kept.variant_field(name, value, details, &words);
                                }
                                self.tally.add(Severity::Info, words);
                            }
                        }
                    }
                    Some(other) => {
                        let words = format!("footprint variant setting(s) {other} (omitted)");
                        self.kept.variant_setting(item, &mut found.details, &words);
                        self.tally.add(Severity::Info, words);
                    }
                    None => {}
                }
            }
            self.variant_entries.push(found);
        }
    }

    /// The link of a hidden model, for a target that keeps links. A hidden model that the
    /// board holds is left out.
    fn hidden_model(
        &mut self,
        m: &Node,
        local: &[crate::embedded_models::File],
        footprint_index: usize,
    ) -> Option<ModelRef> {
        let file = m.args().first().and_then(|a| a.text());
        if file.is_none_or(|f| f.starts_with(crate::embedded_models::PREFIX)) {
            self.tally.add(Severity::Info, HIDDEN_HELD);
            return None;
        }
        self.tally.add(Severity::Info, HIDDEN_LINK);
        self.model(m, local, footprint_index)
    }

    fn model(
        &mut self,
        m: &Node,
        local: &[crate::embedded_models::File],
        footprint_index: usize,
    ) -> Option<ModelRef> {
        let opacity = m.child("opacity").and_then(|n| match n.num(0) {
            Some(value) => {
                if !(0.0..=1.0).contains(&value) {
                    self.tally.add(
                        Severity::Info,
                        "3D model opacity value(s) outside 0..=1 were clamped",
                    );
                }
                Some(value.clamp(0.0, 1.0))
            }
            None => {
                self.tally.add(
                    Severity::Warning,
                    "3D model opacity value(s) that are not finite numbers were ignored",
                );
                None
            }
        });
        let file = m.args().first()?.text()?.to_string();
        let name = file.rsplit(['/', '\\']).next().unwrap_or(&file).to_string();
        let offset = m
            .child("offset")
            .or_else(|| m.child("at"))
            .and_then(Node::triple)
            .unwrap_or([0.0; 3]);
        // KiCad's rotation (x, y, z) turns the model the other way about each axis, X first, then
        // Y, then Z (measured on KiCad's own VRML export, see fixtures/kicad/model_axes): the
        // model's offset and the footprint's frame then agree with `Placement` as they are.
        let rotation_deg = m
            .child("rotate")
            .and_then(Node::triple)
            .unwrap_or([0.0; 3])
            .map(|d| if d == 0.0 { 0.0 } else { -d });
        let scale = m.child("scale").and_then(Node::triple).unwrap_or([1.0; 3]);
        if scale.iter().any(|s| (s - scale[0]).abs() > 1e-9) {
            self.tally.add(
                Severity::Warning,
                "non-uniform 3D model scale(s) require STEP geometry rewriting",
            );
        }
        let source = match file.strip_prefix(crate::embedded_models::PREFIX) {
            Some(wanted) => {
                let found = self.embedded_model(wanted, local, footprint_index);
                if found.is_none() {
                    self.tally.add(
                        Severity::Warning,
                        format!(
                            "the embedded 3D model {wanted} is not in the board's embedded files"
                        ),
                    );
                }
                found
            }
            None => None,
        }
        .unwrap_or(ModelSource::External {
            file,
            checksum: None,
        });
        Some(ModelRef {
            scale,
            opacity,
            name,
            source,
            offset,
            rotation_deg,
            color: None,
        })
    }

    /// The model a `kicad-embed://` link names, from the board's list first and then the
    /// footprint's own, which is what KiCad 10.0.9 does (`docs/kicad-models.md`). A footprint's
    /// model gets an id of its own, since two footprints may hold different files under one
    /// name. `None` (with a note) when no list holds it.
    fn embedded_model(
        &mut self,
        wanted: &str,
        local: &[crate::embedded_models::File],
        footprint_index: usize,
    ) -> Option<ModelSource> {
        let own = local.iter().find(|f| f.name == wanted);
        let (id, file) = match self.board_models.iter().find(|f| f.name == wanted) {
            Some(f) => {
                if own.is_some_and(|own| own.data != f.data) {
                    self.tally.add(
                        Severity::Dropped,
                        "3D model file(s) of footprints omitted: the board holds another file of \
                         the same name, which KiCad 10 uses",
                    );
                }
                (format!("board:{wanted}"), f)
            }
            None => (format!("fp{footprint_index}:{wanted}"), own?),
        };
        if self.model_ids.insert(id.clone()) {
            let step = file.data.clone();
            self.models_used.push(EmbeddedModel {
                id: id.clone(),
                name: wanted.to_string(),
                step,
            });
        }
        Some(ModelSource::Embedded { id })
    }

    /// The contours of a custom pad, in the pad's frame: its anchor (a rectangle of the pad's
    /// size, or a circle of its width) and what its primitives draw. A stroke is a band with round
    /// ends along each piece of its shape, and a filled shape with a width is the shape and that
    /// band round its edge. The copper is the union of the contours. What KiCad draws for each
    /// primitive is measured on `k10-pad-strokes` (see its README.txt).
    fn custom_pad(&mut self, pad: &Node, sx: f64, sy: f64) -> Vec<Contour> {
        /// The most primitives read from one pad.
        const MAX_PRIMITIVES: usize = 256;
        /// The most contours the primitives of one pad may become.
        const MAX_PIECES: usize = 4096;
        let mut out: Vec<Contour> = Vec::new();
        let anchor = pad
            .child("options")
            .and_then(|o| o.child("anchor"))
            .and_then(|a| a.str_at(0))
            .unwrap_or("rect");
        if anchor == "circle" {
            out.push(padshape::circle(Point { x: 0.0, y: 0.0 }, sx / 2.0));
        } else {
            let (hx, hy) = (sx / 2.0, sy / 2.0);
            out.push(padshape::polygon(&[
                Point { x: -hx, y: -hy },
                Point { x: hx, y: -hy },
                Point { x: hx, y: hy },
                Point { x: -hx, y: hy },
            ]));
        }
        let prims = pad.child("primitives");
        let all = prims.map(Node::args).unwrap_or(&[]);
        if all.len() > MAX_PRIMITIVES {
            self.tally.add(
                Severity::Dropped,
                "custom pad primitive(s) past the 256 read for each pad",
            );
        }
        let mut room = MAX_PIECES;
        for prim in all.iter().take(MAX_PRIMITIVES) {
            if room == 0 {
                self.tally.add(Severity::Dropped, PAD_PIECES_FULL);
                continue;
            }
            let Some(drawn) = self.pad_primitive(prim, room) else {
                self.tally.add(
                    Severity::Dropped,
                    "custom pad primitive(s) that are unreadable or no copper shape (omitted from the pad)",
                );
                continue;
            };
            room = room.saturating_sub(drawn.len());
            out.extend(drawn);
        }
        out
    }

    /// The contours one primitive of a custom pad draws, in the pad's frame, at most `room`
    /// (at least 1) of them; what does not fit is named in a note. `None` when it cannot be read
    /// or is not a shape that KiCad draws as copper.
    fn pad_primitive(&mut self, prim: &Node, room: usize) -> Option<Vec<Contour>> {
        /// How far the chords of a curve may lie from it (see [`crate::geom::bezier_bounded`]).
        const CURVE_ERROR: f64 = 0.001;
        let head = prim.head()?;
        // A width a nanometer below zero is none (as for drawings); another is unreadable.
        let width =
            Self::stroke_width(prim).or_else(|| Self::width_is_rounding(prim).then_some(0.0))?;
        let local = |n: &Node| n.pair().map(|(x, y)| Point { x, y: -y });
        let area = matches!(head, "gr_poly" | "gr_rect" | "gr_circle");
        // Without a `fill` token a polygon is filled, and so is a rectangle or circle of width 0.
        let filled = area
            && match prim.child("fill") {
                Some(f) => matches!(f.str_at(0), Some("yes" | "solid")),
                None => head == "gr_poly" || width == 0.0,
            };
        let mut curve = false;
        let shape: Option<Contour> = match head {
            "gr_poly" => prim.child("pts").and_then(padshape::pts_contour),
            "gr_line" | "gr_arc" | "gr_circle" | "gr_rect" => {
                let kind = head.trim_start_matches("gr_");
                self.shape(kind, prim, &Frame::IDENTITY)
                    .and_then(|s| match s {
                        Shape::Line(from, to) => Some(Contour {
                            segments: vec![Segment::Line { from, to }],
                        }),
                        Shape::Arc(a) => Some(Contour {
                            segments: vec![a.segment()],
                        }),
                        Shape::Circle(c, r) => r.is_finite().then(|| padshape::circle(c, r)),
                        Shape::Poly(c) | Shape::Open(c) => Some(c),
                    })
            }
            "gr_curve" => {
                curve = true;
                let points: Vec<Point> = prim
                    .child("pts")
                    .into_iter()
                    .flat_map(|p| p.children("xy"))
                    .take(5)
                    .filter_map(local)
                    .collect();
                match points.as_slice() {
                    [a, b, c, d] => {
                        let mut left = self.pad_curve_budget;
                        let drawn = with_room(&mut left, || {
                            self.curve(|| crate::geom::bezier_bounded(*a, *b, *c, *d))
                        });
                        self.pad_curve_budget = left;
                        let Some(drawn) = drawn else {
                            self.tally.add(Severity::Dropped, PAD_CURVES_FULL);
                            return Some(Vec::new());
                        };
                        // The board's own room for curves ran out; that has its note.
                        if drawn.is_none() && self.curve_budget == 0 {
                            return Some(Vec::new());
                        }
                        drawn
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let shape = shape.filter(|c| !c.segments.is_empty())?;
        // KiCad draws an outline or a path of width 0 with a width of its own.
        let width = if width == 0.0 && !filled {
            PAD_ZERO_WIDTH
        } else {
            width
        };
        if filled && width == 0.0 {
            return Some(vec![shape]);
        }
        // A filled circle grown by half its width is a circle.
        if let (true, "gr_circle", [Segment::Arc { center, radius, .. }]) =
            (filled, head, shape.segments.as_slice())
        {
            return Some(vec![padshape::circle(*center, radius + width / 2.0)]);
        }
        // The chords of a curve are widened by their error, so that none of its copper is lost.
        let width = if curve {
            width + 2.0 * CURVE_ERROR
        } else {
            width
        };
        // A filled shape itself takes one of the contours.
        let left = room.saturating_sub(usize::from(filled));
        let mut pieces = if shape.segments.len() <= left {
            padshape::stroke(&shape, width)
        } else {
            Vec::new()
        };
        if pieces.is_empty() || pieces.len() > left {
            // The inside of a filled shape is copper whatever its edge costs.
            self.tally.add(
                Severity::Dropped,
                if filled {
                    "stroke width(s) of filled custom pad shapes past 4096 contours in one pad (omitted)"
                } else {
                    PAD_PIECES_FULL
                },
            );
            pieces.clear();
        } else if curve {
            self.tally.add(
                Severity::Info,
                "custom pad curve(s) drawn as chords, with copper at most 0.002 mm outside the curve's",
            );
        }
        if filled {
            pieces.insert(0, shape);
        }
        Some(pieces)
    }

    /// A pad's shape from `node` (the pad, or one layer of its pad stack): the plain shape, and its
    /// own outline when it is not a plain shape (contours in the pad's frame, Y up).
    fn pad_outline(
        &mut self,
        node: &Node,
        shape_name: &str,
        sx: f64,
        sy: f64,
    ) -> (PadShape, Option<Vec<Contour>>) {
        let pad = node;
        let mut polygon: Option<Vec<Contour>> = None;
        let min_side = sx.min(sy);
        let shape = match shape_name {
            "circle" => PadShape::Round,
            "oval" => PadShape::Oval,
            "rect" => PadShape::Rectangle,
            "roundrect" => {
                let ratio = pad
                    .child("roundrect_rratio")
                    .and_then(|r| r.num(0))
                    .unwrap_or(0.0)
                    .clamp(0.0, 0.5);
                let corners = padshape::Corners::from_names(
                    pad.child("chamfer")
                        .map(Node::args)
                        .unwrap_or(&[])
                        .iter()
                        .filter_map(Node::text),
                );
                let chamfer = pad
                    .child("chamfer_ratio")
                    .and_then(|r| r.num(0))
                    .unwrap_or(0.0)
                    .clamp(0.0, 0.5);
                if corners.any() && chamfer > 0.0 {
                    polygon = Some(vec![padshape::rounded_chamfered_rect(
                        sx,
                        sy,
                        ratio * min_side,
                        chamfer * min_side,
                        corners,
                    )]);
                    PadShape::Rectangle
                } else if ratio > 0.0 {
                    PadShape::RoundedRectangle {
                        radius_ratio: ratio,
                    }
                } else {
                    PadShape::Rectangle
                }
            }
            "trapezoid" => {
                let (dx, dy) = pad
                    .child("rect_delta")
                    .and_then(Node::pair)
                    .unwrap_or((0.0, 0.0));
                match padshape::trapezoid(sx, sy, dx, dy) {
                    Some(c) => polygon = Some(vec![c]),
                    None => self.tally.add(
                        Severity::Warning,
                        "trapezoid pad(s) whose deltas leave no shape were read as rectangles",
                    ),
                }
                PadShape::Rectangle
            }
            "custom" => {
                let shapes = self.custom_pad(pad, sx, sy);
                if shapes.is_empty() {
                    self.tally.add(
                        Severity::Warning,
                        "custom pad(s) with no readable shape were read as rectangles of their anchor size",
                    );
                } else {
                    polygon = Some(shapes);
                }
                PadShape::Rectangle
            }
            _ => {
                self.tally.add(
                    Severity::Warning,
                    "pad(s) of an unknown shape were read as rectangles",
                );
                PadShape::Rectangle
            }
        };
        (shape, polygon)
    }

    /// Shape override from the saved pad stack for one copper layer.
    fn pad_stack(
        &mut self,
        pad: &Node,
        shape_name: &str,
        sx: f64,
        sy: f64,
        layer: &str,
    ) -> Option<PadBack> {
        let stack = pad.child("padstack")?;
        let mode = stack.child("mode").and_then(|m| m.str_at(0));
        if !matches!(mode, Some("front_inner_back") | Some("custom")) {
            return None;
        }
        let key = if mode == Some("front_inner_back") && layer != "B.Cu" {
            "Inner"
        } else {
            layer
        };
        let entry = stack.children("layer").find(|e| e.str_at(0) == Some(key))?;
        let name = entry
            .child("shape")
            .and_then(|n| n.str_at(0))
            .unwrap_or(shape_name);
        let (w, h) = entry.child("size").and_then(Node::pair).unwrap_or((sx, sy));
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            self.tally.add(
                Severity::Warning,
                "pad stack layer(s) with invalid size use the front shape",
            );
            return None;
        }
        let (shape, polygon) = self.pad_outline(entry, name, w, h);
        Some(PadBack {
            shape,
            size_x: w,
            size_y: h,
            polygon,
        })
    }

    /// `footprint` has the mask margin and the paste settings of the pad's footprint.
    fn pad(
        &mut self,
        pad: &Node,
        f: &Frame,
        owner: Option<&str>,
        footprint: (Option<f64>, PasteSettings),
    ) {
        let (footprint_margin, footprint_paste) = footprint;
        // The pad's number, its first string; an empty one states that the pad has no number.
        let number = pad.str_at(0).map(str::to_string);
        let kind = pad.str_at(1).unwrap_or("");
        let shape_name = pad.str_at(2).unwrap_or("");
        let at = pad.child("at");
        let size = pad.child("size").and_then(Node::pair);
        let (Some(ax), Some(ay), Some((sx, sy))) =
            (at.and_then(|a| a.num(0)), at.and_then(|a| a.num(1)), size)
        else {
            self.tally
                .add(Severity::Dropped, "pad(s) with unreadable numbers");
            return;
        };
        if !(sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0) {
            self.tally.add(
                Severity::Dropped,
                "pad(s) whose size is not a positive number",
            );
            return;
        }
        if kind == "connect" {
            self.tally.add(
                Severity::Dropped,
                "edge connector pad(s) (type `connect`) read as surface pads (their type is omitted)",
            );
        }
        if pad
            .children("property")
            .any(|p| p.args().iter().any(|a| a.text().is_some()))
        {
            self.tally.add(
                Severity::Dropped,
                "pad mark(s) for fabrication, such as castellated or fiducial (omitted)",
            );
        }
        self.lost_machining(pad);
        self.lost_pad_settings(pad);
        let rotation_deg = at.and_then(|a| a.num(2)).unwrap_or(0.0);
        let center = f.point(ax, ay);
        let (shape, polygon) = self.pad_outline(pad, shape_name, sx, sy);
        // KiCad 10's pad stack: a shape of the pad's own on the back copper, and on inner layers.
        let stack = self.pad_stack(pad, shape_name, sx, sy, "B.Cu");
        // The drill, as KiCad's file-format documentation gives it ("Pad Drill Definition",
        // https://dev-docs.kicad.org/en/file-formats/sexpr-intro/#_pad_drill_definition):
        // `(drill [oval] DIAMETER [WIDTH] [(offset X Y)])`, WIDTH being the slot's width for an
        // oval drill and the offset measured from the center of the pad. On our board
        // k10-oval-drills, read back with KiCad, DIAMETER is the slot's size along the pad's own x
        // axis and WIDTH along its y axis, as in `(size X Y)` (`(drill oval 2 0.8)` is KiCad's
        // slot from x = -0.6 to 0.6, 0.8 wide), and the hole stays at the pad's `at` while KiCad
        // draws the copper `offset` away from it, in the pad's frame.
        let drill_node = pad.child("drill");
        let (hole, quarter) = match drill_node.map(|d| (d.args().first(), d)) {
            Some((Some(Node::Atom(w)), d)) if w == "oval" => {
                match (d.num(1).filter(|x| *x > 0.0), d.num(2).filter(|y| *y > 0.0)) {
                    (Some(x), Some(y)) => {
                        let (h, quarter) = Hole::slot(y, x, 0.0);
                        (Some(h), quarter)
                    }
                    (Some(x), None) => (Some(Hole::Round { diameter: x }), false),
                    _ => (None, false),
                }
            }
            Some((_, d)) => (
                d.num(0)
                    .filter(|x| *x > 0.0)
                    .map(|diameter| Hole::Round { diameter }),
                false,
            ),
            None => (None, false),
        };
        if hole.is_none() && matches!(kind, "thru_hole" | "np_thru_hole") {
            // No size is known for the hole, and we make none up.
            self.tally.add(
                Severity::Dropped,
                "drilled pad(s) with a drill size that is 0 or unreadable: their holes are omitted",
            );
        }
        if quarter {
            self.tally.add(
                Severity::Info,
                "oval drill(s) longer along the pad's y axis than its x axis were read as slots turned 90 degrees in the pad",
            );
        }
        let offset = drill_node
            .and_then(|d| d.child("offset"))
            .and_then(Node::pair)
            .filter(|(x, y)| x.is_finite() && y.is_finite() && (x.abs() > 1e-9 || y.abs() > 1e-9));
        let drill = hole.map(|h| h.width());
        let plated = kind == "thru_hole" && drill.is_some();
        // The copper layers the pad has copper on.
        let mut targets: Vec<usize> = Vec::new();
        let mut wildcard = false;
        // Whether the pad names its front, its back, and an inner copper layer by name.
        let (mut front_named, mut back_named, mut inner_named) = (false, false, false);
        for l in pad
            .child("layers")
            .map(Node::args)
            .unwrap_or(&[])
            .iter()
            .filter_map(Node::text)
        {
            match l {
                "*.Cu" => wildcard = true,
                "F&B.Cu" => {
                    (front_named, back_named) = (true, true);
                    for n in ["F.Cu", "B.Cu"] {
                        if let Some(i) = self.layer_index(n) {
                            targets.push(i);
                        }
                    }
                }
                other if other.ends_with(".Cu") => {
                    match other {
                        "F.Cu" => front_named = true,
                        "B.Cu" => back_named = true,
                        _ => inner_named = true,
                    }
                    if let Some(i) = self.layer_index(other) {
                        targets.push(i);
                    }
                }
                other => {
                    if let Some(i) = self
                        .layer_index(other)
                        .filter(|i| self.mapped_layers.contains(i))
                    {
                        targets.push(i);
                    }
                }
            }
        }
        let outer = front_named && back_named && !inner_named && !wildcard;
        // A plated pad has copper on every layer, whatever copper layers it names. We asked
        // KiCad 10.0.9 with a four-layer board of our own: plated pads on `F&B.Cu`, on `F.Cu` and
        // `B.Cu`, on `F.Cu` alone, and on three of the four layers were each plotted on all four,
        // and each was saved as `*.Cu` (`k10-pad-layers`).
        if plated && !wildcard && (front_named || back_named || inner_named) {
            wildcard = true;
            if !outer {
                self.tally.add(
                    Severity::Info,
                    "plated pad(s) that name only some copper layers were read with copper on every one, as KiCad 10 draws and saves them; the list of layers is omitted",
                );
            }
        }
        if wildcard {
            targets = vec![self.all_copper()];
        } else if targets.is_empty() && drill.is_some() {
            // A bare hole (no copper on any layer) still has to be cut through the board.
            targets = vec![self.all_copper()];
        }
        targets.sort_unstable();
        targets.dedup();
        if plated
            || (kind != "np_thru_hole"
                && targets.iter().any(|i| {
                    self.layers
                        .get(*i)
                        .is_some_and(|l| l.kind == LayerKind::Copper)
                }))
        {
            self.edge_pads.push(center);
        }
        let hole_only_note = targets.is_empty();
        let own_margin = pad
            .child("solder_mask_margin")
            .and_then(|m| m.num(0))
            .filter(|m| m.is_finite());
        let margin = own_margin.or(footprint_margin);
        let margin_of_footprint = own_margin.is_none() && footprint_margin.is_some();
        // A drill offset moves the copper off the hole: the pad is then drawn as its outline where
        // the copper lies, with the hole on the pad's position. The offset is in the pad's frame
        // (Y down in the file), turned with the pad, and moves the copper on every layer.
        let copper_center = match offset {
            Some((ox, oy)) => {
                let (sin, cos) = rotation_deg.to_radians().sin_cos();
                let (x, y) = (ox, -oy);
                self.tally.add(
                    Severity::Info,
                    "pad(s) whose copper is set off from the hole (a drill offset) were drawn as outlines where the copper lies; the hole stays at the pad's position",
                );
                Point {
                    x: center.x + x * cos - y * sin,
                    y: center.y + x * sin + y * cos,
                }
            }
            None => center,
        };
        let front = PadBack {
            shape,
            size_x: sx,
            size_y: sy,
            polygon,
        };
        let stacked = pad.child("padstack").is_some();
        let mut inner_layers: Vec<(usize, String)> = self
            .by_name
            .iter()
            .filter(|_| stacked)
            .filter(|(name, _)| name.starts_with("In") && name.ends_with(".Cu"))
            .map(|(name, &index)| (index, name.clone()))
            .collect();
        inner_layers.sort_by_key(|(layer, _)| *layer);
        let inner: Vec<(usize, Vec<Contour>)> = inner_layers
            .into_iter()
            .filter_map(|(layer, name)| {
                if self.pad_pieces == 0 {
                    self.tally.add(Severity::Dropped, PAD_STACKS_SPENT);
                    return None;
                }
                let shape = self.pad_stack(pad, shape_name, sx, sy, &name)?;
                let contours: Vec<Contour> = shape
                    .contours()
                    .iter()
                    .map(|c| padshape::placed(c, copper_center, rotation_deg))
                    .collect();
                if !self.pad_room(piece_count(&contours)) {
                    self.tally.add(Severity::Dropped, PAD_STACKS_SPENT);
                    return None;
                }
                Some((layer, contours))
            })
            .collect();
        let inner_pieces = inner.iter().fold(0_usize, |sum, (_, contours)| {
            sum.saturating_add(piece_count(contours))
        });
        let all = self.layer_index(ALL_COPPER);
        let back_copper = self.layer_index("B.Cu");
        let net = self.stated_net(pad, true);
        let mut paste = self.paste_faces(pad, footprint_paste);
        // KiCad 10.0.9 takes a custom pad's ratio of its anchor's width, on both axes
        // (`k9-custom-paste`). The shape we keep has no anchor size, so we keep millimeters.
        let scaled_custom = shape_name == "custom" && resolve_ratio(&mut paste, sx);
        if scaled_custom {
            self.tally.add(
                Severity::Info,
                "custom pad(s) with a paste margin ratio keep the margin it gives in millimeters; \
                 the ratio is omitted",
            );
        }
        let own_paste = PasteSettings::read(
            Some(pad),
            "solder_paste_margin",
            &["solder_paste_margin_ratio"],
        );
        let paste_of_footprint = !scaled_custom
            && own_paste.margin.is_none()
            && own_paste.ratio.is_none()
            && (footprint_paste.margin.is_some() || footprint_paste.ratio.is_some());
        // KiCad opens the solder mask over a pad only on the faces whose mask the pad names
        // (`k10-mask-faces`). A drilled pad has both faces, a surface pad the one it lies on.
        let mut mask = Self::mask_faces(pad);
        let drawn = self.draw_leaving(
            pad,
            (&targets, drill.is_some()),
            (&front, stack.as_ref()),
            (copper_center, rotation_deg),
            (margin.unwrap_or(self.board_mask), owner),
            (&mut mask, &mut paste),
        );
        let [top_named, bottom_named] = mask;
        let mut kept = false;
        for &layer in &targets {
            // A pad on both faces (`*.Cu`) carries its back shape as its bottom; one listed on
            // B.Cu alone is the back shape.
            let (main, bottom) = match &stack {
                Some(back) if Some(layer) == all => (&front, Some(back)),
                Some(back) if Some(layer) == back_copper => (back, None),
                _ => (&front, None),
            };
            let as_polygons = offset.is_some()
                || main.polygon.is_some()
                || bottom.is_some_and(|b| b.polygon.is_some());
            if as_polygons && self.pad_pieces == 0 {
                self.tally.add(Severity::Dropped, PAD_PIECES_SPENT);
                continue;
            }
            let place = |p: &PadBack| -> Vec<Contour> {
                p.contours()
                    .iter()
                    .map(|c| padshape::placed(c, copper_center, rotation_deg))
                    .collect()
            };
            let outlines = as_polygons.then(|| (place(main), bottom.map(place)));
            // The inner shapes are counted once above, and once more for each further copy.
            let copied = if kept { inner_pieces } else { 0 };
            let pieces = outlines.as_ref().map_or(0, |(shapes, back)| {
                piece_count(shapes).saturating_add(back.as_deref().map_or(0, piece_count))
            });
            if !self.pad_room(pieces.saturating_add(copied)) {
                self.tally.add(Severity::Dropped, PAD_PIECES_SPENT);
                continue;
            }
            if kept {
                self.further_layers.insert(self.copper.len());
            } else if outer {
                self.outer_pads.insert(self.copper.len());
            }
            kept = true;
            let side = self.layers.get(layer).and_then(|l| l.side);
            let through = drill.is_some() || Some(layer) == all;
            let covered = |face: Side, named: bool| {
                ((through || side == Some(face)) && !named).then_some(true)
            };
            let tented = [
                covered(Side::Top, top_named),
                covered(Side::Bottom, bottom_named),
            ];
            self.record_paste(layer, drill.is_some(), paste);
            // Where the next copper item gets its settings from.
            if margin_of_footprint {
                self.footprint_mask.insert(self.copper.len());
            }
            if paste_of_footprint {
                self.footprint_paste.insert(self.copper.len());
            }
            if let Some((shapes, back)) = outlines {
                // A polygon pad has no turn of its own: its hole's turn is the pad's plus the
                // hole's own.
                let hole = hole.map(|h| h.turned(rotation_deg));
                self.record_zone(pad);
                self.copper.push(CopperItem::PolygonPad {
                    number: self.copies.some(number.as_ref()),
                    net: self.copies.some(net.as_ref()),
                    inner: inner.clone(),
                    bottom: back,
                    layer,
                    at: center,
                    shapes,
                    hole,
                    plated,
                    owner: self.copies.some(owner),
                    tented,
                    mask_expansion: [margin, margin],
                });
                continue;
            }
            self.record_zone(pad);
            self.copper.push(CopperItem::Pad {
                number: self.copies.some(number.as_ref()),
                net: self.copies.some(net.as_ref()),
                inner: inner.clone(),
                bottom: bottom.map(|b| (b.shape, b.size_x, b.size_y)),
                layer,
                at: center,
                shape: main.shape,
                size_x: main.size_x,
                size_y: main.size_y,
                rotation_deg,
                hole,
                plated,
                owner: self.copies.some(owner),
                tented,
                mask_expansion: [margin, margin],
            });
        }
        if drill.is_none() && !hole_only_note {
            // A padstack may give the other face a shape of its own, which we have not measured.
            let plain = stack.is_none().then_some(&front);
            let ratio = (shape_name == "roundrect").then(|| {
                pad.child("roundrect_rratio")
                    .and_then(|r| r.num(0))
                    .unwrap_or(0.0)
                    .clamp(0.0, 0.5)
            });
            let place = (copper_center, rotation_deg);
            let grown = margin.unwrap_or(self.board_mask);
            self.far_mask(
                &targets,
                (plain, ratio),
                (sx, sy),
                place,
                [top_named, bottom_named],
                grown,
            );
            self.far_paste(&targets, (plain, ratio), (sx, sy), place, owner, paste);
        }
        if hole_only_note
            && !self.bare_openings(pad, &front, copper_center, rotation_deg, owner)
            && !drawn
        {
            self.tally
                .add(Severity::Dropped, "pad(s) with no copper layer and no hole");
        }
    }

    /// Draws a pad on the layers it names that a layer mapping gives another role once the design is
    /// read: as its own shape, or as the opening it has in a mask or paste layer. The pad then has
    /// no such opening of its own, so `mask` and `paste` lose that face. An opening on a face
    /// without the pad's copper is drawn elsewhere (`far_mask`, `far_paste`, `bare_openings`).
    /// True when it drew something.
    fn draw_leaving(
        &mut self,
        pad: &Node,
        (targets, drilled): (&[usize], bool),
        (front, back): (&PadBack, Option<&PadBack>),
        (at, rotation_deg): (Point, f64),
        (margin, owner): (f64, Option<&str>),
        (mask, paste): (&mut [bool; 2], &mut [(bool, Option<PadPaste>); 2]),
    ) -> bool {
        if self.leaving.is_empty() {
            return false;
        }
        let names: Vec<&str> = self.layers.iter().map(|l| l.name.as_str()).collect();
        let named: BTreeSet<usize> = pad
            .child("layers")
            .map(Node::args)
            .unwrap_or(&[])
            .iter()
            .filter_map(Node::text)
            .flat_map(|name| layer_list::expand(name, &names))
            .filter_map(|name| self.layer_index(name))
            .filter(|layer| self.leaving.contains(layer))
            .collect();
        let mut drawn = false;
        for layer in named {
            let Some((kind, side)) = self.layers.get(layer).map(|l| (l.kind, l.side)) else {
                continue;
            };
            let face = usize::from(side == Some(Side::Bottom));
            let grown = if matches!(kind, LayerKind::SolderMask | LayerKind::Paste) {
                let on_face = |i: &usize| self.layers.get(*i).is_some_and(|l| l.side == side);
                if side.is_none() || !(drilled || targets.iter().any(on_face)) {
                    continue;
                }
                if kind == LayerKind::SolderMask {
                    if let Some(named) = mask.get_mut(face) {
                        *named = false;
                    }
                    PadPaste::Own(margin)
                } else {
                    let stated = paste.get_mut(face).and_then(|(named, stated)| {
                        *named = false;
                        *stated
                    });
                    stated.unwrap_or(PadPaste::Own(0.0))
                }
            } else {
                PadPaste::Own(0.0)
            };
            let own = back.filter(|_| side == Some(Side::Bottom));
            // The corner ratio of the pad is that of its front shape.
            let ratio = match own.unwrap_or(front).shape {
                PadShape::RoundedRectangle { radius_ratio } => Some(radius_ratio),
                _ => None,
            };
            let shape = own.unwrap_or(front);
            let size = (shape.size_x, shape.size_y);
            let contours = far_outline(shape, ratio, size, grown).unwrap_or_else(|| {
                self.tally.add(
                    Severity::Dropped,
                    "pad opening(s) that the layer mapping moves were drawn at the size of the \
                     pad: the margin of a pad with its own outline was omitted",
                );
                shape.contours()
            });
            // These count with the pieces of the pads, as each pad can name many layers.
            if !self.pad_room(piece_count(&contours)) {
                self.tally.add(Severity::Dropped, PAD_PIECES_SPENT);
                break;
            }
            for contour in contours {
                drawn = true;
                self.graphics.push(Graphic::Area {
                    layer,
                    contour: padshape::placed(&contour, at, rotation_deg),
                    holes: Vec::new(),
                    owner: self.copies.some(owner),
                });
            }
        }
        drawn
    }

    /// A pad with no copper and no hole is an opening in the paste and mask layers it names, and
    /// nothing else. KiCad 10.0.9 plots it at the pad's own size, without the margin or the ratio
    /// of the pad, its footprint, or the board (`k10-bare-openings`). We keep its openings as
    /// drawn areas. True when the pad names no copper and each of its paste and mask layers got
    /// its opening.
    fn bare_openings(
        &mut self,
        pad: &Node,
        outline: &PadBack,
        at: Point,
        rotation_deg: f64,
        owner: Option<&str>,
    ) -> bool {
        let named: Vec<&str> = pad
            .child("layers")
            .map(Node::args)
            .unwrap_or(&[])
            .iter()
            .filter_map(Node::text)
            .collect();
        if named.iter().any(|l| l.ends_with(".Cu")) {
            return false;
        }
        let contours: Vec<Contour> = outline
            .contours()
            .iter()
            .map(|c| padshape::placed(c, at, rotation_deg))
            .collect();
        let (mut kept, mut lost) = (false, false);
        for (side, paste_name, mask_name) in [
            (Side::Top, "F.Paste", "F.Mask"),
            (Side::Bottom, "B.Paste", "B.Mask"),
        ] {
            if named.iter().any(|l| *l == paste_name || *l == "*.Paste") {
                let layer = self
                    .layer_index(paste_name)
                    .filter(|i| !self.step || self.mapped_layers.contains(i));
                match layer {
                    Some(layer) => {
                        for contour in &contours {
                            self.graphics.push(Graphic::Area {
                                layer,
                                contour: contour.clone(),
                                holes: Vec::new(),
                                owner: self.copies.some(owner),
                            });
                        }
                        kept = true;
                    }
                    None => lost = true,
                }
            }
            if named.iter().any(|l| *l == mask_name || *l == "*.Mask") {
                for contour in &contours {
                    self.mask_openings.push(MaskOpening {
                        side,
                        contour: contour.clone(),
                        holes: Vec::new(),
                    });
                }
                kept = true;
            }
        }
        let whole = kept && !lost;
        if whole {
            self.tally.add(
                Severity::Info,
                "pad(s) with no copper and no hole were read as openings in the paste and mask layers they name",
            );
            // An opening has no place for a number. KiCad 10.0.9 saves such a pad with an empty
            // number too (`k10-pad-layers`).
            if let Some(number) = pad.str_at(0).filter(|n| !n.is_empty()) {
                let of = owner
                    .filter(|o| !o.is_empty())
                    .unwrap_or("a part without a name");
                self.tally.named(
                    Severity::Dropped,
                    "pad number(s) omitted: the pads are only openings in the paste or mask, which have no number, and KiCad 10 leaves the number out when it saves the board",
                    format!("pad {} of {}", short(number), short(of)),
                );
            }
        }
        whole
    }

    /// Takes the pieces of a pad's outlines from what the board has left. False when they do not
    /// fit; after that no more are kept.
    fn pad_room(&mut self, pieces: usize) -> bool {
        let rest = self.pad_pieces.checked_sub(pieces);
        self.pad_pieces = rest.unwrap_or(0);
        rest.is_some()
    }

    /// Whether a pad names the solder mask of the top and of the bottom.
    fn mask_faces(pad: &Node) -> [bool; 2] {
        ["F.Mask", "B.Mask"].map(|side| {
            pad.child("layers")
                .map(Node::args)
                .unwrap_or(&[])
                .iter()
                .filter_map(Node::text)
                .any(|l| l == side || l == "*.Mask" || l == "F&B.Mask")
        })
    }

    /// Opens the mask a surface pad names on a side where it has no copper. KiCad 10.0.9 plots the
    /// opening there as on the copper's side: the pad's shape, grown by the pad's margin, else
    /// by the board's (a pad on `F.Cu` and `*.Mask`, exported to Gerber).
    fn far_mask(
        &mut self,
        copper: &[usize],
        (plain, roundrect): (Option<&PadBack>, Option<f64>),
        (sx, sy): (f64, f64),
        (at, rotation_deg): (Point, f64),
        faces: [bool; 2],
        margin: f64,
    ) {
        for (named, side) in faces.into_iter().zip([Side::Top, Side::Bottom]) {
            let taken = |i: &usize| {
                self.layers
                    .get(*i)
                    .and_then(|l| l.side)
                    .is_none_or(|s| s == side)
            };
            if !named || copper.iter().any(taken) {
                continue;
            }
            let grown = PadPaste::Own(margin);
            let contours = plain.and_then(|pad| far_outline(pad, roundrect, (sx, sy), grown));
            let Some(contours) = contours else {
                self.tally.add(
                    Severity::Dropped,
                    "pad(s) with a mask opening on the side without their copper: that opening was omitted",
                );
                continue;
            };
            for contour in contours {
                self.mask_openings.push(MaskOpening {
                    side,
                    contour: padshape::placed(&contour, at, rotation_deg),
                    holes: Vec::new(),
                });
            }
        }
    }

    /// Draws the paste a surface pad names on a side where it has no copper. KiCad 10.0.9 plots it
    /// there with the pad's margins (`k10-far-paste`). `copper` are the layers of the pad's copper.
    /// `plain` is `None` when the other face may have another shape, and `roundrect` is the corner
    /// ratio of a `roundrect` pad.
    fn far_paste(
        &mut self,
        copper: &[usize],
        (plain, roundrect): (Option<&PadBack>, Option<f64>),
        (sx, sy): (f64, f64),
        (at, rotation_deg): (Point, f64),
        owner: Option<&str>,
        faces: [(bool, Option<PadPaste>); 2],
    ) {
        let [(top, on_top), (bottom, on_bottom)] = faces;
        for (named, stated, side, name) in [
            (top, on_top, Side::Top, "F.Paste"),
            (bottom, on_bottom, Side::Bottom, "B.Paste"),
        ] {
            if !named {
                continue;
            }
            // Copper on this side has the paste itself; copper without a side has a note.
            let taken = |i: &usize| {
                self.layers
                    .get(*i)
                    .and_then(|l| l.side)
                    .is_none_or(|s| s == side)
            };
            if copper.iter().any(taken) {
                continue;
            }
            let layer = self
                .layer_index(name)
                .filter(|i| !self.step || self.mapped_layers.contains(i));
            let contours = plain
                .zip(stated)
                .and_then(|(pad, paste)| far_outline(pad, roundrect, (sx, sy), paste));
            let (Some(layer), Some(contours)) = (layer, contours) else {
                self.tally.add(
                    Severity::Dropped,
                    "pad(s) with solder paste on the side without their copper: that paste was omitted",
                );
                continue;
            };
            for contour in contours {
                self.graphics.push(Graphic::Area {
                    layer,
                    contour: padshape::placed(&contour, at, rotation_deg),
                    holes: Vec::new(),
                    owner: self.copies.some(owner),
                });
            }
        }
    }

    /// Whether a pad names the paste layer of the top and of the bottom, and if it does, how much
    /// paste it gets there; `None` inside when that is not known.
    fn paste_faces(
        &mut self,
        pad: &Node,
        footprint: PasteSettings,
    ) -> [(bool, Option<PadPaste>); 2] {
        let own = PasteSettings::read(
            Some(pad),
            "solder_paste_margin",
            &["solder_paste_margin_ratio"],
        );
        let ratio = own.ratio.or(footprint.ratio).or(self.board_paste.ratio);
        let named = |side: &str| {
            pad.child("layers")
                .map(Node::args)
                .unwrap_or(&[])
                .iter()
                .filter_map(Node::text)
                .any(|l| l == side || l == "*.Paste")
        };
        let faces = [named("F.Paste"), named("B.Paste")];
        let margin = own.margin.or(footprint.margin);
        let stated = match ratio.filter(|r| *r != 0.0) {
            // KiCad resolves the margin and the ratio apart, each from the pad, its footprint,
            // or the board.
            Some(ratio) => Some(PadPaste::Scaled {
                expansion: margin.or(self.board_paste.margin).unwrap_or(0.0),
                ratio,
                ruled: margin.is_none() && own.ratio.or(footprint.ratio).is_none(),
            }),
            None => match margin {
                Some(margin) => Some(PadPaste::Own(margin)),
                None => Some(PadPaste::Rule(self.board_paste.margin.unwrap_or(0.0))),
            },
        };
        faces.map(|named| (named, stated))
    }

    /// What the next pad item says about the zones around it.
    fn record_zone(&mut self, pad: &Node) {
        let zone = zones::inherited(zones::pad_zone(pad), self.footprint_zone);
        if zone != PadZone::default() {
            self.pad_zones.insert(self.copper.len(), zone);
        }
    }

    /// Keeps the paste of the copper item that comes next, on `layer`. A pad with a hole may have
    /// paste on each side it names; one without has it on the side of its copper, or none.
    fn record_paste(&mut self, layer: usize, drilled: bool, faces: [(bool, Option<PadPaste>); 2]) {
        let at = self.copper.len();
        let [(top, on_top), (bottom, on_bottom)] = faces;
        if drilled {
            let paste = [on_top.filter(|_| top), on_bottom.filter(|_| bottom)];
            if paste.iter().any(Option::is_some) {
                self.hole_paste.insert(at, paste);
            }
            return;
        }
        // Paste of the other side is not of this item: `far_paste` draws it.
        let (named, stated) = match self.layers.get(layer).and_then(|l| l.side) {
            Some(Side::Top) => (top, on_top),
            Some(Side::Bottom) => (bottom, on_bottom),
            _ => {
                if top || bottom {
                    self.tally.add(
                        Severity::Dropped,
                        "pad(s) on a layer without a side: their solder paste was omitted",
                    );
                }
                return;
            }
        };
        if let Some(paste) = if named { stated } else { Some(PadPaste::Off) } {
            self.pad_paste.insert(at, paste);
        }
    }
}

/// Moves what is kept by copper index to where the items are now. `moved` has the old and the new
/// index of each item that stayed. Returns how many entries had no item to follow.
fn rekey<T>(map: &mut BTreeMap<usize, T>, moved: &[(usize, usize)]) -> usize {
    let mut old = std::mem::take(map);
    for (from, to) in moved {
        if let Some(value) = old.remove(from) {
            map.insert(*to, value);
        }
    }
    old.len()
}

/// [`rekey`] for a set of copper indices.
fn rekey_set(set: &mut BTreeSet<usize>, moved: &[(usize, usize)]) {
    let old = std::mem::take(set);
    set.extend(
        moved
            .iter()
            .filter(|(from, _)| old.contains(from))
            .map(|(_, to)| *to),
    );
}

fn pour_note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// A plain pad shape `w` by `h` as a contour in the pad's frame.
fn plain_outline(shape: PadShape, w: f64, h: f64) -> Contour {
    let none = padshape::Corners::default();
    match shape {
        PadShape::Round => padshape::circle(Point { x: 0.0, y: 0.0 }, w / 2.0),
        PadShape::Oval => padshape::rounded_chamfered_rect(w, h, w.min(h) / 2.0, 0.0, none),
        PadShape::RoundedRectangle { radius_ratio } => {
            padshape::rounded_chamfered_rect(w, h, radius_ratio * w.min(h), 0.0, none)
        }
        _ => padshape::rounded_chamfered_rect(w, h, 0.0, 0.0, none),
    }
}

/// The paste outline, in the pad's frame, of a surface pad on the side where it has no copper, as
/// KiCad 10.0.9 plots it (`k10-far-paste`). Each axis grows by the margin plus the ratio of the
/// pad's size along it, and paste that shrinks to nothing is no outline. A rectangle gets corners
/// of the X margin when that is positive. A `roundrect` whose two margins are equal grows its
/// radius by the margin, and keeps its corner ratio otherwise. `None` for a pad with its own
/// outline and a margin, which we do not work out.
fn far_outline(
    pad: &PadBack,
    roundrect: Option<f64>,
    (sx, sy): (f64, f64),
    paste: PadPaste,
) -> Option<Vec<Contour>> {
    let (margin, ratio) = match paste {
        PadPaste::Rule(margin) | PadPaste::Own(margin) => (margin, 0.0),
        PadPaste::Scaled {
            expansion, ratio, ..
        } => (expansion, ratio),
        PadPaste::Off => return Some(Vec::new()),
    };
    let (mx, my) = (margin + ratio * sx, margin + ratio * sy);
    if mx == 0.0 && my == 0.0 {
        return Some(pad.contours());
    }
    if pad.polygon.is_some() {
        return None;
    }
    let (w, h) = (sx + 2.0 * mx, sy + 2.0 * my);
    if !(w > 0.0 && h > 0.0) {
        return Some(Vec::new());
    }
    let none = padshape::Corners::default();
    let rounded = |r: f64| padshape::rounded_chamfered_rect(w, h, r, 0.0, none);
    Some(vec![match (pad.shape, roundrect) {
        (PadShape::Round, _) => padshape::circle(Point { x: 0.0, y: 0.0 }, w / 2.0),
        (PadShape::Oval, _) => rounded(w.min(h) / 2.0),
        (_, Some(corner)) if (mx - my).abs() < 1e-9 => rounded(corner * sx.min(sy) + mx),
        (_, Some(corner)) => rounded(corner * w.min(h)),
        _ => rounded(mx.max(0.0)),
    }])
}

/// The names KiCad shows for the layers (`F.SilkS` shows as `F.Silkscreen`): the user name the
/// layer table gives after the layer's kind, or the canonical name when it gives none.
fn shown_layer_names(root: &Node) -> HashMap<String, String> {
    let mut names = HashMap::new();
    if let Some(layers) = root.child("layers") {
        for entry in layers.args() {
            let Node::List(items) = entry else { continue };
            let (Some(name), Some(shown)) = (
                items.get(1).and_then(Node::text),
                items.get(3).and_then(Node::text),
            ) else {
                continue;
            };
            names.insert(name.to_string(), shown.to_string());
        }
    }
    names
}

/// The title block's fields as text variables: `TITLE`, `REVISION`, `COMPANY`, `ISSUE_DATE` and
/// `COMMENT1` to `COMMENT9`.
fn title_block_variables(root: &Node) -> Vec<(String, String)> {
    let Some(tb) = root.child("title_block") else {
        return Vec::new();
    };
    let mut vars = Vec::new();
    for (key, name) in [
        ("title", "TITLE"),
        ("rev", "REVISION"),
        ("company", "COMPANY"),
        ("date", "ISSUE_DATE"),
    ] {
        if let Some(v) = tb.child(key).and_then(|c| c.str_at(0)) {
            vars.push((name.to_string(), v.to_string()));
        }
    }
    for c in tb.children("comment") {
        if let (Some(n), Some(v)) = (c.num(0), c.str_at(1)) {
            if (1.0..=9.0).contains(&n) && n.fract() == 0.0 {
                vars.push((format!("COMMENT{}", n as u32), v.to_string()));
            }
        }
    }
    vars
}

/// A whole circle as a contour.
fn circle_contour(center: Point, radius: f64) -> Contour {
    Contour {
        segments: vec![circle_segment(center, radius)],
    }
}

/// The band a stroke of half-width `h` covers along the line `a`-`b`: two straight sides and a
/// half circle round each end. A line of no length is a disc.
fn stadium(a: Point, b: Point, h: f64) -> Contour {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    if len < 1e-9 {
        return circle_contour(a, h);
    }
    let n = Point {
        x: -dy / len * h,
        y: dx / len * h,
    };
    let left = n.y.atan2(n.x).to_degrees();
    let at = |p: Point, s: f64| Point {
        x: p.x + s * n.x,
        y: p.y + s * n.y,
    };
    // Along the left side, round the far end (clockwise, through the line's direction), back
    // along the right side and round the near end.
    Contour {
        segments: vec![
            Segment::Line {
                from: at(a, 1.0),
                to: at(b, 1.0),
            },
            Segment::Arc {
                center: b,
                radius: h,
                start_deg: left.rem_euclid(360.0),
                end_deg: (left - 180.0).rem_euclid(360.0),
                clockwise: true,
            },
            Segment::Line {
                from: at(b, -1.0),
                to: at(a, -1.0),
            },
            Segment::Arc {
                center: a,
                radius: h,
                start_deg: (left - 180.0).rem_euclid(360.0),
                end_deg: left.rem_euclid(360.0),
                clockwise: true,
            },
        ],
    }
}

/// The band a stroke of half-width `h` covers along an arc of `radius` about `center`, running
/// counter-clockwise from `start` to `end` (degrees), with a half circle round each end. `None`
/// when the stroke is wider than the arc's diameter.
fn arc_band(center: Point, radius: f64, start: f64, end: f64, h: f64) -> Option<Contour> {
    if radius <= h {
        return None;
    }
    let on = |deg: f64, r: f64| {
        let (sin, cos) = deg.to_radians().sin_cos();
        Point {
            x: center.x + r * cos,
            y: center.y + r * sin,
        }
    };
    let (start, end) = (start.rem_euclid(360.0), end.rem_euclid(360.0));
    Some(Contour {
        segments: vec![
            // The outer edge, counter-clockwise from the start to the end.
            Segment::Arc {
                center,
                radius: radius + h,
                start_deg: start,
                end_deg: end,
                clockwise: false,
            },
            // Round the end, outward past it.
            Segment::Arc {
                center: on(end, radius),
                radius: h,
                start_deg: end,
                end_deg: (end + 180.0).rem_euclid(360.0),
                clockwise: false,
            },
            // The inner edge, back to the start.
            Segment::Arc {
                center,
                radius: radius - h,
                start_deg: end,
                end_deg: start,
                clockwise: true,
            },
            // Round the start.
            Segment::Arc {
                center: on(start, radius),
                radius: h,
                start_deg: (start + 180.0).rem_euclid(360.0),
                end_deg: start,
                clockwise: false,
            },
        ],
    })
}

/// Reads the layer table: canonical names in stack order, with kind and side.
fn read_layers(root: &Node) -> Vec<Layer> {
    let mut found: Vec<(usize, usize, Layer)> = Vec::new();
    if let Some(layers) = root.child("layers") {
        for (order, entry) in layers.args().iter().enumerate() {
            let Node::List(items) = entry else { continue };
            let Some(name) = items.get(1).and_then(Node::text) else {
                continue;
            };
            let (kind, side) = classify(name);
            found.push((
                stack_rank(name, order),
                order,
                Layer {
                    name: name.to_string(),
                    kind,
                    side,
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                },
            ));
        }
    }
    found.sort_by_key(|(rank, order, _)| (*rank, *order));
    found.into_iter().map(|(_, _, l)| l).collect()
}

/// Physical planes measured from our own KiCad STEP exports (docs/kicad-stackup.md).
fn read_stack(
    root: &Node,
    layers: &mut [Layer],
    tally: &mut Tally,
) -> (Option<f64>, board_model::Stack) {
    let general = root
        .child("general")
        .and_then(|g| g.child("thickness"))
        .and_then(|t| t.num(0))
        .filter(|t| *t > 0.0);
    // A stack-up without any dielectric thickness (only mask or silk colors, say) cannot give
    // the board a body, so the board takes the no-stack-up rule instead.
    let listed = root.child("setup").and_then(|s| s.child("stackup"));
    let stackup = listed.filter(|s| {
        s.children("layer").any(|l| {
            l.str_at(0).is_some_and(|n| n.starts_with("dielectric"))
                && l.children("thickness")
                    .any(|t| t.num(0).is_some_and(|v| v > 0.0))
        })
    });
    if listed.is_some() && stackup.is_none() {
        tally.add(
            Severity::Info,
            "board(s) whose stack-up has no dielectric thickness: the board thickness was used instead",
        );
    }
    let mut copper = [0.035; 2];
    let mut mask = [0.01; 2];
    let mut body = 0.0;
    let mut total = 0.0;
    let mut positions = HashMap::new();
    if let Some(stackup) = stackup {
        // Files list the top first; we build upward from the bottom copper's upper face.
        let entries: Vec<_> = stackup.children("layer").collect();
        copper = [0.0; 2];
        mask = [0.0; 2];
        for layer in entries.into_iter().rev() {
            let name = layer.str_at(0).unwrap_or("");
            // The sheets of one dielectric each have a thickness in the layer itself.
            let mut t = 0.0;
            for value in layer.children("thickness") {
                match value.num(0).filter(|v| *v >= 0.0) {
                    Some(v) => t += v,
                    None => tally.add(
                        Severity::Warning,
                        "stack-up thickness value(s) unreadable; omitted",
                    ),
                }
            }
            if name.ends_with(".Cu") || name.ends_with(".Mask") || name.starts_with("dielectric") {
                total += t;
            }
            match name {
                "F.Cu" => {
                    copper[0] = t;
                }
                "B.Cu" => {
                    copper[1] = t;
                }
                "F.Mask" => {
                    mask[0] = t;
                }
                "B.Mask" => {
                    mask[1] = t;
                }
                _ if name.starts_with("dielectric") => body += t,
                _ if name.ends_with(".Cu") => {
                    positions.insert(name.to_string(), (body, t));
                    body += t;
                }

                _ => {}
            }
        }
        if let Some(g) = general {
            if (total - g).abs() > 0.001 {
                tally.add(Severity::Warning, format!("the stack-up adds up to {total:.3} mm but the board says {g:.3} mm; using {total:.3} mm as KiCad does"));
            }
        }
    } else {
        total = general.unwrap_or(1.6);
        // Each mask layer present takes 0.01 mm from the default core (KiCad
        // 10.0.8: 1.53 mm with none, 1.52 with F.Mask, 1.51 with both). A file
        // without a layer table gets KiCad's default layers, both masks included.
        let masks = if root.child("layers").is_none() {
            2
        } else {
            ["F.Mask", "B.Mask"]
                .iter()
                .filter(|name| {
                    layers.iter().any(|l| l.name == **name)
                        || listed.is_some_and(|s| {
                            s.children("layer").any(|l| l.str_at(0) == Some(**name))
                        })
                })
                .count()
        };
        body = total - 0.07 - masks as f64 * 0.01;
        tally.add(Severity::Info, "board(s) with no stack-up: the default stack-up was assumed; inner copper layers are placed evenly through the thickness");
        let names: Vec<_> = layers
            .iter()
            .filter(|l| l.kind == LayerKind::Copper && l.name != ALL_COPPER)
            .map(|l| l.name.clone())
            .collect();
        let last = names.len().saturating_sub(1);
        if last > 0 {
            for (i, name) in names.into_iter().rev().enumerate() {
                positions.insert(
                    name,
                    (-0.035 + i as f64 * (body + 0.035) / last as f64, 0.035),
                );
            }
        }
    }
    positions.insert("F.Cu".into(), (body, copper[0]));
    positions.insert("B.Cu".into(), (-copper[1], copper[1]));
    for layer in layers {
        if let Some(&(z, t)) = positions.get(&layer.name) {
            layer.position = Some(StackPosition {
                depth: body - z - t,
                thickness: t,
            });
        } else if layer.kind == LayerKind::Copper && layer.name != ALL_COPPER {
            tally.add(
                Severity::Warning,
                "copper layer(s) absent from the stack-up; position unknown",
            );
        }
    }
    (
        Some(total),
        board_model::Stack {
            body_top: body,
            copper,
            mask,
            part_plane: [body + copper[0] + 0.05, -(copper[1] + 0.05)],
            assumed: stackup.is_none(),
        },
    )
}

/// Reads a parsed `.kicad_pcb`.
/// `variables` is what the texts' text variables may use besides the board file.
/// The board's variants (`(variants (variant (name "LITE")))`, KiCad 10, `k10-dnp`) with what
/// each footprint's entries change in them: `(dnp yes)` leaves the part out, `(dnp no)` fits a
/// part the board marks do-not-populate (R2 in LITE), a `Value` field changes its comment. A
/// part is never in both lists: when two entries of one variant disagree, the first is kept.
fn board_variants(
    root: &Node,
    entries: &[FootprintVariant],
    kept: &mut Keeper,
    tally: &mut Tally,
) -> Vec<Variant> {
    let mut variants: Vec<Variant> = Vec::new();
    // The place of each name, and the parts each variant fits and leaves out so far.
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut fitted: HashSet<(usize, &str)> = HashSet::new();
    let mut not_fitted: HashSet<(usize, &str)> = HashSet::new();
    for v in root
        .child("variants")
        .into_iter()
        .flat_map(|v| v.children("variant"))
    {
        match v.child("name").and_then(|n| n.str_at(0)) {
            Some(name) if !places.contains_key(name) => {
                let description = v.child("description").and_then(|d| d.str_at(0));
                if let Some(text) = description.filter(|text| !text.is_empty()) {
                    let words = "board variant description(s) (omitted)";
                    tally.add(Severity::Info, words);
                    kept.describe_variant(variants.len(), text, words);
                }
                places.insert(name, variants.len());
                variants.push(Variant {
                    name: name.to_string(),
                    ..Variant::default()
                });
            }
            Some(_) => tally.add(
                Severity::Warning,
                "board variant(s) listed twice (read once)",
            ),
            None => tally.add(
                Severity::Warning,
                "board variant(s) without a name (omitted)",
            ),
        }
    }
    for e in entries {
        let place = places.get(e.variant.as_str()).copied();
        let Some((place, variant)) = place.and_then(|i| Some((i, variants.get_mut(i)?))) else {
            tally.add(
                Severity::Warning,
                format!(
                    "footprint variant entr(ies) for {}, a variant the board does not list (not \
                     read)",
                    e.variant
                ),
            );
            continue;
        };
        let d = &e.designator;
        let both = || {
            format!(
                "footprint variant entr(ies) that both fit and leave out a part in {} (the first \
                 is kept)",
                e.variant
            )
        };
        let part = (place, d.as_str());
        match e.dnp {
            Some(true) if fitted.contains(&part) => tally.add(Severity::Warning, both()),
            Some(true) if not_fitted.insert(part) => variant.not_fitted.push(d.clone()),
            // Fitting a part the board fits changes nothing; only a DNP part is listed.
            Some(false) if e.board_dnp && not_fitted.contains(&part) => {
                tally.add(Severity::Warning, both());
            }
            Some(false) if e.board_dnp && fitted.insert(part) => variant.fitted.push(d.clone()),
            _ => {}
        }
        if kept.variant_part(place, e.component, &e.details) {
            tally.add(
                Severity::Warning,
                format!(
                    "footprint variant entr(ies) that set the same thing twice for {} (the first \
                     is kept, the others omitted)",
                    e.variant
                ),
            );
        }
        if let Some(comment) = &e.value {
            variant.values.push(VariantValue {
                designator: e.designator.clone(),
                comment: comment.clone(),
            });
        }
    }
    variants
}

/// Whether a mapping gives a layer another role than its own. Copper is not asked for: a read keeps
/// all of it.
fn leaves(layer: &Layer, mapping: &board_model::LayerMap) -> bool {
    let own: &[&str] = match (layer.kind, layer.side) {
        (LayerKind::Copper | LayerKind::Plane | LayerKind::Outline, _) => return false,
        (LayerKind::Silkscreen, Some(Side::Top)) => &["silkscreen-top"],
        (LayerKind::Silkscreen, Some(Side::Bottom)) => &["silkscreen-bottom"],
        (LayerKind::SolderMask, Some(Side::Top)) => &["mask-top"],
        (LayerKind::SolderMask, Some(Side::Bottom)) => &["mask-bottom"],
        (LayerKind::Paste, Some(Side::Top)) => &["paste-top"],
        (LayerKind::Paste, Some(Side::Bottom)) => &["paste-bottom"],
        _ => &["none", "left-out", "mechanical"],
    };
    mapping
        .role_of(layer)
        .is_some_and(|role| !own.contains(&role))
}

/// Reads a parsed board. For a `design`, `mapping` changes no role here: the caller applies it to
/// the finished board, and this read draws what it moves on its own layer first.
pub(crate) fn read(
    mut root: Node,
    old: Option<&crate::kicad5::Old>,
    variables: &Variables,
    step: bool,
    design: bool,
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, board_model::ReadError> {
    let none = board_model::LayerMap::default();
    let (mapping, later) = if design {
        (&none, Some(mapping))
    } else {
        (mapping, None)
    };
    let absurd = crate::sexpr::limit_numbers(&mut root);
    let root = &root;
    let mut tally = Tally::default();
    if absurd > 0 {
        tally.counts.insert(
            (
                0,
                "number(s) beyond 100 m for a position or 10 m for a size were treated as unreadable, and the items holding them omitted".into(),
            ),
            absurd,
        );
    }
    let name = root
        .child("title_block")
        .and_then(|t| t.child("title"))
        .and_then(|t| t.str_at(0))
        .unwrap_or("")
        .to_string();
    let mut kept = Keeper::new(design && !step);
    if let Some(block) = root.child("title_block") {
        for (name, what) in [
            ("rev", "revision"),
            ("date", "date"),
            ("company", "company"),
            ("comment", "comment"),
        ] {
            // A comment has its number first.
            let at = usize::from(name == "comment");
            let words = format!("title block {what} field(s) (omitted)");
            for field in block.children(name) {
                let Some(value) = field.str_at(at).filter(|v| !v.is_empty()) else {
                    continue;
                };
                tally.add(Severity::Dropped, words.as_str());
                if at == 0 {
                    kept.title_word(name, value, &words);
                } else {
                    kept.comment(field.num(0), value, &words);
                }
            }
        }
    }
    let table = root.child("layers").map(Node::args).unwrap_or(&[]);
    for entry in table {
        let Node::List(items) = entry else { continue };
        let (Some(name), Some(kind)) = (
            items.get(1).and_then(Node::text),
            items.get(2).and_then(Node::text),
        ) else {
            continue;
        };
        if name.ends_with(".Cu") && matches!(kind, "power" | "mixed" | "jumper") {
            tally.field(
                "copper layer(s) of another type than signal (the type is omitted)",
                format!("{name} {kind}"),
            );
        }
    }
    let mut layers = read_layers(root);
    let (thickness, stack) = read_stack(root, &mut layers, &mut tally);
    let mut mapping_notes = Vec::new();
    let shown = shown_layer_names(root);
    let mut canonical = mapping.clone();
    for (name, _) in &mut canonical.0 {
        if !layers.iter().any(|l| l.name == *name) {
            let matches: Vec<_> = shown
                .iter()
                .filter(|(_, alias)| alias.as_str() == name.as_str())
                .collect();
            if let [(key, _)] = matches.as_slice() {
                *name = key.as_str().to_string();
            }
        }
    }
    let original_layers = layers.clone();
    // `purpose:` entries match the purposes `layer_list::complete` gives the layers at the end.
    let mut with_purposes = layers.clone();
    for layer in &mut with_purposes {
        layer.purpose = layer_list::purpose(&layer.name);
    }
    let leaving = with_purposes
        .iter()
        .enumerate()
        .filter(|(_, layer)| later.is_some_and(|map| leaves(layer, map)))
        .map(|(index, _)| index)
        .collect();
    let resolved = canonical.resolve(&with_purposes, &mut mapping_notes)?;
    let mapped_layers = resolved.iter().map(|(index, _)| *index).collect();
    for (index, target) in resolved {
        if let Some(layer) = layers.get_mut(index) {
            *layer = target;
        }
    }
    let by_name = layers
        .iter()
        .enumerate()
        .map(|(i, l)| (l.name.clone(), i))
        .collect();
    let mut nets = HashMap::new();
    for n in root.children("net") {
        if let (Some(id), Some(name)) = (n.num(0), n.str_at(1)) {
            nets.insert(id as i64, name.to_string());
        }
    }
    // We measured zero effective expansion in the CC0 silk-clip-drill board when
    // setup omits this value. Preserve that default instead of the generic fab margin.
    let mask_expansion = root
        .child("setup")
        .and_then(|s| s.child("pad_to_mask_clearance"))
        .and_then(|c| c.num(0))
        // A negative value makes every opening smaller than its pad.
        .filter(|c| c.is_finite())
        .or(Some(0.0));
    let min_web = root
        .child("setup")
        .and_then(|s| s.child("solder_mask_min_width"))
        .is_some_and(|w| w.num(0).is_none_or(|w| w != 0.0));
    if min_web {
        tally.add(
            Severity::Dropped,
            "the board's smallest solder mask web (`solder_mask_min_width`, omitted)",
        );
    }
    let mut r = Reader {
        dimensions: Vec::new(),
        kept,
        pours: Vec::new(),
        pour_settings: BTreeMap::new(),
        footprint_zone: PadZone::default(),
        pad_zones: BTreeMap::new(),
        zones_left: zones::Left::new(),
        unfilled: BTreeMap::new(),
        unfilled_nets: BTreeSet::new(),
        footprint_pours: 0,
        part_fields: PartFields::default(),
        step,
        design,
        old: old.is_some(),
        widening: Default::default(),
        barcode_budget: Default::default(),
        curve_budget: MAX_CURVE_PIECES,
        pad_curve_budget: MAX_PAD_CURVE_PIECES,
        pad_pieces: MAX_PAD_PIECES,
        copies: Copies::default(),
        // Copper mapped from another layer (artwork) has no net of its own.
        nets_stated: mapping.0.is_empty()
            && root.child("version").and_then(|v| v.str_at(0)) == Some(STATED_NETS_VERSION),
        layers,
        by_name,
        mapped_layers,
        leaving,
        nets,
        tally,
        copper: Vec::new(),
        keepouts: Vec::new(),
        graphics: Vec::new(),
        line_styles: BTreeMap::new(),
        texts: Vec::new(),
        components: Vec::new(),
        edge_open: Vec::new(),
        edge_pads: Vec::new(),
        edge_closed: Vec::new(),
        edge_widths: BTreeMap::new(),
        // A KiCad 4 or 5 board that does not say `viasonmask` has covered vias: KiCad 10.0.9 saves
        // `k5-names` with `(tenting (front yes) (back yes))`. A KiCad 10 board without the setting
        // has covered vias too (`vias_without_a_word_follow_the_board`).
        default_tenting: root
            .child("setup")
            .and_then(setup_tenting)
            .or((old.is_some()
                || root.child("version").and_then(|v| v.str_at(0)) == Some(STATED_NETS_VERSION))
            .then_some([true, true])),
        fonts_unused: Vec::new(),
        board_models: Vec::new(),
        model_budget: crate::embedded_models::MAX_TOTAL,
        models_used: Vec::new(),
        model_ids: HashSet::new(),
        free_models: Vec::new(),
        fonts_used: Vec::new(),
        embedded: Vec::new(),
        fields: Vec::new(),
        sources: Vec::new(),
        mask_openings: Vec::new(),
        part_shapes: Vec::new(),
        part_locks: Default::default(),
        mask_discs: Vec::new(),
        shown_layer_names: shown_layer_names(root),
        variant_entries: Vec::new(),
        board_mask: mask_expansion.unwrap_or(0.0),
        via_rings: BTreeMap::new(),
        part_classes: BTreeMap::new(),
        class_members: 0,
        board_paste: PasteSettings::read(
            root.child("setup"),
            "pad_to_paste_clearance",
            &["pad_to_paste_clearance_ratio"],
        ),
        pad_paste: Default::default(),
        hole_paste: Default::default(),
        footprint_mask: Default::default(),
        footprint_paste: Default::default(),
        further_layers: Default::default(),
        outer_pads: Default::default(),
    };
    audit_metadata(root, &mut r.tally);
    let mut net_classes = Vec::new();
    for class in old.iter().flat_map(|o| &o.rules.classes) {
        // Every net is in Default, so it is no class of the designer.
        if class.name == "Default" {
            continue;
        }
        r.tally.add(
            Severity::Info,
            "KiCad 5 net class(es) (the board keeps their names and nets; only a conversion reads their widths, clearances, and via sizes)",
        );
        net_classes.push(NetClass {
            name: class.name.clone(),
            nets: class.nets.clone(),
        });
    }
    let mut font_notes = Vec::new();
    r.embedded = crate::fonts::read(root, &mut font_notes);
    r.fonts_unused = vec![true; r.embedded.len()];
    r.board_models = crate::embedded_models::read(root, &[], &mut r.model_budget, &mut font_notes);
    for n in font_notes {
        r.tally.add(n.severity, n.message);
    }

    let mut marks = (design && !step).then(|| Collector::new(root));
    let mut generated = Vec::new();
    for item in root.args() {
        let Some(head) = item.head() else { continue };
        let (before, placed) = (r.lengths(), r.kept.placed());
        match head {
            "version" | "generator" | "generator_version" | "general" | "paper" | "title_block"
            | "layers" | "setup" | "net" | "embedded_fonts" | "embedded_files" | "uuid"
            | "property" | "variants" | "group" => {}
            "footprint" | "module" => r.footprint(item),
            "target" if !step => r.target(item),
            "dimension" if !step => r.dimension(item),
            "image" if !step => {
                let layer = r.named_layer(item);
                let words = "picture(s) placed on the board (\"image\") omitted";
                let words = r.kept.picture(item, layer, None, words);
                r.tally.add(Severity::Dropped, words);
            }
            "generated" => generated.push(item),
            "dimension" | "image" | "target" => r.tally.add(
                Severity::Info,
                format!("board item(s) of kind \"{head}\" were omitted; KiCad 10 STEP export leaves them out too"),
            ),
            "table" => r.table(item),
            "barcode" => r.barcode(item),
            "segment" => r.segment(item),
            "arc" => r.track_arc(item),
            "via" => r.via(item),
            "zone" => r.zone(item, None),
            "gr_text_box" => r.text_box(item, &Frame::IDENTITY, None, None),
            "gr_text" => match (Reader::text_spot(item), item.str_at(0)) {
                (Some(spot), Some(text)) => r.text(text, item, spot, &Frame::IDENTITY, None),
                _ if item.has_flag("hide") || item.is_yes("hide") => {}
                _ => r.lost_text(),
            },
            h if h.starts_with("gr_") => {
                let kind = h.trim_start_matches("gr_");
                r.graphic_item(kind, item, &Frame::IDENTITY, None, DrawnAs::Board);
            }
            other => r.tally.add(
                Severity::Dropped,
                format!("board item(s) of kind \"{other}\" (omitted)"),
            ),
        }
        r.copies.check()?;
        if let Some(marks) = marks.as_mut() {
            let after = r.lengths();
            marks.item(item, before, after);
            if !matches!(head, "footprint" | "module") && r.kept.placed() > placed {
                marks.kept_lock(item);
            }
            if matches!(head, "footprint" | "module") && after.components > before.components {
                marks.footprint(item, before.components, &r.part_shapes);
            }
            if matches!(head, "footprint" | "module") {
                marks.part_locks(&r.part_locks.0, r.part_locks.1);
            }
        }
    }
    if !step {
        for _ in root.children("group") {
            r.tally.add(
                Severity::Info,
                "editor group(s) of the board (\"group\") omitted: their items are read one by one",
            );
        }
    }

    generated_notes(root, &generated, &mut r.tally);
    let openings_taken = r.via_openings();
    if let Some(marks) = marks.as_mut() {
        marks.openings_removed(&openings_taken);
    }

    let joined = outline::join_ordered(
        std::mem::take(&mut r.edge_open),
        std::mem::take(&mut r.edge_closed),
        &r.edge_pads,
    );
    if joined.repair_limit {
        r.tally
            .add(Severity::Warning, crate::outline_repair::LIMIT_NOTE);
    }
    if joined.outline.outer.segments.is_empty() {
        r.tally.add(
            Severity::Warning,
            "board(s) with no closed outline on Edge.Cuts",
        );
    }
    if joined.open_chains > 0 {
        r.tally.counts.insert(
            (
                0,
                "chain(s) of Edge.Cuts lines that do not close were omitted from the outline"
                    .into(),
            ),
            joined.open_chains,
        );
    }
    // A smaller gap is rounding, and says nothing about the drawing.
    if joined.widest_gap > crate::geom::JOIN_TOLERANCE {
        let reason = if joined.repaired_with_closed {
            "the outline does not close without that"
        } else {
            "nothing on that layer closes without that"
        };
        let place = joined
            .gap_at
            .filter(|_| joined.repaired_with_closed)
            .map_or_else(String::new, |at| {
                format!(
                    " The widest gap is near X {:.3}, Y {:.3} in KiCad.",
                    at.x,
                    0.0 - at.y
                )
            });
        r.tally.add(
            Severity::Warning,
            format!(
                "board outline(s) on Edge.Cuts with ends that do not meet: we closed gaps of up \
                 to {:.3} mm, because {reason}.{place} Check the outline in KiCad",
                joined.widest_gap
            ),
        );
    }
    if !joined.more.is_empty() {
        r.tally.counts.insert(
            (
                2,
                "further board(s) with an outline of their own on Edge.Cuts were read beside the \
                 biggest one"
                    .into(),
            ),
            joined.more.len(),
        );
    }
    if joined.outside > 0 {
        let (x0, y0, x1, y1) = joined.outside_box.unwrap_or_default();
        // In KiCad's own coordinates, Y down, so that the shape can be found there.
        let message = format!(
            "closed Edge.Cuts shape(s) outside the outline were omitted, so this part of the \
             drawing is missing from the board's outline. A shape beside a board is a board of its \
             own only when the boxes around the two do not touch, and we read at most {} boards. \
             What is drawn on an omitted one is still read, off the board. The biggest one omitted \
             is {:.3} by {:.3} mm, with its top left corner at X {x0:.3}, Y {:.3} in KiCad",
            outline::MAX_MORE + 1,
            x1 - x0,
            y1 - y0,
            0.0 - y1,
        );
        r.tally.counts.insert((0, message), joined.outside);
    }
    if joined.points > 0 {
        r.tally.counts.insert(
            (
                2,
                "Edge.Cuts line(s) of no length were omitted: they cut nothing".into(),
            ),
            joined.points,
        );
    }
    if joined.over_limit > 0 {
        r.tally.counts.insert(
            (
                0,
                "Edge.Cuts piece(s) beyond the limit were not joined".into(),
            ),
            joined.over_limit,
        );
    }
    for (e, unused) in r.embedded.iter().zip(&r.fonts_unused) {
        if *unused {
            r.tally.add(
                Severity::Info,
                format!(
                    "embedded font(s) ({}) that no text uses were not handed over",
                    e.file_name
                ),
            );
        }
    }
    let scope = Scope {
        title_block: title_block_variables(root),
        properties: root
            .children("property")
            .filter(|_| !step)
            .filter_map(|p| Some((p.str_at(0)?.to_string(), p.str_at(1)?.to_string())))
            .collect(),
        footprints: &r.fields,
        variables,
    };
    let mut resolver = Resolver::new(&scope);
    for (text, (raw, owner, layer)) in r.texts.iter_mut().zip(&r.sources) {
        text.content = resolver.resolve(raw, *owner, layer);
    }
    if !mapping.0.is_empty() {
        let mut retained = Vec::new();
        let mut kept = Vec::new();
        for (from, item) in r.copper.into_iter().enumerate() {
            let graphic =
                match &item {
                    CopperItem::Track {
                        layer,
                        from,
                        to,
                        width,
                        ..
                    } if r.layers.get(*layer).is_some_and(|l| {
                        !matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                    }) =>
                    {
                        Some(Graphic::Line {
                            layer: *layer,
                            from: *from,
                            to: *to,
                            width: *width,
                            owner: None,
                        })
                    }
                    CopperItem::TrackArc {
                        layer,
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        width,
                        ..
                    } if r.layers.get(*layer).is_some_and(|l| {
                        !matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                    }) =>
                    {
                        Some(Graphic::Arc {
                            layer: *layer,
                            center: *center,
                            radius: *radius,
                            start_deg: *start_deg,
                            end_deg: *end_deg,
                            width: *width,
                            owner: None,
                        })
                    }
                    CopperItem::Region {
                        layer,
                        contour,
                        holes,
                        ..
                    } if r.layers.get(*layer).is_some_and(|l| {
                        !matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                    }) =>
                    {
                        Some(Graphic::Area {
                            layer: *layer,
                            contour: contour.clone(),
                            holes: holes.clone(),
                            owner: None,
                        })
                    }
                    _ => None,
                };
            if let Some(graphic) = graphic {
                r.graphics.push(graphic);
            } else {
                kept.push((from, retained.len()));
                retained.push(item);
            }
        }
        r.copper = retained;
        // Only tracks, arcs, and regions leave the copper here, so no pad's paste is lost.
        rekey(&mut r.pad_paste, &kept);
        rekey(&mut r.hole_paste, &kept);
        rekey(&mut r.pad_zones, &kept);
        rekey_set(&mut r.footprint_mask, &kept);
        rekey_set(&mut r.footprint_paste, &kept);
        rekey_set(&mut r.further_layers, &kept);
        rekey_set(&mut r.outer_pads, &kept);
        rekey(&mut r.via_rings, &kept);
    }
    if !mapping.0.is_empty() {
        // A mapping may split a pad or move it off its layer, and then we do not know where its
        // paste belongs. Pads that stay as they are keep it.
        let board_model::MappedItems { kept, moved, .. } =
            board_model::map_pad_roles_tracked_with_unplaced(
                &mut r.copper,
                &mut r.graphics,
                &original_layers,
                &r.layers,
                &[],
                &mut mapping_notes,
            )?;
        // How a pour joins a pad holds on any copper layer, so it follows a pad that stays one.
        let stayed: Vec<(usize, usize)> = kept.iter().chain(&moved).copied().collect();
        rekey(&mut r.via_rings, &kept);
        for _ in 0..rekey(&mut r.pad_zones, &stayed) {
            r.tally.add(
                Severity::Dropped,
                "pad(s) that the layer mapping changes: their zone connection settings were \
                 omitted",
            );
        }
        rekey_set(&mut r.footprint_mask, &stayed);
        rekey_set(&mut r.footprint_paste, &kept);
        rekey_set(&mut r.further_layers, &stayed);
        rekey_set(&mut r.outer_pads, &stayed);
        let lost = rekey(&mut r.pad_paste, &kept) + rekey(&mut r.hole_paste, &kept);
        for _ in 0..lost {
            r.tally.add(
                Severity::Dropped,
                "pad(s) that the layer mapping changes: their solder paste was omitted",
            );
        }
    }
    // A layer mapping moves copper, so a zone's settings would no longer say what its fill is.
    let mut pour_notes = Vec::new();
    if !mapping.0.is_empty() && !r.pours.is_empty() {
        pour_notes.push(pour_note(
            Severity::Dropped,
            format!(
                "{} zone(s): with a layer mapping the outline and settings are omitted; the \
                 saved copper is kept",
                r.pours.len()
            ),
        ));
        r.pours.clear();
        r.pour_settings.clear();
    }
    for (why, count) in &r.zones_left {
        pour_notes.push(pour_note(
            Severity::Dropped,
            format!(
                "{count} zone(s) {why}: the outline and settings are omitted; the saved copper \
                 is kept, and KiCad has no zone there to fill again"
            ),
        ));
    }
    // Each zone without copper gets two notes, for two kinds of output: one that keeps zones and
    // one that does not. `ReadOutcome::keep_zone_notes` leaves the one that holds.
    let mut unfilled_read = BTreeSet::new();
    let mut unfilled_kept = BTreeSet::new();
    let mut unfilled_notes = Vec::new();
    for ((what, kept, lost_fill), count) in std::mem::take(&mut r.unfilled) {
        let (read_as, kept_as) = if lost_fill {
            (
                "whose saved fill we could not read",
                ", saved fill not read",
            )
        } else {
            ("with no filled copper in the file", "")
        };
        let read = format!(
            "{count} zone(s) {read_as} ({what}): no copper is made up, so it is omitted; fill \
             them in KiCad and save"
        );
        // With a layer mapping no zone is kept (below).
        if kept && mapping.0.is_empty() {
            let message = format!(
                "{count} zone(s) {what}{kept_as}: kept without copper; they have none until you \
                 fill them in KiCad"
            );
            unfilled_read.insert(read.clone());
            unfilled_kept.insert(message.clone());
            pour_notes.push(pour_note(Severity::Warning, message));
        }
        unfilled_notes.push(Note {
            severity: Severity::Dropped,
            message: read,
        });
    }
    if r.footprint_pours > 0 && !r.pours.is_empty() {
        pour_notes.push(pour_note(
            Severity::Info,
            format!(
                "{} zone(s) of footprints are written as zones of the board; moving a footprint \
                 does not move them",
                r.footprint_pours
            ),
        ));
    }
    // Every layer of the table is already in `r.layers`; it gets its counts, purpose and pair.
    layer_list::complete(&mut r.layers, root);
    // The layers with a drawing or a text, when this read keeps the notes for people: only those
    // are written again, so only their names go on.
    let noted: std::collections::BTreeSet<usize> = if design {
        let drawn = r.graphics.iter().map(|g| match g {
            Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. } => *layer,
        });
        drawn.chain(r.texts.iter().map(|t| t.layer)).collect()
    } else {
        Default::default()
    };
    // The names KiCad shows for copper layers, which its Gerber file names use, and for the
    // layers of notes, which a design file keeps.
    let shown_names = r
        .layers
        .iter()
        .enumerate()
        .filter(|(i, l)| {
            matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                || (noted.contains(i) && annotation_layer(&l.name))
        })
        .filter_map(|(_, l)| {
            let own = shown.get(&l.name).filter(|own| **own != l.name)?;
            Some((l.name.clone(), own.clone()))
        })
        .collect();
    // The width most outline drawings have, for a writer that gives the outline one width.
    let outline_width = r
        .edge_widths
        .iter()
        .max_by_key(|(width, count)| (**count, std::cmp::Reverse(**width)))
        .map(|(width, _)| *width as f64 / 1e6);
    // Drawings of one width need no list. A drawing that states none gets the commonest one.
    let outline_segment_widths: Vec<Vec<f64>> = if r.edge_widths.len() > 1 {
        let common = outline_width.unwrap_or(0.0);
        let widths: Vec<Vec<f64>> = joined
            .widths
            .into_iter()
            .map(|contour| {
                contour
                    .into_iter()
                    .map(|w| if w > 0.0 { w } else { common })
                    .collect()
            })
            .collect();
        // The other widths may all be of lines that are not in the outline.
        if widths.iter().flatten().all(|w| (w - common).abs() < 1e-9) {
            Vec::new()
        } else {
            widths
        }
    } else {
        Vec::new()
    };
    let variants = board_variants(root, &r.variant_entries, &mut r.kept, &mut r.tally);
    let mut appearance_notes = Vec::new();
    let mut appearance = crate::appearance::read(root, &mut appearance_notes);
    appearance.line_styles = std::mem::take(&mut r.line_styles);
    let strata = crate::stackup::sheets(root, &r.layers);
    crate::stackup::read(root, &strata, &mut r.tally);
    let lock_flags = r
        .tally
        .counts
        .get(&(
            2,
            "locked flag(s) (editor state is not retained)".to_string(),
        ))
        .copied()
        .unwrap_or(0);
    let (mut kept, answers) = r.kept.finish();
    let answered = |kind| r.tally.answered(answers.get(&kind));
    kept.read_notes = KeptNotes {
        title_block: answered(Kind::TitleBlock),
        variants: answered(Kind::Variant),
        pictures: answered(Kind::Picture),
        tables: answered(Kind::Table),
        barcodes: answered(Kind::Barcode),
    };
    let mut notes = r.tally.into_notes();
    notes.extend(r.part_fields.notes());
    notes.extend(unfilled_notes);
    notes.extend(appearance_notes);
    notes.extend(mapping_notes);
    notes.extend(resolver.notes());
    notes.sort_by_key(|n| match n.severity {
        Severity::Dropped => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    });
    let marks = marks.map_or_else(Default::default, |m| {
        m.finish(&notes, lock_flags, !mapping.0.is_empty())
    });
    Ok(ReadOutcome {
        board: Board {
            name,
            thickness,
            stack: Some(stack),
            layers: r.layers,
            outline: joined.outline,
            more_outlines: joined.more,
            copper: r.copper,
            keepouts: r.keepouts,
            unplaced_copper: Vec::new(),
            mask_openings: r.mask_openings,
            graphics: r.graphics,
            texts: r.texts,
            components: r.components,
            appearance,
            free_models: r.free_models,
            variants,
            solder_mask_expansion: mask_expansion,
            design_rules: Vec::new(),
            net_classes,
            differential_pairs: Vec::new(),
            part_classes: (r.part_classes.into_iter())
                .map(|(name, parts)| PartClass { name, parts })
                .collect(),
            nets_stated: r.nets_stated,
            strata,
            fabrication: crate::stackup::fabrication(root),
            pad_paste: r.pad_paste,
            hole_paste: r.hole_paste,
            footprint_mask: r.footprint_mask,
            footprint_paste: r.footprint_paste,
            further_layers: r.further_layers,
            outer_pads: r.outer_pads,
            pours: r.pours,
            pour_notes,
            zone_settings: ZoneSettings {
                pours: r.pour_settings,
                pads: r.pad_zones,
                unfilled_read_notes: unfilled_read,
                unfilled_kept_notes: unfilled_kept,
                unfilled_nets: r.unfilled_nets,
                notes: BTreeMap::new(),
            },
            shown_names,
            // `circuit_facts` says whether a KiCad board states its thickness.
            thickness_assumed: false,
            dimensions: r.dimensions,
            outline_width,
            outline_segment_widths,
            marks,
            kept,
            via_rings: r.via_rings,
        },
        notes,
        models: r.models_used,
        fonts: r.fonts_used,
    })
}

#[cfg(test)]
mod upright_tests {
    use super::upright_angle;

    #[test]
    fn footprint_text_angles_turn_readable() {
        // What KiCad's STEP export draws for footprint texts (docs/kicad-text-metrics.md).
        for (stored, drawn) in [
            (0.0, 0.0),
            (45.0, 45.0),
            (90.0, 90.0),
            (91.0, -89.0),
            (150.0, -30.0),
            (180.0, 0.0),
            (225.0, 45.0),
            (270.0, 90.0),
            (271.0, 271.0),
            (315.0, 315.0),
            (-30.0, -30.0),
            (-90.0, 90.0),
            (-150.0, 30.0),
            (510.0, -30.0),
        ] {
            let got = upright_angle(stored);
            assert!((got - drawn).abs() < 1e-9, "{stored}: {got} != {drawn}");
        }
        assert!(upright_angle(f64::NAN).is_nan());
    }
}

#[cfg(test)]
mod curve_room {
    use super::*;

    #[test]
    fn a_board_draws_only_as_many_curve_pieces_as_it_has_room_for() {
        let end = Point { x: 1.0, y: 0.0 };
        let piece = Segment::Line {
            from: Point::default(),
            to: end,
        };
        let three = || {
            Some(Contour {
                segments: vec![piece.clone(); 3],
            })
        };
        let mut left = 7;
        assert_eq!(with_room(&mut left, three), Some(three()));
        assert_eq!(with_room(&mut left, || None), Some(None));
        assert_eq!(with_room(&mut left, three), Some(three()));
        assert_eq!(left, 1);
        assert_eq!(with_room(&mut left, three), None);
        let mut drawn = false;
        let after = with_room(&mut left, || {
            drawn = true;
            three()
        });
        assert_eq!((after, drawn), (None, false));
    }
}
