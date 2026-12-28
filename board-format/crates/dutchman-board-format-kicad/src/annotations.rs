//! Board text and graphics, and the text and graphics of footprints, in the forms of our CC0
//! KiCad 10 boards. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::copper_areas::{filled_graphic, joined_notes, points, rings, Arcs};
use super::dimensions::Dimension;
use super::kept::Table;
use super::marks::Marks;
use super::pad_shapes::{num, one_turn};
use super::{curve, fit, in_order, line_width, point, quoted, WELD};
use dutchman_board_core::{not_written, Budget, Note, NoteMeter, Refusal, Stage, WorkMeter};
use dutchman_board_model::{
    object_path, Anchor, Board, Component, Curve, CurveUse, FontRef, Footprint, Graphic,
    GraphicGeometry, Id, LayerKind, LayerRole, ObjectKind, ObjectRef, Placement, Point, Region,
    Side, StrokeStyle, Text, KICAD_EM_PER_SIZE,
};
use std::collections::{BTreeMap, BTreeSet};

/// KiCad's distance between two baselines, as a multiple of the text size. We measured it on
/// `k10-text-box`: 3.21989 mm for a size of 2 mm.
const LINE_PITCH: f64 = 1.61;

/// The end of the layer table that this writer always writes.
pub(super) const LAST_LAYER: &str = "(25 \"Edge.Cuts\" user)";

/// The layers a drawing may need, as every KiCad 10 board of ours lists them.
const LAYER_TABLE: &[(&str, &str)] = &[
    ("F.Paste", "(13 \"F.Paste\" user)"),
    ("B.Paste", "(15 \"B.Paste\" user)"),
    ("F.SilkS", "(5 \"F.SilkS\" user \"F.Silkscreen\")"),
    ("B.SilkS", "(7 \"B.SilkS\" user \"B.Silkscreen\")"),
    ("F.Mask", "(1 \"F.Mask\" user)"),
    ("B.Mask", "(3 \"B.Mask\" user)"),
    ("F.CrtYd", "(31 \"F.CrtYd\" user \"F.Courtyard\")"),
    ("B.CrtYd", "(29 \"B.CrtYd\" user \"B.Courtyard\")"),
    ("F.Fab", "(35 \"F.Fab\" user)"),
    ("B.Fab", "(33 \"B.Fab\" user)"),
];
/// The names of KiCad's own layers that our table can list beside the copper and the edge.
pub(super) fn table_names() -> impl Iterator<Item = &'static str> {
    LAYER_TABLE.iter().map(|(name, _)| *name)
}

/// The most user layers of a KiCad board, `User.1` (39), `User.2` (41), and so on. KiCad 10.0.9
/// opened and saved a board of ours with all 45.
const USER_LAYERS: usize = 45;
/// The font name of a text that KiCad draws in its own letters.
const KICAD_FONT: &str = "KiCad Font";

const NO_LAYER: &str =
    "KiCad has no layer like the one this is on, so it is missing from the new file";
const UNKNOWN: &str =
    "The original board does not give this value, so KiCad may use its own. Check it there";
const LOOSE: &str =
    "A courtyard line that closes no outline moves to the fabrication layer, because KiCad \
     reports an error for it on the courtyard";
const SHAPE: &str =
    "This drawing has no known line width, has a curve other than a straight line or circle \
     arc, or is too complex to fill, so it is missing from the new file";

/// The first line of the physical stack, and what follows its last sheet.
pub(super) const STACK_START: &str = "(setup (stackup\n";
pub(super) const STACK_END: &str = "\n))\n";

/// Gives each mask, paste, and silkscreen layer of the layer table a line in the physical stack.
/// KiCad 10.0.9 ignores every thickness of a stack that does not list exactly the layers of the
/// table. The words are those of `k10-four-layer-stackup`, where paste and silkscreen have no
/// thickness either. A mask that the document gives no sheet has none here, with a note.
pub(super) fn complete_stack(output: &mut String, notes: &mut Vec<Note>, path: &str) {
    let Some(start) = output.find(STACK_START) else {
        return;
    };
    let (before, stack) = output.split_at(start);
    let Some(end) = stack.find(STACK_END) else {
        return;
    };
    let sheets = stack.get(..end).unwrap_or_default();
    let missing = |name: &str| {
        let quoted = format!("\"{name}\"");
        before.contains(&quoted) && !sheets.contains(&quoted)
    };
    let mut lines = |names: [(&str, &str); 3]| {
        let mut added = String::new();
        for (name, kind) in names {
            if !missing(name) {
                continue;
            }
            added.push_str(&format!("(layer \"{name}\" (type \"{kind}\"))\n"));
            if name.ends_with(".Mask") {
                let path = format!("{path}/stackup/strata");
                notes.push(
                    Note::new("target.feature_dropped", Stage::Encode, UNKNOWN).with_path(path),
                );
            }
        }
        added
    };
    let top = lines([
        ("F.SilkS", "Top Silk Screen"),
        ("F.Paste", "Top Solder Paste"),
        ("F.Mask", "Top Solder Mask"),
    ]);
    let bottom = lines([
        ("B.Mask", "Bottom Solder Mask"),
        ("B.Paste", "Bottom Solder Paste"),
        ("B.SilkS", "Bottom Silk Screen"),
    ]);
    // The later place first, so that the earlier one stays where it is.
    output.insert_str(start.saturating_add(end).saturating_add(1), &bottom);
    output.insert_str(start.saturating_add(STACK_START.len()), &top);
}

/// How an object reaches the frame of the footprint it is written in.
#[derive(Clone, Copy)]
struct Local {
    mirror: bool,
    bottom: bool,
    rotation: f64,
    /// For an object of the board that the part owns: where the part is. The object has board
    /// coordinates and the layer it is on, so it takes no reflection.
    around: Option<Point>,
}

impl Local {
    fn new(placement: &Placement) -> Local {
        Local {
            mirror: placement.mirror == Some(true),
            bottom: placement.side == Side::Bottom,
            rotation: placement.rotation,
            around: None,
        }
    }

    /// The frame of a part for what the board itself holds of it.
    fn owned(placement: &Placement) -> Local {
        Local {
            mirror: false,
            bottom: false,
            rotation: placement.rotation,
            around: Some(placement.position),
        }
    }

    /// The reflection that also applies to pads. KiCad applies the rotation itself, to the parts
    /// of both faces alike, so an object in board coordinates is turned back by it.
    fn point(self, p: Point) -> Point {
        if let Some(origin) = self.around {
            let (x, y) = (p.x - origin.x, p.y - origin.y);
            let (sin, cos) = sin_cos(self.rotation);
            return Point::new(num(x * cos + y * sin), num(y * cos - x * sin));
        }
        Point::new(
            if self.mirror { -p.x } else { p.x },
            if self.bottom { -p.y } else { p.y },
        )
    }

    fn curve(self, used: &CurveUse) -> Option<CurveUse> {
        let odd = self.mirror != self.bottom;
        let angle = |a: f64| {
            if self.around.is_some() {
                return one_turn(a, -self.rotation);
            }
            let a = if self.mirror { 180.0 - a % 360.0 } else { a };
            if self.bottom {
                -a
            } else {
                a
            }
        };
        let turn = |sweep: f64| if odd { -sweep } else { sweep };
        let mut interval = used.interval;
        let curve = match (&used.curve, used.interval) {
            (Curve::Line { start, end }, _) => Curve::Line {
                start: self.point(*start),
                end: self.point(*end),
            },
            (Curve::Circle { center, radius }, None) => Curve::Circle {
                center: self.point(*center),
                radius: *radius,
            },
            // A trimmed circle counts from +X, which the reflection moves.
            (Curve::Circle { center, radius }, Some([a, b])) => {
                interval = None;
                Curve::Arc {
                    center: self.point(*center),
                    radius: *radius,
                    start_angle: angle(360.0 * a),
                    sweep: turn(360.0 * (b - a)),
                }
            }
            (
                Curve::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep,
                },
                _,
            ) => Curve::Arc {
                center: self.point(*center),
                radius: *radius,
                start_angle: angle(*start_angle),
                sweep: turn(*sweep),
            },
            _ => return None,
        };
        Some(CurveUse {
            curve,
            // One reflection turns a contour the other way round; walk it backward.
            reversed: used.reversed != odd,
            interval,
        })
    }

    fn path(self, path: &[CurveUse]) -> Option<Vec<CurveUse>> {
        let mut out: Vec<_> = path.iter().map(|c| self.curve(c)).collect::<Option<_>>()?;
        if self.mirror != self.bottom {
            out.reverse();
        }
        Some(out)
    }

    fn region(self, region: &Region) -> Option<Region> {
        Some(Region {
            outer: self.path(&region.outer)?,
            holes: region
                .holes
                .iter()
                .map(|h| self.path(h))
                .collect::<Option<_>>()?,
            fill_rule: region.fill_rule,
        })
    }
}

/// The sine and cosine of an angle in degrees, exact for a quarter turn.
fn sin_cos(angle: f64) -> (f64, f64) {
    let angle = angle.rem_euclid(360.0);
    if angle == 0.0 {
        (0.0, 1.0)
    } else if angle == 90.0 {
        (1.0, 0.0)
    } else if angle == 180.0 {
        (0.0, -1.0)
    } else if angle == 270.0 {
        (-1.0, 0.0)
    } else {
        angle.to_radians().sin_cos()
    }
}

/// What the board holds of one part.
#[derive(Default)]
struct Owned<'a> {
    graphics: Vec<(&'a Id, &'a Graphic)>,
    texts: Vec<(&'a Id, &'a Text)>,
}

/// An outline that a part owns, in the frame of its footprint.
pub(super) fn in_footprint(placement: &Placement, path: &[CurveUse]) -> Option<Vec<CurveUse>> {
    Local::owned(placement).path(path)
}

/// An area that a part owns, in the frame of its footprint.
pub(super) fn area_in_footprint(placement: &Placement, region: &Region) -> Option<Region> {
    Local::owned(placement).region(region)
}

/// The part whose footprint an object of the board is written in, if it has one.
pub(super) fn owner<'a>(board: &'a Board, owner: Option<&'a ObjectRef>) -> Option<&'a Id> {
    let owner = owner.filter(|o| o.kind == ObjectKind::Component)?;
    let part = board.components.get(&owner.id)?;
    let placed = matches!(part.placement.side, Side::Top | Side::Bottom)
        && board.footprints.contains_key(&part.footprint);
    placed.then_some(&owner.id)
}

/// A mechanical layer's KiCad layer and its line in the layer table.
struct UserLayer {
    name: String,
    entry: String,
}

/// The number in the layer table of one of KiCad's layers of notes that no side has: its own
/// adhesive, comment, drawing, eco, and margin layers, and `User.1` to `User.45`, as KiCad 10 lists them.
fn note_layer_number(name: &str) -> Option<usize> {
    let number = match name {
        "F.Adhes" => 9,
        "B.Adhes" => 11,
        "Dwgs.User" => 17,
        "Cmts.User" => 19,
        "Eco1.User" => 21,
        "Eco2.User" => 23,
        "Margin" => 27,
        _ => {
            let digits = name.strip_prefix("User.")?;
            let n = (1..=USER_LAYERS).find(|n| n.to_string() == digits)?;
            n.checked_mul(2)?.checked_add(37)?
        }
    };
    Some(number)
}

/// The names under which KiCad shows its layers of notes. Its IPC-2581 files have only these.
const SHOWN_NOTE_LAYERS: [(&str, &str); 4] = [
    ("Dwgs.User", "User.Drawings"),
    ("Cmts.User", "User.Comments"),
    ("Eco1.User", "User.Eco1"),
    ("Eco2.User", "User.Eco2"),
];

/// The KiCad layer of each mechanical layer that holds a drawing. A layer with the name of one of
/// KiCad's own layers of notes is that layer, with the name it shows there. The first layer of glue
/// on a side is KiCad's adhesive layer of that side, unless one has its name. The others become
/// user layers in ID order; a layer's own name goes into the table when it cannot be taken for
/// another layer.
fn user_layers<'a>(board: &'a Board, used: BTreeSet<&'a Id>) -> BTreeMap<&'a Id, UserLayer> {
    let mechanical: Vec<_> = used
        .into_iter()
        .filter_map(|id| {
            let layer = board.layers.get(id)?;
            (layer.kind == LayerKind::Mechanical).then_some((id, layer))
        })
        .collect();
    let mut kicad = BTreeSet::new();
    let mut taken = BTreeSet::new();
    let mut users = BTreeMap::new();
    let named = mechanical.iter().map(|(id, layer)| {
        let name = layer.name.as_deref().unwrap_or_default();
        let shown = layer.attributes.get("shown_name").map(String::as_str);
        (id, name, shown)
    });
    // A layer with KiCad's own name comes before one with the name that KiCad shows for it.
    let shown_only = named.clone().filter_map(|(id, name, _)| {
        let (kicad, shown) = (SHOWN_NOTE_LAYERS.into_iter()).find(|(_, shown)| *shown == name)?;
        Some((id, kicad, Some(shown)))
    });
    for (id, name, shown) in named.chain(shown_only) {
        let Some(number) = note_layer_number(name) else {
            continue;
        };
        if !kicad.insert(name.to_string()) {
            continue;
        }
        let own = match shown {
            Some(own)
                if !own.is_empty()
                    && !own.ends_with(".Cu")
                    && own != "Edge.Cuts"
                    && note_layer_number(own).is_none()
                    && taken.insert(own) =>
            {
                format!(" {}", quoted(own))
            }
            _ => String::new(),
        };
        let entry = format!("({number} \"{name}\" user{own})");
        let name = name.to_string();
        users.insert(*id, UserLayer { name, entry });
    }
    for (id, layer) in &mechanical {
        let (name, shown) = match layer.side {
            Side::Top => ("F.Adhes", "F.Adhesive"),
            Side::Bottom => ("B.Adhes", "B.Adhesive"),
            _ => continue,
        };
        if users.contains_key(id) || !layer.roles.contains(&LayerRole::Adhesive) {
            continue;
        }
        let Some(number) = note_layer_number(name).filter(|_| kicad.insert(name.to_string()))
        else {
            continue;
        };
        // As every KiCad 10 board of ours lists them: `(9 "F.Adhes" user "F.Adhesive")`.
        let entry = format!("({number} \"{name}\" user \"{shown}\")");
        taken.insert(shown);
        let name = name.to_string();
        users.insert(*id, UserLayer { name, entry });
    }
    let mut free_names = (1..=USER_LAYERS)
        .map(|n| format!("User.{n}"))
        .filter(|name| !kicad.contains(name));
    for (id, layer) in mechanical {
        if users.contains_key(id) {
            continue;
        }
        let Some(name) = free_names.next() else {
            break;
        };
        let Some(number) = note_layer_number(&name) else {
            continue;
        };
        let given = layer.name.as_deref().map(str::trim).unwrap_or_default();
        let free = !given.is_empty() && !like_kicad(given) && taken.insert(given);
        let own = if free {
            format!(" {}", quoted(given))
        } else {
            String::new()
        };
        let entry = format!("({number} \"{name}\" user{own})");
        users.insert(id, UserLayer { name, entry });
    }
    users
}

/// The lines of the layer table for the fabrication and courtyard layers that show a name of their
/// own, by KiCad's name of the layer.
fn renamed_layers(board: &Board) -> BTreeMap<&'static str, String> {
    let mut renamed = BTreeMap::new();
    for (name, number, kind, side) in [
        ("F.Fab", 35, LayerKind::Fabrication, Side::Top),
        ("B.Fab", 33, LayerKind::Fabrication, Side::Bottom),
        ("F.CrtYd", 31, LayerKind::Courtyard, Side::Top),
        ("B.CrtYd", 29, LayerKind::Courtyard, Side::Bottom),
    ] {
        let own = board
            .layers
            .values()
            .filter(|l| l.kind == kind && l.side == side && l.name.as_deref() == Some(name))
            .find_map(|l| l.attributes.get("shown_name"))
            .filter(|own| !own.is_empty());
        if let Some(own) = own {
            renamed.insert(name, format!("({number} \"{name}\" user {})", quoted(own)));
        }
    }
    renamed
}

/// Whether a name is one that KiCad gives a layer: `Edge.Cuts`, `In1.Cu`, `User.2`.
fn like_kicad(name: &str) -> bool {
    let ends = |end: &str| name.ends_with(end);
    ends(".Cu")
        || name.starts_with("User.")
        || matches!(name, "Edge.Cuts" | "Margin")
        || LAYER_TABLE
            .iter()
            .any(|(_, entry)| entry.contains(&format!("\"{name}\"")))
}

/// The most lines and arcs of one footprint's courtyard that we look through; one with more is
/// written as it is.
const MAX_COURTYARD_PIECES: usize = 2_000;

/// One line or arc of a courtyard, where it ends up.
struct Piece {
    front: bool,
    start: Point,
    middle: Point,
    end: Point,
}

impl Piece {
    fn closed(&self) -> bool {
        self.start.distance(self.end) < WELD
    }

    /// Whether the two draw the same line or arc, in either direction.
    fn same(&self, other: &Piece) -> bool {
        let near = |a: Point, b: Point| a.distance(b) < WELD;
        self.front == other.front
            && near(self.middle, other.middle)
            && (near(self.start, other.start) && near(self.end, other.end)
                || near(self.start, other.end) && near(self.end, other.start))
    }
}

/// Which pieces belong to a closed figure: we take away each piece with an end that no other piece
/// meets, until none is left. A piece drawn twice counts once.
fn closed(pieces: &[Piece]) -> Vec<bool> {
    // The first piece that draws what each one draws.
    let first: Vec<usize> = (pieces.iter().enumerate())
        .map(|(i, piece)| pieces.iter().position(|p| p.same(piece)).unwrap_or(i))
        .collect();
    let mut alive: Vec<bool> = first.iter().enumerate().map(|(i, f)| i == *f).collect();
    // For each end of a piece, the other pieces that meet it.
    let meets: Vec<[Vec<usize>; 2]> = (pieces.iter().enumerate())
        .map(|(i, piece)| {
            [piece.start, piece.end].map(|end| {
                (pieces.iter().enumerate())
                    .filter(|(j, other)| {
                        *j != i
                            && first.get(*j) == Some(j)
                            && other.front == piece.front
                            && (other.start.distance(end) < WELD || other.end.distance(end) < WELD)
                    })
                    .map(|(j, _)| j)
                    .collect()
            })
        })
        .collect();
    let mut check: Vec<usize> = (0..pieces.len()).collect();
    while let Some(i) = check.pop() {
        let (Some(piece), Some(ends)) = (pieces.get(i), meets.get(i)) else {
            continue;
        };
        if alive.get(i) != Some(&true) || piece.closed() {
            continue;
        }
        let free = |end: &Vec<usize>| !end.iter().any(|j| alive.get(*j) == Some(&true));
        if ends.iter().any(free) {
            if let Some(state) = alive.get_mut(i) {
                *state = false;
            }
            check.extend(ends.iter().flatten());
        }
    }
    (first.iter())
        .map(|f| alive.get(*f) == Some(&true))
        .collect()
}

/// Writes the text and graphics of one board and of its footprints.
pub(super) struct Writer<'a> {
    board: &'a Board,
    /// The path of the board in the document.
    path: String,
    copper: &'a [(String, String)],
    users: BTreeMap<&'a Id, UserLayer>,
    /// What the board holds of each part that is written.
    owned: BTreeMap<&'a Id, Owned<'a>>,
    /// The paths of the courtyard drawings of the current part that close no figure.
    loose: BTreeSet<String>,
    /// The paths of the texts of the current part that its fields show.
    shown: BTreeSet<String>,
    budget: &'a Budget,
    meter: WorkMeter,
    report: NoteMeter,
}

impl<'a> Writer<'a> {
    pub(super) fn new(
        // `kept` has the layers of what the document keeps beside the board's own lists.
        (board, kept): (&'a Board, BTreeSet<&'a Id>),
        copper: &'a [(String, String)],
        budget: &'a Budget,
        path: String,
    ) -> Writer<'a> {
        let footprints = board.footprints.values();
        let used: BTreeSet<&Id> = footprints
            .flat_map(|f| {
                let graphics = f.graphics.values().map(|g| &g.layer);
                graphics.chain(f.texts.values().map(|t| &t.layer))
            })
            .chain(board.graphics.values().map(|g| &g.layer))
            .chain(board.texts.values().map(|t| &t.layer))
            .chain(kept)
            .collect();
        let mut owned: BTreeMap<&Id, Owned> = BTreeMap::new();
        for (id, graphic) in in_order(&board.graphics) {
            if let Some(part) = owner(board, graphic.owner.as_ref()) {
                owned.entry(part).or_default().graphics.push((id, graphic));
            }
        }
        for (id, text) in in_order(&board.texts) {
            if let Some(part) = owner(board, text.owner.as_ref()) {
                owned.entry(part).or_default().texts.push((id, text));
            }
        }
        Writer {
            board,
            path,
            copper,
            users: user_layers(board, used),
            owned,
            loose: BTreeSet::new(),
            shown: BTreeSet::new(),
            budget,
            meter: WorkMeter::new(budget),
            report: NoteMeter::default(),
        }
    }

    /// The KiCad user layer that stands for a mechanical layer with drawings or texts.
    pub(super) fn user_layer(&self, id: &Id) -> Option<&str> {
        self.users.get(id).map(|u| u.name.as_str())
    }

    /// Adds each layer that a written object names to the layer table, once.
    pub(super) fn list_layers(&self, output: &mut String) {
        let Some(at) = output.find(LAST_LAYER) else {
            return;
        };
        let (table, objects) = output.split_at(at);
        let mut missing = String::new();
        let renamed = renamed_layers(self.board);
        let known = LAYER_TABLE
            .iter()
            .map(|(name, entry)| (*name, renamed.get(name).map_or(*entry, String::as_str)));
        // In the order of KiCad's numbers, so that it does not depend on the IDs in the document.
        let mut users: Vec<&UserLayer> = self.users.values().collect();
        users.sort_by_key(|u| note_layer_number(&u.name));
        let users = users
            .into_iter()
            .map(|u| (u.name.as_str(), u.entry.as_str()));
        for (name, entry) in known.chain(users) {
            // A quotation mark inside a written string is escaped, so this matches tokens only.
            if objects.contains(&format!("(layer \"{name}\"")) && !table.contains(entry) {
                missing.push_str(entry);
                missing.push(' ');
            }
        }
        output.insert_str(at, &missing);
    }

    /// Writes the graphics and texts that no part owns, in the order of [`in_order`].
    pub(super) fn board(
        &mut self,
        (dimensions, tables): (&[Dimension], &[Table]),
        marks: &mut Marks,
        output: &mut String,
        notes: &mut Vec<Note>,
    ) -> Result<(), Refusal> {
        let board = self.board;
        // A dimension whose layer KiCad does not get is left to its lines, which say so.
        let dimensions: Vec<(&Dimension, String)> = dimensions
            .iter()
            .filter_map(|d| Some((d, self.layer(&d.layer, None)?)))
            .collect();
        let tables: Vec<(&Table, String)> = tables
            .iter()
            .filter_map(|t| Some((t, self.layer(t.layer, None)?)))
            .collect();
        let mut graphics: BTreeSet<&str> = dimensions
            .iter()
            .flat_map(|(d, _)| d.graphics.iter().map(String::as_str))
            .collect();
        graphics.extend(tables.iter().flat_map(|(t, _)| t.graphics.iter().copied()));
        let mut texts: BTreeSet<&str> = dimensions
            .iter()
            .filter_map(|(d, _)| d.text.as_deref())
            .collect();
        texts.extend(tables.iter().flat_map(|(t, _)| t.texts.iter().copied()));
        for (id, graphic) in in_order(&board.graphics) {
            if owner(board, graphic.owner.as_ref()).is_none() && !graphics.contains(id.as_str()) {
                let path = object_path(&self.path, "graphics", id);
                let from = output.len();
                self.graphic(&path, graphic, None, output, notes)?;
                let locked = graphic.locked == Some(true);
                marks.stamp(output, from, ObjectKind::Graphic, id, locked);
            }
        }
        for (id, text) in in_order(&board.texts) {
            if owner(board, text.owner.as_ref()).is_none() && !texts.contains(id.as_str()) {
                let path = object_path(&self.path, "texts", id);
                let from = output.len();
                self.text(&path, text, None, None, output, notes)?;
                // A board text's lock is among its own words.
                marks.stamp(output, from, ObjectKind::Text, id, false);
            }
        }
        for (dimension, layer) in dimensions {
            let mut written = String::new();
            let held = dimension
                .text
                .as_ref()
                .and_then(|id| Some((id, board.texts.get(id)?)));
            if let Some((id, text)) = held {
                let path = object_path(&self.path, "texts", id);
                self.text(&path, text, None, None, &mut written, notes)?;
            }
            let from = output.len();
            output.push_str(&dimension.form(&layer, &written));
            let lines = dimension.graphics.iter().map(String::as_str);
            let text = dimension.text.iter().map(String::as_str);
            let drawn = lines
                .map(|id| (ObjectKind::Graphic, id))
                .chain(text.map(|id| (ObjectKind::Text, id)));
            marks.stamp_all(output, from, drawn);
            self.check(output, notes)?;
        }
        for (table, layer) in tables {
            let from = output.len();
            table.write(&layer, output, self.budget)?;
            let lines = table.graphics.iter().map(|id| (ObjectKind::Graphic, *id));
            let texts = table.texts.iter().map(|id| (ObjectKind::Text, *id));
            marks.stamp_all(output, from, lines.chain(texts));
            if table.names_a_font {
                let path = format!("/extensions/{}", super::kept::TABLES);
                dropped(
                    notes,
                    &path,
                    "The font is named but not embedded, so the letters look right only where it \
                     is installed",
                );
            }
            self.check(output, notes)?;
        }
        Ok(())
    }

    /// Writes the designator and the value of a part. A field takes the place of the text that
    /// shows it on the board, on the silkscreen if there is one, so that no text is there twice.
    /// Without such a text the field is hidden: KiCad 10.0.9 shows a field that has no place.
    pub(super) fn fields(
        &mut self,
        id: &Id,
        component: &Component,
        footprint: &Footprint,
        output: &mut String,
        notes: &mut Vec<Note>,
    ) -> Result<(), Refusal> {
        self.shown.clear();
        let placement = &component.placement;
        for (name, word, layer) in [
            ("Reference", Some(&component.designator), "SilkS"),
            ("Value", component.value.as_ref(), "Fab"),
        ] {
            let Some(word) = word else {
                continue;
            };
            match self.showing(id, footprint, placement, word)? {
                Some((path, text, local)) => {
                    self.text(&path, text, Some(local), Some(name), output, notes)?;
                    self.shown.insert(path);
                }
                None => {
                    if word.contains("${") {
                        let field = if name == "Reference" {
                            "designator"
                        } else {
                            "value"
                        };
                        let path = object_path(&self.path, "components", id) + "/" + field;
                        dropped(notes, &path, fit::VARIABLE);
                    }
                    output.push_str(&fit::hidden_field(name, word, layer, placement));
                }
            }
        }
        Ok(())
    }

    /// The path of the footprint of a part, which holds its graphics and its texts.
    fn definition(&self, part: &Id) -> String {
        let used = self.board.components.get(part);
        object_path(
            &self.path,
            "footprints",
            used.map_or("", |c| c.footprint.as_str()),
        )
    }

    /// The text of a part that shows this word and no field has yet: its path, and its frame.
    fn showing<'t>(
        &mut self,
        id: &Id,
        footprint: &'t Footprint,
        placement: &Placement,
        word: &str,
    ) -> Result<Option<(String, &'t Text, Local)>, Refusal>
    where
        'a: 't,
    {
        if word.trim().is_empty() {
            return Ok(None);
        }
        let owned = self.owned.get(id).into_iter().flat_map(|o| &o.texts);
        let owned = owned.map(|(text_id, text)| {
            let path = object_path(&self.path, "texts", text_id);
            (path, *text, Local::owned(placement))
        });
        let definition = self.definition(id);
        let own = in_order(&footprint.texts)
            .into_iter()
            .map(|(text_id, text)| {
                let path = object_path(&definition, "texts", text_id);
                (path, text, Local::new(placement))
            });
        let mut found = None;
        let mut looked_at = 0;
        for (path, text, local) in owned.chain(own) {
            looked_at += 1;
            let shows = text.text == word
                && text.expression.is_none()
                && text.visible != Some(false)
                && !self.shown.contains(&path)
                && self.layer(&text.layer, Some(local)).is_some();
            if !shows {
                continue;
            }
            let layer = self.board.layers.get(&text.layer);
            if layer.is_some_and(|l| l.kind == LayerKind::Silkscreen) {
                found = Some((path, text, local));
                break;
            }
            found = found.or(Some((path, text, local)));
        }
        self.meter.spend(looked_at)?;
        Ok(found)
    }

    /// Writes one occurrence's footprint graphics and texts, and those the board holds of it, in
    /// the order of [`in_order`].
    pub(super) fn footprint(
        &mut self,
        id: &Id,
        footprint: &Footprint,
        placement: &Placement,
        output: &mut String,
        notes: &mut Vec<Note>,
    ) -> Result<(), Refusal> {
        let path = self.definition(id);
        let owned = self
            .owned
            .get(id)
            .map(|o| o.graphics.clone())
            .unwrap_or_default();
        self.find_loose(&path, footprint, &owned, placement)?;
        if let Some(owned) = self.owned.remove(id) {
            let local = Some(Local::owned(placement));
            for (id, graphic) in owned.graphics {
                let path = object_path(&self.path, "graphics", id);
                self.graphic(&path, graphic, local, output, notes)?;
            }
            for (id, text) in owned.texts {
                let path = object_path(&self.path, "texts", id);
                if !self.shown.contains(&path) {
                    self.text(&path, text, local, None, output, notes)?;
                }
            }
        }
        let local = Some(Local::new(placement));
        for (id, graphic) in in_order(&footprint.graphics) {
            self.graphic(
                &object_path(&path, "graphics", id),
                graphic,
                local,
                output,
                notes,
            )?;
        }
        for (id, text) in in_order(&footprint.texts) {
            let path = object_path(&path, "texts", id);
            if !self.shown.contains(&path) {
                self.text(&path, text, local, None, output, notes)?;
            }
        }
        Ok(())
    }

    /// Finds the courtyard lines and arcs of one footprint that are no part of a closed figure,
    /// such as a cross that marks its middle. KiCad 10.0.9 calls a courtyard with one malformed.
    fn find_loose(
        &mut self,
        path: &str,
        footprint: &Footprint,
        owned: &[(&Id, &Graphic)],
        placement: &Placement,
    ) -> Result<(), Refusal> {
        self.loose.clear();
        let own = (owned.iter()).map(|(id, graphic)| {
            let path = object_path(&self.path, "graphics", id);
            (path, *graphic, Local::owned(placement))
        });
        let held = (footprint.graphics.iter()).map(|(id, graphic)| {
            let path = object_path(path, "graphics", id);
            (path, graphic, Local::new(placement))
        });
        let mut pieces = Vec::new();
        // The path of each drawing, and for each piece the place of its drawing in that list.
        let mut paths = Vec::new();
        let mut places = Vec::new();
        for (path, graphic, local) in own.chain(held) {
            let GraphicGeometry::Path { path: open } = &graphic.geometry else {
                continue;
            };
            let Some(layer) = self.layer(&graphic.layer, Some(local)) else {
                continue;
            };
            if !layer.ends_with(".CrtYd") {
                continue;
            }
            // A layer with KiCad's own name comes from a KiCad board, whose drawings stay where
            // they are.
            let source = self.board.layers.get(&graphic.layer);
            if matches!(
                source.and_then(|l| l.name.as_deref()),
                Some("F.CrtYd" | "B.CrtYd")
            ) {
                continue;
            }
            self.meter.spend(curves(&graphic.geometry))?;
            let place = paths.len();
            paths.push(path);
            for used in local.path(open).unwrap_or_default() {
                let Some((a, b)) = used.effective_interval() else {
                    continue;
                };
                let at = |t| used.curve.point_at(t);
                if let (Some(start), Some(middle), Some(end)) = (at(a), at((a + b) / 2.0), at(b)) {
                    pieces.push(Piece {
                        front: layer.starts_with('F'),
                        start,
                        middle,
                        end,
                    });
                    places.push(place);
                }
                if pieces.len() > MAX_COURTYARD_PIECES {
                    return Ok(());
                }
            }
        }
        let count = pieces.len() as u64;
        self.meter.spend(count.saturating_mul(count))?;
        let open = places.into_iter().zip(closed(&pieces));
        let open: BTreeSet<usize> = (open.filter(|(_, closed)| !closed))
            .map(|(place, _)| place)
            .collect();
        for (place, path) in paths.into_iter().enumerate() {
            if open.contains(&place) {
                self.loose.insert(path);
            }
        }
        Ok(())
    }

    fn check(&mut self, output: &str, notes: &[Note]) -> Result<(), Refusal> {
        self.budget.check(
            "max_output_bytes",
            self.budget.max_output_bytes,
            output.len() as u64,
        )?;
        self.report.check(self.budget, notes)?;
        Ok(())
    }

    /// The KiCad layer of a picture or a barcode, whose layer is the one it is on. KiCad 10.0.9
    /// keeps a picture on the edge layer, where it cuts nothing.
    pub(super) fn kept_layer(&self, id: &Id) -> Option<String> {
        let outline = |l: &&dutchman_board_model::Layer| l.kind == LayerKind::Outline;
        let edge = self.board.layers.get(id).filter(outline);
        edge.map_or_else(|| self.layer(id, None), |_| Some("Edge.Cuts".into()))
    }

    /// The KiCad layer of the same kind on the side where the object ends up.
    fn layer(&self, id: &Id, local: Option<Local>) -> Option<String> {
        let layer = self.board.layers.get(id)?;
        let kind = match layer.kind {
            LayerKind::Copper => "Cu",
            LayerKind::SolderMask => "Mask",
            LayerKind::Paste => "Paste",
            LayerKind::Silkscreen => "SilkS",
            LayerKind::Fabrication => "Fab",
            LayerKind::Courtyard => "CrtYd",
            LayerKind::Mechanical => return self.users.get(id).map(|u| u.name.clone()),
            // A user layer would come back as mechanical, and Edge.Cuts would cut the board.
            LayerKind::Unclassified | LayerKind::Outline | LayerKind::Dielectric => return None,
        };
        let top = match layer.side {
            Side::Top => true,
            Side::Bottom => false,
            Side::Internal
                if layer.kind == LayerKind::Copper && local.is_none_or(|l| l.around.is_some()) =>
            {
                let found = self.copper.iter().find(|(c, _)| c == id);
                return found.map(|(_, name)| name.clone());
            }
            _ => return None,
        };
        // A flipped footprint carries its drawings to the other side.
        let front = top != local.is_some_and(|l| l.bottom);
        Some(format!("{}.{kind}", if front { "F" } else { "B" }))
    }

    fn graphic(
        &mut self,
        path: &str,
        graphic: &Graphic,
        local: Option<Local>,
        output: &mut String,
        notes: &mut Vec<Note>,
    ) -> Result<(), Refusal> {
        self.meter.spend(1)?;
        self.check(output, notes)?;
        let Some(layer) = self.layer(&graphic.layer, local) else {
            dropped(notes, path, NO_LAYER);
            return Ok(());
        };
        // A footprint's drawings are copied for each placement, so each one is paid for.
        self.meter.spend(curves(&graphic.geometry))?;
        let mut layer = layer;
        if self.loose.contains(path) {
            if let Some(side) = layer.strip_suffix(".CrtYd") {
                layer = format!("{side}.Fab");
                // Only the layer changes, so the note names that field and not the whole drawing.
                flattened(notes, &format!("{path}/layer"), LOOSE);
            }
        }
        let width = graphic.stroke.as_ref().map(|s| s.width);
        // Each unfinished shape with its stroke width and whether it is filled.
        let mut shapes: Vec<(String, f64, bool)> = Vec::new();
        let mut bridged = false;
        let supported =
            match &graphic.geometry {
                GraphicGeometry::Path { path: open } => {
                    let placed = local.map_or_else(|| Some(open.clone()), |l| l.path(open));
                    let placed = placed.map(|p| whole_circle(&p).map_or(p, |circle| vec![circle]));
                    stroked(placed.iter(), width, &mut shapes)
                }
                GraphicGeometry::Area { region } => {
                    let placed = local.map_or_else(|| Some(region.clone()), |l| l.region(region));
                    match placed {
                        None => false,
                        Some(region) if graphic.filled != Some(true) => {
                            stroked(contours(&region), width, &mut shapes)
                        }
                        Some(region) if region.holes.is_empty() && region.fill_rule.is_none() => {
                            match filled_graphic(&region) {
                                Some(shape) => {
                                    shapes.push((shape, width.unwrap_or(0.0), true));
                                    true
                                }
                                None => false,
                            }
                        }
                        Some(region) => match rings(&region, Arcs::Exact, &mut self.meter)? {
                            Some(found) => {
                                bridged = !region.holes.is_empty();
                                joined_notes(notes, &format!("{path}/geometry/region"), &found);
                                // A stroke along the bridges would be extra ink, so it is separate.
                                shapes.extend(found.rings.iter().map(|r| {
                                    (format!("(gr_poly {}", points(&r.corners)), 0.0, true)
                                }));
                                width.is_none() || stroked(contours(&region), width, &mut shapes)
                            }
                            None => false,
                        },
                    }
                }
            };
        if !supported {
            dropped(notes, path, SHAPE);
            return Ok(());
        }
        let line = match graphic.stroke.as_ref().and_then(|s| s.style) {
            None | Some(StrokeStyle::Solid) => "default",
            Some(StrokeStyle::Dashed) => "dash",
            Some(StrokeStyle::Dotted) => "dot",
            Some(StrokeStyle::DashDot) => "dash_dot",
            Some(StrokeStyle::DashDotDot) => "dash_dot_dot",
        };
        let from = output.len();
        for (shape, width, filled) in shapes {
            // A filled shape may have no line. KiCad gives any other shape one of 0.1 mm then.
            let width = if filled { width } else { line_width(width) };
            let shape = if local.is_some() {
                shape.replacen("(gr_", "(fp_", 1)
            } else {
                shape
            };
            let fill = if filled {
                " (fill yes)"
            } else if shape.contains("_circle ") {
                " (fill no)"
            } else {
                ""
            };
            output.push_str(&format!(
                "{shape} (stroke (width {width}) (type {line})){fill} (layer \"{layer}\"))\n"
            ));
        }
        // The caller locks a drawing of the board, together with the ID that a group needs.
        if local.is_some() && graphic.locked == Some(true) {
            super::marks::lock(output, from);
        }
        self.check(output, notes)?;
        if bridged {
            flattened(
                notes,
                &format!("{path}/geometry/region/holes"),
                "The holes in this shape join its edge by cuts with no width, so you see a seam \
                 there. The covered area is the same",
            );
        }
        match (&graphic.geometry, graphic.filled) {
            (GraphicGeometry::Path { .. }, Some(true)) => dropped(
                notes,
                &format!("{path}/filled"),
                "This line is marked as filled, but KiCad fills only closed shapes, so you see \
                 just the line",
            ),
            (GraphicGeometry::Area { .. }, None) => {
                dropped(notes, &format!("{path}/filled"), UNKNOWN);
            }
            _ => {}
        }
        metadata(
            notes,
            path,
            [
                ("name", graphic.name.is_some()),
                ("attributes", !graphic.attributes.is_empty()),
                ("source_ref", graphic.source_ref.is_some()),
            ],
            graphic.owner.as_ref().filter(|_| !is_owned(local)),
        );
        Ok(())
    }

    /// Writes a text, or the field of this name in its place.
    fn text(
        &mut self,
        path: &str,
        text: &Text,
        local: Option<Local>,
        field: Option<&str>,
        output: &mut String,
        notes: &mut Vec<Note>,
    ) -> Result<(), Refusal> {
        self.meter.spend(1)?;
        self.check(output, notes)?;
        let Some(layer) = self.layer(&text.layer, local) else {
            dropped(notes, path, NO_LAYER);
            return Ok(());
        };
        // KiCad saves no hidden board text, and our boards show no hidden footprint text.
        if text.visible == Some(false) {
            dropped(notes, path, "A hidden text is missing from the new file");
            return Ok(());
        }
        let content = shown(path, text, self.budget, notes)?;
        let placed = Placed::new(text, local);
        output.push_str(&match (field, local) {
            (Some(name), _) => format!("(property {} {}", quoted(name), quoted(&content)),
            (None, Some(_)) => format!("(fp_text user {}", quoted(&content)),
            (None, None) => format!("(gr_text {}", quoted(&content)),
        });
        if text.locked == Some(true) {
            output.push_str(" (locked yes)");
        }
        let knockout = if text.knockout == Some(true) {
            " knockout"
        } else {
            ""
        };
        let unlocked = if placed.unlocked {
            " (unlocked yes)"
        } else {
            ""
        };
        output.push_str(&format!(
            " (at {} {}){unlocked} (layer \"{layer}\"{knockout}) (effects (font",
            point(placed.position),
            placed.angle
        ));
        // An empty name is no face: KiCad's own font is the one without the token.
        let face = match &text.font {
            Some(FontRef::TrueType { name, .. }) if !name.trim().is_empty() => Some(name),
            _ => None,
        };
        if let Some(name) = face {
            output.push_str(&format!(" (face {})", quoted(name)));
        }
        output.push_str(&format!(
            " (size {} {})",
            text.kicad_size(),
            text.kicad_width()
        ));
        // A line spacing is a multiple of the size, and KiCad's size is not the em. KiCad spaces
        // the lines of an outline font by the file's value, and those of its stroke font not.
        let per_size = match &text.font {
            Some(FontRef::TrueType { .. }) => KICAD_EM_PER_SIZE,
            _ => 1.0,
        };
        let spacing = text
            .line_spacing
            .map(|s| s * per_size / LINE_PITCH)
            .filter(|s| (s - 1.0).abs() > 1e-6);
        let stated = spacing.filter(|s| face.is_some() && *s > 0.0 && *s <= 100.0);
        if let Some(spacing) = stated {
            output.push_str(&format!(" (line_spacing {})", num(spacing)));
        }
        match text.pen_width {
            Some(pen) if face.is_none() || pen > 0.0 => {
                output.push_str(&format!(" (thickness {pen})"));
            }
            // The letters of a TrueType font are outlines, which have no pen, but the bar of
            // `~{CS}` is a line. KiCad 10.0.9 crashes when it saves such a text with no width or
            // a width of zero, so the file always states one: an eighth of the size, and a fifth for
            // bold. It does not change the letters (`k10-font-overbar`).
            _ if face.is_some() => {
                let parts = if text.bold == Some(true) { 5.0 } else { 8.0 };
                let pen = num(text.kicad_size() / parts);
                output.push_str(&format!(" (thickness {pen})"));
            }
            _ => dropped(notes, &format!("{path}/pen_width"), UNKNOWN),
        }
        for (token, set) in [("bold", text.bold), ("italic", text.italic)] {
            if set == Some(true) {
                output.push_str(&format!(" ({token} yes)"));
            }
        }
        output.push(')');
        output.push_str(&placed.justify());
        output.push_str("))\n");
        self.check(output, notes)?;
        match &text.font {
            Some(FontRef::Stroke { name, .. }) if name != KICAD_FONT => dropped(
                notes,
                &format!("{path}/font"),
                "KiCad does not have the font of this text, so it draws the letters in its own stroke \
                 font, which can look different",
            ),
            Some(FontRef::TrueType { resource, .. }) if face.is_some() => dropped(
                notes,
                &format!(
                    "{path}/font{}",
                    if resource.is_some() { "/resource" } else { "" }
                ),
                "The font is named but not embedded, so the letters look right only where it is \
                 installed",
            ),
            Some(FontRef::TrueType { .. }) => dropped(
                notes,
                &format!("{path}/font"),
                "The font has no name, so KiCad draws the text in its own stroke font",
            ),
            _ => {}
        }
        // The spacing of a text of one line changes nothing.
        if spacing.is_some() && stated.is_none() && content.contains('\n') {
            outside(notes, &format!("{path}/line_spacing"));
        }
        if text.wrap_width.is_some() {
            dropped(
                notes,
                &format!("{path}/wrap_width"),
                "The text no longer wraps by itself, so a long line can reach past its frame \
                 and over its neighbors. Check it and add line breaks",
            );
        }
        metadata(
            notes,
            path,
            [
                ("name", text.name.is_some()),
                ("attributes", !text.attributes.is_empty()),
                ("source_ref", text.source_ref.is_some()),
            ],
            text.owner.as_ref().filter(|_| !is_owned(local)),
        );
        Ok(())
    }
}

/// The string to write. A KiCad variable stays one; another expression becomes its known value.
fn shown(
    path: &str,
    text: &Text,
    budget: &Budget,
    notes: &mut Vec<Note>,
) -> Result<String, Refusal> {
    let Some(e) = &text.expression else {
        if text.text.contains("${") {
            dropped(
                notes,
                &format!("{path}/text"),
                "KiCad reads part of this text as a variable, so it can show other words. Check \
                 it there",
            );
        }
        return Ok(text.text.clone());
    };
    let field = format!("{path}/expression");
    let inside = !e.expression.is_empty() && text.text.contains(&e.expression);
    if inside && e.expression.contains("${") {
        dropped(
            notes,
            &field,
            "The variable stays in the text, but KiCad fills it in its own way. Check what the \
             text shows",
        );
        return Ok(text.text.clone());
    }
    let Some(value) = &e.resolved else {
        dropped(
            notes,
            &field,
            "We do not know what this formula in the text gives, so the text shows the formula \
             itself",
        );
        return Ok(text.text.clone());
    };
    flattened(
        notes,
        &field,
        "A formula in the text is replaced by its result, so it no longer updates",
    );
    if !inside {
        return Ok(value.clone());
    }
    // A long value in place of many short expressions must not outgrow the output.
    let count = text.text.matches(e.expression.as_str()).count() as u64;
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        count.saturating_mul(value.len() as u64),
    )?;
    Ok(text.text.replace(&e.expression, value))
}

/// A text's position, angle, and justification as KiCad stores them.
struct Placed {
    position: Point,
    angle: f64,
    mirrored: bool,
    anchor: Anchor,
    /// KiCad turns footprint text that would read upside down, unless it is unlocked.
    unlocked: bool,
}

impl Placed {
    fn new(text: &Text, local: Option<Local>) -> Placed {
        let mut placed = Placed {
            position: text.position,
            // Adding zero turns a negative zero into zero.
            angle: text.rotation + 0.0,
            mirrored: text.mirror == Some(true),
            anchor: text.anchor,
            unlocked: false,
        };
        let Some(local) = local else {
            return placed;
        };
        placed.position = local.point(text.position);
        placed.angle %= 360.0;
        // A reflection in front of a turn is the opposite turn of a mirrored text.
        if local.mirror {
            placed.angle = -placed.angle;
            placed.mirrored = !placed.mirrored;
        }
        if local.bottom {
            placed.angle = 180.0 - placed.angle;
            placed.mirrored = !placed.mirrored;
        }
        // The stored angle of a footprint text includes the footprint's own, which the angle of
        // a text of the board has already.
        if local.around.is_none() {
            placed.angle = one_turn(placed.angle, local.rotation);
        }
        placed.angle = num(placed.angle.rem_euclid(360.0));
        placed.unlocked = placed.angle > 90.0 && placed.angle <= 270.0;
        placed
    }

    fn justify(&self) -> String {
        let (across, up) = match self.anchor {
            Anchor::TopLeft => (" left", " top"),
            Anchor::TopCenter => ("", " top"),
            Anchor::TopRight => (" right", " top"),
            Anchor::MiddleLeft => (" left", ""),
            Anchor::Center => ("", ""),
            Anchor::MiddleRight => (" right", ""),
            Anchor::BottomLeft => (" left", " bottom"),
            Anchor::BottomCenter => ("", " bottom"),
            Anchor::BottomRight => (" right", " bottom"),
        };
        let mirror = if self.mirrored { " mirror" } else { "" };
        if across.is_empty() && up.is_empty() && mirror.is_empty() {
            return String::new();
        }
        format!(" (justify{across}{up}{mirror})")
    }
}

/// Whether an object of the board is written in the footprint of its part.
fn is_owned(local: Option<Local>) -> bool {
    local.is_some_and(|l| l.around.is_some())
}

/// How many curves a drawing has.
fn curves(geometry: &GraphicGeometry) -> u64 {
    let count = match geometry {
        GraphicGeometry::Path { path } => path.len(),
        GraphicGeometry::Area { region } => contours(region).map(Vec::len).sum(),
    };
    count as u64
}

/// The circle that a path of two or more arcs goes once around. KiCad has one drawing for it, so
/// a circle that was read as two halves stays one, with one line pattern around it.
fn whole_circle(path: &[CurveUse]) -> Option<CurveUse> {
    const UNIT: f64 = 1e-6;
    let [first, _, ..] = path else { return None };
    let Curve::Arc { center, radius, .. } = first.curve else {
        return None;
    };
    let mut end = first.endpoints()?.0;
    let mut around: f64 = 0.0;
    for used in path {
        let Curve::Arc {
            center: c,
            radius: r,
            sweep,
            ..
        } = used.curve
        else {
            return None;
        };
        let (a, b) = used.effective_interval()?;
        let turned = sweep * (b - a) * if used.reversed { -1.0 } else { 1.0 };
        let (from, to) = used.endpoints()?;
        let elsewhere = c.distance(center) > UNIT || (r - radius).abs() > UNIT;
        // Each arc goes on where the one before it ends, and turns the same way.
        if elsewhere || from.distance(end) > UNIT || turned * around < 0.0 {
            return None;
        }
        around += turned;
        end = to;
    }
    ((around.abs() - 360.0).abs() <= UNIT).then(|| CurveUse::new(Curve::Circle { center, radius }))
}

fn contours(region: &Region) -> impl Iterator<Item = &Vec<CurveUse>> {
    std::iter::once(&region.outer).chain(&region.holes)
}

/// Adds every curve of the paths as a stroke. False when the width is unknown, there is nothing
/// to draw, or a curve is outside the envelope.
fn stroked<'p>(
    paths: impl Iterator<Item = &'p Vec<CurveUse>>,
    width: Option<f64>,
    shapes: &mut Vec<(String, f64, bool)>,
) -> bool {
    let Some(width) = width else {
        return false;
    };
    let mut any = false;
    for used in paths.flatten() {
        let Some(parts) = curve(used) else {
            return false;
        };
        any = true;
        shapes.extend(parts.into_iter().map(|part| (part, width, false)));
    }
    any
}

fn dropped(notes: &mut Vec<Note>, path: &str, message: &str) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
}

/// Notes a value that the KiCad board file does not get.
fn outside(notes: &mut Vec<Note>, path: &str) {
    dropped(notes, path, &not_written("the KiCad board", path));
}

fn flattened(notes: &mut Vec<Note>, path: &str, message: &str) {
    notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
}

/// Reports the common object fields that are present and not written.
fn metadata(
    notes: &mut Vec<Note>,
    path: &str,
    fields: [(&str, bool); 3],
    owner: Option<&ObjectRef>,
) {
    for (key, present) in fields.into_iter().chain([("owner", owner.is_some())]) {
        if present {
            outside(notes, &format!("{path}/{key}"));
        }
    }
}
