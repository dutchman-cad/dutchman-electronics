//! Board text and graphics, and the text and graphics of footprints, in the forms of our CC0
//! KiCad 10 boards. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::copper_areas::{filled_graphic, points, ring, Arcs};
use super::pad_shapes::one_turn;
use super::{curve, point, quoted};
use dutchman_board_core::{Budget, Note, NoteMeter, Refusal, Stage, WorkMeter};
use dutchman_board_model::{
    Anchor, Board, Curve, CurveUse, FontRef, Footprint, Graphic, GraphicGeometry, Id, LayerKind,
    ObjectRef, Placement, Point, Region, Side, StrokeStyle, Text,
};
use std::collections::{BTreeMap, BTreeSet};

/// KiCad's distance between two baselines, as a multiple of the text size. We measured it on
/// `k10-text-box`: 3.21989 mm for a size of 2 mm.
const LINE_PITCH: f64 = 1.61;

/// The end of the layer table that this writer always writes.
const LAST_LAYER: &str = "(25 \"Edge.Cuts\" user)";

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
    ("User.1", "(39 \"User.1\" user)"),
    ("User.2", "(41 \"User.2\" user)"),
    ("User.3", "(43 \"User.3\" user)"),
    ("User.4", "(45 \"User.4\" user)"),
];
/// The user layers our boards show, in order.
const USER_LAYERS: [&str; 4] = ["User.1", "User.2", "User.3", "User.4"];

const OUTSIDE: &str = "Outside the KiCad board writer envelope";
const NO_LAYER: &str = "The layer has no KiCad layer that keeps its kind and side";
const UNKNOWN: &str = "The value is unknown, so none is written; KiCad may apply its own default";
const SHAPE: &str =
    "A drawing is written with a known stroke width and with lines, circular arcs, and circles";

/// Adds each layer that a written object names to the layer table, once.
pub(super) fn list_layers(output: &mut String) {
    let Some(at) = output.find(LAST_LAYER) else {
        return;
    };
    let (table, objects) = output.split_at(at);
    let mut missing = String::new();
    for (name, entry) in LAYER_TABLE {
        // A quotation mark inside a written string is escaped, so this matches tokens only.
        if objects.contains(&format!("(layer \"{name}\"")) && !table.contains(*entry) {
            missing.push_str(entry);
            missing.push(' ');
        }
    }
    output.insert_str(at, &missing);
}

/// The first line of the physical stack, and what follows its last sheet.
const STACK_START: &str = "(setup (stackup\n";
const STACK_END: &str = "\n))\n";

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

/// How a footprint-local object reaches the board.
#[derive(Clone, Copy)]
struct Local {
    mirror: bool,
    bottom: bool,
    rotation: f64,
}

impl Local {
    fn new(placement: &Placement) -> Local {
        Local {
            mirror: placement.mirror == Some(true),
            bottom: placement.side == Side::Bottom,
            rotation: placement.rotation,
        }
    }

    /// The reflection that also applies to pads. KiCad applies the rotation itself.
    fn point(self, p: Point) -> Point {
        Point::new(
            if self.mirror { -p.x } else { p.x },
            if self.bottom { -p.y } else { p.y },
        )
    }

    fn curve(self, used: &CurveUse) -> Option<CurveUse> {
        let odd = self.mirror != self.bottom;
        let angle = |a: f64| {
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

/// Writes the text and graphics of one board and of its footprints.
pub(super) struct Writer<'a> {
    board: &'a Board,
    copper: &'a [(String, String)],
    /// The user layer of each mechanical layer that holds a drawing, in ID order.
    users: BTreeMap<&'a Id, &'static str>,
    budget: &'a Budget,
    meter: WorkMeter,
    report: NoteMeter,
}

impl<'a> Writer<'a> {
    pub(super) fn new(
        board: &'a Board,
        copper: &'a [(String, String)],
        budget: &'a Budget,
    ) -> Writer<'a> {
        let footprints = board.footprints.values();
        let used: BTreeSet<&Id> = footprints
            .flat_map(|f| {
                let graphics = f.graphics.values().map(|g| &g.layer);
                graphics.chain(f.texts.values().map(|t| &t.layer))
            })
            .chain(board.graphics.values().map(|g| &g.layer))
            .chain(board.texts.values().map(|t| &t.layer))
            .collect();
        let mechanical = used.into_iter().filter(|id| {
            let layer = board.layers.get(*id);
            layer.is_some_and(|l| l.kind == LayerKind::Mechanical)
        });
        Writer {
            board,
            copper,
            users: mechanical.zip(USER_LAYERS).collect(),
            budget,
            meter: WorkMeter::new(budget),
            report: NoteMeter::default(),
        }
    }

    /// Writes the board's own graphics and texts, in ID order.
    pub(super) fn board(
        &mut self,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Result<(), Refusal> {
        for (id, graphic) in &self.board.graphics {
            self.graphic(
                &format!("{path}/graphics/{id}"),
                graphic,
                None,
                output,
                notes,
            )?;
        }
        for (id, text) in &self.board.texts {
            self.text(&format!("{path}/texts/{id}"), text, None, output, notes)?;
        }
        Ok(())
    }

    /// Writes one occurrence's footprint graphics and texts, in ID order.
    pub(super) fn footprint(
        &mut self,
        footprint: &Footprint,
        placement: &Placement,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Result<(), Refusal> {
        let local = Some(Local::new(placement));
        for (id, graphic) in &footprint.graphics {
            self.graphic(
                &format!("{path}/graphics/{id}"),
                graphic,
                local,
                output,
                notes,
            )?;
        }
        for (id, text) in &footprint.texts {
            self.text(&format!("{path}/texts/{id}"), text, local, output, notes)?;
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
            LayerKind::Mechanical => return self.users.get(id).map(|n| (*n).to_string()),
            // A user layer would come back as mechanical, and Edge.Cuts would cut the board.
            LayerKind::Unclassified | LayerKind::Outline | LayerKind::Dielectric => return None,
        };
        let top = match layer.side {
            Side::Top => true,
            Side::Bottom => false,
            Side::Internal if layer.kind == LayerKind::Copper && local.is_none() => {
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
        let width = graphic.stroke.as_ref().map(|s| s.width);
        // Each unfinished shape with its stroke width and whether it is filled.
        let mut shapes: Vec<(String, f64, bool)> = Vec::new();
        let mut bridged = false;
        let supported = match &graphic.geometry {
            GraphicGeometry::Path { path: open } => {
                let placed = local.map_or_else(|| Some(open.clone()), |l| l.path(open));
                stroked(placed.iter(), width, &mut shapes)
            }
            GraphicGeometry::Area { region } => {
                let placed = local.map_or_else(|| Some(region.clone()), |l| l.region(region));
                match placed {
                    None => false,
                    Some(region) if graphic.filled != Some(true) => {
                        stroked(contours(&region), width, &mut shapes)
                    }
                    Some(region) if region.holes.is_empty() => match filled_graphic(&region) {
                        Some(shape) => {
                            shapes.push((shape, width.unwrap_or(0.0), true));
                            true
                        }
                        None => false,
                    },
                    Some(region) => match ring(&region, Arcs::Exact, &mut self.meter)? {
                        Some(ring) => {
                            bridged = true;
                            // A stroke along the bridges would be extra ink, so it is separate.
                            shapes.push((format!("(gr_poly {}", points(&ring.corners)), 0.0, true));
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
        for (shape, width, filled) in shapes {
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
                "{shape} (stroke (width {width}) (type default)){fill} (layer \"{layer}\"))\n"
            ));
        }
        self.check(output, notes)?;
        if bridged {
            flattened(
                notes,
                &format!("{path}/geometry/region/holes"),
                "Holes join the outer contour through zero-width bridges; the covered area is exact",
            );
        }
        match (&graphic.geometry, graphic.filled) {
            (GraphicGeometry::Path { .. }, Some(true)) => dropped(
                notes,
                &format!("{path}/filled"),
                "Only an area is written filled; this path is written as its stroke",
            ),
            (GraphicGeometry::Area { .. }, None) => {
                dropped(notes, &format!("{path}/filled"), UNKNOWN);
            }
            _ => {}
        }
        let style = graphic.stroke.as_ref().and_then(|s| s.style);
        if matches!(style, Some(StrokeStyle::Dashed | StrokeStyle::Dotted)) {
            dropped(
                notes,
                &format!("{path}/stroke/style"),
                "The stroke is written solid",
            );
        }
        metadata(
            notes,
            path,
            [
                ("name", graphic.name.is_some()),
                ("attributes", !graphic.attributes.is_empty()),
                ("source_ref", graphic.source_ref.is_some()),
                ("locked", graphic.locked.is_some()),
            ],
            graphic.owner.as_ref(),
        );
        Ok(())
    }

    fn text(
        &mut self,
        path: &str,
        text: &Text,
        local: Option<Local>,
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
            dropped(notes, path, "A hidden text is not written");
            return Ok(());
        }
        let content = shown(path, text, self.budget, notes)?;
        let placed = Placed::new(text, local);
        if placed.turned {
            flattened(
                notes,
                &format!("{path}/rotation"),
                "KiCad keeps footprint text upright, so it is written a half turn round in the same place",
            );
        }
        output.push_str(&match local {
            Some(_) => format!("(fp_text user {}", quoted(&content)),
            None => format!("(gr_text {}", quoted(&content)),
        });
        let locked = local.is_none() && text.locked == Some(true);
        if locked {
            output.push_str(" (locked yes)");
        }
        let knockout = if text.knockout == Some(true) {
            " knockout"
        } else {
            ""
        };
        output.push_str(&format!(
            " (at {} {}) (layer \"{layer}\"{knockout}) (effects (font",
            point(placed.position),
            placed.angle
        ));
        if let Some(FontRef::TrueType { name, .. }) = &text.font {
            output.push_str(&format!(" (face {})", quoted(name)));
        }
        output.push_str(&format!(" (size {0} {0})", text.size));
        match text.pen_width {
            Some(pen) => output.push_str(&format!(" (thickness {pen})")),
            None => dropped(notes, &format!("{path}/pen_width"), UNKNOWN),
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
            Some(FontRef::Stroke { .. }) => dropped(
                notes,
                &format!("{path}/font"),
                "KiCad draws the text in its own stroke font",
            ),
            Some(FontRef::TrueType {
                resource: Some(_), ..
            }) => dropped(
                notes,
                &format!("{path}/font/resource"),
                "The font is named but not embedded",
            ),
            _ => {}
        }
        if text
            .line_spacing
            .is_some_and(|s| (s - LINE_PITCH).abs() > 1e-9)
        {
            dropped(notes, &format!("{path}/line_spacing"), OUTSIDE);
        }
        if text.wrap_width.is_some() {
            dropped(
                notes,
                &format!("{path}/wrap_width"),
                "The text keeps only its own line breaks",
            );
        }
        metadata(
            notes,
            path,
            [
                ("name", text.name.is_some()),
                ("attributes", !text.attributes.is_empty()),
                ("source_ref", text.source_ref.is_some()),
                // An unlocked board text is one without the token.
                ("locked", local.is_some() && text.locked.is_some()),
            ],
            text.owner.as_ref(),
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
                "KiCad reads this literal text as a variable",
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
            "The variable stays in the text; its scope and saved value are not written",
        );
        return Ok(text.text.clone());
    }
    let Some(value) = &e.resolved else {
        dropped(
            notes,
            &field,
            "The expression has no known value, so the text is written as authored",
        );
        return Ok(text.text.clone());
    };
    flattened(
        notes,
        &field,
        "The expression is written as its known value",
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
    turned: bool,
}

impl Placed {
    fn new(text: &Text, local: Option<Local>) -> Placed {
        let mut placed = Placed {
            position: text.position,
            // Adding zero turns a negative zero into zero.
            angle: text.rotation + 0.0,
            mirrored: text.mirror == Some(true),
            anchor: text.anchor,
            turned: false,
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
        // The stored angle of a footprint text includes the footprint's own.
        placed.angle = one_turn(placed.angle, local.rotation).rem_euclid(360.0);
        if placed.angle > 90.0 && placed.angle <= 270.0 {
            placed.angle = (placed.angle + 180.0).rem_euclid(360.0);
            placed.anchor = opposite(placed.anchor);
            placed.turned = true;
        }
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

/// The anchor that keeps a text over the same place after a half turn.
fn opposite(anchor: Anchor) -> Anchor {
    match anchor {
        Anchor::TopLeft => Anchor::BottomRight,
        Anchor::TopCenter => Anchor::BottomCenter,
        Anchor::TopRight => Anchor::BottomLeft,
        Anchor::MiddleLeft => Anchor::MiddleRight,
        Anchor::Center => Anchor::Center,
        Anchor::MiddleRight => Anchor::MiddleLeft,
        Anchor::BottomLeft => Anchor::TopRight,
        Anchor::BottomCenter => Anchor::TopCenter,
        Anchor::BottomRight => Anchor::TopLeft,
    }
}

/// How many curves a drawing has.
fn curves(geometry: &GraphicGeometry) -> u64 {
    let count = match geometry {
        GraphicGeometry::Path { path } => path.len(),
        GraphicGeometry::Area { region } => contours(region).map(Vec::len).sum(),
    };
    count as u64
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

fn flattened(notes: &mut Vec<Note>, path: &str, message: &str) {
    notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
}

/// Reports the common object fields that are present and not written.
fn metadata(
    notes: &mut Vec<Note>,
    path: &str,
    fields: [(&str, bool); 4],
    owner: Option<&ObjectRef>,
) {
    for (key, present) in fields.into_iter().chain([("owner", owner.is_some())]) {
        if present {
            dropped(notes, &format!("{path}/{key}"), OUTSIDE);
        }
    }
}
