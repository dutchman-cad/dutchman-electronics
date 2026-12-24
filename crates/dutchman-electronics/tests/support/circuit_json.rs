//! One small hand-built Circuit JSON board, read with the design read, written as KiCad, and read
//! back. The element and field names are those of `third_party/circuit-json`. KiCad's Y axis
//! points down, so a point (x, y) is written (x, -y).
#![allow(dead_code)]
use board_model::Board;
use dutchman_board_core::Budget;
use dutchman_board_model::Document;
use kicad_pcb::sexpr::{parse, Node};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

/// One board at each step from Circuit JSON to KiCad.
pub struct Through {
    /// The board as the design read gives it.
    pub board: Board,
    pub doc: Document,
    /// The KiCad file.
    pub tree: Node,
    /// The KiCad file as our own reader takes it.
    pub back: Board,
    /// The messages of the reader, the conversion, and the writer.
    pub notes: Vec<String>,
}

/// A board of 20 mm by 20 mm around the origin with these elements after it.
pub fn elements(layers: u64, more: &Value) -> Vec<Value> {
    let mut all = vec![
        json!({"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},
            "width":20,"height":20,"thickness":1.6,"num_layers":layers}),
    ];
    all.extend(more.as_array().unwrap().iter().cloned());
    all
}

/// Reads these elements and writes them as KiCad.
pub fn through(layers: u64, more: Value) -> Through {
    through_all(&elements(layers, &more))
}

/// The same for a file that has a board element of its own.
pub fn through_all(elements: &[Value]) -> Through {
    let source = CircuitJson
        .read_design(&serde_json::to_vec(elements).unwrap(), None)
        .unwrap();
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let back = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    let read = source.notes.iter().map(|n| n.message.clone());
    let converted = doc.notes.iter().map(|n| n.message.clone());
    let encoded = written.notes.iter().map(|n| n.message.clone());
    let notes = read.chain(converted).chain(encoded).collect();
    Through {
        tree: parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap(),
        back: back.board,
        board: source.board,
        doc,
        notes,
    }
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// Whether two lists of numbers are the same to 0.001 mm.
pub fn all_near(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(*a, *b))
}

/// The numbers of a child of a node, such as `(at 1 2)`.
pub fn numbers(node: &Node, child: &str) -> Vec<f64> {
    let child = node.child(child);
    child.map_or_else(Vec::new, |c| (0..8).map_while(|i| c.num(i)).collect())
}

/// The first word of a child of a node, such as `(layer "F.Cu")`.
pub fn word<'a>(node: &'a Node, child: &str) -> Option<&'a str> {
    node.child(child).and_then(|c| c.str_at(0))
}

/// The corners of the `pts` of a node, with Y up.
pub fn corners(node: &Node) -> Vec<(f64, f64)> {
    let points = node.child("pts").unwrap().children("xy");
    points
        .map(|p| (p.num(0).unwrap(), -p.num(1).unwrap()))
        .collect()
}

/// The least and greatest x and y of some points.
pub fn bounds(points: &[(f64, f64)]) -> [f64; 4] {
    points.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[x0, y0, x1, y1], (x, y)| [x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y)],
    )
}

impl Through {
    pub fn noted(&self, part: &str) -> bool {
        self.notes.iter().any(|n| n.contains(part))
    }

    /// The footprint with this reference designator.
    pub fn footprint(&self, designator: &str) -> &Node {
        let named = |f: &&Node| {
            f.children("property")
                .any(|p| p.str_at(0) == Some("Reference") && p.str_at(1) == Some(designator))
        };
        self.tree.children("footprint").find(named).unwrap()
    }

    /// Every pad of the KiCad file.
    pub fn pads(&self) -> Vec<&Node> {
        let parts = self.tree.children("footprint");
        parts.flat_map(|f| f.children("pad")).collect()
    }

    /// Every form of this name on a layer, on the board or in a footprint: `line`, `poly`, ...
    pub fn drawn(&self, kind: &str, layer: &str) -> Vec<&Node> {
        let (board, part) = match kind {
            "line" => ("gr_line", "fp_line"),
            "arc" => ("gr_arc", "fp_arc"),
            "circle" => ("gr_circle", "fp_circle"),
            "poly" => ("gr_poly", "fp_poly"),
            "text" => ("gr_text", "fp_text"),
            _ => panic!("{kind}"),
        };
        let parts = self.tree.children("footprint");
        let in_parts = parts.flat_map(move |f| f.children(part));
        let all = self.tree.children(board).chain(in_parts);
        all.filter(|n| word(n, "layer") == Some(layer)).collect()
    }
}
