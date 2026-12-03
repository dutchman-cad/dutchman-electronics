//! We expose reader-identified via drills to the STEP comparison, without guessing from hole size.
use board_model::{CopperItem, InputFormat};

fn via_drills(bytes: &[u8]) -> Result<Vec<[f64; 3]>, board_model::ReadError> {
    let outcome = altium_pcbdoc::Altium.read(bytes)?;
    Ok(outcome
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via { at, drill, .. } if *drill > 0.0 => Some([at.x, at.y, *drill]),
            _ => None,
        })
        .collect())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected a CC0 board path")?;
    let bytes = dutchman_electronics::package::read_file(std::path::Path::new(&path))?;
    println!("{}", serde_json::to_string(&via_drills(&bytes)?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_cc0_via_counts_and_dimensions() -> Result<(), Box<dyn std::error::Error>> {
        let boards =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
        for (name, count) in [
            ("all-features", 45),
            ("vias-tenting", 5),
            ("four-layer", 1),
            ("one-via", 1),
        ] {
            let vias = via_drills(&std::fs::read(boards.join(format!("{name}.PcbDoc")))?)?;
            assert_eq!(vias.len(), count, "{name}");
            if name == "one-via" {
                let via = vias.first().ok_or("missing via")?;
                for (actual, expected) in via.iter().zip([25.0, 15.0, 0.5]) {
                    assert!((actual - expected).abs() < 0.001);
                }
            }
        }
        Ok(())
    }
}
