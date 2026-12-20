//! Conversion from reader geometry to a validated neutral document.
use board_model as b;
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model as n;
use serde_json::json;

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
            b::CopperItem::Pad {
                at,
                hole,
                plated,
                rotation_deg,
                ..
            } => {
                if let Some(h) = hole {
                    out.drills.push(drill(
                        *h,
                        format!("pad-drill-{i}"),
                        *at,
                        *rotation_deg,
                        *plated,
                    ));
                }
                dropped(&mut doc, &format!("/copper/{i}"), "Pad copper, ownership, and mask settings are outside this envelope; pad numbers are unavailable.");
            }
            b::CopperItem::PolygonPad {
                at, hole, plated, ..
            } => {
                if let Some(h) = hole {
                    out.drills
                        .push(drill(*h, format!("pad-drill-{i}"), *at, 0.0, *plated));
                }
                dropped(&mut doc, &format!("/copper/{i}"), "Custom pad copper, ownership, and mask settings are outside this envelope; pad numbers are unavailable.");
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
    for (field, present) in [
        ("stack", board.stack.is_some()),
        ("mask_openings", !board.mask_openings.is_empty()),
        ("texts", !board.texts.is_empty()),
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
    }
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
