//! We expose reader-identified via drills to the STEP comparison, without guessing from hole size.
use board_model::{CopperItem, Hole, InputFormat};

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

// With --square-pads we expose center, side and absolute hole rotation instead.
fn square_pad_drills(bytes: &[u8]) -> Result<Vec<[f64; 4]>, board_model::ReadError> {
    let outcome = altium_pcbdoc::Altium.read(bytes)?;
    Ok(outcome
        .board
        .copper
        .iter()
        .filter_map(|item| {
            let (at, hole, pad_rotation) = match item {
                CopperItem::Pad {
                    at,
                    hole,
                    rotation_deg,
                    ..
                } => (at, hole, *rotation_deg),
                CopperItem::PolygonPad { at, hole, .. } => (at, hole, 0.0),
                _ => return None,
            };
            match hole {
                Some(Hole::Square { side, rotation_deg }) if *side > 0.0 => {
                    Some([at.x, at.y, *side, pad_rotation + rotation_deg])
                }
                _ => None,
            }
        })
        .collect())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected a CC0 board path")?;
    let bytes = dutchman_electronics::package::read_file(std::path::Path::new(&path))?;
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("--square-pads")) {
        println!("{}", serde_json::to_string(&square_pad_drills(&bytes)?)?);
    } else {
        println!("{}", serde_json::to_string(&via_drills(&bytes)?)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_cc0_square_pad_dimensions() -> Result<(), Box<dyn std::error::Error>> {
        let boards =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
        let pads = square_pad_drills(&std::fs::read(boards.join("all-features.PcbDoc"))?)?;
        assert_eq!(pads.len(), 1);
        let square = pads.first().ok_or("missing SQH")?;
        for (actual, expected) in square.iter().zip([39.6, 4.9, 0.7, 0.0]) {
            assert!((actual - expected).abs() < 0.001);
        }
        assert!(square_pad_drills(&std::fs::read(boards.join("one-via.PcbDoc"))?)?.is_empty());
        Ok(())
    }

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
