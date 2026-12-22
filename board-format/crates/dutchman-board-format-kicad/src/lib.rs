//! Deterministic KiCad 10 board output. Unsupported fields receive encode notes.
use dutchman_board_core::{Budget, Note, NoteMeter, Refusal, RefusalKind, Stage, WorkMeter};
use dutchman_board_model::{check, Curve, CurveUse, Document, Point};
use serde_json::Value;

mod annotations;
mod copper_areas;
mod pad_shapes;

/// A staged artifact and the additional encode losses.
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
}

impl Growth<'_> {
    fn check(&mut self, output: &str, notes: &[Note]) -> Result<(), Refusal> {
        self.budget.check(
            "max_output_bytes",
            self.budget.max_output_bytes,
            output.len() as u64,
        )?;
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
            "Outside the KiCad board writer envelope",
        )
        .with_path(path),
    );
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
    let (a, b) = c.effective_interval()?;
    let start = c.curve.point_at(a)?;
    let end = c.curve.point_at(b)?;
    match &c.curve {
        Curve::Line { .. } => Some(vec![format!(
            "(gr_line (start {}) (end {})",
            point(start),
            point(end)
        )]),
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
            let parts = if sweep.abs() > 180.0 { 2 } else { 1 };
            let mut out = Vec::new();
            for i in 0..parts {
                let t = a + (b - a) * f64::from(i) / f64::from(parts);
                let u = a + (b - a) * f64::from(i + 1) / f64::from(parts);
                out.push(format!(
                    "(gr_arc (start {}) (mid {}) (end {})",
                    point(c.curve.point_at(t)?),
                    point(c.curve.point_at((t + u) / 2.0)?),
                    point(c.curve.point_at(u)?)
                ));
            }
            Some(out)
        }
        _ => None,
    }
}

/// The copper layers in physical order, as layer ID and KiCad name. Empty unless the strata name
/// two or four copper layers from top to bottom. Layer order comes from physical strata, never
/// from map key order, and does not need their thicknesses.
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
    if !ordered || !matches!(copper.len(), 2 | 4) {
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

fn stack(
    board: &dutchman_board_model::Board,
    copper: &[(String, String)],
    notes: &mut Vec<Note>,
    path: &str,
) -> String {
    use dutchman_board_model::{LayerKind, Side};
    let mut out = String::new();
    let Some(stack) = &board.stackup else {
        return out;
    };
    if let Some(thickness) = stack.nominal_thickness {
        out.push_str(&format!("(general (thickness {thickness}))\n"));
    }
    if copper.is_empty() {
        return out;
    }
    let mut names = std::collections::BTreeMap::new();
    out.push_str("(layers ");
    for (i, (id, name)) in copper.iter().enumerate() {
        let number = match i {
            0 => 0,
            i if i + 1 == copper.len() => 2,
            i => 2 * i + 2,
        };
        names.insert(id.clone(), name.clone());
        out.push_str(&format!("({number} \"{name}\" signal) "));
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
        return out;
    }
    out.push_str("(setup (stackup\n");
    let mut dielectric = 0;
    for (i, stratum) in stack.strata.iter().enumerate() {
        let name = stratum.layer.as_ref().and_then(|id| names.get(id)).cloned();
        let name = match name {
            Some(name) => name,
            None if stratum.layer.is_none()
                || stratum
                    .layer
                    .as_ref()
                    .and_then(|id| board.layers.get(id))
                    .is_some_and(|l| l.kind == LayerKind::Dielectric) =>
            {
                dielectric += 1;
                format!("dielectric {dielectric}")
            }
            None => {
                dropped(notes, &format!("{path}/strata/{i}"));
                continue;
            }
        };
        out.push_str(&format!("(layer \"{name}\""));
        // The neutral model does not distinguish core from prepreg. Leave type absent.
        if name.ends_with(".Cu") {
            out.push_str(" (type \"copper\")");
        }
        if let Some(t) = stratum.thickness {
            out.push_str(&format!(" (thickness {t})"));
        }
        out.push_str(")\n");
    }
    out.push_str("))\n");
    out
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

fn routes(
    board: &dutchman_board_model::Board,
    copper: &[(String, String)],
    growth: &mut Growth,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    use dutchman_board_model::{LayerKind, NetRef, Side, Width};
    // There is no list of nets: KiCad 10 takes each name from the objects that carry it, and
    // refuses a file with a `net` line of its own.
    for (id, route) in &board.routes {
        let field = format!("{path}/routes/{id}");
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
        let net = match &route.net {
            NetRef::Net { id } => board
                .nets
                .get(id)
                .map(|n| format!(" (net {})", quoted(&n.net_name))),
            // Unknown and deliberately unconnected are distinct neutral states.
            _ => None,
        };
        let (Some(name), Some(net), Width::Fixed { width }) = (name, net, &route.width) else {
            dropped(notes, &field);
            continue;
        };
        let mut geometry = Vec::new();
        let mut supported = true;
        for c in &route.path {
            // Full circles use two exact arcs rather than a drawing circle.
            let mut c = c.clone();
            if matches!(c.curve, Curve::Circle { .. }) && c.interval.is_none() {
                c.interval = Some([0.0, 1.0]);
            }
            match curve(&c) {
                Some(parts) => geometry.extend(parts),
                None => supported = false,
            }
        }
        if !supported {
            dropped(notes, &field);
            continue;
        }
        for part in geometry {
            let part = part
                .replacen("gr_line", "segment", 1)
                .replacen("gr_arc", "arc", 1);
            output.push_str(&format!(
                "{part} (width {width}) (layer {}){net})\n",
                quoted(&name)
            ));
            growth.check(output, notes)?;
        }
        // Report metadata and stroke semantics separately from preserved geometry.
        let mut value = serde_json::to_value(route).map_err(|_| refuse("Cannot inspect route"))?;
        if let Some(fields) = value.as_object_mut() {
            for key in ["net", "layer", "path", "width"] {
                fields.remove(key);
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

// Vias require known, equal circular copper over their physical span.
fn vias(
    board: &dutchman_board_model::Board,
    copper: &[(String, String)],
    growth: &mut Growth,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    use dutchman_board_model::{
        DrillProfile, DrillSpan, LayerShape, NetRef, Plating, Shape, ViaType,
    };
    for (id, via) in &board.vias {
        let field = format!("{path}/vias/{id}");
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
                ViaType::Buried if start > 0 && end + 1 < copper.len() => "blind ",
                ViaType::Micro if start == 0 && end == 1 => "micro ",
                _ => return None,
            };
            let (_, from) = copper.get(start)?;
            let (_, to) = copper.get(end)?;
            if via.padstack.layers.len() != end - start + 1 {
                return None;
            }
            let mut size = None;
            for (layer, _) in copper.iter().skip(start).take(end - start + 1) {
                let LayerShape::Shape {
                    shape: Shape::Circle { diameter },
                    offset,
                    ..
                } = via.padstack.layers.get(layer)?
                else {
                    return None;
                };
                if *offset != Point::default() || size.is_some_and(|s| s != *diameter) {
                    return None;
                }
                size = Some(*diameter);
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
            let NetRef::Net { id } = &via.net else {
                return None;
            };
            Some((
                size?,
                *diameter,
                &board.nets.get(id)?.net_name,
                token,
                from,
                to,
            ))
        })();
        let Some((size, drill, net, token, start, end)) = geometry else {
            dropped(notes, &field);
            continue;
        };
        output.push_str(&format!(
            "(via {token}(at {}) (size {size}) (drill {drill}) (layers \"{start}\" \"{end}\") (net {}))\n",
            point(via.position),
            quoted(net)
        ));
        growth.check(output, notes)?;
        // Preserve geometry while explicitly accounting for all remaining semantics.
        let mut value = serde_json::to_value(via).map_err(|_| refuse("Cannot inspect via"))?;
        if let Some(fields) = value.as_object_mut() {
            for key in ["net", "position", "via_type", "span"] {
                fields.remove(key);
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

// Footprint definitions are instantiated once for each component occurrence.
fn footprints(
    board: &dutchman_board_model::Board,
    layers: &pad_shapes::Layers,
    growth: &mut Growth,
    annotations: &mut annotations::Writer,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    use dutchman_board_model::Side;
    let budget = growth.budget;
    let mut meter = WorkMeter::new(budget);
    for (id, component) in &board.components {
        let field = format!("{path}/components/{id}");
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
        output.push_str(&format!(
            "(footprint {} (layer {}) (at {} {})\n",
            quoted(footprint.name.as_ref().unwrap_or(&component.footprint)),
            quoted(layer),
            point(placement.position),
            placement.rotation
        ));
        output.push_str(&format!(
            "(property \"Reference\" {})\n",
            quoted(&component.designator)
        ));
        if let Some(value) = &component.value {
            output.push_str(&format!("(property \"Value\" {})\n", quoted(value)));
        }
        pad_shapes::write_pads(
            layers,
            component,
            &footprint.pads,
            (budget, &mut meter),
            output,
            notes,
            &field,
        )?;
        annotations.footprint(footprint, placement, output, notes, &field)?;
        output.push_str(")\n");
        growth.check(output, notes)?;
    }
    Ok(())
}

/// Validates and stages one board. Strict mode refuses any inherited or additional loss.
/// No project file, resource loading, or destination I/O is performed.
pub fn encode(document: &Document, budget: &Budget, strict: bool) -> Result<Encoded, Refusal> {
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
    let (id, board) = document
        .boards
        .iter()
        .next()
        .ok_or_else(|| refuse("Missing board"))?;
    let mut notes = Vec::new();
    // Report every excluded field, including metadata; no native opaque data is replayed.
    let value = serde_json::to_value(document).map_err(|_| refuse("Cannot inspect document"))?;
    if let Some(fields) = value.as_object() {
        for (key, v) in fields {
            if !matches!(
                key.as_str(),
                "format" | "format_version" | "units" | "tolerances" | "boards" | "notes"
            ) && meaningful(v)
            {
                dropped(&mut notes, &format!("/{key}"));
            }
        }
    }
    let value = serde_json::to_value(board).map_err(|_| refuse("Cannot inspect board"))?;
    if let Some(fields) = value.as_object() {
        for (key, v) in fields {
            if !matches!(
                key.as_str(),
                "boundary"
                    | "routes"
                    | "vias"
                    | "zones"
                    | "copper_regions"
                    | "keepouts"
                    | "drills"
                    | "graphics"
                    | "texts"
            ) && meaningful(v)
            {
                let path = format!("/boards/{id}/{key}");
                dropped(&mut notes, &path);
                // Whole objects left out are named one by one.
                match v {
                    Value::Object(objects) if NOT_WRITTEN.contains(&key.as_str()) => {
                        for object in objects.keys() {
                            dropped(&mut notes, &format!("{path}/{object}"));
                        }
                    }
                    Value::Array(objects) if NOT_WRITTEN.contains(&key.as_str()) => {
                        for i in 0..objects.len() {
                            dropped(&mut notes, &format!("{path}/{i}"));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let copper = copper_names(board);
    let stack_output = stack(board, &copper, &mut notes, &format!("/boards/{id}/stackup"));
    let mut output = String::from("(kicad_pcb (version 20260206) (generator \"neutral\")\n");
    if !stack_output.contains("(layers") {
        output.push_str(&format!(
            "(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) {}(25 \"Edge.Cuts\" user))\n",
            pad_shapes::mask_table(board)
        ));
    }
    output.push_str(&stack_output);
    let mut growth = Growth {
        budget,
        notes: NoteMeter::default(),
    };
    let layers = pad_shapes::Layers::new(board);
    routes(
        board,
        &copper,
        &mut growth,
        &mut output,
        &mut notes,
        &format!("/boards/{id}"),
    )?;
    let mut annotations = annotations::Writer::new(board, &copper, budget);
    footprints(
        board,
        &layers,
        &mut growth,
        &mut annotations,
        &mut output,
        &mut notes,
        &format!("/boards/{id}"),
    )?;
    pad_shapes::write_board_drills(&layers, &mut output, &mut notes, &format!("/boards/{id}"));
    vias(
        board,
        &copper,
        &mut growth,
        &mut output,
        &mut notes,
        &format!("/boards/{id}"),
    )?;
    copper_areas::write(
        board,
        &copper,
        budget,
        &mut output,
        &mut notes,
        &format!("/boards/{id}"),
    )?;
    annotations.board(&mut output, &mut notes, &format!("/boards/{id}"))?;
    annotations::list_layers(&mut output);
    for (i, region) in board.boundary.iter().enumerate() {
        let contours = std::iter::once(&region.outer).chain(region.holes.iter());
        let mut geometry = Vec::new();
        let mut supported = region.fill_rule.is_none();
        for contour in contours {
            for c in contour {
                match curve(c) {
                    Some(parts) => geometry.extend(parts),
                    None => supported = false,
                }
            }
        }
        if supported {
            for part in geometry {
                output.push_str(&part);
                output.push_str(" (stroke (width 0.1) (type default)) (layer \"Edge.Cuts\"))\n");
            }
        } else {
            dropped(&mut notes, &format!("/boards/{id}/boundary/{i}"));
        }
        growth.check(&output, &notes)?;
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
    Ok(Encoded {
        bytes: output.into_bytes(),
        notes,
    })
}
