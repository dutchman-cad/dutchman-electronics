//! A layer mapping on a board that was read for a design file. The read comes first and is the same
//! as without a mapping, so all that is not on a mapped layer stays as it was. Then the objects of
//! the mapped layers go to the layers that hold their new roles ([`settle_layers`]).
use crate::{
    board_mapping::map_board_by, item_places::each_layer, settle_layers, DrawnAs, Layer, LayerKind,
    LayerListing, LayerMap, Note, ReadError, ReadOutcome, RoleRules, Severity, Side,
};
use std::collections::{BTreeMap, BTreeSet};

/// What a reader says of its board for [`map_design`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignMapping {
    /// The names that the listing has for layers of the board, where they differ: by the name in
    /// [`crate::Board::layers`].
    pub listed_names: BTreeMap<String, String>,
    /// As [`RoleRules::paste_moves`].
    pub paste_moves: bool,
}

/// The kind and side of a layer that the listing says is drawn, of those a mapping moves things to.
fn drawn_role(drawn_as: DrawnAs) -> Option<(LayerKind, Option<Side>)> {
    match drawn_as {
        DrawnAs::Silkscreen(side) => Some((LayerKind::Silkscreen, side)),
        DrawnAs::Mask(side) => Some((LayerKind::SolderMask, Some(side))),
        DrawnAs::Paste(side) => Some((LayerKind::Paste, Some(side))),
        _ => None,
    }
}

/// Gives the layers that `map` names their roles, in a board that was read for a design file as
/// without a mapping. `listed` is the listing of the file's layers without a mapping. A layer that
/// the design leaves out holds nothing here: a reader that can read it for a mapping does so before,
/// on a layer of the kind [`LayerKind::Other`].
///
/// The layers of the board stay as they are, in their order; only a role that none of them has adds
/// one, after all others. The mapping is refused as [`LayerMap::checked`] and [`LayerMap::resolve`]
/// say. The layer of the outline keeps its role here, with a note: the board edge is not artwork.
pub fn map_design(
    out: &mut ReadOutcome,
    listed: &[LayerListing],
    map: &LayerMap,
    how: DesignMapping,
) -> Result<(), ReadError> {
    let mut map = map.checked(listed)?;
    map.0.retain(|(name, _)| {
        let edge = listed
            .iter()
            .any(|row| row.name == *name && row.drawn_as == DrawnAs::Outline);
        if edge {
            out.notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "layer mapping: {name} is the board edge and keeps its role in the new file"
                ),
            });
        }
        !edge
    });
    if map.0.is_empty() {
        return Ok(());
    }
    let ReadOutcome { board, notes, .. } = out;
    let plain = board.layers.clone();
    for layer in &mut board.layers {
        if let Some(name) = how.listed_names.get(&layer.name) {
            layer.name.clone_from(name);
        }
        // A layer that holds nothing may have no kind yet, but things can move there.
        let row = listed.iter().find(|row| row.name == layer.name);
        let role = row.and_then(|row| drawn_role(row.drawn_as));
        if let Some((kind, side)) = role.filter(|_| layer.kind == LayerKind::Other) {
            layer.kind = kind;
            layer.side = side;
        }
    }
    let extra: Vec<Layer> = listed
        .iter()
        .filter(|row| !board.layers.iter().any(|layer| layer.name == row.name))
        .filter(|row| {
            !matches!(
                row.drawn_as,
                DrawnAs::Copper(_) | DrawnAs::AllCopper | DrawnAs::Outline
            )
        })
        .map(|row| {
            let (kind, side) = drawn_role(row.drawn_as).unwrap_or((LayerKind::Other, row.side));
            Layer {
                name: row.name.clone(),
                kind,
                side,
                position: None,
                purpose: row.purpose.clone(),
                pair: None,
                counts: None,
            }
        })
        .collect();
    let rules = RoleRules {
        design: true,
        paste_moves: how.paste_moves,
        ..RoleRules::default()
    };
    let mapped = map_board_by(board, &extra, &map, rules, notes)?;
    settle_layers(board, &mapped, notes)?;
    restore(board, &plain);
    Ok(())
}

/// Gives the layers of the board their own names and kinds back, and takes out the added layers that
/// hold nothing. `plain` holds the layers before the mapping.
fn restore(board: &mut crate::Board, plain: &[Layer]) {
    let mut used = BTreeSet::new();
    each_layer(board, |layer| {
        used.insert(*layer);
    });
    let mut places = BTreeMap::new();
    let mut layers = Vec::with_capacity(board.layers.len());
    for (index, layer) in std::mem::take(&mut board.layers).into_iter().enumerate() {
        match plain.get(index) {
            // Something moved to a layer that had no kind.
            Some(own) if own.kind == LayerKind::Other && used.contains(&index) => {
                layers.push(Layer {
                    name: own.name.clone(),
                    ..layer
                });
            }
            Some(own) => layers.push(own.clone()),
            None if used.contains(&index) => {
                places.insert(index, layers.len());
                layers.push(layer);
            }
            None => {}
        }
    }
    board.layers = layers;
    each_layer(board, |layer| {
        if let Some(to) = places.get(layer) {
            *layer = *to;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Board, Contour, CopperItem, Graphic, Keepout, LayerCounts, MarkedItem, MaskOpening,
        PadConnection, PadPaste, PadShape, PadZone, Point, Pour, PourFill, PourSettings, Segment,
        StackPosition, StrokeFont, Text, TextAnchor, TextFont,
    };

    const NAMES: [&str; 8] = [
        "F.Cu", "In1.Cu", "In2.Cu", "B.Cu", "F.Silk", "F.Mask", "Notes", "All",
    ];

    fn layer(at: usize, name: &str) -> Layer {
        let (kind, side) = match at {
            0 => (LayerKind::Copper, Some(Side::Top)),
            1 | 2 | 7 => (LayerKind::Copper, None),
            3 => (LayerKind::Copper, Some(Side::Bottom)),
            4 => (LayerKind::Silkscreen, Some(Side::Top)),
            _ => (LayerKind::Other, None),
        };
        Layer {
            name: name.into(),
            kind,
            side,
            position: (at < 4).then_some(StackPosition {
                depth: at as f64 * 0.5,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        }
    }

    fn listed() -> Vec<LayerListing> {
        let row = |(at, name): (usize, &&str)| LayerListing {
            name: (*name).into(),
            drawn_as: match at {
                0..=3 => DrawnAs::Copper(Some(at + 1)),
                4 => DrawnAs::Silkscreen(Some(Side::Top)),
                5 => DrawnAs::Mask(Side::Top),
                7 => DrawnAs::AllCopper,
                _ => DrawnAs::LeftOut,
            },
            side: layer(at, name).side,
            kind: None,
            pair: None,
            user_name: None,
            purpose: None,
            role_source: None,
            counts: LayerCounts::default(),
        };
        NAMES.iter().enumerate().map(row).collect()
    }

    fn square(x: f64, y: f64, size: f64) -> Contour {
        let corners = [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)];
        let points = corners.map(|(dx, dy)| Point {
            x: x + dx,
            y: y + dy,
        });
        let next = points.iter().cycle().skip(1);
        Contour {
            segments: points
                .iter()
                .zip(next)
                .map(|(from, to)| Segment::Line {
                    from: *from,
                    to: *to,
                })
                .collect(),
        }
    }

    fn track(layer: usize, net: &str, y: f64) -> CopperItem {
        CopperItem::Track {
            layer,
            from: Point { x: 0.0, y },
            to: Point { x: 5.0, y },
            width: 0.2,
            net: Some(net.into()),
        }
    }

    fn fill(layer: usize, net: &str, y: f64) -> CopperItem {
        CopperItem::Region {
            layer,
            contour: square(20.0, y, 4.0),
            holes: Vec::new(),
            net: Some(net.into()),
        }
    }

    fn pour(layers: &[usize], net: &str, copper: &[usize]) -> Pour {
        Pour {
            outline: square(20.0, 0.0, 4.0),
            layers: layers.iter().copied().collect(),
            net: Some(net.into()),
            fill: PourFill::Solid,
            copper: copper.to_vec(),
            clearance: None,
            thermal: None,
            min_width: None,
            islands: None,
            priority: None,
        }
    }

    fn text(layer: usize, content: &str) -> Text {
        Text {
            knockout: false,
            knockout_margin: None,
            knockout_shape: None,
            knockout_frame: None,
            layer,
            at: Point::default(),
            content: content.into(),
            height: 1.0,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: TextAnchor::default(),
            line_pitch: None,
            wrap_width: None,
            font: TextFont::Stroke {
                width: 0.1,
                font: StrokeFont::Default,
            },
            component: None,
        }
    }

    fn line(layer: usize) -> Graphic {
        Graphic::Line {
            layer,
            from: Point::default(),
            to: Point { x: 1.0, y: 1.0 },
            width: 0.1,
            owner: None,
        }
    }

    /// A drilled pad on all copper, with thermal settings and paste on both faces.
    fn pad() -> CopperItem {
        CopperItem::Pad {
            number: Some("1".into()),
            net: Some("GND".into()),
            layer: 7,
            at: Point { x: 40.0, y: 40.0 },
            shape: PadShape::Round,
            size_x: 2.0,
            size_y: 2.0,
            rotation_deg: 0.0,
            bottom: None,
            inner: Vec::new(),
            hole: Some(crate::Hole::Round { diameter: 1.0 }),
            plated: true,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    /// Copper with zones on one and on two layers, a keepout, texts, a mask opening, and notes.
    fn board() -> Board {
        let mut board = Board {
            layers: NAMES.iter().enumerate().map(|(i, n)| layer(i, n)).collect(),
            copper: vec![
                track(0, "A", 0.0),
                track(1, "B", 1.0),
                fill(1, "GND", 0.0),
                fill(2, "GND", 0.0),
                fill(2, "VCC", 10.0),
                pad(),
            ],
            graphics: vec![line(4), line(6), line(6)],
            texts: vec![text(4, "R1"), text(6, "note")],
            mask_openings: vec![MaskOpening {
                side: Side::Top,
                contour: square(0.0, 0.0, 1.0),
                holes: Vec::new(),
            }],
            keepouts: vec![Keepout {
                contour: square(60.0, 0.0, 1.0),
                layers: vec![1, 2],
                ..Keepout::default()
            }],
            pours: vec![pour(&[1, 2], "GND", &[2, 3]), pour(&[2], "VCC", &[4])],
            hole_paste: [(5, [Some(PadPaste::Own(0.1)), Some(PadPaste::Own(0.2))])]
                .into_iter()
                .collect(),
            nets_stated: true,
            ..Board::default()
        };
        board.zone_settings.pads.insert(
            5,
            PadZone {
                connection: Some(PadConnection::Solid),
                ..PadZone::default()
            },
        );
        for (index, name) in ["ground", "supply"].into_iter().enumerate() {
            board.zone_settings.pours.insert(
                index,
                PourSettings {
                    name: Some(name.into()),
                    ..PourSettings::default()
                },
            );
        }
        board.marks.locked = [MarkedItem::Pour(1), MarkedItem::Graphic(2)]
            .into_iter()
            .collect();
        board
    }

    fn mapped(board: Board, text: &str) -> Result<ReadOutcome, String> {
        let mut out = ReadOutcome {
            board,
            ..ReadOutcome::default()
        };
        let map = LayerMap::parse(text).unwrap();
        map_design(&mut out, &listed(), &map, DesignMapping::default())
            .map_err(|e| e.to_string())?;
        Ok(out)
    }

    fn says(out: &ReadOutcome, words: &str) -> bool {
        let mut dropped = out.notes.iter().filter(|n| n.severity == Severity::Dropped);
        dropped.any(|n| n.message.contains(words))
    }

    #[test]
    fn a_mapped_drawing_layer_changes_its_own_objects_only() {
        let out = mapped(board(), "Notes=silkscreen-top").unwrap();
        let mut expected = board();
        expected.graphics = vec![line(4), line(4), line(4)];
        expected.texts = vec![text(4, "R1"), text(4, "note")];
        assert_eq!(out.board, expected);
        assert!(!out.notes.iter().any(|n| n.severity == Severity::Dropped));

        // The mask layer held nothing and had no kind. The lines are on it now.
        let out = mapped(board(), "Notes=mask-top").unwrap();
        let mut expected = board();
        expected.layers[5].kind = LayerKind::SolderMask;
        expected.layers[5].side = Some(Side::Top);
        expected.graphics = vec![line(4), line(5), line(5)];
        expected.texts[1].layer = 5;
        assert_eq!(out.board, expected);

        let out = mapped(board(), "Notes=none").unwrap();
        let mut expected = board();
        expected.graphics.truncate(1);
        expected.texts.truncate(1);
        expected.marks.locked = [MarkedItem::Pour(1)].into_iter().collect();
        assert_eq!(out.board, expected);
        assert!(says(&out, "1 mapped text(s) omitted by layer role"));
        assert!(says(&out, "2 mapped artwork objects omitted by layer role"));

        // A role that no layer has gets one, after all others.
        let out = mapped(board(), "Notes=silkscreen-bottom").unwrap();
        assert_eq!(out.board.layers.len(), NAMES.len() + 1);
        assert_eq!(out.board.layers[NAMES.len()].name, "silkscreen-bottom");
        assert_eq!(out.board.layers[..NAMES.len()], board().layers);
        assert_eq!(out.board.copper, board().copper);
    }

    #[test]
    fn a_mask_that_moves_leaves_its_layer_as_it_was() {
        let out = mapped(board(), "F.Mask=silkscreen-top").unwrap();
        assert!(out.board.mask_openings.is_empty());
        assert_eq!(out.board.layers, board().layers);
        assert_eq!(out.board.graphics.len(), 4);
        assert!(matches!(
            out.board.graphics[3],
            Graphic::Area { layer: 4, .. }
        ));
    }

    #[test]
    fn zones_and_keepouts_go_with_copper_and_leave_what_is_none() {
        // The copper of two inner layers trades places, and the zones with it.
        let out = mapped(board(), "In1.Cu=copper-3\nIn2.Cu=copper-2").unwrap();
        assert_eq!(out.board.pours[0], board().pours[0]);
        assert_eq!(out.board.pours[1].layers, BTreeSet::from([1]));
        assert_eq!(out.board.keepouts[0].layers, [2, 1]);
        assert_eq!(out.board.zone_settings.pours, board().zone_settings.pours);
        assert!(out.board.nets_stated);
        assert_eq!(out.board.marks, board().marks);

        let out = mapped(board(), "In2.Cu=none").unwrap();
        assert_eq!(out.board.pours.len(), 1);
        assert_eq!(out.board.pours[0].layers, BTreeSet::from([1]));
        assert_eq!(out.board.pours[0].copper, [2]);
        assert_eq!(out.board.keepouts[0].layers, [1]);
        assert!(says(
            &out,
            "the zone supply of net VCC on In2.Cu was omitted: no layer of it is copper"
        ));
        assert!(says(
            &out,
            "the zone ground of net GND was omitted on In2.Cu, which the layer mapping takes from \
             the copper; it stays on In1.Cu"
        ));
        assert_eq!(
            out.board.marks.locked,
            BTreeSet::from([MarkedItem::Graphic(2)])
        );
        // The parts of the pad keep how a zone joins it, and its paste on the two faces.
        assert_eq!(out.board.zone_settings.pads.len(), 3);
        let paste: Vec<PadPaste> = out.board.pad_paste.values().copied().collect();
        assert_eq!(paste, [PadPaste::Own(0.1), PadPaste::Own(0.2)]);
        assert!(!says(&out, "solder paste"));
    }

    #[test]
    fn two_copper_layers_join_and_a_short_between_two_nets_is_named() {
        // Track A and track B lie apart, and the zone's copper is alone there.
        let out = mapped(board(), "In1.Cu=copper-1").unwrap();
        assert_eq!(out.board.pours[0].layers, BTreeSet::from([0, 2]));
        let front = out.board.copper.iter().filter(|item| {
            matches!(
                item,
                CopperItem::Track { layer: 0, .. } | CopperItem::Region { layer: 0, .. }
            )
        });
        assert_eq!(front.count(), 3);
        assert_eq!(out.board.layers, board().layers);

        let mut crossing = board();
        crossing.copper[1] = track(1, "B", 0.05);
        let shorted = mapped(crossing.clone(), "In1.Cu=copper-1").unwrap();
        let named = "layer mapping: F.Cu and In1.Cu are one copper layer now, and copper of the \
                     nets A and B touches there";
        assert!(shorted
            .notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.starts_with(named)));
        // One net may touch itself, and a layer that is left out is not in the way.
        crossing.copper[1] = track(1, "A", 0.05);
        mapped(crossing.clone(), "In1.Cu=copper-1").unwrap();
        crossing.copper[1] = track(1, "B", 0.05);
        mapped(crossing.clone(), "F.Cu=none\nIn1.Cu=copper-1").unwrap();
        // Two nets that the source itself shorts are not said again.
        crossing.copper.push(track(0, "B", 0.1));
        mapped(crossing, "In1.Cu=copper-1").unwrap();
    }
}
