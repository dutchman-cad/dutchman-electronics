//! Offline mutations of original CC0 geometry fixtures.
#![allow(clippy::unwrap_used, clippy::unreachable)]
#[path = "../../../tests/support/mutations.rs"]
mod mutations;

fn run(cases: usize) {
    let mesh = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mesh-only");
    for (name, bytes) in [
        ("obj", std::fs::read(mesh.join("part.obj")).unwrap()),
        ("glb", std::fs::read(mesh.join("part.glb")).unwrap()),
        (
            "step",
            include_bytes!("../tests/fixtures/hostile/tiny.step").to_vec(),
        ),
        (
            "stl",
            include_bytes!("../tests/fixtures/hostile/tiny.stl").to_vec(),
        ),
        (
            "wrl",
            include_bytes!("../tests/fixtures/hostile/tiny.wrl").to_vec(),
        ),
        (
            "gltf",
            include_bytes!("../tests/fixtures/hostile/tiny.gltf").to_vec(),
        ),
    ] {
        mutations::exercise(name, &bytes, cases, |b| match name {
            "obj" => {
                let _ = crate::obj::parse(b);
            }
            "glb" | "gltf" => {
                let _ = crate::gltf::parse(b, |_| Err("offline mutation".into()));
            }
            "step" => {
                let _ = crate::step_scale::rewrite(b, 2.0);
            }
            "stl" => {
                let _ = crate::stl::parse(b);
            }
            "wrl" => {
                let _ = crate::wrl::parse(b);
            }
            _ => unreachable!(),
        });
    }
}
#[test]
fn model_mutation_smoke() {
    run(16);
}
#[test]
#[ignore = "extended deterministic model mutation campaign"]
fn model_mutation_full() {
    run(8192);
}
