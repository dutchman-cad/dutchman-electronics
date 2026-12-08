//! Bounded reader derived from our CC0 exports; see docs/ipc2581/format-notes.md.
use board_model::*;
use quick_xml::{events::Event, Reader, XmlVersion};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Ipc2581;
fn bad(s: impl ToString) -> ReadError {
    ReadError::Invalid(s.to_string())
}
type Attrs = BTreeMap<String, String>;
fn get<'a>(a: &'a Attrs, k: &str) -> Result<&'a str, ReadError> {
    a.get(k)
        .map(String::as_str)
        .ok_or_else(|| bad(format!("missing {k}")))
}
fn num(s: &str) -> Result<f64, ReadError> {
    let n: f64 = s.parse().map_err(bad)?;
    if !n.is_finite() || n.abs() > 100_000.0 {
        return Err(bad("number outside limits"));
    }
    Ok(n)
}
fn point(a: &Attrs, x: &str, y: &str) -> Result<Point, ReadError> {
    Ok(Point {
        x: num(get(a, x)?)?,
        y: num(get(a, y)?)?,
    })
}
fn attrs(
    e: &quick_xml::events::BytesStart<'_>,
    decoder: quick_xml::encoding::Decoder,
) -> Result<Attrs, ReadError> {
    let mut a = Attrs::new();
    for item in e.attributes() {
        let item = item.map_err(bad)?;
        if a.len() >= 64 || item.value.len() > 1_048_576 {
            return Err(bad("attribute limit"));
        }
        a.insert(
            std::str::from_utf8(item.key.as_ref()).map_err(bad)?.into(),
            item.decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)
                .map_err(bad)?
                .into_owned(),
        );
    }
    Ok(a)
}
fn root(a: &Attrs) -> Result<(), ReadError> {
    if get(a, "xmlns")? != "http://webstds.ipc.org/2581" {
        return Err(bad("unsupported IPC-2581 namespace"));
    }
    let rev = get(a, "revision")?;
    if rev != "C" {
        return Err(ReadError::NotYet(format!("IPC-2581 revision {rev}")));
    }
    Ok(())
}
impl InputFormat for Ipc2581 {
    fn id(&self) -> &'static str {
        "ipc2581"
    }
    fn name(&self) -> &'static str {
        "IPC-2581 board (measured revision C exports)"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["xml"]
    }
    fn detect(&self, head: &[u8], _: Option<&str>) -> Detection {
        let mut r = Reader::from_reader(head);
        for _ in 0..100 {
            match r.read_event() {
                Ok(Event::Start(e) | Event::Empty(e)) => {
                    return if e.name().as_ref() == b"IPC-2581"
                        && attrs(&e, r.decoder()).and_then(|a| root(&a)).is_ok()
                    {
                        Detection::Yes
                    } else {
                        Detection::No
                    }
                }
                Ok(Event::Decl(_) | Event::Comment(_) | Event::Text(_)) => (),
                _ => break,
            }
        }
        Detection::No
    }
    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        read(bytes)
    }
}
fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < 0.001
}
fn polygon(points: &[Point]) -> Result<Contour, ReadError> {
    if points.len() < 4
        || !points
            .first()
            .zip(points.last())
            .is_some_and(|(a, b)| near(*a, *b))
    {
        return Err(bad("open profile"));
    }
    Ok(Contour {
        segments: points
            .windows(2)
            .filter_map(|w| w.first().zip(w.get(1)))
            .map(|(a, b)| Segment::Line { from: *a, to: *b })
            .collect(),
    })
}
fn winding(c: &mut Contour, positive: bool) {
    let area: f64 = c
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let a = start_deg.to_radians();
                let b = end_deg.to_radians();
                let sweep = s.sweep_deg().unwrap_or(0.0).to_radians();
                (center.x * radius * (b.sin() - a.sin())
                    + center.y * radius * (a.cos() - b.cos())
                    + radius * radius * sweep)
                    / 2.0
            }
        })
        .sum();
    if (area > 0.0) != positive {
        c.segments.reverse();
        for s in &mut c.segments {
            match s {
                Segment::Line { from, to } => std::mem::swap(from, to),
                Segment::Arc {
                    start_deg,
                    end_deg,
                    clockwise,
                    ..
                } => {
                    std::mem::swap(start_deg, end_deg);
                    *clockwise = !*clockwise;
                }
            }
        }
    }
}
fn read(bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES.min(128 * 1024 * 1024) {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let mut r = Reader::from_reader(bytes);
    let mut path: Vec<String> = Vec::new();
    let mut out = ReadOutcome::default();
    let mut seen = false;
    let mut events = 0usize;
    let mut profiles = 0usize;
    let mut points = 0usize;
    let mut units_seen = false;
    let mut steps = 0usize;
    let mut loops: Vec<Vec<Point>> = Vec::new();
    let mut layers = BTreeMap::<String, (String, Option<Side>)>::new();
    let mut stack = Vec::<(usize, String, f64)>::new();
    let mut dropped = BTreeMap::<String, usize>::new();
    let mut edge_layer = false;
    let mut edges = Vec::<(Point, Point, Segment)>::new();
    let mut circle_defs = BTreeMap::<String, f64>::new();
    let mut definition = String::new();
    let mut location = Point { x: 0.0, y: 0.0 };
    let mut circles = Vec::new();
    loop {
        let event = r.read_event().map_err(bad)?;
        events = events.checked_add(1).ok_or_else(|| bad("event overflow"))?;
        if events > 4_000_000 || event.as_ref().len() > 1_048_576 {
            return Err(bad("XML event/token limit"));
        }
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                if path.len() >= 64 {
                    return Err(bad("XML depth limit"));
                }
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(bad)?
                    .to_string();
                let a = attrs(e, r.decoder())?;
                if path.is_empty() {
                    if seen || name != "IPC-2581" {
                        return Err(bad("expected one IPC-2581 root"));
                    }
                    root(&a)?;
                    seen = true;
                }
                if let Some(unit) = a.get("units") {
                    if unit != "MILLIMETER" {
                        return Err(bad(format!("unsupported units {unit}")));
                    }
                }
                let parent = path.last().map(String::as_str);
                let in_profile = path.iter().any(|s| s == "Profile");
                let mut used = false;
                match name.as_str() {
                    "CadHeader" => {
                        units_seen = true;
                        if get(&a, "units")? != "MILLIMETER" {
                            return Err(bad("units"));
                        }
                    }
                    "Step" => {
                        steps += 1;
                        if steps > 1 || get(&a, "type")? != "BOARD" {
                            return Err(bad("multiple steps or panel unsupported"));
                        }
                        out.board.name = get(&a, "name")?.into();
                    }
                    "Profile" => {
                        profiles += 1;
                        if profiles > 1 {
                            return Err(bad("multiple profiles unsupported"));
                        }
                        used = true;
                    }
                    "Polygon" | "Cutout" if in_profile => {
                        if loops.len() >= 4096 {
                            return Err(bad("contour limit"));
                        }
                        loops.push(Vec::new());
                        used = true;
                    }
                    "PolyBegin" | "PolyStepSegment" if in_profile => {
                        let p = point(&a, "x", "y")?;
                        let v = loops
                            .last_mut()
                            .ok_or_else(|| bad("point outside contour"))?;
                        points += 1;
                        if points > 400_000 {
                            return Err(bad("contour point limit"));
                        }
                        v.push(p);
                        used = true;
                    }
                    "Layer" if parent == Some("CadData") => {
                        if layers.len() >= 100_000 {
                            return Err(bad("layer limit"));
                        }
                        let side = match a.get("side").map(String::as_str) {
                            Some("TOP") => Some(Side::Top),
                            Some("BOTTOM") => Some(Side::Bottom),
                            _ => None,
                        };
                        if layers
                            .insert(
                                get(&a, "name")?.into(),
                                (get(&a, "layerFunction")?.into(), side),
                            )
                            .is_some()
                        {
                            return Err(bad("duplicate layer"));
                        }
                        used = true;
                    }
                    "Stackup" => {
                        if out.board.thickness.is_some() {
                            return Err(bad("multiple stacks"));
                        }
                        out.board.thickness = Some(num(get(&a, "overallThickness")?)?);
                        used = true;
                    }
                    "StackupLayer" => {
                        if stack.len() >= 100_000 {
                            return Err(bad("stack limit"));
                        }
                        stack.push((
                            get(&a, "sequence")?.parse().map_err(bad)?,
                            get(&a, "layerOrGroupRef")?.into(),
                            num(get(&a, "thickness")?)?,
                        ));
                        used = true;
                    }
                    "LayerFeature" => {
                        edge_layer = a.get("layerRef").is_some_and(|s| s == "Edge.Cuts");
                    }
                    "EntryUser" => {
                        definition = get(&a, "id")?.into();
                    }
                    "Circle" if path.iter().any(|s| s == "EntryUser") => {
                        circle_defs.insert(definition.clone(), num(get(&a, "diameter")?)? / 2.0);
                    }
                    "Location" if edge_layer => {
                        location = point(&a, "x", "y")?;
                    }
                    "UserPrimitiveRef" if edge_layer => {
                        if let Some(radius) = circle_defs.get(get(&a, "id")?) {
                            circles.push((location, *radius));
                        }
                    }
                    "Line" | "Arc" if edge_layer => {
                        let from = point(&a, "startX", "startY")?;
                        let to = point(&a, "endX", "endY")?;
                        let s = if name == "Line" {
                            Segment::Line { from, to }
                        } else {
                            let center = point(&a, "centerX", "centerY")?;
                            Segment::Arc {
                                center,
                                radius: (from.x - center.x).hypot(from.y - center.y),
                                start_deg: (from.y - center.y)
                                    .atan2(from.x - center.x)
                                    .to_degrees(),
                                end_deg: (to.y - center.y).atan2(to.x - center.x).to_degrees(),
                                clockwise: get(&a, "clockwise")? == "true",
                            }
                        };
                        if edges.len() >= 400_000 {
                            return Err(bad("exact edge limit"));
                        }
                        edges.push((from, to, s));
                        used = true;
                    }
                    _ => (),
                }
                if !used {
                    let n = dropped.entry(name.clone()).or_default();
                    *n = n.checked_add(1).ok_or_else(|| bad("count overflow"))?;
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::End(_) => {
                if path.pop().as_deref() == Some("LayerFeature") {
                    edge_layer = false;
                }
            }
            Event::DocType(_) => return Err(bad("DTD and entity declarations forbidden")),
            Event::GeneralRef(e) => {
                let raw = format!("&{};", e.decode().map_err(bad)?);
                quick_xml::escape::unescape(&raw).map_err(bad)?;
            }
            Event::Text(e) => {
                e.xml_content(XmlVersion::Implicit1_0).map_err(bad)?;
            }
            Event::PI(_) => return Err(bad("processing instructions unsupported")),
            Event::Eof => break,
            _ => (),
        }
    }
    if !seen || !units_seen || !path.is_empty() || profiles != 1 {
        return Err(bad("missing profile or truncated XML"));
    }
    let mut contours = loops
        .iter()
        .map(|p| polygon(p))
        .collect::<Result<Vec<_>, _>>()?;
    if contours.is_empty() {
        return Err(bad("missing outer contour"));
    }
    out.board.outline.outer = contours.remove(0);
    out.board.outline.cutouts = contours;
    if !edges.is_empty() {
        let (first, start, s) = edges.remove(0);
        let mut end = start;
        let mut segments = vec![s];
        while !near(first, end) {
            let i = edges
                .iter()
                .position(|(a, _, _)| near(*a, end))
                .ok_or_else(|| bad("unconnected exact outline"))?;
            let (_, b, s) = edges.swap_remove(i);
            end = b;
            segments.push(s);
        }
        if !edges.is_empty() {
            return Err(bad("multiple exact outlines"));
        }
        out.board.outline.outer = Contour { segments };
    }
    for (center, radius) in circles {
        if let Some(c)=out.board.outline.cutouts.iter_mut().find(|c|c.segments.iter().all(|s|matches!(s,Segment::Line{from,..} if ((from.x-center.x).hypot(from.y-center.y)-radius).abs()<0.01))) {
            c.segments=vec![Segment::Arc{center,radius,start_deg:0.0,end_deg:0.0,clockwise:false}];
        } else {return Err(bad("circle has no matching profile cutout"));}
    }
    stack.sort_by_key(|s| s.0);
    let mut depth = 0.0;
    let mut previous = None;
    for (seq, name, t) in stack {
        if previous == Some(seq) || t < 0.0 {
            return Err(bad("duplicate stack sequence or negative thickness"));
        }
        previous = Some(seq);
        let (role, side) = layers
            .get(&name)
            .ok_or_else(|| bad("unresolved stack layer"))?;
        if t > 0.0 {
            out.board.layers.push(Layer {
                name,
                kind: match role.as_str() {
                    "CONDUCTOR" => LayerKind::Copper,
                    "SOLDERMASK" => LayerKind::SolderMask,
                    _ => LayerKind::Other,
                },
                side: *side,
                position: Some(StackPosition {
                    depth,
                    thickness: t,
                }),
                purpose: None,
                pair: None,
                counts: None,
            });
        }
        depth += t;
    }
    if !out
        .board
        .thickness
        .is_some_and(|t| t > 0.0 && (t - depth).abs() < 0.001)
    {
        return Err(bad("inconsistent stack thickness"));
    }
    winding(&mut out.board.outline.outer, true);
    for c in &mut out.board.outline.cutouts {
        winding(c, false);
    }
    for (kind, count) in dropped {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} {kind} elements not read"),
        });
    }
    Ok(out)
}
