//! Layer use from our Circuit JSON fixtures and the reader's existing shape parsers.
use super::*;
use board_model::{DrawnAs, LayerCounts, LayerListing};

pub(super) fn list(bytes: &[u8], selection: Option<&str>) -> Result<Vec<LayerListing>, ReadError> {
    // Reuse the reader's input limits, board choice and stack validation before examining records.
    let (elements, _) = board_elements(parse(bytes)?, selection)?;
    let board = Reader::default().read(&elements)?.board;
    Ok(rows(&elements, &board))
}

/// The rows for the elements of a board and what [`Reader::read`] made of them.
pub(super) fn rows(elements: &[Value], board: &Board) -> Vec<LayerListing> {
    let stack = board_model::copper_stack(&board.layers);
    let mut rows: BTreeMap<String, LayerListing> = BTreeMap::new();
    let mut add = |name: String, drawn_as: DrawnAs, side: Option<Side>, counts: LayerCounts| {
        let row = rows.entry(name.clone()).or_insert_with(|| LayerListing {
            name,
            drawn_as,
            side,
            kind: None,
            pair: None,
            user_name: None,
            purpose: None,
            role_source: None,
            counts: LayerCounts::default(),
        });
        row.counts.lines = row.counts.lines.saturating_add(counts.lines);
        row.counts.arcs = row.counts.arcs.saturating_add(counts.arcs);
        row.counts.areas = row.counts.areas.saturating_add(counts.areas);
        row.counts.texts = row.counts.texts.saturating_add(counts.texts);
        row.counts.pads = row.counts.pads.saturating_add(counts.pads);
        row.counts.bodies = row.counts.bodies.saturating_add(counts.bodies);
        row.counts.vias = row.counts.vias.saturating_add(counts.vias);
    };
    let copper_role = |name: &str| {
        stack
            .iter()
            .position(|l| l.name == name)
            .map(|i| DrawnAs::Copper(Some(i.saturating_add(1))))
    };
    for e in elements {
        let kind = text(e, "type").unwrap_or("");
        let name = layer_name(e).unwrap_or("top");
        let side = match name {
            "top" => Some(Side::Top),
            "bottom" => Some(Side::Bottom),
            _ => None,
        };
        let mut counts = LayerCounts::default();
        match kind {
            "pcb_board" => {
                for segment in &board.outline.outer.segments {
                    match segment {
                        Segment::Line { .. } => counts.lines = counts.lines.saturating_add(1),
                        Segment::Arc { .. } => counts.arcs = counts.arcs.saturating_add(1),
                    }
                }
                add("outline".into(), DrawnAs::Outline, None, counts);
            }
            // Vias are counted below, each on the layers of its own span.
            "pcb_plated_hole" => {
                counts.pads = 1;
                for (i, layer) in stack.iter().enumerate() {
                    add(
                        layer.name.clone(),
                        DrawnAs::Copper(Some(i.saturating_add(1))),
                        layer.side,
                        counts,
                    );
                }
            }
            "pcb_smtpad" | "pcb_copper_pour" => {
                counts.pads = usize::from(kind == "pcb_smtpad");
                counts.areas = usize::from(kind == "pcb_copper_pour");
                if let Some(role) = copper_role(name) {
                    add(name.into(), role, side, counts);
                }
            }
            "pcb_trace" => {
                let layer_of =
                    |n: Option<&str>| n.and_then(|n| stack.iter().position(|l| l.name == n));
                if let Some(Route { tracks, vias, .. }) = traces(e, &Value::Null, &layer_of) {
                    for track in tracks {
                        if let CopperItem::Track { layer, .. } = track {
                            if let Some(l) = stack.get(layer) {
                                add(
                                    l.name.clone(),
                                    DrawnAs::Copper(Some(layer.saturating_add(1))),
                                    l.side,
                                    LayerCounts {
                                        lines: 1,
                                        ..LayerCounts::default()
                                    },
                                );
                            }
                        }
                    }
                    if !vias.is_empty() {
                        for (i, l) in stack.iter().enumerate() {
                            add(
                                l.name.clone(),
                                DrawnAs::Copper(Some(i.saturating_add(1))),
                                l.side,
                                LayerCounts::default(),
                            );
                        }
                    }
                }
            }
            "pcb_silkscreen_text" => {
                counts.texts = 1;
                add(
                    format!("silkscreen-{name}"),
                    DrawnAs::Silkscreen(side),
                    side,
                    counts,
                );
            }
            k if k.starts_with("pcb_silkscreen_") => {
                if let Some(silk) = silk_graphics(e, k, 0).filter(|s| !s.graphics.is_empty()) {
                    for g in silk.graphics {
                        match g {
                            Graphic::Path { contour, .. } => {
                                for segment in contour.segments {
                                    match segment {
                                        Segment::Line { .. } => {
                                            counts.lines = counts.lines.saturating_add(1)
                                        }
                                        Segment::Arc { .. } => {
                                            counts.arcs = counts.arcs.saturating_add(1)
                                        }
                                    }
                                }
                            }
                            Graphic::Line { .. } => counts.lines = counts.lines.saturating_add(1),
                            Graphic::Arc { .. } => counts.arcs = counts.arcs.saturating_add(1),
                            Graphic::Area { .. } => counts.areas = counts.areas.saturating_add(1),
                        }
                    }
                    add(
                        format!("silkscreen-{name}"),
                        DrawnAs::Silkscreen(side),
                        side,
                        counts,
                    );
                }
            }
            _ => {}
        }
    }
    // Vias come from the read board, where a route's via and an explicit `pcb_via` at the same
    // place are already one via. Each counts on every copper layer of its span.
    for item in &board.copper {
        let CopperItem::Via { layers: span, .. } = item else {
            continue;
        };
        for (i, l) in stack.iter().enumerate() {
            let index = board.layers.iter().position(|b| b.name == l.name);
            if span.is_none_or(|(a, b)| index.is_some_and(|x| (a..=b).contains(&x))) {
                add(
                    l.name.clone(),
                    DrawnAs::Copper(Some(i.saturating_add(1))),
                    l.side,
                    LayerCounts {
                        vias: 1,
                        ..LayerCounts::default()
                    },
                );
            }
        }
    }
    for opening in &board.mask_openings {
        let name = DrawnAs::Mask(opening.side).name();
        add(
            name,
            DrawnAs::Mask(opening.side),
            Some(opening.side),
            LayerCounts {
                areas: 1,
                ..LayerCounts::default()
            },
        );
    }
    let courtyards = courtyard::read(elements).0;
    for c in &courtyards {
        let mut counts = LayerCounts::default();
        for segment in &c.contour.segments {
            match segment {
                Segment::Line { .. } => counts.lines = counts.lines.saturating_add(1),
                Segment::Arc { .. } => counts.arcs = counts.arcs.saturating_add(1),
            }
        }
        add(
            courtyard::name(c.side).into(),
            DrawnAs::LeftOut,
            Some(c.side),
            counts,
        );
    }
    for side in [Side::Top, Side::Bottom] {
        if let Some(row) = rows.get_mut(courtyard::name(side)) {
            row.kind = Some("courtyard".into());
            row.purpose = Some(board_model::LayerPurpose::Courtyard);
        }
    }
    let mut listed = Vec::new();
    for l in stack {
        if let Some(row) = rows.remove(&l.name) {
            listed.push(row);
        }
    }
    listed.extend(rows.into_values());
    listed
}
