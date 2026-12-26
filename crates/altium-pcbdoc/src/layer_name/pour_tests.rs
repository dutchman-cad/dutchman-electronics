#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

#[test]
fn pours_compare_face_names_without_case_or_spaces() {
    let board = Properties::parse(
        b"|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_LAYERID=16777217\
          |V9_STACK_LAYER0_COPTHICK=1mil|V9_STACK_LAYER1_NAME=Bottom Layer\
          |V9_STACK_LAYER1_LAYERID=16842751|V9_STACK_LAYER1_COPTHICK=1mil",
    );
    let layers = CopperLayers::new(&board);
    let copper: Vec<_> = (0..2)
        .map(|layer| CopperItem::Region {
            layer,
            contour: Contour {
                segments: Vec::new(),
            },
            holes: Vec::new(),
            net: None,
        })
        .collect();
    for (name, expected) in [
        ("TOP", Some(0)),
        ("top", Some(0)),
        ("Top Layer", Some(0)),
        ("toplayer", Some(0)),
        ("BOTTOM", Some(1)),
        ("bottom", Some(1)),
        ("Bottom Layer", Some(1)),
        ("bottomlayer", Some(1)),
    ] {
        let record = Properties::parse(format!("|LAYER={name}").as_bytes());
        for layer in 0..2 {
            assert_eq!(
                layer_of(&record, &[layer], &copper, &None, &layers),
                expected.filter(|&n| n == layer),
                "{name} on {layer}"
            );
        }
    }
}
