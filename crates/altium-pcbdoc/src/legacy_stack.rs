//! The layer stack of a file that has no `V9_STACK_LAYERn_…` keys.
//!
//! Such a `/Board6/Data` record lists its copper as a chain instead: it starts at layer byte 1,
//! `LAYERnNEXT` names the layer below layer `n` (0 after the last), `LAYERnCOPTHICK` is the
//! thickness of the copper, and `LAYERnDIELHEIGHT`, `…DIELCONST`, `…DIELTYPE`, and
//! `…DIELMATERIAL` describe the dielectric under it. The solder masks are `TOPHEIGHT`,
//! `TOPTYPE`, `TOPCONST`, and `TOPMATERIAL` and the same keys with `BOTTOM`. The pull-back of
//! internal plane k is `PLANEkPULLBACK`.
//!
//! Our own CC0 boards in `tests/boards/` carry both forms. On each with one dielectric between
//! two copper layers the chain says what the V9 stack says; `rigid-flex` has two sheets there,
//! and the chain has only one. So we write the chain as V9 keys, and the rest of the reader
//! reads one form.

use std::collections::BTreeMap;

use crate::layer_number::{is_copper, INTERNAL_PLANES};

/// The layer bytes of the top and bottom copper layers.
const TOP: u8 = 1;
const BOTTOM: u8 = 32;
/// The `LAYERID` of the top and bottom solder masks, and their layer bytes.
const MASKS: [(&str, u32, u8); 2] = [("TOP", 0x0103_000a, 37), ("BOTTOM", 0x0103_000b, 38)];

/// The `LAYERID` that the V9 stack gives the copper layer of this byte.
fn layer_id(number: u8) -> u32 {
    let low = u32::from(number);
    if number == BOTTOM {
        0x0100_ffff
    } else if INTERNAL_PLANES.contains(&number) {
        0x0101_0000 | low.saturating_sub(u32::from(BOTTOM) + 6)
    } else {
        0x0100_0000 | low
    }
}

/// The copper layers of the chain from the top, or `None` when it does not lead from the top
/// layer to the bottom layer through copper layers, each once and with a thickness.
fn chain(fields: &BTreeMap<String, String>) -> Option<Vec<u8>> {
    let mut chain: Vec<u8> = Vec::new();
    let mut number = TOP;
    loop {
        if !is_copper(number)
            || chain.contains(&number)
            || !fields.contains_key(&format!("LAYER{number}COPTHICK"))
        {
            return None;
        }
        chain.push(number);
        let next = fields.get(&format!("LAYER{number}NEXT"))?;
        number = next.trim().parse().ok()?;
        if number == 0 {
            return (chain.last() == Some(&BOTTOM)).then_some(chain);
        }
    }
}

/// Adds the V9 keys of the chain to a record that has no V9 stack. A record with one, and a
/// record without a whole chain, stays as it is.
pub(crate) fn add_v9_keys(fields: &mut BTreeMap<String, String>) {
    if fields.contains_key("V9_STACK_LAYER0_NAME") {
        return;
    }
    let Some(chain) = chain(fields) else {
        return;
    };
    // Each sheet is its keys without the `V9_STACK_LAYERn_` prefix, from the top.
    let mut sheets: Vec<Vec<(&str, String)>> = Vec::new();
    let text = |key: String| fields.get(&key).map(|v| v.trim().to_string());
    let mask = |(side, id, byte): (&str, u32, u8)| {
        let height = text(format!("{side}HEIGHT"))?;
        let name = text(format!("LAYER{byte}NAME")).unwrap_or_default();
        let mut sheet = vec![
            ("NAME", name),
            ("LAYERID", id.to_string()),
            ("DIELHEIGHT", height),
        ];
        for (part, key) in [
            ("DIELTYPE", "TYPE"),
            ("DIELCONST", "CONST"),
            ("DIELMATERIAL", "MATERIAL"),
        ] {
            sheet.extend(text(format!("{side}{key}")).map(|v| (part, v)));
        }
        Some(sheet)
    };
    let [top, bottom] = MASKS;
    sheets.extend(mask(top));
    let mut dielectrics = 0usize;
    for &number in &chain {
        let name = text(format!("LAYER{number}NAME")).unwrap_or_default();
        let mut sheet = vec![("NAME", name), ("LAYERID", layer_id(number).to_string())];
        sheet.extend(text(format!("LAYER{number}COPTHICK")).map(|v| ("COPTHICK", v)));
        if INTERNAL_PLANES.contains(&number) {
            let plane = number.saturating_sub(BOTTOM + 6);
            let pull_back = text(format!("PLANE{plane}PULLBACK"));
            sheet.extend(pull_back.map(|v| ("PULLBACKDISTANCE", v)));
        }
        sheets.push(sheet);
        if number == BOTTOM {
            continue;
        }
        if let Some(height) = text(format!("LAYER{number}DIELHEIGHT")) {
            dielectrics = dielectrics.saturating_add(1);
            let mut sheet = vec![
                ("NAME", format!("Dielectric {dielectrics}")),
                ("DIELHEIGHT", height),
            ];
            for part in ["DIELTYPE", "DIELCONST", "DIELMATERIAL"] {
                sheet.extend(text(format!("LAYER{number}{part}")).map(|v| (part, v)));
            }
            sheets.push(sheet);
        }
    }
    sheets.extend(mask(bottom));
    for (n, sheet) in sheets.into_iter().enumerate() {
        for (part, value) in sheet {
            fields.insert(format!("V9_STACK_LAYER{n}_{part}"), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use super::*;
    use crate::board::{board_record, stack_thickness, Properties};
    use crate::copper::CopperLayers;

    fn record(board: &[u8]) -> Properties {
        let mut file = cfb::CompoundFile::open(Cursor::new(board)).unwrap();
        let mut data = Vec::new();
        file.open_stream("/Board6/Data")
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        board_record(&data).unwrap()
    }

    /// The record read again from its text without any V9 key.
    fn without_v9(record: &Properties) -> Properties {
        let text: String = record
            .fields()
            .iter()
            .filter(|(key, _)| !key.starts_with("V9_"))
            .map(|(key, value)| format!("|{key}={value}"))
            .collect();
        let mut data = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        data.extend(text.chars().map(|c| u8::try_from(c).unwrap()));
        board_record(&data).unwrap()
    }

    fn places(layers: &CopperLayers) -> Vec<(u8, String, f64, f64)> {
        (0..=74u8)
            .filter_map(|n| {
                let at = layers.stack_index(n)?;
                let position = layers.layers.get(at)?.position?;
                Some((n, layers.name(n), position.depth, position.thickness))
            })
            .collect()
    }

    #[test]
    fn the_chain_of_a_four_layer_board_says_what_its_v9_stack_says() {
        let v9 = record(include_bytes!("../tests/boards/four-layer-planes.PcbDoc"));
        let old = without_v9(&v9);
        // README.txt: Top Layer, Layer 1, Layer 2, and Bottom Layer.
        let (_, thickness) = stack_thickness(&v9, None).unwrap();
        let (_, from_chain) = stack_thickness(&old, None).unwrap();
        assert!((thickness - from_chain).abs() <= 0.001);
        let (a, b) = (
            places(&CopperLayers::new(&v9)),
            places(&CopperLayers::new(&old)),
        );
        assert_eq!(a.len(), 4);
        assert_eq!(a, b);
    }

    #[test]
    fn a_chain_that_does_not_reach_the_bottom_adds_nothing() {
        for text in [
            "|LAYER1COPTHICK=1.4mil|LAYER1NEXT=0",
            "|LAYER1COPTHICK=1.4mil|LAYER1NEXT=1",
            "|LAYER1COPTHICK=1.4mil|LAYER1NEXT=200",
            "|LAYER1NEXT=32|LAYER32COPTHICK=1.4mil|LAYER32NEXT=0",
        ] {
            let mut fields = Properties::parse(text.as_bytes()).into_fields();
            let before = fields.clone();
            add_v9_keys(&mut fields);
            assert_eq!(fields, before, "{text}");
        }
    }
}
