//! What a board keeps by the place of an object in one of its lists, and how it follows when the
//! list changes: locks, groups, the objects of a part, dimensions, and the saved fill of pours.
use crate::{Board, CopperItem, Graphic, MarkedItem};

/// One of the lists of a [`Board`] that [`MarkedItem`] points into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum List {
    Copper,
    Graphics,
    Texts,
    MaskOpenings,
    Pours,
    Keepouts,
}

impl List {
    /// The place of an object in this list. `None` when it is in another one.
    fn place(self, item: MarkedItem) -> Option<usize> {
        match (self, item) {
            (Self::Copper, MarkedItem::Copper(i))
            | (Self::Graphics, MarkedItem::Graphic(i))
            | (Self::Texts, MarkedItem::Text(i))
            | (Self::MaskOpenings, MarkedItem::MaskOpening(i))
            | (Self::Pours, MarkedItem::Pour(i))
            | (Self::Keepouts, MarkedItem::Keepout(i)) => Some(i),
            _ => None,
        }
    }
}

/// Lets everything that points into `list` follow. `now` says for each object, by the place it had,
/// what it is now: an object of the same or of another list, or `None` when it is gone. The lists
/// themselves have changed already.
pub(crate) fn follow(board: &mut Board, list: List, now: &[Option<MarkedItem>]) {
    let now = |item: MarkedItem| match list.place(item) {
        Some(i) => now.get(i).copied().flatten(),
        None => Some(item),
    };
    let marks = &mut board.marks;
    marks.locked = marks.locked.iter().filter_map(|item| now(*item)).collect();
    for group in &mut marks.groups {
        group.members = group.members.iter().filter_map(|item| now(*item)).collect();
    }
    let copper = std::mem::take(&mut marks.part_copper).into_iter();
    let openings = std::mem::take(&mut marks.part_mask_openings).into_iter();
    let graphics = std::mem::take(&mut marks.part_graphics).into_iter();
    let shapes: Vec<(MarkedItem, usize)> = copper
        .map(|(i, part)| (MarkedItem::Copper(i), part))
        .chain(openings.map(|(i, part)| (MarkedItem::MaskOpening(i), part)))
        .chain(graphics.map(|(i, part)| (MarkedItem::Graphic(i), part)))
        .collect();
    for (item, part) in shapes {
        match now(item) {
            Some(MarkedItem::Copper(i)) => {
                marks.part_copper.insert(i, part);
            }
            Some(MarkedItem::MaskOpening(i)) => {
                marks.part_mask_openings.insert(i, part);
            }
            // A drawing that names its part needs no entry.
            Some(MarkedItem::Graphic(i)) if board.graphics.get(i).is_some_and(unowned) => {
                marks.part_graphics.insert(i, part);
            }
            _ => {}
        }
    }
    if list == List::Copper {
        for pour in &mut board.pours {
            let pieces = pour.copper.iter();
            pour.copper = pieces
                .filter_map(|i| match now(MarkedItem::Copper(*i)) {
                    Some(MarkedItem::Copper(i)) => Some(i),
                    _ => None,
                })
                .collect();
        }
    }
    if matches!(list, List::Graphics | List::Texts) {
        // A dimension without one of its lines, or without its text, is only drawings.
        board.dimensions.retain_mut(|dimension| {
            let lines: Option<Vec<usize>> = dimension
                .graphics
                .iter()
                .map(|i| match now(MarkedItem::Graphic(*i)) {
                    Some(MarkedItem::Graphic(i)) => Some(i),
                    _ => None,
                })
                .collect();
            let text = match dimension.text.map(|i| now(MarkedItem::Text(i))) {
                None => None,
                Some(Some(MarkedItem::Text(i))) => Some(i),
                Some(_) => return false,
            };
            dimension.text = text;
            match lines {
                Some(lines) => {
                    dimension.graphics = lines;
                    true
                }
                None => false,
            }
        });
    }
}

fn unowned(graphic: &Graphic) -> bool {
    let (Graphic::Line { owner, .. }
    | Graphic::Arc { owner, .. }
    | Graphic::Path { owner, .. }
    | Graphic::Area { owner, .. }) = graphic;
    owner.is_none()
}

/// The designator of a part, as a drawing names its owner.
pub(crate) fn part_name(board: &Board, part: Option<&usize>) -> Option<String> {
    let part = board.components.get(*part?)?;
    (!part.designator.is_empty()).then(|| part.designator.clone())
}

/// Calls `see` with the layer of every object that lies on one layer: copper but vias, drawings,
/// texts, and dimensions.
pub(crate) fn each_layer(board: &mut Board, mut see: impl FnMut(&mut usize)) {
    for item in &mut board.copper {
        match item {
            CopperItem::Track { layer, .. }
            | CopperItem::TrackArc { layer, .. }
            | CopperItem::Region { layer, .. }
            | CopperItem::Pad { layer, .. }
            | CopperItem::PolygonPad { layer, .. } => see(layer),
            CopperItem::Via { .. } => {}
        }
    }
    for graphic in &mut board.graphics {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = graphic;
        see(layer);
    }
    for text in &mut board.texts {
        see(&mut text.layer);
    }
    for dimension in &mut board.dimensions {
        see(&mut dimension.layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dimension, ItemGroup, Point, Pour, PourFill};
    use std::collections::BTreeSet;

    fn line(owner: Option<&str>) -> Graphic {
        Graphic::Line {
            layer: 0,
            from: Point::default(),
            to: Point { x: 1.0, y: 0.0 },
            width: 0.1,
            owner: owner.map(str::to_string),
        }
    }

    #[test]
    fn marks_and_pours_follow_copper_that_moves_or_becomes_a_drawing() {
        let mut board = Board {
            graphics: vec![line(None), line(None), line(Some("R1"))],
            pours: vec![Pour {
                outline: Default::default(),
                layers: BTreeSet::from([0]),
                net: None,
                fill: PourFill::Solid,
                copper: vec![1, 2, 3],
                clearance: None,
                thermal: None,
                min_width: None,
                islands: None,
                priority: None,
            }],
            ..Board::default()
        };
        let all = [0, 1, 2, 3].map(MarkedItem::Copper);
        board.marks.locked = all.into_iter().chain([MarkedItem::Text(0)]).collect();
        board.marks.groups = vec![ItemGroup {
            members: BTreeSet::from([MarkedItem::Copper(1), MarkedItem::Pour(0)]),
            ..ItemGroup::default()
        }];
        board.marks.part_copper = [(0, 7), (1, 7), (2, 7)].into_iter().collect();
        // The first is gone, the second and third are drawings, and the last closes up.
        let now = [
            None,
            Some(MarkedItem::Graphic(1)),
            Some(MarkedItem::Graphic(2)),
            Some(MarkedItem::Copper(0)),
        ];
        follow(&mut board, List::Copper, &now);
        assert_eq!(
            board.marks.locked,
            BTreeSet::from([
                MarkedItem::Copper(0),
                MarkedItem::Graphic(1),
                MarkedItem::Graphic(2),
                MarkedItem::Text(0),
            ])
        );
        assert_eq!(
            board.marks.groups[0].members,
            BTreeSet::from([MarkedItem::Graphic(1), MarkedItem::Pour(0)])
        );
        assert!(board.marks.part_copper.is_empty());
        // The third names its part itself.
        let drawn: Vec<_> = board.marks.part_graphics.into_iter().collect();
        assert_eq!(drawn, [(1, 7)]);
        assert_eq!(board.pours[0].copper, [0]);
    }

    #[test]
    fn a_dimension_follows_its_lines_and_its_text_or_goes() {
        let dimension = |graphics: &[usize], text| Dimension {
            graphics: graphics.to_vec(),
            text,
            ..Dimension::default()
        };
        let mut board = Board {
            graphics: vec![line(None), line(None)],
            dimensions: vec![dimension(&[1, 2], Some(1)), dimension(&[0, 1], None)],
            ..Board::default()
        };
        let now = [
            None,
            Some(MarkedItem::Graphic(0)),
            Some(MarkedItem::Graphic(1)),
        ];
        follow(&mut board, List::Graphics, &now);
        assert_eq!(board.dimensions, [dimension(&[0, 1], Some(1))]);
        follow(&mut board, List::Texts, &[None, Some(MarkedItem::Text(0))]);
        assert_eq!(board.dimensions, [dimension(&[0, 1], Some(0))]);
        follow(&mut board, List::Texts, &[None]);
        assert!(board.dimensions.is_empty());
    }
}
