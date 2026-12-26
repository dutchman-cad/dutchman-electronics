//! The copper layers. A GenCAD file does not list them: they are those that padstacks and tracks
//! name.
use crate::{header::Header, text::Tally};
use board_model::{
    copper_number, Board, CopperItem, DrawnAs, Layer, LayerCounts, LayerKind, LayerListing,
    Segment, Severity, Side, Stack, StackPosition,
};
use std::collections::BTreeMap;

/// The thickness of a board whose file does not say, and of its copper and solder mask, in mm.
const BOARD: f64 = 1.6;
const COPPER: f64 = 0.035;
const MASK: f64 = 0.01;

/// The most inner copper layers we keep.
const MAX_INNER: usize = 128;

/// The board's copper layers, top first: each one's name and its place in [`Board::layers`],
/// which is the same as its place in the stack.
#[derive(Default)]
pub(crate) struct Layers {
    places: BTreeMap<String, usize>,
    /// How many copper layers there are, without the one that stands for all.
    pub(crate) count: usize,
    /// The layer that stands for all copper at once, once something lies on it.
    all: Option<usize>,
}

/// `n` of `INNERn`, which may be negative.
fn inner(name: &str) -> Option<i64> {
    name.strip_prefix("INNER")?.parse().ok()
}

impl Layers {
    /// Makes the layers that `names` mention, and the assumed stack.
    pub(crate) fn new<'a>(
        header: &Header,
        names: impl Iterator<Item = &'a str>,
        board: &mut Board,
        tally: &mut Tally,
    ) -> Self {
        let mut found: BTreeMap<i64, String> = BTreeMap::new();
        for name in names {
            if let Some(n) = inner(name) {
                if found.len() < MAX_INNER {
                    found.entry(n).or_insert_with(|| name.to_string());
                }
            }
        }
        // KiCad 10.0.9 counts down from the top: `INNER1`, `INNER-1`, `INNER-3`, `INNER-5` are
        // In1.Cu to In4.Cu of `k10-buried-via`. We have no file of another program.
        let known = header.kicad || found.len() < 2;
        if !known {
            tally.add(
                Severity::Warning,
                "inner copper layer(s) in an unknown order: we know the order that KiCad writes, \
                 and this file is from another program. Their places in the board are omitted",
                found.len(),
            );
        }
        let count = found.len().saturating_add(2);
        let body = BOARD - 2.0 * COPPER - 2.0 * MASK;
        // The outer copper lies outside the body and the inner copper in it, spread evenly, as our
        // KiCad reader places it for a board without a stack.
        let last = count.saturating_sub(1).max(1);
        let depth = |i: usize| -COPPER + (body + COPPER) * i as f64 / last as f64;
        let mut layers = Self {
            count,
            ..Self::default()
        };
        let names = std::iter::once("TOP".to_string())
            .chain(found.into_values().rev())
            .chain(std::iter::once("BOTTOM".to_string()));
        for (i, name) in names.enumerate() {
            let side = match i {
                0 => Some(Side::Top),
                _ if i == last => Some(Side::Bottom),
                _ => None,
            };
            let placed = known || side.is_some();
            if !placed {
                board.unplaced_copper.push(i);
            }
            layers.places.insert(name.clone(), i);
            board.layers.push(Layer {
                name,
                kind: LayerKind::Copper,
                side,
                position: placed.then(|| StackPosition {
                    depth: depth(i),
                    thickness: COPPER,
                }),
                purpose: None,
                pair: None,
                counts: None,
            });
        }
        board.layers.push(Layer {
            name: "BOARD".into(),
            kind: LayerKind::Outline,
            side: None,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        board.thickness = Some(BOARD);
        board.thickness_assumed = true;
        board.stack = Some(Stack {
            body_top: body,
            copper: [COPPER; 2],
            mask: [MASK; 2],
            part_plane: [body + COPPER + 0.05, -(COPPER + 0.05)],
            assumed: true,
        });
        tally.add(
            Severity::Info,
            "board(s) with no stack-up: the default stack-up was assumed; inner copper layers are \
             placed evenly through the thickness",
            1,
        );
        layers
    }

    /// The place of the copper layer with this name.
    pub(crate) fn find(&self, name: &str) -> Option<usize> {
        self.places.get(name).copied()
    }

    /// The bottom copper layer's place.
    pub(crate) fn bottom(&self) -> usize {
        self.count.saturating_sub(1)
    }

    /// The layer that stands for all copper at once, made at its first use.
    pub(crate) fn all(&mut self, board: &mut Board) -> usize {
        *self.all.get_or_insert_with(|| {
            board.layers.push(Layer {
                name: "all copper layers".into(),
                kind: LayerKind::Copper,
                side: None,
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            });
            board.layers.len().saturating_sub(1)
        })
    }
}

/// Counts what lies on each layer, and lists the layers that the file names.
pub(crate) fn listing(board: &mut Board) -> Vec<LayerListing> {
    let mut counts = vec![LayerCounts::default(); board.layers.len()];
    let stack: Vec<usize> = (0..board.layers.len())
        .filter(|i| {
            board
                .layers
                .get(*i)
                .is_some_and(|l| l.kind == LayerKind::Copper)
                && !board.is_all_copper(*i)
        })
        .collect();
    for item in &board.copper {
        match item {
            CopperItem::Track { layer, .. } => add(&mut counts, *layer, |c| &mut c.lines),
            CopperItem::TrackArc { layer, .. } => add(&mut counts, *layer, |c| &mut c.arcs),
            CopperItem::Region { layer, .. } => add(&mut counts, *layer, |c| &mut c.areas),
            CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. } => {
                if board.is_all_copper(*layer) {
                    for &i in &stack {
                        add(&mut counts, i, |c| &mut c.pads);
                    }
                } else {
                    add(&mut counts, *layer, |c| &mut c.pads);
                }
            }
            CopperItem::Via { layers, .. } => {
                let (first, last) = layers.unwrap_or((0, usize::MAX));
                for &i in stack.iter().filter(|i| (first..=last).contains(*i)) {
                    add(&mut counts, i, |c| &mut c.vias);
                }
            }
        }
    }
    let outline = std::iter::once(&board.outline.outer).chain(&board.outline.cutouts);
    if let Some(i) = board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Outline)
    {
        for s in outline.flat_map(|c| &c.segments) {
            match s {
                Segment::Line { .. } => add(&mut counts, i, |c| &mut c.lines),
                Segment::Arc { .. } => add(&mut counts, i, |c| &mut c.arcs),
            }
        }
    }
    let mut listed = Vec::new();
    for (i, count) in counts.into_iter().enumerate() {
        // The layer for all copper at once is ours, not the file's.
        let ours = board.is_all_copper(i);
        let number = copper_number(&board.layers, i);
        let Some(layer) = board.layers.get_mut(i) else {
            continue;
        };
        if ours && layer.kind == LayerKind::Copper {
            continue;
        }
        layer.counts = Some(count);
        listed.push(LayerListing {
            name: layer.name.clone(),
            drawn_as: if layer.kind == LayerKind::Outline {
                DrawnAs::Outline
            } else {
                DrawnAs::Copper(number)
            },
            side: layer.side,
            kind: None,
            pair: None,
            user_name: None,
            purpose: None,
            role_source: None,
            counts: count,
        });
    }
    listed
}

fn add(counts: &mut [LayerCounts], layer: usize, field: impl Fn(&mut LayerCounts) -> &mut usize) {
    if let Some(count) = counts.get_mut(layer).map(field) {
        *count = count.saturating_add(1);
    }
}
