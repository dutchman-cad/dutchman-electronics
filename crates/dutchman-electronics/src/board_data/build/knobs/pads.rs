//! The pads of a listed part: their nets and centers, and the pads of a DIP switch that face
//! each other.

use std::collections::BTreeMap;

use board_model::circuit::MAX_FACT_BYTES;
use board_model::{Board, CopperItem, Point};

use super::super::{Notes, MAX_PADS};

/// How far a pad may lie from its exact place in a row, in mm.
const TOLERANCE: f64 = 0.01;

/// The pads of one number.
pub(in crate::board_data::build) struct Pin<'a> {
    /// `None` when they lie at several places.
    at: Option<Point>,
    /// `None` on no net, and when they are on several.
    pub net: Option<&'a str>,
}

#[derive(Default)]
pub(in crate::board_data::build) struct Pads<'a> {
    pub pins: BTreeMap<&'a str, Pin<'a>>,
    bounds: Option<(Point, Point)>,
    /// Some pads are left out, so what the others are not does not prove anything.
    pub incomplete: bool,
}

impl<'a> Pads<'a> {
    fn add(
        &mut self,
        number: &'a str,
        at: Point,
        net: Option<&'a str>,
    ) -> Result<(), &'static str> {
        let (low, high) = self.bounds.get_or_insert((at, at));
        (low.x, low.y) = (low.x.min(at.x), low.y.min(at.y));
        (high.x, high.y) = (high.x.max(at.x), high.y.max(at.y));
        if let Some(pin) = self.pins.get_mut(number) {
            pin.at = pin.at.filter(|known| *known == at);
            if pin.net != net {
                pin.net = None;
                return Err("pads of one number are on different nets");
            }
        } else if self.pins.len() >= MAX_PADS || number.len() > MAX_FACT_BYTES {
            self.incomplete = true;
            return Err("control pins beyond the size or count limit are left out");
        } else {
            self.pins.insert(number, Pin { at: Some(at), net });
        }
        Ok(())
    }

    /// The middle between the outermost pads, as for a connector.
    pub(in crate::board_data::build) fn center(&self) -> Option<Point> {
        let (low, high) = self.bounds?;
        Some(Point {
            x: low.x.midpoint(high.x),
            y: low.y.midpoint(high.y),
        })
    }

    /// The pads of each way of a DIP switch, when their numbers and places prove them: 1 to n
    /// along one row, and n + 1 to 2n back along the other.
    pub(in crate::board_data::build) fn ways(
        &self,
        is_contact: &dyn Fn(&str) -> bool,
    ) -> Option<Vec<[&'a str; 2]>> {
        let mut by_number = BTreeMap::new();
        for (name, pin) in self.pins.iter().filter(|(name, _)| is_contact(name)) {
            let number: usize = name.parse().ok()?;
            // "01" and "+1" are other names.
            if number.to_string() != *name {
                return None;
            }
            by_number.insert(number, (*name, pin.at?));
        }
        let last = by_number.len();
        if last < 2 || !last.is_multiple_of(2) {
            return None;
        }
        let mut ways = Vec::new();
        let mut before: Option<(Point, Point)> = None;
        let mut turn = 0.0;
        for way in 1..=last / 2 {
            let (name, at) = by_number.get(&way)?;
            let facing = last.checked_add(1)?.checked_sub(way)?;
            let (other, opposite) = by_number.get(&facing)?;
            let across = Point {
                x: opposite.x - at.x,
                y: opposite.y - at.y,
            };
            let width = across.x.hypot(across.y);
            if width.is_nan() || width <= TOLERANCE {
                return None;
            }
            if let Some((last_at, last_across)) = before {
                let step = Point {
                    x: at.x - last_at.x,
                    y: at.y - last_at.y,
                };
                let along = (step.x * across.x + step.y * across.y) / width;
                let sideways = (across.x * step.y - across.y * step.x) / width;
                let same = (across.x - last_across.x).abs() <= TOLERANCE
                    && (across.y - last_across.y).abs() <= TOLERANCE;
                // The row runs at a right angle to the pairs and never turns back.
                if !same || along.abs() > TOLERANCE || sideways.abs() <= TOLERANCE {
                    return None;
                }
                if turn != 0.0 && turn != sideways.signum() {
                    return None;
                }
                turn = sideways.signum();
            }
            before = Some((*at, across));
            ways.push([*name, *other]);
        }
        Some(ways)
    }
}

/// Fills in the pads of the parts in `parts`, by reference.
pub(in crate::board_data::build) fn collect<'a>(
    board: &'a Board,
    parts: &mut BTreeMap<&str, Pads<'a>>,
    notes: &mut Notes,
) {
    for item in &board.copper {
        let (CopperItem::Pad {
            owner,
            number,
            net,
            at,
            ..
        }
        | CopperItem::PolygonPad {
            owner,
            number,
            net,
            at,
            ..
        }) = item
        else {
            continue;
        };
        let Some(reference) = owner.as_deref() else {
            continue;
        };
        let Some(pads) = parts.get_mut(reference) else {
            continue;
        };
        let mut net = net.as_deref().filter(|n| !n.is_empty());
        let Some(number) = number.as_deref().filter(|n| !n.trim().is_empty()) else {
            // A pad on a net does something, and we cannot say what.
            pads.incomplete |= net.is_some();
            notes.add("unnumbered control pads are left out", reference);
            continue;
        };
        if net.is_some_and(|n| n.len() > MAX_FACT_BYTES) {
            notes.add("long control net names are left out", reference);
            net = None;
        }
        if let Err(why) = pads.add(number, *at, net) {
            notes.add(why, reference);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(pads: &[(&'static str, f64, f64)]) -> Option<Vec<[&'static str; 2]>> {
        let mut out = Pads::default();
        for (number, x, y) in pads {
            out.add(number, Point { x: *x, y: *y }, None).unwrap();
        }
        out.ways(&|_| true)
    }

    #[test]
    fn numbers_that_come_back_along_the_other_row_prove_the_ways() {
        let around = [
            ("1", 0.0, 0.0),
            ("2", 0.0, -2.0),
            ("3", 7.0, -2.0),
            ("4", 7.0, 0.0),
        ];
        assert_eq!(rows(&around), Some(vec![["1", "4"], ["2", "3"]]));
        // Any turn gives the same pairs.
        let (s, c) = 0.5_f64.sin_cos();
        let turned = around.map(|(n, x, y)| (n, c * x - s * y, s * x + c * y));
        assert_eq!(rows(&turned), rows(&around));
        // Rows numbered in the same direction, odd and even rows, and a missing number.
        for other in [
            [
                ("1", 0.0, 0.0),
                ("2", 0.0, -2.0),
                ("3", 7.0, 0.0),
                ("4", 7.0, -2.0),
            ],
            [
                ("1", 0.0, 0.0),
                ("2", 7.0, 0.0),
                ("3", 0.0, -2.0),
                ("4", 7.0, -2.0),
            ],
            [
                ("1", 0.0, 0.0),
                ("2", 0.0, -2.0),
                ("3", 7.0, -2.0),
                ("5", 7.0, 0.0),
            ],
            [
                ("1", 0.0, 0.0),
                ("02", 0.0, -2.0),
                ("3", 7.0, -2.0),
                ("4", 7.0, 0.0),
            ],
        ] {
            assert_eq!(rows(&other), None, "{other:?}");
        }
        assert_eq!(rows(&around[..3]), None);
    }

    #[test]
    fn a_row_that_turns_back_proves_nothing() {
        let pads = [
            ("1", 0.0, 0.0),
            ("2", 0.0, -4.0),
            ("3", 0.0, -2.0),
            ("4", 7.0, -2.0),
            ("5", 7.0, -4.0),
            ("6", 7.0, 0.0),
        ];
        assert_eq!(rows(&pads), None);
    }

    #[test]
    fn more_pins_than_the_limit_are_left_out() {
        let names: Vec<String> = (0..=MAX_PADS).map(|i| i.to_string()).collect();
        let mut pads = Pads::default();
        let at = Point { x: 0.0, y: 0.0 };
        let refused = names
            .iter()
            .filter(|n| pads.add(n, at, None).is_err())
            .count();
        assert_eq!((pads.pins.len(), refused), (MAX_PADS, 1));
        assert!(pads.incomplete);
        let long = "x".repeat(MAX_FACT_BYTES + 1);
        assert!(Pads::default().add(&long, at, None).is_err());
    }
}
