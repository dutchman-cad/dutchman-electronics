//! Convert local motion to design coordinates with the same frame as the piece.
use super::Transform;
use crate::standard::moving::Motion;
use serde_json::{json, Value};

pub(super) fn in_board(motion: Motion, frame: &Transform) -> Value {
    let vector = |v: [f64; 3], point: bool| {
        let [x, y, z] = v;
        frame.map(|[a, b, c, d]| a * x + b * y + c * z + if point { d } else { 0. })
    };
    json!({
        "kind": motion.kind,
        "axis": vector(motion.axis, false),
        "through": vector(motion.through, true),
        "travel": motion.travel,
        "typical": motion.typical,
    })
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
