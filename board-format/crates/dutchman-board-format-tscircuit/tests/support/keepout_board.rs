//! A 20 by 10 mm board with keepouts. `all` is 4 by 2 mm about (-6, 0) on both layers and keeps
//! everything out. `round` has radius 1.5 about (4, 0) on the bottom and keeps out vias and poured
//! copper only. `pours` and `pads` have rules that no field holds, and `triangle` a shape that no
//! element holds.
use serde_json::{json, Value};

fn path(points: &[(f64, f64)]) -> Value {
    let ends = points.iter().cycle().skip(1);
    let lines = points.iter().zip(ends).map(
        |(a, b)| json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}}),
    );
    Value::Array(lines.collect())
}

pub fn value() -> Value {
    let rect = path(&[(-8.0, -1.0), (-4.0, -1.0), (-4.0, 1.0), (-8.0, 1.0)]);
    let circle = json!([{"curve":{"type":"circle","center":{"x":4,"y":0},"radius":1.5}}]);
    let triangle = path(&[(0.0, -4.0), (2.0, -4.0), (1.0, -2.0)]);
    let keepout = |outer: &Value, layers: Value, affects: Value| {
        json!({"layers":layers,"regions":[{"outer":outer}],"affects":affects,
            "restriction":"prohibit"})
    };
    let every = json!(["track", "via", "pad", "pour", "component"]);
    json!({"format":"name.pcb","format_version":"1.0","project":{"id":"keepouts"},"boards":{"b":{
        "boundary":[{"outer":path(&[(-10.0, -5.0), (10.0, -5.0), (10.0, 5.0), (-10.0, 5.0)])}],
        "stackup":{"nominal_thickness":1.6},
        "layers":{"top":{"kind":"copper","side":"top"},
            "bottom":{"kind":"copper","side":"bottom"}},
        "keepouts":{
            "all":keepout(&rect, json!([]), every.clone()),
            "pads":keepout(&rect, json!(["top"]), json!(["via", "pad", "pour"])),
            "pours":keepout(&rect, json!(["top"]), json!(["pour"])),
            "round":keepout(&circle, json!(["bottom"]), json!(["via", "pour"])),
            "triangle":keepout(&triangle, json!(["top"]), every)}}}})
}
