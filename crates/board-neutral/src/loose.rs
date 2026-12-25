//! The names of the stand-in parts that hold the pads of no part. A name must not be that of a
//! real part, or one of the two would be lost with its pads. It must also stay the same when the
//! source lists its objects in another order, so it follows from what the pads are, and not from
//! where the source lists them.
use board_model as b;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

/// What the name of every such stand-in part starts with.
const NAME: &str = "loose-pad-";

/// What the pads are ordered by. Pads that are equal in all of it are the same pad twice.
struct Key<'a> {
    at: b::Point,
    net: Option<&'a str>,
    number: Option<&'a str>,
    /// The layer's name: its place in the table is an order of the source too.
    layer: &'a str,
    shape: u64,
}

impl Key<'_> {
    fn order(&self, other: &Key) -> Ordering {
        (self.at.x.total_cmp(&other.at.x))
            .then(self.at.y.total_cmp(&other.at.y))
            .then_with(|| self.net.cmp(&other.net))
            .then_with(|| self.number.cmp(&other.number))
            .then_with(|| self.layer.cmp(other.layer))
            .then_with(|| self.shape.cmp(&other.shape))
    }
}

/// A 64-bit FNV-1a sum of what is written to it, so that a shape of any size gives one number.
struct Sum(u64);

impl fmt::Write for Sum {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        Ok(())
    }
}

fn layer_name(board: &b::Board, layer: usize) -> &str {
    board.layers.get(layer).map_or("", |l| l.name.as_str())
}

/// One number for all the rest of a pad: its shapes, its hole, and its mask settings.
fn shape(board: &b::Board, item: &b::CopperItem) -> u64 {
    let mut sum = Sum(0xcbf2_9ce4_8422_2325);
    // Writing into a sum never fails.
    let (written, inner) = match item {
        b::CopperItem::Pad {
            inner,
            shape,
            size_x,
            size_y,
            bottom,
            rotation_deg,
            hole,
            plated,
            tented,
            mask_expansion,
            ..
        } => {
            let sizes = (shape, size_x, size_y, bottom, rotation_deg);
            let settings = (hole, plated, tented, mask_expansion);
            (write!(sum, "{sizes:?}{settings:?}"), inner)
        }
        b::CopperItem::PolygonPad {
            inner,
            shapes,
            bottom,
            hole,
            plated,
            tented,
            mask_expansion,
            ..
        } => {
            let settings = (hole, plated, tented, mask_expansion);
            (write!(sum, "{shapes:?}{bottom:?}{settings:?}"), inner)
        }
        _ => return 0,
    };
    let mut inner: Vec<(&str, &Vec<b::Contour>)> = (inner.iter())
        .map(|(layer, contours)| (layer_name(board, *layer), contours))
        .collect();
    inner.sort_by_key(|(name, _)| *name);
    let written = written.and_then(|()| write!(sum, "{inner:?}"));
    written.map_or(0, |()| sum.0)
}

/// The name of the stand-in part of each pad that belongs to no part, by the place of the pad in
/// [`b::Board::copper`]. `parts` holds the designators of the board's parts, and `later` the
/// drawings that are one more layer of an earlier pad.
pub(crate) fn names(
    board: &b::Board,
    parts: &BTreeMap<&str, usize>,
    later: &BTreeMap<usize, usize>,
) -> BTreeMap<usize, String> {
    // Of the drawings of one pad, the first by the order of the keys stands for it.
    let mut pads: BTreeMap<usize, Key> = BTreeMap::new();
    for (i, item) in board.copper.iter().enumerate() {
        let (b::CopperItem::Pad {
            layer,
            at,
            net,
            number,
            owner,
            ..
        }
        | b::CopperItem::PolygonPad {
            layer,
            at,
            net,
            number,
            owner,
            ..
        }) = item
        else {
            continue;
        };
        let owned = (owner.as_deref()).is_some_and(|name| parts.contains_key(name));
        if owned || *layer >= board.layers.len() {
            continue;
        }
        let key = Key {
            at: *at,
            net: net.as_deref(),
            number: number.as_deref(),
            layer: layer_name(board, *layer),
            shape: shape(board, item),
        };
        let pad = later.get(&i).copied().unwrap_or(i);
        let least = pads.get(&pad);
        if least.is_none_or(|least| key.order(least) == Ordering::Less) {
            pads.insert(pad, key);
        }
    }
    let mut pads: Vec<(usize, Key)> = pads.into_iter().collect();
    pads.sort_by(|(_, a), (_, b)| a.order(b));
    let mut number: usize = 0;
    let mut names = BTreeMap::new();
    for (i, _) in pads {
        // Each round passes the name of one real part, so there are no more rounds than parts.
        let name = loop {
            number = number.saturating_add(1);
            let name = format!("{NAME}{number}");
            if !parts.contains_key(name.as_str()) || number == usize::MAX {
                break name;
            }
        };
        names.insert(i, name);
    }
    names
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn pad(layer: usize, x: f64, size: f64, owner: Option<&str>) -> b::CopperItem {
        b::CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer,
            at: b::Point { x, y: 0.0 },
            shape: b::PadShape::Round,
            size_x: size,
            size_y: size,
            bottom: None,
            rotation_deg: 0.0,
            hole: None,
            plated: false,
            owner: owner.map(String::from),
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    fn board(copper: Vec<b::CopperItem>) -> b::Board {
        let layer = |name: &str| b::Layer {
            name: name.into(),
            kind: b::LayerKind::Copper,
            side: None,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        };
        b::Board {
            layers: vec![layer("top"), layer("bottom")],
            copper,
            ..b::Board::default()
        }
    }

    /// The name of the pad of each size.
    fn by_size(board: &b::Board, parts: &[&str]) -> Vec<(String, String)> {
        let parts = parts.iter().map(|name| (*name, 0)).collect();
        let mut found: Vec<(String, String)> = names(board, &parts, &BTreeMap::new())
            .into_iter()
            .filter_map(|(i, name)| match board.copper.get(i)? {
                b::CopperItem::Pad { size_x, .. } => Some((size_x.to_string(), name)),
                _ => None,
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn a_name_does_not_depend_on_the_order_of_the_source() {
        let mut copper = vec![
            pad(0, 3.0, 1.0, None),
            pad(0, 1.0, 2.0, None),
            // Two pads at one place differ by their size alone.
            pad(0, 1.0, 3.0, None),
            pad(1, 1.0, 4.0, Some("R1")),
        ];
        let first = by_size(&board(copper.clone()), &["R1"]);
        copper.reverse();
        copper.insert(0, pad(9, 0.0, 5.0, None));
        let second = by_size(&board(copper), &["R1"]);
        assert_eq!(first, second);
        assert_eq!(first.len(), 3);
        // The pad farthest to the right is the last one.
        assert_eq!(first.first().unwrap().1, "loose-pad-3");
    }

    #[test]
    fn a_name_is_never_that_of_a_real_part() {
        let copper = vec![pad(0, 1.0, 1.0, None), pad(0, 2.0, 2.0, None)];
        let found = by_size(&board(copper), &["loose-pad-1", "loose-pad-3"]);
        let names: Vec<&str> = found.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, ["loose-pad-2", "loose-pad-4"]);
    }

    /// Two drawings of one drilled pad take one name together.
    #[test]
    fn drawings_of_one_pad_share_a_name() {
        let copper = vec![
            pad(0, 1.0, 1.0, None),
            pad(1, 1.0, 1.0, None),
            pad(0, 2.0, 2.0, None),
        ];
        let later = BTreeMap::from([(1, 0)]);
        let found = names(&board(copper), &BTreeMap::new(), &later);
        let found: Vec<(usize, &str)> = found.iter().map(|(i, name)| (*i, name.as_str())).collect();
        assert_eq!(found, [(0, "loose-pad-1"), (2, "loose-pad-2")]);
    }
}
