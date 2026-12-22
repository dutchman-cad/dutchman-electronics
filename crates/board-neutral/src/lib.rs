//! Conversion from reader geometry to a validated neutral document.
use board_model as b;
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model as n;
use serde_json::json;

pub mod schematic;

/// Millimeters: the distance within which the readers treat two outline ends as one point.
pub const READER_JOIN_TOLERANCE: f64 = 0.001;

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

fn drill(hole: b::Hole, id: String, at: b::Point, rotation: f64, plated: bool) -> n::Drill {
    let profile = match hole {
        b::Hole::Round { diameter } => n::DrillProfile::Round { diameter },
        b::Hole::Square { side, rotation_deg } => n::DrillProfile::Square {
            size: side,
            rotation: rotation + rotation_deg,
        },
        b::Hole::Slot {
            width,
            length,
            rotation_deg,
        } => n::DrillProfile::Slot {
            width,
            length,
            rotation: rotation + rotation_deg,
        },
    };
    n::Drill {
        id,
        profile,
        offset: point(at),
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
    board: &b::Board,
    out: &mut n::Board,
    doc: &mut n::Document,
    item: &b::CopperItem,
    i: usize,
    net: n::NetRef,
) -> Result<(), b::ReadError> {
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
    let component = owner.as_ref().and_then(|o| {
        board
            .components
            .iter()
            .enumerate()
            .find(|(_, c)| &c.designator == o)
    });
    let (fid, cid, position, angle, flip) = if let Some((j, c)) = component {
        (
            format!("footprint-{j}"),
            format!("component-{j}"),
            local(at, c.at, c.rotation_deg, c.side == b::Side::Bottom),
            c.rotation_deg,
            c.side == b::Side::Bottom,
        )
    } else {
        let fid = format!("loose-footprint-{i}");
        let cid = format!("loose-component-{i}");
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"attributes":{},"pads":{}}))
                .map_err(|e| b::ReadError::Invalid(e.to_string()))?,
        );
        out.components.insert(cid.clone(),serde_json::from_value(json!({"attributes":{},"footprint":fid,"designator":format!("loose-pad-{i}"),"placement":{"position":{"x":0.0,"y":0.0},"side":"top"},"body_mode":"unknown"})).map_err(|e| b::ReadError::Invalid(e.to_string()))?);
        dropped(
            doc,
            &format!("/copper/{i}/owner"),
            "A pad without a resolved component owner uses a generated carrier component.",
        );
        (fid, cid, at, 0.0, false)
    };
    let source = board
        .layers
        .get(layer)
        .ok_or_else(|| b::ReadError::Invalid("Pad layer is missing".into()))?;
    let all = source.side.is_none() && source.position.is_none();
    let mut ps = n::Padstack::default();
    for (j, l) in board.layers.iter().enumerate() {
        if !(j == layer
            || all
                && matches!(l.kind, b::LayerKind::Copper | b::LayerKind::Plane)
                && (l.side.is_some() || l.position.is_some()))
        {
            continue;
        }
        let copper = if let Some((_, contours)) = inner.iter().find(|(k, _)| *k == j) {
            if contours.is_empty() {
                ps.layers
                    .insert(format!("layer-{j}"), n::LayerShape::NoCopper);
                continue;
            }
            custom(contours, at, angle, flip)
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
                    angle,
                    flip,
                ),
                _ => continue,
            }
        };
        let turn = if matches!(copper, n::Shape::Custom { .. }) {
            0.0
        } else {
            (rotation - angle) * if flip { -1.0 } else { 1.0 }
        };
        ps.layers.insert(
            format!("layer-{j}"),
            n::LayerShape::Shape {
                shape: copper,
                offset: n::Point::default(),
                rotation: turn,
            },
        );
    }
    for (j, l) in board
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == b::LayerKind::SolderMask)
    {
        let index = match l.side {
            Some(b::Side::Top) => 0,
            Some(b::Side::Bottom) => 1,
            None => continue,
        };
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
            let mut d = drill(
                h,
                format!("pad-drill-{i}"),
                b::Point::default(),
                rotation,
                plated,
            );
            match &mut d.profile {
                n::DrillProfile::Slot { rotation, .. }
                | n::DrillProfile::Square { rotation, .. } => {
                    *rotation = (*rotation - angle) * if flip { -1.0 } else { 1.0 }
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
    let p = serde_json::from_value(
        json!({"attributes":{},"position":point(position),"padstack":ps,"drills":drills}),
    )
    .map_err(|e| b::ReadError::Invalid(e.to_string()))?;
    if let Some(f) = out.footprints.get_mut(&fid) {
        f.pads.insert(pid.clone(), p);
    }
    if let Some(c) = out.components.get_mut(&cid) {
        c.pad_nets.insert(pid, net);
    }
    dropped(
        doc,
        &format!("/copper/{i}/number"),
        "The reader model does not supply pad numbers; the pad number remains unknown.",
    );
    Ok(())
}

/// Converts a reader board and its decode notes. Invalid geometry returns an error;
/// no invalid or partially converted document is returned.
pub fn convert(board: &b::Board, notes: &[b::Note]) -> Result<n::Document, b::ReadError> {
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
            None => "none",
        };
        out.layers.insert(format!("layer-{i}"), serde_json::from_value(json!({"name":l.name,"kind":kind,"side":side,"mapping_origin":{"origin":"source"},"attributes":{}})).map_err(|e| b::ReadError::Invalid(e.to_string()))?);
        if l.position.is_some() || l.purpose.is_some() || l.pair.is_some() || l.counts.is_some() {
            dropped(&mut doc, &format!("/layers/{i}"), "Physical position, purpose, pairing, and source counts are outside this adapter envelope.");
        }
    }
    for (i, c) in board.components.iter().enumerate() {
        let fid = format!("footprint-{i}");
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"name":c.footprint,"attributes":{},"pads":{}}))
                .map_err(|e| b::ReadError::Invalid(e.to_string()))?,
        );
        out.components.insert(format!("component-{i}"), serde_json::from_value(json!({"attributes":{},"footprint":fid,"designator":c.designator,"value":if c.comment.is_empty() {None} else {Some(&c.comment)},"placement":{"position":point(c.at),"rotation":c.rotation_deg,"side":if c.side == b::Side::Top {"top"} else {"bottom"}},"body_mode":if c.models_hidden {"hidden"} else {"unknown"}})).map_err(|e| b::ReadError::Invalid(e.to_string()))?);
        if !c.models.is_empty() || !c.source_kind.is_empty() || c.height.is_some() || !c.fitted {
            dropped(&mut doc, &format!("/components/{i}"), "Component bodies, source kind, height, and fitted state are outside this envelope.");
        }
    }
    for (i, l) in board.layers.iter().enumerate() {
        if let Some(p) = l.position {
            if let Some(stack) = out.stackup.as_mut() {
                stack.strata.push(serde_json::from_value(json!({"id":format!("stratum-{i}"),"attributes":{},"layer":format!("layer-{i}"),"z_top":-p.depth,"z_bottom":-p.depth-p.thickness,"thickness":p.thickness})).map_err(|e| b::ReadError::Invalid(e.to_string()))?);
            }
        }
    }
    if let Some(stack) = out.stackup.as_mut() {
        if !stack.strata.is_empty() {
            // The reader does not supply the intervening dielectric stack.
            stack.strata.push(
                serde_json::from_value(json!({"id":"unresolved-interior","attributes":{}}))
                    .map_err(|e| b::ReadError::Invalid(e.to_string()))?,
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
        out.graphics.insert(format!("graphic-{i}"), serde_json::from_value(json!({"attributes":{},"layer":format!("layer-{layer}"),"geometry":geometry,"stroke":width.map(|w| json!({"width":w})),"filled":width.is_none()})).map_err(|e| b::ReadError::Invalid(e.to_string()))?);
        if owner.is_some() {
            dropped(
                &mut doc,
                &format!("/graphics/{i}/owner"),
                "Graphic ownership is outside this envelope.",
            );
        }
    }
    for (i, item) in board.copper.iter().enumerate() {
        let id = format!("copper-{i}");
        let net = if let Some(name) = item.net() {
            let nid = format!("net-{}", name);
            out.nets.insert(
                nid.clone(),
                serde_json::from_value(json!({"net_name":name,"attributes":{}}))
                    .map_err(|e| b::ReadError::Invalid(e.to_string()))?,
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
                pad(board, &mut out, &mut doc, item, i, net)?;
            }
            b::CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => {
                out.copper_regions.insert(
                    id,
                    n::CopperRegion {
                        name: None,
                        attributes: Default::default(),
                        source_ref: None,
                        locked: None,
                        net,
                        layer: format!("layer-{layer}"),
                        regions: vec![region(contour, holes)],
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
                let copper: Vec<_> = board
                    .layers
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| matches!(l.kind, b::LayerKind::Copper | b::LayerKind::Plane))
                    .map(|(i, _)| i)
                    .collect();
                let ends = layers.or_else(|| Some((*copper.first()?, *copper.last()?)));
                let span = ends
                    .map(|(a, z)| json!({"start":format!("layer-{a}"),"end":format!("layer-{z}")}));
                let mut shapes = serde_json::Map::new();
                for l in copper {
                    if ends.is_some_and(|(a, z)| l >= a && l <= z) {
                        shapes.insert(
                            format!("layer-{l}"),
                            json!({"state":"shape","shape":{"type":"circle","diameter":diameter}}),
                        );
                    }
                }
                let v: n::Via = serde_json::from_value(json!({"attributes":{},"net":net,"position":point(*at),"via_type":"unknown","span":span,"padstack":{"layers":shapes},"drills":[{"id":format!("drill-{i}"),"profile":{"type":"round","diameter":drill},"plating":"plated","span": if layers.is_none() {json!({"type":"through"})} else if let Some((a,z))=ends {json!({"type":"layers","start":format!("layer-{a}"),"end":format!("layer-{z}")})} else {json!({"type":"unknown"})}}]})).map_err(|e| b::ReadError::Invalid(e.to_string()))?;
                out.vias.insert(id, v);
                dropped(&mut doc, &format!("/copper/{i}"), "Via protection, tenting, and mask expansion are outside this adapter envelope.");
            }
            _ => dropped(
                &mut doc,
                &format!("/copper/{i}"),
                "Pad geometry and attached holes are outside this adapter envelope.",
            ),
        }
    }
    for (i, m) in board.mask_openings.iter().enumerate() {
        let lid = if let Some((j, _)) = board
            .layers
            .iter()
            .enumerate()
            .find(|(_, l)| l.kind == b::LayerKind::SolderMask && l.side == Some(m.side))
        {
            format!("layer-{j}")
        } else {
            let id = format!("mask-{:?}", m.side);
            out.layers.insert(id.clone(),serde_json::from_value(json!({"attributes":{},"kind":"solder_mask","side":if m.side==b::Side::Top {"top"}else{"bottom"}})).map_err(|e|b::ReadError::Invalid(e.to_string()))?);
            id
        };
        out.graphics.insert(format!("mask-opening-{i}"),serde_json::from_value(json!({"attributes":{},"layer":lid,"filled":true,"geometry":{"type":"area","region":region(&m.contour,&m.holes)}})).map_err(|e|b::ReadError::Invalid(e.to_string()))?);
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
        out.texts.insert(format!("text-{i}"),serde_json::from_value(json!({"attributes":{},"text":t.content,"layer":format!("layer-{}",t.layer),"position":point(t.at),"rotation":t.rotation_deg,"size":t.height,"mirror":t.mirrored,"anchor":anchor,"line_spacing":t.line_pitch,"wrap_width":t.wrap_width,"knockout":t.knockout})).map_err(|e|b::ReadError::Invalid(e.to_string()))?);
        dropped(&mut doc,&format!("/texts/{i}"),"Font metrics, baseline anchoring, ownership, and knockout geometry are outside this text envelope.");
    }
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
    decode_notes(&mut doc, notes);
    doc.boards.insert("board".into(), out);
    let findings =
        n::validate(&doc, &Budget::default()).map_err(|e| b::ReadError::Invalid(e.to_string()))?;
    if !findings.is_empty() {
        return Err(b::ReadError::Invalid(format!(
            "neutral adapter validation: {findings:?}"
        )));
    }
    Ok(doc)
}

/// Carries a reader's notes into the document as decode notes.
fn decode_notes(doc: &mut n::Document, notes: &[b::Note]) {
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
    }
}
