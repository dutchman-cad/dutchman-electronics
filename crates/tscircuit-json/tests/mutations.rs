//! Mutations of our original test boards, covered by their README.txt declarations.
#![allow(clippy::unwrap_used)]
#[path = "../../../tests/support/mutations.rs"]
mod mutations;
use board_model::InputFormat;

fn run(cases: usize, smoke: bool) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for path in mutations::fixtures(&dir, ".circuit.json")
        .into_iter()
        .take(if smoke { 1 } else { usize::MAX })
    {
        let bytes = std::fs::read(&path).unwrap();
        mutations::exercise(&path.display().to_string(), &bytes, cases, |b| {
            let _ = tscircuit_json::CircuitJson.read(b);
        });
    }
}
#[test]
fn mutation_smoke() {
    run(16, true);
}
#[test]
#[ignore = "extended deterministic mutation campaign"]
fn mutation_full() {
    run(256, false);
}

#[test]
fn deeply_nested_json_is_a_read_error() {
    assert!(tscircuit_json::CircuitJson
        .read(include_bytes!("boards/hostile-depth.json"))
        .is_err());
}
