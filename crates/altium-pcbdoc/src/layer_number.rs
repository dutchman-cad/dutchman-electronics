//! The number of a layer: the byte that every object keeps, and the `LAYERID` of its record in the
//! layer stack. A name is only what a person reads: a designer may rename a layer, and two layers
//! may have one name.
//!
//! Worked out from our own CC0 boards in `tests/boards/` (see LEGAL.md). `/Board6/Data` names the
//! layer of byte n in `LAYERnNAME`, and gives a `LAYERID` and a name in each `V9_STACK_LAYERn_…`
//! and `V9_CACHE_LAYERn_…` record. On each of those boards the names in the two lists pair the
//! numbers like this, with no exception:
//!
//! | `LAYERID` | Layer byte | Layer |
//! |---|---|---|
//! | `0x01000001` to `0x0100001f` | 1 to 31 | Top Layer and Mid-Layer 1 to 30 |
//! | `0x0100ffff` | 32 | Bottom Layer |
//! | `0x01010001` to `0x01010010` | 39 to 54 | Internal Plane 1 to 16 |
//! | `0x01030006` and `0x01030007` | 33 and 34 | Top and Bottom Overlay |
//! | `0x01030008` and `0x01030009` | 35 and 36 | Top and Bottom Paste |
//! | `0x0103000a` and `0x0103000b` | 37 and 38 | Top and Bottom Solder |
//!
//! `four-layer` has the inner copper `0x01000002` and `0x01000003` in its stack, with a track on
//! byte 2 and one on byte 3. `four-layer-planes` has `0x01010001` and `0x01010002`, with regions
//! on `PLANE1` and `PLANE2`. A dielectric has `0x0104` in its upper half and no layer byte.

use board_model::Side;

use crate::board::Properties;

/// The layer byte of the bottom copper layer.
const BOTTOM: u8 = 32;
/// The layer byte before Internal Plane 1.
const BEFORE_PLANES: u8 = 38;
/// The layer bytes of Altium's internal planes (Internal Plane 1 to 16).
pub(crate) const INTERNAL_PLANES: std::ops::RangeInclusive<u8> = 39..=54;
/// The layer byte of the Keep-Out layer (`keepouts`).
pub(crate) const KEEPOUT_NUMBER: u8 = 56;
/// The layer byte of Multi-Layer, which stands for all copper layers at once.
pub(crate) const MULTI_LAYER: u8 = 74;

/// The layer byte of record `n` of the layer stack, from its `LAYERID`. `None` for a dielectric,
/// and for a number that is missing or not in the table above.
pub(crate) fn of_stack_record(board: &Properties, n: usize) -> Option<u8> {
    let id: u32 = board
        .get(&format!("V9_STACK_LAYER{n}_LAYERID"))?
        .trim()
        .parse()
        .ok()?;
    let low = id & 0xffff;
    let byte = |from: u32| u8::try_from(low.checked_add(from)?).ok();
    match (id >> 16, low) {
        (0x0100, 0xffff) => Some(BOTTOM),
        (0x0100, 1..=31) => byte(0),
        (0x0101, 1..=16) => byte(u32::from(BEFORE_PLANES)),
        (0x0103, 6..=11) => byte(27),
        _ => None,
    }
}

/// Whether the byte is that of a copper layer or an internal plane.
pub(crate) fn is_copper(number: u8) -> bool {
    (1..=BOTTOM).contains(&number) || INTERNAL_PLANES.contains(&number)
}

/// What Altium calls a copper layer or an internal plane before anyone renames it, in words.
pub(crate) fn copper_words(number: u8) -> Option<String> {
    match number {
        1 => Some("top layer".into()),
        BOTTOM => Some("bottom layer".into()),
        n if INTERNAL_PLANES.contains(&n) => Some(format!(
            "internal plane {}",
            n.saturating_sub(BEFORE_PLANES)
        )),
        n if is_copper(n) => Some(format!("mid-layer {}", n.saturating_sub(1))),
        _ => None,
    }
}

/// The layer byte of `PLANEn` in a record of `/Polygons6/Data`.
pub(crate) fn of_plane(name: &str) -> Option<u8> {
    crate::layer_name::normalized(name)
        .strip_prefix("PLANE")?
        .parse::<u8>()
        .ok()?
        .checked_add(BEFORE_PLANES)
        .filter(|byte| INTERNAL_PLANES.contains(byte))
}

/// The layer byte of `MECHANICALn` in a text property, for Mechanical 1 to 16.
pub(crate) fn of_mechanical(name: &str) -> Option<u8> {
    crate::layer_name::normalized(name)
        .strip_prefix("MECHANICAL")?
        .parse::<u8>()
        .ok()?
        .checked_add(56)
        .filter(|&byte| is_mechanical(byte))
}

/// The side of a silkscreen layer.
pub(crate) fn overlay_side(number: u8) -> Option<Side> {
    match number {
        33 => Some(Side::Top),
        34 => Some(Side::Bottom),
        _ => None,
    }
}

/// Whether the number is that of a mechanical layer, Mechanical 1 to 16.
pub(crate) fn is_mechanical(number: u8) -> bool {
    (57..=72).contains(&number)
}

/// Whether the number is that of Drill Guide (55) or Drill Drawing (73). Every board in
/// `tests/boards/` names the two so in `LAYER55NAME` and `LAYER73NAME`.
pub(crate) fn is_drill_drawing(number: u8) -> bool {
    matches!(number, 55 | 73)
}

/// The side of a paste layer.
pub(crate) fn paste_side(number: u8) -> Option<Side> {
    match number {
        35 => Some(Side::Top),
        36 => Some(Side::Bottom),
        _ => None,
    }
}

/// The side of a solder mask layer.
pub(crate) fn solder_mask_side(number: u8) -> Option<Side> {
    match number {
        37 => Some(Side::Top),
        38 => Some(Side::Bottom),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn byte(id: &str) -> Option<u8> {
        let text = format!("|V9_STACK_LAYER0_LAYERID={id}");
        of_stack_record(&Properties::parse(text.as_bytes()), 0)
    }

    #[test]
    fn a_stack_number_gives_the_layer_byte() {
        for (id, wanted) in [
            ("16777217", Some(1)),
            ("16777218", Some(2)),
            ("16777247", Some(31)),
            ("16842751", Some(32)),
            ("16842753", Some(39)),
            ("16842768", Some(54)),
            ("16973830", Some(33)),
            ("16973835", Some(38)),
            // A dielectric, one past each range, and what is no number.
            ("17039361", None),
            ("16777248", None),
            ("16842769", None),
            ("16777216", None),
            ("16973829", None),
            ("16973836", None),
            ("4294967296", None),
            ("-1", None),
            ("", None),
        ] {
            assert_eq!(byte(id), wanted, "{id}");
        }
        assert_eq!(of_stack_record(&Properties::default(), 0), None);
    }

    #[test]
    fn a_plane_of_a_polygon_gives_the_layer_byte() {
        assert_eq!(of_plane("PLANE1"), Some(39));
        assert_eq!(of_plane("PLANE16"), Some(54));
        for name in ["PLANE0", "PLANE17", "PLANE255", "PLANE", "TOP"] {
            assert_eq!(of_plane(name), None, "{name}");
        }
    }

    #[test]
    fn the_two_drill_layers_are_no_mechanical_layers() {
        let found: Vec<u8> = (0..=u8::MAX).filter(|&n| is_drill_drawing(n)).collect();
        assert_eq!(found, [55, 73]);
        assert!(!found.iter().any(|&n| is_mechanical(n)));
    }

    #[test]
    fn copper_that_is_not_in_the_stack_is_called_by_its_number() {
        let words = |n| copper_words(n).unwrap_or_default();
        assert_eq!(words(1), "top layer");
        assert_eq!(words(3), "mid-layer 2");
        assert_eq!(words(32), "bottom layer");
        assert_eq!(words(40), "internal plane 2");
        assert_eq!(copper_words(33), None);
        assert_eq!(copper_words(0), None);
    }
}
