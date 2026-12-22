//! Conversion from reader geometry to a validated neutral document.
use board_model as b;
use dutchman_board_core::{
    Budget, BudgetExceeded, Note, NoteMeter, Refusal, RefusalKind, Stage, WorkMeter,
};
use dutchman_board_model as n;
use serde_json::json;
use std::collections::BTreeMap;

mod copper;

/// Millimeters: the distance within which the readers treat two outline ends as one point.
pub const READER_JOIN_TOLERANCE: f64 = 0.001;

/// The most validation findings one refusal names; it gives the exact number of all of them.
const MAX_NAMED_FINDINGS: usize = 8;

/// A board that has no valid neutral document.
fn invalid(message: impl std::fmt::Display) -> Refusal {
    Refusal::new(RefusalKind::Invalid, "convert.invalid", message.to_string())
}

/// What one conversion may still spend.
struct Limits<'a> {
    budget: &'a Budget,
    work: WorkMeter,
    notes: NoteMeter,
}

impl Limits<'_> {
    /// Spends `work` units on one object and counts the notes added since the last call.
    fn check(&mut self, work: usize, doc: &n::Document) -> Result<(), BudgetExceeded> {
        self.work.spend(work as u64)?;
        self.notes.check(self.budget, &doc.notes)
    }
}

/// What the pads and vias ask about the board, found once and not again for each of them.
struct Lookup<'a> {
    board: &'a b::Board,
    /// The copper layers from the top face down.
    stack: Vec<usize>,
    /// The place of each copper layer in the stack.
    places: BTreeMap<usize, usize>,
    /// The first component with each designator.
    components: BTreeMap<&'a str, usize>,
    /// The solder mask layers that are on a side.
    masks: Vec<(usize, b::Side)>,
}

impl<'a> Lookup<'a> {
    fn new(board: &'a b::Board) -> Lookup<'a> {
        let stack = copper_stack(board);
        let mut components = BTreeMap::new();
        for (i, c) in board.components.iter().enumerate() {
            components.entry(c.designator.as_str()).or_insert(i);
        }
        Lookup {
            board,
            places: stack.iter().enumerate().map(|(p, l)| (*l, p)).collect(),
            stack,
            components,
            masks: board
                .layers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.kind == b::LayerKind::SolderMask)
                .filter_map(|(i, l)| Some((i, l.side?)))
                .collect(),
        }
    }

    /// The copper layer that takes the place of `layer` when the board is turned over.
    fn mirrored(&self, layer: usize) -> usize {
        let place = self.places.get(&layer);
        place
            .and_then(|p| self.stack.iter().rev().nth(*p))
            .copied()
            .unwrap_or(layer)
    }
}

fn point(p: b::Point) -> n::Point {
    n::Point::new(p.x, p.y)
}
fn path(c: &b::Contour, ccw: Option<bool>) -> n::Path {
    let mut out = Vec::new();
    for s in &c.segments {
        match *s {
            b::Segment::Line { from, to } => out.push(n::CurveUse::new(n::Curve::Line {
                start: point(from),
                end: point(to),
            })),
            b::Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0);
                let parts = if sweep.abs() > 180.0 { 2 } else { 1 };
                for i in 0..parts {
                    out.push(n::CurveUse::new(n::Curve::Arc {
                        center: point(center),
                        radius,
                        start_angle: start_deg + f64::from(i) * sweep / f64::from(parts),
                        sweep: sweep / f64::from(parts),
                    }));
                }
            }
        }
    }
    if let Some(ccw) = ccw {
        if (n::signed_area(&n::sample_path(&out, 32)) > 0.0) != ccw {
            out.reverse();
            for c in &mut out {
                c.reversed = !c.reversed;
            }
        }
    }
    out
}
fn region(c: &b::Contour, holes: &[b::Contour]) -> n::Region {
    n::Region {
        outer: path(c, Some(true)),
        holes: holes.iter().map(|h| path(h, Some(false))).collect(),
        fill_rule: None,
    }
}
fn dropped(doc: &mut n::Document, field: &str, message: impl Into<String>) {
    doc.notes
        .push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(field));
}

/// The copper layers from the top face down, as indexes into [`b::Board::layers`]. The layer that
/// stands for all copper at once has neither a side nor a position, so it is not one of them.
fn copper_stack(board: &b::Board) -> Vec<usize> {
    let mut stack: Vec<_> = board
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            matches!(l.kind, b::LayerKind::Copper | b::LayerKind::Plane)
                && (l.side.is_some() || l.position.is_some())
        })
        .map(|(i, l)| {
            let side = match l.side {
                Some(b::Side::Top) => 0,
                None => 1,
                Some(b::Side::Bottom) => 2,
            };
            (side, l.position.map_or(0.0, |p| p.depth), i)
        })
        .collect();
    stack.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    stack.into_iter().map(|(_, _, i)| i).collect()
}

/// A drill through the pad's center. Its profile keeps the hole's own turn, in the pad's frame.
fn drill(hole: b::Hole, id: String, plated: bool) -> n::Drill {
    let profile = match hole {
        b::Hole::Round { diameter } => n::DrillProfile::Round { diameter },
        b::Hole::Square { side, rotation_deg } => n::DrillProfile::Square {
            size: side,
            rotation: rotation_deg,
        },
        b::Hole::Slot {
            width,
            length,
            rotation_deg,
        } => n::DrillProfile::Slot {
            width,
            length,
            rotation: rotation_deg,
        },
    };
    n::Drill {
        id,
        profile,
        offset: n::Point::default(),
        plating: if plated {
            n::Plating::Plated
        } else {
            n::Plating::Unplated
        },
        plating_thickness: None,
        size_meaning: None,
        span: n::DrillSpan::Through,
        backdrill: None,
    }
}

fn shape(s: b::PadShape, x: f64, y: f64) -> n::Shape {
    match s {
        b::PadShape::Round if (x - y).abs() <= f64::EPSILON => n::Shape::Circle { diameter: x },
        b::PadShape::Round | b::PadShape::Oval => n::Shape::Oval {
            width: x,
            height: y,
        },
        b::PadShape::Rectangle => n::Shape::Rectangle {
            width: x,
            height: y,
        },
        b::PadShape::RoundedRectangle { radius_ratio } => n::Shape::RoundedRectangle {
            width: x,
            height: y,
            corner_radius: None,
            corner_radius_ratio: Some(radius_ratio),
            corners: None,
        },
    }
}
fn local(p: b::Point, origin: b::Point, angle: f64, flip: bool) -> b::Point {
    let (s, c) = angle.to_radians().sin_cos();
    let x = p.x - origin.x;
    let y = p.y - origin.y;
    b::Point {
        x: c * x + s * y,
        y: (-s * x + c * y) * if flip { -1.0 } else { 1.0 },
    }
}
fn custom(shapes: &[b::Contour], at: b::Point, angle: f64, flip: bool) -> n::Shape {
    let operations = shapes
        .iter()
        .map(|contour| {
            let mut c = contour.clone();
            for segment in &mut c.segments {
                match segment {
                    b::Segment::Line { from, to } => {
                        *from = local(*from, at, angle, flip);
                        *to = local(*to, at, angle, flip);
                    }
                    b::Segment::Arc {
                        center,
                        start_deg,
                        end_deg,
                        clockwise,
                        ..
                    } => {
                        *center = local(*center, at, angle, flip);
                        *start_deg -= angle;
                        *end_deg -= angle;
                        if flip {
                            *start_deg = -*start_deg;
                            *end_deg = -*end_deg;
                            *clockwise = !*clockwise;
                        }
                    }
                }
            }
            n::CustomOperation {
                op: n::ShapeOp::Union,
                region: region(&c, &[]),
            }
        })
        .collect();
    n::Shape::Custom { operations }
}
fn pad(
    lookup: &Lookup,
    out: &mut n::Board,
    doc: &mut n::Document,
    item: &b::CopperItem,
    i: usize,
    net: n::NetRef,
) -> Result<(), Refusal> {
    let (board, stack) = (lookup.board, &lookup.stack);
    let (layer, at, owner, hole, plated, rotation, inner, tented, expansion) = match item {
        b::CopperItem::Pad {
            layer,
            at,
            owner,
            hole,
            plated,
            rotation_deg,
            inner,
            tented,
            mask_expansion,
            ..
        } => (
            *layer,
            *at,
            owner,
            *hole,
            *plated,
            *rotation_deg,
            inner,
            tented,
            mask_expansion,
        ),
        b::CopperItem::PolygonPad {
            layer,
            at,
            owner,
            hole,
            plated,
            inner,
            tented,
            mask_expansion,
            ..
        } => (
            *layer,
            *at,
            owner,
            *hole,
            *plated,
            0.0,
            inner,
            tented,
            mask_expansion,
        ),
        _ => return Ok(()),
    };
    let component = owner
        .as_ref()
        .and_then(|o| lookup.components.get(o.as_str()))
        .and_then(|j| Some((*j, board.components.get(*j)?)));
    let source = board
        .layers
        .get(layer)
        .ok_or_else(|| invalid("Pad layer is missing"))?;
    let (fid, cid, position, angle, flip) = if let Some((j, c)) = component {
        (
            format!("footprint-{j}"),
            format!("component-{j}"),
            local(at, c.at, c.rotation_deg, c.side == b::Side::Bottom),
            c.rotation_deg,
            c.side == b::Side::Bottom,
        )
    } else {
        // The carrier sits at the board origin, on the side of a pad that is on one face only.
        let flip = source.side == Some(b::Side::Bottom);
        let side = if flip { "bottom" } else { "top" };
        let fid = format!("loose-footprint-{i}");
        let cid = format!("loose-component-{i}");
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"attributes":{},"pads":{}})).map_err(invalid)?,
        );
        out.components.insert(cid.clone(),serde_json::from_value(json!({"attributes":{},"footprint":fid,"designator":format!("loose-pad-{i}"),"placement":{"position":{"x":0.0,"y":0.0},"side":side},"body_mode":"unknown"})).map_err(invalid)?);
        dropped(
            doc,
            &format!("/copper/{i}/owner"),
            "A pad without a resolved component owner uses a generated carrier component.",
        );
        let position = local(at, b::Point::default(), 0.0, flip);
        (fid, cid, position, 0.0, flip)
    };
    let sign = if flip { -1.0 } else { 1.0 };
    // A plain pad's shapes and hole turn with the pad. A polygon pad is drawn in board
    // coordinates, so its pad has no turn and its contours and hole take the footprint's frame.
    let plain = matches!(item, b::CopperItem::Pad { .. });
    let frame = if plain { rotation } else { angle };
    let turn = if plain {
        (rotation - angle) * sign
    } else {
        0.0
    };
    // A footprint's layers are described as if it were placed on the top side.
    let placed = |j: usize| if flip { lookup.mirrored(j) } else { j };
    // The first contours a pad has for an inner layer count.
    let mut own_shapes = BTreeMap::new();
    for (j, contours) in inner {
        own_shapes.entry(*j).or_insert(contours);
    }
    let all = source.side.is_none() && source.position.is_none();
    let mut ps = n::Padstack::default();
    let own_layer = [layer];
    let targets: &[usize] = if all && !stack.is_empty() {
        stack
    } else {
        &own_layer
    };
    for &j in targets {
        let Some(l) = board.layers.get(j) else {
            continue;
        };
        let key = format!("layer-{}", placed(j));
        let copper = if let Some(contours) = own_shapes.get(&j) {
            if contours.is_empty() {
                ps.layers.insert(key, n::LayerShape::NoCopper);
                continue;
            }
            custom(contours, at, frame, flip)
        } else {
            match item {
                b::CopperItem::Pad {
                    shape: s,
                    size_x,
                    size_y,
                    bottom,
                    ..
                } => {
                    let (s, x, y) = if all && l.side == Some(b::Side::Bottom) {
                        bottom.unwrap_or((*s, *size_x, *size_y))
                    } else {
                        (*s, *size_x, *size_y)
                    };
                    shape(s, x, y)
                }
                b::CopperItem::PolygonPad { shapes, bottom, .. } => custom(
                    if all && l.side == Some(b::Side::Bottom) {
                        bottom.as_deref().unwrap_or(shapes)
                    } else {
                        shapes
                    },
                    at,
                    frame,
                    flip,
                ),
                _ => continue,
            }
        };
        ps.layers.insert(
            key,
            n::LayerShape::Shape {
                shape: copper,
                offset: n::Point::default(),
                rotation: 0.0,
            },
        );
    }
    for &(j, side) in &lookup.masks {
        // The board side this footprint-local mask layer ends up on.
        let index = usize::from((side == b::Side::Bottom) != flip);
        if let Some(t) = tented.get(index).copied().flatten() {
            ps.tenting.insert(format!("layer-{j}"), t);
        }
        if let Some(e) = expansion
            .get(index)
            .copied()
            .flatten()
            .or(board.solder_mask_expansion)
        {
            ps.margins.insert(
                format!("layer-{j}"),
                n::Margin {
                    absolute: Some(e),
                    ratio: None,
                    order: None,
                    inherited_from: None,
                },
            );
        }
    }
    let drills = hole
        .map(|h| {
            let mut d = drill(h, format!("pad-drill-{i}"), plated);
            match &mut d.profile {
                n::DrillProfile::Slot { rotation, .. }
                | n::DrillProfile::Square { rotation, .. } => {
                    let from = if plain { 0.0 } else { angle };
                    *rotation = (*rotation - from) * sign;
                }
                _ => {}
            }
            d
        })
        .into_iter()
        .collect::<Vec<_>>();
    if tented.iter().any(Option::is_some) || expansion.iter().any(Option::is_some) {
        dropped(doc, &format!("/copper/{i}/mask"), "Mask settings without a corresponding mask layer and margin inheritance are outside this envelope.");
    }
    let pid = format!("pad-{i}");
    let number = item.pad_number().filter(|n| !n.is_empty());
    let p = serde_json::from_value(
        json!({"attributes":{},"position":point(position),"number":number,"rotation":turn,"padstack":ps,"drills":drills}),
    )
    .map_err(invalid)?;
    if let Some(f) = out.footprints.get_mut(&fid) {
        f.pads.insert(pid.clone(), p);
    }
    if let Some(c) = out.components.get_mut(&cid) {
        c.pad_nets.insert(pid, net);
    }
    if number.is_none() {
        dropped(
            doc,
            &format!("/copper/{i}/number"),
            "The source does not give this pad a number; the pad number remains unknown.",
        );
    }
    Ok(())
}

/// The document extension that holds every design rule as its source record.
pub const SOURCE_RULES: &str = "board_neutral.source_rules";

/// The most rules one note names; its count is exact, and it says how many names it left out.
const MAX_NAMED_RULES: usize = 64;

/// One note for the rules in `names`, all kept as source records for the reason `message` gives.
fn retained(message: &str, names: Vec<String>) -> Option<Note> {
    if names.is_empty() {
        return None;
    }
    let mut note = Note::new("rule.opaque_retained", Stage::Encode, message)
        .with_path(format!("/extensions/{SOURCE_RULES}"));
    note.count = names.len() as u64;
    note.omitted_examples = names.len().saturating_sub(MAX_NAMED_RULES) as u64;
    note.objects = names.into_iter().take(MAX_NAMED_RULES).collect();
    Some(note)
}

/// Writes the design rules. A rule that is on, applies to every object, and has values we
/// understand becomes a neutral rule. Every rule also keeps its source record, and notes name
/// those that have nothing else: a narrower scope never becomes a board-wide rule.
fn design_rules(board: &b::Board, out: &mut n::Board, doc: &mut n::Document) {
    if board.design_rules.is_empty() {
        return;
    }
    let mut records = Vec::new();
    let (mut off, mut beside, mut narrower, mut unread) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The kinds with a neutral rule: another rule of such a kind may be an exception to it.
    let typed: std::collections::BTreeSet<&str> = board
        .design_rules
        .iter()
        .filter(|r| r.enabled && r.board_wide && r.constraint.is_some())
        .map(|r| r.kind.as_str())
        .collect();
    for (i, rule) in board.design_rules.iter().enumerate() {
        let mut record = json!({
            "name": rule.name,
            "kind": rule.kind,
            "scopes": rule.scopes,
            "enabled": rule.enabled,
            "fields": rule.fields,
        });
        let scopes = rule.scopes.join("; ");
        let label = format!("{} ({}): {scopes}", rule.name, rule.kind);
        match rule.constraint {
            _ if !rule.enabled => off.push(label),
            Some(constraint) if rule.board_wide => {
                let id = format!("rule-{i}");
                if let Some(fields) = record.as_object_mut() {
                    fields.insert("rule".into(), json!(id));
                }
                let constraint = match constraint {
                    b::RuleConstraint::Clearance { min } => n::Constraint::Clearance { min },
                    b::RuleConstraint::TrackWidth {
                        min,
                        preferred,
                        max,
                    } => n::Constraint::TrackWidth {
                        min: Some(min),
                        preferred: Some(preferred),
                        max: Some(max),
                    },
                };
                out.rules.insert(
                    id,
                    n::Rule {
                        name: Some(rule.name.clone()),
                        attributes: [
                            ("source_kind".to_string(), rule.kind.clone()),
                            ("source_scope".to_string(), scopes),
                        ]
                        .into_iter()
                        .collect(),
                        source_ref: None,
                        locked: None,
                        scope: vec![n::Selector::All],
                        priority: rule.priority,
                        constraint,
                    },
                );
            }
            _ if typed.contains(rule.kind.as_str()) => beside.push(label),
            _ if !rule.board_wide => narrower.push(label),
            _ => unread.push(label),
        }
        records.push(record);
    }
    doc.extensions.insert(
        SOURCE_RULES.into(),
        n::Extension {
            version: "1".into(),
            required: false,
            value: json!({ "rules": records }),
        },
    );
    doc.notes.extend(retained(
        "Design rules of a kind, or with values, that we do not read are kept as source records.",
        unread,
    ));
    doc.notes.extend(retained(
        "Design rules for some objects only are kept as source records with their scope as written.",
        narrower,
    ));
    doc.notes.extend(
        retained(
            "Design rules beside a board-wide rule of the same kind are kept as source records \
             with their scope as written; the board-wide values may not hold where these apply.",
            beside,
        )
        .map(|mut note| {
            note.severity = dutchman_board_core::Severity::Degraded;
            note
        }),
    );
    doc.notes.extend(retained(
        "Design rules that are switched off are kept as source records.",
        off,
    ));
}

/// Converts a reader board and its decode notes. Invalid geometry returns an error;
/// no invalid or partially converted document is returned.
///
/// The limits are those of [`Budget::default`]. An error about one of them starts with its
/// stable code, such as `budget.max_work_units`.
pub fn convert(board: &b::Board, notes: &[b::Note]) -> Result<n::Document, b::ReadError> {
    convert_within(board, notes, &Budget::default()).map_err(|refusal| {
        b::ReadError::Invalid(match refusal.kind {
            RefusalKind::Budget => refusal.to_string(),
            _ => refusal.message,
        })
    })
}

/// [`convert`] with the caller's limits. The notes of the document count against
/// `max_output_bytes`. An exceeded limit refuses with `budget.` and the name of the limit, and
/// a board that has no valid neutral document with `convert.invalid`.
pub fn convert_within(
    board: &b::Board,
    notes: &[b::Note],
    budget: &Budget,
) -> Result<n::Document, Refusal> {
    let mut limits = Limits {
        budget,
        work: WorkMeter::new(budget),
        notes: NoteMeter::default(),
    };
    let mut doc = n::Document::new("project");
    // The readers join outline pieces whose ends meet within 0.001 mm (the repository's
    // measurement tolerance), so a converted document cannot claim a finer one.
    doc.tolerances.linear = READER_JOIN_TOLERANCE;
    let mut out = n::Board {
        name: Some(board.name.clone()),
        ..n::Board::default()
    };
    if !board.outline.outer.segments.is_empty() {
        out.boundary
            .push(region(&board.outline.outer, &board.outline.cutouts));
    }
    out.stackup = Some(n::Stackup {
        nominal_thickness: board.thickness,
        strata: Vec::new(),
    });
    let lookup = Lookup::new(board);
    let stack = &lookup.stack;
    for (i, l) in board.layers.iter().enumerate() {
        let kind = match l.kind {
            b::LayerKind::Copper | b::LayerKind::Plane => "copper",
            b::LayerKind::Silkscreen => "silkscreen",
            b::LayerKind::SolderMask => "solder_mask",
            b::LayerKind::Paste => "paste",
            b::LayerKind::Outline => "outline",
            b::LayerKind::Other => "mechanical",
        };
        let side = match l.side {
            Some(b::Side::Top) => "top",
            Some(b::Side::Bottom) => "bottom",
            None if lookup.places.contains_key(&i) => "internal",
            None => "none",
        };
        out.layers.insert(format!("layer-{i}"), serde_json::from_value(json!({"name":l.name,"kind":kind,"side":side,"mapping_origin":{"origin":"source"},"attributes":{}})).map_err(invalid)?);
        if l.position.is_some() || l.purpose.is_some() || l.pair.is_some() || l.counts.is_some() {
            dropped(&mut doc, &format!("/layers/{i}"), "Physical position, purpose, pairing, and source counts are outside this adapter envelope.");
        }
    }
    for (i, c) in board.components.iter().enumerate() {
        let fid = format!("footprint-{i}");
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"name":c.footprint,"attributes":{},"pads":{}}))
                .map_err(invalid)?,
        );
        out.components.insert(format!("component-{i}"), serde_json::from_value(json!({"attributes":{},"footprint":fid,"designator":c.designator,"value":if c.comment.is_empty() {None} else {Some(&c.comment)},"placement":{"position":point(c.at),"rotation":c.rotation_deg,"side":if c.side == b::Side::Top {"top"} else {"bottom"}},"body_mode":if c.models_hidden {"hidden"} else {"unknown"}})).map_err(invalid)?);
        if !c.models.is_empty() || !c.source_kind.is_empty() || c.height.is_some() || !c.fitted {
            dropped(&mut doc, &format!("/components/{i}"), "Component bodies, source kind, height, and fitted state are outside this envelope.");
        }
        limits.check(1, &doc)?;
    }
    for (i, l) in board.layers.iter().enumerate() {
        if let Some(p) = l.position {
            if let Some(stack) = out.stackup.as_mut() {
                stack.strata.push(serde_json::from_value(json!({"id":format!("stratum-{i}"),"attributes":{},"layer":format!("layer-{i}"),"z_top":-p.depth,"z_bottom":-p.depth-p.thickness,"thickness":p.thickness})).map_err(invalid)?);
            }
        }
    }
    if let Some(stack) = out.stackup.as_mut() {
        if !stack.strata.is_empty() {
            // The reader does not supply the intervening dielectric stack.
            stack.strata.push(
                serde_json::from_value(json!({"id":"unresolved-interior","attributes":{}}))
                    .map_err(invalid)?,
            );
        }
        stack.strata.sort_by(|a, b| {
            b.z_top
                .partial_cmp(&a.z_top)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    for (i, g) in board.graphics.iter().enumerate() {
        let (layer, geometry, width, owner) = match g {
            b::Graphic::Area {
                layer,
                contour,
                holes,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Area {
                    region: region(contour, holes),
                },
                None,
                owner,
            ),
            b::Graphic::Path {
                layer,
                contour,
                width,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Path {
                    path: path(contour, None),
                },
                Some(*width),
                owner,
            ),
            b::Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Path {
                    path: path(
                        &b::Contour {
                            segments: vec![b::Segment::Line {
                                from: *from,
                                to: *to,
                            }],
                        },
                        None,
                    ),
                },
                Some(*width),
                owner,
            ),
            b::Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Path {
                    path: path(
                        &b::Contour {
                            segments: vec![b::Segment::Arc {
                                center: *center,
                                radius: *radius,
                                start_deg: *start_deg,
                                end_deg: *end_deg,
                                clockwise: false,
                            }],
                        },
                        None,
                    ),
                },
                Some(*width),
                owner,
            ),
        };
        out.graphics.insert(format!("graphic-{i}"), serde_json::from_value(json!({"attributes":{},"layer":format!("layer-{layer}"),"geometry":geometry,"stroke":width.map(|w| json!({"width":w})),"filled":width.is_none()})).map_err(invalid)?);
        if owner.is_some() {
            dropped(
                &mut doc,
                &format!("/graphics/{i}/owner"),
                "Graphic ownership is outside this envelope.",
            );
        }
        limits.check(1, &doc)?;
    }
    for (i, item) in board.copper.iter().enumerate() {
        limits.check(1, &doc)?;
        let id = format!("copper-{i}");
        let net = if let Some(name) = item.net() {
            let nid = format!("net-{}", name);
            out.nets.insert(
                nid.clone(),
                serde_json::from_value(json!({"net_name":name,"attributes":{}}))
                    .map_err(invalid)?,
            );
            n::NetRef::Net { id: nid }
        } else {
            n::NetRef::Unknown
        };
        let route = match item {
            b::CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => Some((
                *layer,
                b::Segment::Line {
                    from: *from,
                    to: *to,
                },
                *width,
            )),
            b::CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => Some((
                *layer,
                b::Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                },
                *width,
            )),
            _ => None,
        };
        if let Some((layer, segment, width)) = route {
            out.routes.insert(
                id,
                n::Route {
                    name: None,
                    attributes: Default::default(),
                    source_ref: None,
                    locked: None,
                    net,
                    layer: format!("layer-{layer}"),
                    path: path(
                        &b::Contour {
                            segments: vec![segment],
                        },
                        None,
                    ),
                    width: n::Width::Fixed { width },
                    cap: None,
                    join: None,
                },
            );
            continue;
        }
        match item {
            b::CopperItem::Pad { .. } | b::CopperItem::PolygonPad { .. } => {
                // A pad may have a shape on each copper layer and settings for each mask.
                limits.check(stack.len() + lookup.masks.len(), &doc)?;
                pad(&lookup, &mut out, &mut doc, item, i, net)?;
            }
            b::CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => {
                let regions = match copper::separate(contour, holes, &mut limits.work)? {
                    Some(areas) => areas.iter().map(|(c, h)| region(c, h)).collect(),
                    None => vec![region(contour, holes)],
                };
                out.copper_regions.insert(
                    id,
                    n::CopperRegion {
                        name: None,
                        attributes: Default::default(),
                        source_ref: None,
                        locked: None,
                        net,
                        layer: format!("layer-{layer}"),
                        regions,
                    },
                );
            }
            b::CopperItem::Via {
                at,
                diameter,
                drill,
                layers,
                ..
            } => {
                let place = |l: usize| lookup.places.get(&l).copied();
                let last = stack.len().checked_sub(1);
                let ends = match layers {
                    Some((a, z)) => place(*a).zip(place(*z)).map(|(a, z)| (a.min(z), a.max(z))),
                    None => last.map(|z| (0, z)),
                };
                let (from, to) =
                    ends.ok_or_else(|| invalid("Via layers are not in the copper stack"))?;
                let through = from == 0 && Some(to) == last;
                // The span alone tells these apart; a microvia reads as a blind via.
                let via_type = if through {
                    "through"
                } else if from == 0 || Some(to) == last {
                    "blind"
                } else {
                    "buried"
                };
                let count = to.saturating_sub(from).saturating_add(1);
                limits.check(count, &doc)?;
                let joined: Vec<_> = stack
                    .iter()
                    .skip(from)
                    .take(count)
                    .map(|l| format!("layer-{l}"))
                    .collect();
                let span = json!({"start":joined.first(),"end":joined.last()});
                let bore = if through {
                    json!({"type":"through"})
                } else {
                    json!({"type":"layers","start":joined.first(),"end":joined.last()})
                };
                let shapes: serde_json::Map<String, serde_json::Value> = joined
                    .iter()
                    .map(|l| {
                        let ring =
                            json!({"state":"shape","shape":{"type":"circle","diameter":diameter}});
                        (l.clone(), ring)
                    })
                    .collect();
                let v: n::Via = serde_json::from_value(json!({"attributes":{},"net":net,"position":point(*at),"via_type":via_type,"span":span,"padstack":{"layers":shapes},"drills":[{"id":format!("drill-{i}"),"profile":{"type":"round","diameter":drill},"plating":"plated","span":bore}]})).map_err(invalid)?;
                out.vias.insert(id, v);
                dropped(&mut doc, &format!("/copper/{i}"), "Via protection, tenting, mask expansion, and microvia intent are outside this adapter envelope.");
            }
            _ => dropped(
                &mut doc,
                &format!("/copper/{i}"),
                "Pad geometry and attached holes are outside this adapter envelope.",
            ),
        }
    }
    for (i, m) in board.mask_openings.iter().enumerate() {
        limits.check(lookup.masks.len(), &doc)?;
        let lid = if let Some((j, _)) = lookup.masks.iter().find(|(_, side)| *side == m.side) {
            format!("layer-{j}")
        } else {
            let id = format!("mask-{:?}", m.side);
            out.layers.insert(id.clone(),serde_json::from_value(json!({"attributes":{},"kind":"solder_mask","side":if m.side==b::Side::Top {"top"}else{"bottom"}})).map_err(invalid)?);
            id
        };
        out.graphics.insert(format!("mask-opening-{i}"),serde_json::from_value(json!({"attributes":{},"layer":lid,"filled":true,"geometry":{"type":"area","region":region(&m.contour,&m.holes)}})).map_err(invalid)?);
    }
    for (i, t) in board.texts.iter().enumerate() {
        let anchor = match (t.anchor.horizontal, t.anchor.vertical) {
            (b::HorizontalAnchor::Left, b::VerticalAnchor::Top) => "top_left",
            (b::HorizontalAnchor::Center, b::VerticalAnchor::Top) => "top_center",
            (b::HorizontalAnchor::Right, b::VerticalAnchor::Top) => "top_right",
            (b::HorizontalAnchor::Left, b::VerticalAnchor::Center) => "middle_left",
            (b::HorizontalAnchor::Center, b::VerticalAnchor::Center) => "center",
            (b::HorizontalAnchor::Right, b::VerticalAnchor::Center) => "middle_right",
            (b::HorizontalAnchor::Left, _) => "bottom_left",
            (b::HorizontalAnchor::Center, _) => "bottom_center",
            (b::HorizontalAnchor::Right, _) => "bottom_right",
        };
        out.texts.insert(format!("text-{i}"),serde_json::from_value(json!({"attributes":{},"text":t.content,"layer":format!("layer-{}",t.layer),"position":point(t.at),"rotation":t.rotation_deg,"size":t.height,"mirror":t.mirrored,"anchor":anchor,"line_spacing":t.line_pitch,"wrap_width":t.wrap_width,"knockout":t.knockout})).map_err(invalid)?);
        dropped(&mut doc,&format!("/texts/{i}"),"Font metrics, baseline anchoring, ownership, and knockout geometry are outside this text envelope.");
        limits.check(1, &doc)?;
    }
    design_rules(board, &mut out, &mut doc);
    for (field, present) in [
        ("stack", board.stack.is_some()),
        ("variants", !board.variants.is_empty()),
        ("free_models", !board.free_models.is_empty()),
        ("appearance", board.appearance != b::Appearance::default()),
        (
            "solder_mask_expansion",
            board.solder_mask_expansion.is_some(),
        ),
    ] {
        if present {
            dropped(
                &mut doc,
                &format!("/{field}"),
                format!("{field} is outside this adapter envelope."),
            );
        }
    }
    for note in notes {
        let code = match note.severity {
            b::Severity::Dropped => "source.unsupported_dropped",
            _ => "legacy.unclassified",
        };
        let mut converted = Note::new(code, Stage::Decode, note.message.clone());
        if note.severity == b::Severity::Warning {
            converted.severity = dutchman_board_core::Severity::Degraded;
            converted.disposition = dutchman_board_core::Disposition::Unresolved;
        }
        doc.notes.push(converted);
        limits.check(1, &doc)?;
    }
    doc.boards.insert("board".into(), out);
    limits.check(0, &doc)?;
    let findings = n::validate(&doc, budget)?;
    if !findings.is_empty() {
        let named = findings.get(..MAX_NAMED_FINDINGS).unwrap_or(&findings);
        return Err(invalid(format!(
            "neutral adapter validation: {} findings, first {named:?}",
            findings.len()
        )));
    }
    Ok(doc)
}
