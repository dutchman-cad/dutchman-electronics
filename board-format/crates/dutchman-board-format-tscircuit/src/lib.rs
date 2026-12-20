//! Deterministic Circuit JSON geometry projection, derived from the vendored ISC definitions.
use dutchman_board_core::{Budget, Note, Refusal, RefusalKind, Stage};
use dutchman_board_format_neutral::{canonical_bytes, sha256_hex};
use dutchman_board_model::Document;
use serde_json::{json, Value};

/// Completed artifact and inherited and additional loss accounting.
#[derive(Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub notes: Vec<Note>,
}
fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn entries(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flat_map(|m| m.iter())
}
fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn loss(notes: &mut Vec<Note>, path: &str) {
    notes.push(
        Note::new(
            "target.feature_dropped",
            Stage::Encode,
            "Content outside the Circuit JSON geometry envelope was omitted",
        )
        .with_path(path),
    );
}
fn extras(v: &Value, allowed: &[&str], path: &str, notes: &mut Vec<Note>) {
    for (key, value) in entries(v) {
        let empty = value.is_null()
            || value.as_array().is_some_and(Vec::is_empty)
            || value.as_object().is_some_and(|m| m.is_empty());
        if !allowed.contains(&key.as_str()) && !empty {
            loss(notes, &format!("{path}/{key}"));
        }
    }
}
fn polygon(path: &Value) -> Option<Vec<Value>> {
    let mut points = Vec::new();
    for segment in items(path) {
        let c = get(segment, "curve");
        if text(get(c, "type")) != "line" {
            return None;
        }
        points.push(
            get(
                c,
                if get(segment, "reversed").as_bool() == Some(true) {
                    "end"
                } else {
                    "start"
                },
            )
            .clone(),
        );
    }
    (points.len() >= 3).then_some(points)
}
fn layer(board: &Value, id: &Value) -> Option<String> {
    let l = get(get(board, "layers"), text(id));
    match text(get(l, "side")) {
        "top" => Some("top".into()),
        "bottom" => Some("bottom".into()),
        _ => None,
    }
}
fn opening(path: &Value, id: &str) -> Option<Value> {
    if let Some(points) = polygon(path) {
        return Some(
            json!({"type":"pcb_cutout","pcb_cutout_id":id,"shape":"polygon","points":points}),
        );
    }
    let first = items(path).next()?;
    let c = get(first, "curve");
    if items(path).count() == 1 && text(get(c, "type")) == "circle" {
        return Some(
            json!({"type":"pcb_cutout","pcb_cutout_id":id,"shape":"circle","center":get(c,"center"),"radius":get(c,"radius")}),
        );
    }
    None
}
fn transform(p: &Value, placement: &Value) -> Value {
    let a = number(get(placement, "rotation")).to_radians();
    let sign = if text(get(placement, "side")) == "bottom" {
        -1.0
    } else {
        1.0
    };
    let x = number(get(p, "x")) * sign;
    let y = number(get(p, "y"));
    let origin = get(placement, "position");
    json!({"x":number(get(origin,"x"))+x*a.cos()-y*a.sin(),"y":number(get(origin,"y"))+x*a.sin()+y*a.cos()})
}
fn round_drill(v: &Value) -> Option<f64> {
    let ds: Vec<_> = items(get(v, "drills")).collect();
    let d = *ds.first()?;
    if ds.len() != 1
        || text(get(get(d, "profile"), "type")) != "round"
        || text(get(get(d, "span"), "type")) != "through"
        || text(get(d, "plating")) != "plated"
        || d.get("backdrill").is_some()
        // The model always writes an offset; only a nonzero one moves the hole off the pad.
        || number(get(get(d, "offset"), "x")) != 0.0
        || number(get(get(d, "offset"), "y")) != 0.0
    {
        return None;
    }
    get(get(d, "profile"), "diameter").as_f64()
}
fn pads(
    board: &Value,
    fp: &Value,
    place: &Value,
    owner: &str,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
) {
    for (id, p) in entries(get(fp, "pads")) {
        let path = format!("{owner}/pads/{id}");
        let pos = transform(get(p, "position"), place);
        let ls: Vec<_> = entries(get(get(p, "padstack"), "layers"))
            .filter(|(_, l)| text(get(l, "state")) == "shape")
            .collect();
        let Some((lid, l)) = ls.first() else {
            loss(notes, &path);
            continue;
        };
        let Some(mut side) = layer(board, &json!(lid)) else {
            loss(notes, &path);
            continue;
        };
        if text(get(place, "side")) == "bottom" {
            side = if side == "top" { "bottom" } else { "top" }.into();
        }
        let s = get(l, "shape");
        let kind = text(get(s, "type"));
        let mut elem = if items(get(p, "drills")).next().is_some() {
            let Some(hole) = round_drill(p) else {
                loss(notes, &path);
                continue;
            };
            if kind != "circle" || ls.iter().any(|(_, l)| get(l, "shape") != s) {
                loss(notes, &path);
                continue;
            }
            json!({"type":"pcb_plated_hole","pcb_plated_hole_id":path,"shape":"circle","outer_diameter":get(s,"diameter"),"hole_diameter":hole,"layers":["top","bottom"]})
        } else {
            if ls.len() != 1 {
                loss(notes, &path);
                continue;
            }
            match kind {
                "circle" => {
                    json!({"type":"pcb_smtpad","shape":"circle","radius":number(get(s,"diameter"))/2.0})
                }
                "rectangle" => {
                    json!({"type":"pcb_smtpad","shape":"rotated_rect","width":get(s,"width"),"height":get(s,"height"),"ccw_rotation":number(get(place,"rotation"))+number(get(p,"rotation"))})
                }
                _ => {
                    loss(notes, &path);
                    continue;
                }
            }
        };
        if let Some(m) = elem.as_object_mut() {
            if text(get(&Value::Object(m.clone()), "type")) == "pcb_smtpad" {
                m.insert("pcb_smtpad_id".into(), json!(path));
                m.insert("layer".into(), json!(side));
            }
            m.insert("pcb_component_id".into(), json!(owner));
            m.insert("x".into(), get(&pos, "x").clone());
            m.insert("y".into(), get(&pos, "y").clone());
        }
        out.push(elem);
        loss(notes, &format!("{path}/padstack"));
        extras(
            p,
            &["position", "rotation", "padstack", "drills"],
            &path,
            notes,
        );
        extras(get(p, "padstack"), &["layers"], &path, notes);
        // Padstack process fields and drill operation intent are outside this projection.
        if !get(p, "drills").is_null() {
            loss(notes, &format!("{path}/drills"));
        }
    }
}
/// Validates, plans losses, and encodes one array. Strict mode refuses any inherited or new loss.
pub fn encode(doc: &Document, budget: &Budget, strict: bool) -> Result<Encoded, Refusal> {
    let checked = dutchman_board_model::check(doc, budget)?;
    if !checked.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "encode.invalid_document",
            "the document has validation findings",
        ));
    }
    let value = serde_json::to_value(doc)
        .map_err(|e| Refusal::new(RefusalKind::Internal, "encode.internal", e.to_string()))?;
    let mut notes = doc.notes.clone();
    notes.extend(checked.notes);
    let mut out = Vec::new();
    extras(
        &value,
        &[
            "format",
            "format_version",
            "units",
            "tolerances",
            "boards",
            "notes",
        ],
        "",
        &mut notes,
    );
    if entries(get(&value, "boards")).count() > 1 {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "encode.multiple_boards",
            "the writer accepts at most one board",
        ));
    }
    for (bid, b) in entries(get(&value, "boards")) {
        let bp = format!("/boards/{bid}");
        extras(
            b,
            &[
                "boundary",
                "stackup",
                "layers",
                "components",
                "footprints",
                "routes",
                "vias",
                "drills",
                "copper_regions",
                "graphics",
            ],
            &bp,
            &mut notes,
        );
        if let Some(region) = items(get(b, "boundary")).next() {
            if items(get(b, "boundary")).count() != 1 {
                loss(&mut notes, &format!("{bp}/boundary"));
            }
            if let Some(points) = polygon(get(region, "outer")) {
                let xs: Vec<_> = points.iter().map(|p| number(get(p, "x"))).collect();
                let ys: Vec<_> = points.iter().map(|p| number(get(p, "y"))).collect();
                let minx = xs.iter().copied().fold(f64::INFINITY, f64::min);
                let maxx = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let miny = ys.iter().copied().fold(f64::INFINITY, f64::min);
                let maxy = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let thickness = get(get(b, "stackup"), "nominal_thickness");
                if thickness.is_null() {
                    return Err(Refusal::new(
                        RefusalKind::Unsupported,
                        "encode.thickness",
                        "board thickness must be known",
                    ));
                }
                out.push(json!({"type":"pcb_board","pcb_board_id":bid,"shape":"polygon","outline":points,"center":{"x":(minx+maxx)/2.0,"y":(miny+maxy)/2.0},"width":maxx-minx,"height":maxy-miny,"thickness":thickness,"num_layers":entries(get(b,"layers")).filter(|(_,l)|text(get(l,"kind"))=="copper").count()}));
                for (i, h) in items(get(region, "holes")).enumerate() {
                    if let Some(e) = opening(h, &format!("{bid}/cutout/{i}")) {
                        out.push(e)
                    } else {
                        loss(&mut notes, &format!("{bp}/boundary/holes/{i}"));
                    }
                }
            } else {
                loss(&mut notes, &format!("{bp}/boundary"));
            }
        }
        extras(
            get(b, "stackup"),
            &["nominal_thickness"],
            &format!("{bp}/stackup"),
            &mut notes,
        );
        if entries(get(b, "layers")).next().is_some() {
            loss(&mut notes, &format!("{bp}/layers"));
        }
        if entries(get(b, "footprints")).next().is_some() {
            loss(&mut notes, &format!("{bp}/footprints"));
        }
        for (id, c) in entries(get(b, "components")) {
            let owner = format!("{bid}/{id}");
            let p = get(c, "placement");
            if get(p, "transform").is_object() || get(p, "mirror").as_bool() == Some(true) {
                loss(&mut notes, &owner);
                continue;
            }
            let side = text(get(p, "side"));
            if !matches!(side, "top" | "bottom") {
                loss(&mut notes, &owner);
                continue;
            }
            loss(&mut notes, &format!("{owner}/package_bounds_and_kind"));
            out.push(json!({"type":"source_component","source_component_id":owner,"name":get(c,"designator"),"ftype":"simple_chip"}));
            out.push(json!({"type":"pcb_component","pcb_component_id":owner,"source_component_id":owner,"center":get(p,"position"),"rotation":number(get(p,"rotation")),"layer":side,"width":0,"height":0}));
            let fp = get(get(b, "footprints"), text(get(c, "footprint")));
            pads(b, fp, p, &owner, &mut out, &mut notes);
            extras(
                p,
                &["position", "rotation", "side"],
                &format!("{owner}/placement"),
                &mut notes,
            );
            extras(
                c,
                &["placement", "designator", "footprint"],
                &owner,
                &mut notes,
            );
            extras(fp, &["pads"], &format!("{owner}/footprint"), &mut notes);
        }
        for (id, v) in entries(get(b, "vias")) {
            let path = format!("{bp}/vias/{id}");
            let Some(hole) = round_drill(v) else {
                loss(&mut notes, &path);
                continue;
            };
            let shapes: Vec<_> = entries(get(get(v, "padstack"), "layers"))
                .map(|(_, l)| get(l, "shape"))
                .collect();
            let Some(s) = shapes.first() else {
                loss(&mut notes, &path);
                continue;
            };
            if text(get(s, "type")) != "circle"
                || shapes.iter().any(|other| other != s)
                || text(get(v, "via_type")) != "through"
            {
                loss(&mut notes, &path);
                continue;
            }
            out.push(json!({"type":"pcb_via","pcb_via_id":path,"x":get(get(v,"position"),"x"),"y":get(get(v,"position"),"y"),"outer_diameter":get(s,"diameter"),"hole_diameter":hole,"layers":["top","bottom"],"through_hole":true}));
            extras(
                v,
                &["position", "padstack", "drills", "via_type", "span"],
                &path,
                &mut notes,
            );
            loss(&mut notes, &format!("{path}/drills"));
            loss(&mut notes, &format!("{path}/padstack"));
            loss(&mut notes, &format!("{path}/span"));
        }
        for (id, r) in entries(get(b, "routes")) {
            let path = format!("{bp}/routes/{id}");
            let Some(l) = layer(b, get(r, "layer")) else {
                loss(&mut notes, &path);
                continue;
            };
            if text(get(get(r, "width"), "type")) != "fixed"
                || items(get(r, "path")).any(|s| text(get(get(s, "curve"), "type")) != "line")
            {
                loss(&mut notes, &path);
                continue;
            }
            let mut route = Vec::new();
            for s in items(get(r, "path")) {
                let c = get(s, "curve");
                let (start, end) = if get(s, "reversed").as_bool() == Some(true) {
                    ("end", "start")
                } else {
                    ("start", "end")
                };
                for key in [start, end] {
                    let p = get(c, key);
                    route.push(json!({"route_type":"wire","x":get(p,"x"),"y":get(p,"y"),"width":get(get(r,"width"),"width"),"layer":l}));
                }
            }
            out.push(json!({"type":"pcb_trace","pcb_trace_id":path,"route":route}));
            extras(r, &["path", "layer", "width"], &path, &mut notes);
        }
        for (i, d) in items(get(b, "drills")).enumerate() {
            let path = format!("{bp}/drills/{i}");
            if text(get(get(d, "profile"), "type")) == "round"
                && text(get(d, "plating")) == "unplated"
                && text(get(get(d, "span"), "type")) == "through"
                && d.get("backdrill").is_none()
            {
                out.push(json!({"type":"pcb_hole","pcb_hole_id":path,"hole_shape":"circle","hole_diameter":get(get(d,"profile"),"diameter"),"x":number(get(get(d,"offset"),"x")),"y":number(get(get(d,"offset"),"y"))}));
            }
            loss(&mut notes, &path);
        }
        for (id, c) in entries(get(b, "copper_regions")) {
            let path = format!("{bp}/copper_regions/{id}");
            for (i, r) in items(get(c, "regions")).enumerate() {
                if let (Some(points), Some(l)) =
                    (polygon(get(r, "outer")), layer(b, get(c, "layer")))
                {
                    if items(get(r, "holes")).next().is_some() {
                        loss(&mut notes, &path);
                        continue;
                    }
                    out.push(json!({"type":"pcb_copper_pour","pcb_copper_pour_id":format!("{path}/{i}"),"shape":"polygon","points":points,"layer":l}));
                } else {
                    loss(&mut notes, &path);
                }
            }
            extras(c, &["layer", "regions"], &path, &mut notes);
        }
        for (id, g) in entries(get(b, "graphics")) {
            let path = format!("{bp}/graphics/{id}");
            let ldef = get(get(b, "layers"), text(get(g, "layer")));
            if text(get(ldef, "kind")) != "silkscreen" {
                loss(&mut notes, &path);
                continue;
            }
            let Some(l) = layer(b, get(g, "layer")) else {
                loss(&mut notes, &path);
                continue;
            };
            for (i, s) in items(get(get(g, "geometry"), "path")).enumerate() {
                let c = get(s, "curve");
                if text(get(c, "type")) != "line" {
                    loss(&mut notes, &path);
                    continue;
                }
                out.push(json!({"type":"pcb_silkscreen_line","pcb_silkscreen_line_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"stroke_width":get(get(g,"stroke"),"width"),"x1":get(get(c,"start"),"x"),"y1":get(get(c,"start"),"y"),"x2":get(get(c,"end"),"x"),"y2":get(get(c,"end"),"y")}));
            }
            loss(&mut notes, &path);
        }
    }
    if strict
        && notes
            .iter()
            .any(|n| n.severity != dutchman_board_core::Severity::Info)
    {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "strict.loss",
            "strict mode refuses encode or inherited loss",
        ));
    }
    let bytes = canonical_bytes(&json!(out), budget.max_output_bytes)?;
    Ok(Encoded {
        sha256: sha256_hex(&bytes),
        bytes,
        notes,
    })
}
