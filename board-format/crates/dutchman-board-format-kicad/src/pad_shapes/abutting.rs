//! Pads of one part and net that touch in the document and miss each other in KiCad.
//!
//! KiCad joins two pads whose edges meet, and not two that lie a nanometer apart. A document can
//! hold pads that close where half a size does not fall on KiCad's grid. We then write the smaller
//! pad a few nanometers larger. The measurements are in `docs/neutral-format/kicad-writer.md`.
use super::{add, quarters, turned};
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::{Board, Component, LayerKind, LayerShape, NetRef, Pad, Point, Shape};
use std::collections::BTreeMap;

/// Pads farther apart than this do not touch, millimeters.
const TOUCH: f64 = 0.001;
/// A gap or a shared length below this is the noise of our sums.
const NOISE: f64 = 1e-9;
/// How far a grown pad reaches into its neighbor: a few steps of KiCad's grid.
const OVERLAP: f64 = 0.000004;

/// A rectangular pad with its sides along the axes of the footprint.
struct Rectangle<'a> {
    pad: &'a str,
    center: Point,
    /// Half the width and half the height.
    half: Point,
}

impl Rectangle<'_> {
    fn left(&self) -> f64 {
        self.center.x - self.half.x
    }

    fn area(&self) -> f64 {
        self.half.x * self.half.y
    }
}

/// The rectangles of one footprint, by net ID and copper layer ID.
type Groups<'a> = BTreeMap<(&'a str, &'a str), Vec<Rectangle<'a>>>;

/// How much wider and higher to write each pad of a placed footprint, by pad ID.
pub(super) fn growth<'a>(
    board: &'a Board,
    component: &'a Component,
    pads: &'a BTreeMap<String, Pad>,
    meter: &mut WorkMeter,
) -> Result<BTreeMap<&'a str, f64>, BudgetExceeded> {
    let mut groups = Groups::new();
    for (id, pad) in pads {
        let Some(NetRef::Net { id: net }) = component.pad_nets.get(id) else {
            continue;
        };
        if !pad.drills.is_empty() {
            continue;
        }
        for (layer, shape) in &pad.padstack.layers {
            meter.spend(1)?;
            let LayerShape::Shape {
                shape: Shape::Rectangle { width, height },
                offset,
                rotation,
            } = shape
            else {
                continue;
            };
            let copper = board.layers.get(layer);
            if !copper.is_some_and(|l| l.kind == LayerKind::Copper) {
                continue;
            }
            let Some(turns) = quarters(pad.rotation + rotation) else {
                continue;
            };
            let (x, y) = if matches!(turns, 1 | 3) {
                (*height, *width)
            } else {
                (*width, *height)
            };
            let group = groups.entry((net.as_str(), layer.as_str())).or_default();
            group.push(Rectangle {
                pad: id,
                center: add(pad.position, turned(*offset, pad.rotation)),
                half: Point::new(x / 2.0, y / 2.0),
            });
        }
    }
    let mut grown = BTreeMap::<&str, f64>::new();
    for group in groups.values_mut() {
        group.sort_by(|a, b| a.left().total_cmp(&b.left()));
        for (i, one) in group.iter().enumerate() {
            for two in group.iter().skip(i.saturating_add(1)) {
                if two.left() > one.center.x + one.half.x + TOUCH {
                    break;
                }
                meter.spend(1)?;
                let x = (one.center.x - two.center.x).abs() - (one.half.x + two.half.x);
                let y = (one.center.y - two.center.y).abs() - (one.half.y + two.half.y);
                let gap = x.max(y);
                // A gap along one axis, and a length that the two sides share along the other.
                if gap > NOISE && gap <= TOUCH && x.min(y) < -NOISE {
                    let small = if one.area() <= two.area() { one } else { two };
                    let more = grown.entry(small.pad).or_default();
                    // Each side of the pad moves by half of what we add.
                    *more = more.max(2.0 * (gap + OVERLAP));
                }
            }
        }
    }
    Ok(grown)
}
