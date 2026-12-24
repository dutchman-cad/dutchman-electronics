//! Where the pins of a placed symbol are on the sheet, and which pins it has.

use std::collections::BTreeMap;

use crate::model::{LibPin, LibSymbol, Mirror, Point, Symbol};

/// How many symbols may extend one another in a row.
const MAX_EXTENDS: usize = 32;
/// The most pins one stacked pin number may stand for.
const MAX_STACKED: usize = 1000;

/// The place on the sheet of a point of the library symbol.
///
/// Measured with KiCad 10.0.9: one symbol with three pins in all twelve turns and mirrors, each
/// pin found by the label at its place. A library's Y is up and a sheet's is down, a turn is
/// counter-clockwise, and a mirror works on the turned symbol. The test `turns_and_mirrors`
/// checks that schematic against KiCad's netlist.
pub fn on_sheet(symbol: &Symbol, at: Point) -> Point {
    let (x, y) = (at.x, at.y.saturating_neg());
    let (x, y) = match symbol.quarters {
        1 => (y, x.saturating_neg()),
        2 => (x.saturating_neg(), y.saturating_neg()),
        3 => (y.saturating_neg(), x),
        _ => (x, y),
    };
    let (x, y) = match symbol.mirror {
        Mirror::None => (x, y),
        Mirror::X => (x, y.saturating_neg()),
        Mirror::Y => (x.saturating_neg(), y),
    };
    symbol.at.moved(Point { x, y })
}

/// The symbol whose units and pins a library symbol has: itself, or the one it extends.
///
/// Syntax page, "Symbols": "The optional extends token attribute defines the LIBRARY_ID of
/// another symbol inside the current library from which to derive a new symbol. Extended symbols
/// currently can only have different SYMBOL_PROPERTIES than their parent symbol."
pub fn drawn_symbol<'a>(
    library: &'a BTreeMap<String, LibSymbol>,
    symbol: &'a LibSymbol,
) -> Option<&'a LibSymbol> {
    let mut current = symbol;
    for _ in 0..MAX_EXTENDS {
        let Some(parent) = &current.extends else {
            return Some(current);
        };
        // The parent's name comes without the library in a library file; look for both forms.
        let nickname = current
            .id
            .split_once(':')
            .map_or("", |(nickname, _)| nickname);
        current = library
            .get(parent)
            .or_else(|| library.get(&format!("{nickname}:{parent}")))?;
    }
    None
}

/// The pins of one unit in one body style. A pin of unit 0 or style 0 belongs to all of them.
pub fn unit_pins(symbol: &LibSymbol, unit: u32, style: u32) -> impl Iterator<Item = &LibPin> {
    symbol
        .pins
        .iter()
        .filter(move |p| (p.unit == 0 || p.unit == unit) && (p.style == 0 || p.style == style))
}

/// The pin numbers a number stands for: KiCad 10.0.9 lists pins 3, 4, and 5 for `[3-5]`, and 7
/// and 9 for `[7,9]`. Anything else is one number.
pub fn stacked_numbers(number: &str) -> Vec<String> {
    let expanded = number
        .strip_prefix('[')
        .and_then(|n| n.strip_suffix(']'))
        .and_then(|list| {
            let mut numbers = Vec::new();
            for part in list.split(',') {
                let part = part.trim();
                let (first, last) = part.split_once('-').unwrap_or((part, part));
                let first: u32 = first.trim().parse().ok()?;
                let last: u32 = last.trim().parse().ok()?;
                for n in first..=last {
                    if numbers.len() >= MAX_STACKED {
                        return None;
                    }
                    numbers.push(n.to_string());
                }
            }
            (!numbers.is_empty()).then_some(numbers)
        });
    expanded.unwrap_or_else(|| vec![number.to_string()])
}

/// The letters of a unit: A for 1, Z for 26, AA for 27.
pub fn unit_letters(unit: u32) -> String {
    let mut letters = Vec::new();
    let mut left = unit;
    while left > 0 {
        left = left.saturating_sub(1);
        letters.push(char::from(b'A'.saturating_add((left % 26) as u8)));
        left /= 26;
    }
    letters.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(quarters: u8, mirror: Mirror) -> Point {
        let symbol = Symbol {
            quarters,
            mirror,
            ..Symbol::default()
        };
        // 3 to the right and 2 up in the library.
        on_sheet(&symbol, Point { x: 3, y: 2 })
    }

    #[test]
    fn a_point_lands_where_kicad_puts_it() {
        let expected = [
            (Mirror::None, [(3, -2), (-2, -3), (-3, 2), (2, 3)]),
            (Mirror::X, [(3, 2), (-2, 3), (-3, -2), (2, -3)]),
            (Mirror::Y, [(-3, -2), (2, -3), (3, 2), (-2, 3)]),
        ];
        for (mirror, places) in expected {
            for (quarters, (x, y)) in (0u8..).zip(places) {
                assert_eq!(
                    placed(quarters, mirror),
                    Point { x, y },
                    "{mirror:?} {quarters}"
                );
            }
        }
    }

    #[test]
    fn stacked_numbers_are_listed() {
        assert_eq!(stacked_numbers("[3-5]"), ["3", "4", "5"]);
        assert_eq!(stacked_numbers("[7,9]"), ["7", "9"]);
        assert_eq!(stacked_numbers("A1"), ["A1"]);
        assert_eq!(stacked_numbers("[A1-A3]"), ["[A1-A3]"]);
        assert_eq!(stacked_numbers("[5-3]"), ["[5-3]"]);
        assert_eq!(stacked_numbers("[0-4000000000]"), ["[0-4000000000]"]);
    }

    #[test]
    fn units_have_letters() {
        assert_eq!(unit_letters(1), "A");
        assert_eq!(unit_letters(26), "Z");
        assert_eq!(unit_letters(27), "AA");
        assert_eq!(unit_letters(0), "");
    }
}
