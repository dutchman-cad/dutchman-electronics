//! A board that is moved, turned a quarter, or mirrored to the other side, or whose lists are in
//! another order. Each change keeps everything the board model says true: what is on a layer goes
//! along to the layer that takes its place, and every index follows its object.
#![allow(dead_code)]

use board_model::{
    copper_number, pad_outline, Board, Contour, CopperItem, DimensionKind, Graphic, Hole, Layer,
    LayerKind, MarkedItem, Point, Segment, Side, StackPosition,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::board_pieces::{has_no_ring, inner_layers, other, side_name};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Moved by [`BY`].
    Moved,
    /// Turned a quarter counter-clockwise about the origin.
    Turned,
    /// Turned over about the x axis, so that the bottom becomes the top.
    Mirrored,
}

/// Millimeters. Both have a finite binary form, so moving a board rounds as little as it can.
const BY: Point = Point { x: 12.5, y: -7.25 };

/// Where a point of the board is after a change.
pub fn changed_point(change: Change, mut point: Point) -> Point {
    let to = Turn {
        change,
        mates: Vec::new(),
        through: BTreeSet::new(),
    };
    to.point(&mut point);
    point
}

/// The same board after a change.
pub fn changed(board: &Board, change: Change) -> Board {
    let mut board = board.clone();
    let over = change == Change::Mirrored;
    let mates = if over {
        // Before the layers change places: a pad without a shape of its own on an inner layer
        // has the shape of its top there, and its top is about to be another one.
        say_inner_shapes(&mut board);
        turn_layers_over(&mut board)
    } else {
        (0..board.layers.len()).collect()
    };
    // The layer that stands for all copper keeps its row.
    let through = (0..board.layers.len()).filter(|&layer| board.is_all_copper(layer));
    let through = through.collect();
    let to = Turn {
        change,
        mates,
        through,
    };
    to.shapes(&mut board);
    to.objects(&mut board);
    to.kept(&mut board);
    if over {
        swap_sides(&mut board);
    }
    board
}

struct Turn {
    change: Change,
    /// The layer that takes the place of each layer.
    mates: Vec<usize>,
    /// The layers that stand for all copper. Only a pad on one has a bottom; on any other layer
    /// the board model ignores what it says of it.
    through: BTreeSet<usize>,
}

impl Turn {
    fn point(&self, p: &mut Point) {
        *p = match self.change {
            Change::Moved => Point {
                x: p.x + BY.x,
                y: p.y + BY.y,
            },
            Change::Turned => Point { x: -p.y, y: p.x },
            Change::Mirrored => Point { x: p.x, y: -p.y },
        };
    }

    /// An angle on the board.
    fn angle(&self, degrees: &mut f64) {
        *degrees = match self.change {
            Change::Moved => *degrees,
            Change::Turned => *degrees + 90.0,
            Change::Mirrored => -*degrees,
        };
    }

    /// An arc that always runs counter-clockwise. Its ends change places when it is mirrored.
    fn arc(&self, center: &mut Point, start: &mut f64, end: &mut f64) {
        self.point(center);
        self.angle(start);
        self.angle(end);
        if self.change == Change::Mirrored {
            std::mem::swap(start, end);
        }
    }

    fn contour(&self, contour: &mut Contour) {
        for segment in &mut contour.segments {
            match segment {
                Segment::Line { from, to } => {
                    self.point(from);
                    self.point(to);
                }
                Segment::Arc {
                    center,
                    start_deg,
                    end_deg,
                    clockwise,
                    ..
                } => {
                    self.point(center);
                    self.angle(start_deg);
                    self.angle(end_deg);
                    // It keeps its first point, so it runs the other way.
                    *clockwise ^= self.change == Change::Mirrored;
                }
            }
        }
    }

    fn contours<'a>(&self, contours: impl IntoIterator<Item = &'a mut Contour>) {
        for contour in contours {
            self.contour(contour);
        }
    }

    fn layer(&self, layer: &mut usize) {
        // A reference past the table stays what it is.
        *layer = self.mates.get(*layer).copied().unwrap_or(*layer);
    }

    /// The turn of a hole, in the frame of a plain pad or on the board.
    fn hole(&self, hole: &mut Option<Hole>, on_board: bool) {
        if let Some(Hole::Square { rotation_deg, .. } | Hole::Slot { rotation_deg, .. }) = hole {
            if on_board || self.change == Change::Mirrored {
                self.angle(rotation_deg);
            }
        }
    }

    fn shapes(&self, board: &mut Board) {
        self.contour(&mut board.outline.outer);
        self.contours(&mut board.outline.cutouts);
        for opening in &mut board.mask_openings {
            self.contour(&mut opening.contour);
            self.contours(&mut opening.holes);
        }
        for keepout in &mut board.keepouts {
            self.contour(&mut keepout.contour);
            self.contours(&mut keepout.holes);
            keepout
                .layers
                .iter_mut()
                .for_each(|layer| self.layer(layer));
        }
        for pour in &mut board.pours {
            self.contour(&mut pour.outline);
            pour.layers = self.layers(&pour.layers);
        }
        for settings in board.zone_settings.pours.values_mut() {
            self.contours(&mut settings.holes);
            if let Some([_, _, angle]) = &mut settings.hatch {
                self.angle(angle);
            }
        }
        for item in &mut board.graphics {
            match item {
                Graphic::Path { layer, contour, .. } => {
                    self.layer(layer);
                    self.contour(contour);
                }
                Graphic::Area {
                    layer,
                    contour,
                    holes,
                    ..
                } => {
                    self.layer(layer);
                    self.contour(contour);
                    self.contours(holes);
                }
                Graphic::Line {
                    layer, from, to, ..
                } => {
                    self.layer(layer);
                    self.point(from);
                    self.point(to);
                }
                Graphic::Arc {
                    layer,
                    center,
                    start_deg,
                    end_deg,
                    ..
                } => {
                    self.layer(layer);
                    self.arc(center, start_deg, end_deg);
                }
            }
        }
        for item in &mut board.copper {
            self.copper(item);
        }
        for rings in board.via_rings.values_mut() {
            rings.iter_mut().for_each(|(layer, _)| self.layer(layer));
        }
    }

    fn layers(&self, layers: &BTreeSet<usize>) -> BTreeSet<usize> {
        let mut layers: Vec<usize> = layers.iter().copied().collect();
        layers.iter_mut().for_each(|layer| self.layer(layer));
        layers.into_iter().collect()
    }

    fn copper(&self, item: &mut CopperItem) {
        let over = self.change == Change::Mirrored;
        match item {
            CopperItem::Track {
                layer, from, to, ..
            } => {
                self.layer(layer);
                self.point(from);
                self.point(to);
            }
            CopperItem::TrackArc {
                layer,
                center,
                start_deg,
                end_deg,
                ..
            } => {
                self.layer(layer);
                self.arc(center, start_deg, end_deg);
            }
            CopperItem::Via {
                protection,
                at,
                tented,
                mask_expansion,
                layers,
                ..
            } => {
                self.point(at);
                if let Some((first, last)) = layers {
                    self.layer(first);
                    self.layer(last);
                }
                if over {
                    if let Some((first, last)) = layers {
                        std::mem::swap(first, last);
                    }
                    protection.plugged.reverse();
                    protection.covered.reverse();
                    tented.reverse();
                    mask_expansion.reverse();
                }
            }
            CopperItem::Pad {
                inner,
                layer,
                at,
                shape,
                size_x,
                size_y,
                bottom,
                rotation_deg,
                hole,
                tented,
                mask_expansion,
                ..
            } => {
                self.layer(layer);
                self.point(at);
                self.angle(rotation_deg);
                self.hole(hole, false);
                self.inner(inner);
                if over {
                    if let Some((other, x, y)) =
                        bottom.as_mut().filter(|_| self.through.contains(layer))
                    {
                        std::mem::swap(shape, other);
                        std::mem::swap(size_x, x);
                        std::mem::swap(size_y, y);
                    }
                    tented.reverse();
                    mask_expansion.reverse();
                }
            }
            CopperItem::PolygonPad {
                inner,
                layer,
                at,
                shapes,
                bottom,
                hole,
                tented,
                mask_expansion,
                ..
            } => {
                self.layer(layer);
                self.point(at);
                self.hole(hole, true);
                self.inner(inner);
                self.contours(shapes.iter_mut());
                self.contours(bottom.iter_mut().flatten());
                if over {
                    if let Some(bottom) = bottom.as_mut().filter(|_| self.through.contains(layer)) {
                        std::mem::swap(shapes, bottom);
                    }
                    tented.reverse();
                    mask_expansion.reverse();
                }
            }
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => {
                self.layer(layer);
                self.contour(contour);
                self.contours(holes);
            }
        }
    }

    fn inner(&self, inner: &mut [(usize, Vec<Contour>)]) {
        for (layer, shapes) in inner.iter_mut() {
            self.layer(layer);
            self.contours(shapes);
        }
        inner.sort_by_key(|(layer, _)| *layer);
    }

    /// The further outlines, pictures, tables, and barcodes.
    fn kept(&self, board: &mut Board) {
        let over = self.change == Change::Mirrored;
        for outline in &mut board.more_outlines {
            self.contour(&mut outline.outer);
            self.contours(&mut outline.cutouts);
        }
        for picture in &mut board.kept.pictures {
            self.layer(&mut picture.layer);
            self.point(&mut picture.at);
        }
        for code in &mut board.kept.barcodes {
            self.layer(&mut code.layer);
            self.point(&mut code.at);
            self.angle(&mut code.angle);
            // A code on the bottom is drawn mirrored, so it turns as a mirrored text does.
            if over {
                code.angle += 180.0;
            }
        }
        // A table is columns and rows, with its header line below the first row. Turned or
        // turned over it is none, so the board has its lines and texts, which go along.
        if self.change == Change::Moved {
            for table in &mut board.kept.tables {
                for cell in &mut table.cells {
                    self.point(&mut cell.from);
                    self.point(&mut cell.to);
                }
            }
        } else {
            board.kept.tables.clear();
        }
    }

    /// Parts, texts, and dimensions. The 3D shapes of a part are in the part's own frame, so
    /// they go along. Those of no part are left where they are: no comparison here looks at them.
    fn objects(&self, board: &mut Board) {
        let over = self.change == Change::Mirrored;
        for part in &mut board.components {
            self.point(&mut part.at);
            self.angle(&mut part.rotation_deg);
            if over {
                part.side = other(part.side);
            }
        }
        for text in &mut board.texts {
            self.layer(&mut text.layer);
            self.point(&mut text.at);
            self.angle(&mut text.rotation_deg);
            if over {
                // A mirrored text is flipped along its own line first and turned then. Flipping
                // the board about the x axis is a flip along the line and half a turn.
                text.rotation_deg += 180.0;
                text.mirrored = !text.mirrored;
            }
            if let Some(shape) = &mut text.knockout_shape {
                self.contour(&mut shape.bounds);
                self.contours(&mut shape.holes);
            }
            self.contours(text.knockout_frame.iter_mut());
        }
        for size in &mut board.dimensions {
            self.layer(&mut size.layer);
            self.point(&mut size.from);
            self.point(&mut size.to);
            match (self.change, size.kind) {
                (Change::Moved, _) => {}
                // To the right of the direction stays to the right of it. Below becomes to the
                // right, and to the right becomes above.
                (Change::Turned, DimensionKind::Orthogonal) => {
                    if size.vertical {
                        size.height = -size.height;
                    }
                    size.vertical = !size.vertical;
                }
                (Change::Turned, _) => {}
                // Below becomes above; to the right stays.
                (Change::Mirrored, DimensionKind::Orthogonal) => {
                    if !size.vertical {
                        size.height = -size.height;
                    }
                }
                // Right of the direction becomes left of it.
                (Change::Mirrored, _) => size.height = -size.height,
            }
        }
    }
}

/// Gives each pad with two different faces its shape on every inner layer it says nothing of and
/// has copper on.
fn say_inner_shapes(board: &mut Board) {
    let through: Vec<bool> = (0..board.layers.len())
        .map(|layer| board.is_all_copper(layer))
        .collect();
    // For a pad without a hole, and for one with a hole.
    let on = [false, true].map(|drilled| {
        let mut on = inner_layers(board);
        on.retain(|&layer| !has_no_ring(board, layer, drilled));
        on
    });
    for item in &mut board.copper {
        let (layer, hole, inner, shapes) = match item {
            CopperItem::Pad {
                layer,
                hole,
                inner,
                at,
                shape,
                size_x,
                size_y,
                bottom: Some(_),
                rotation_deg,
                ..
            } => {
                let shape = pad_outline(*shape, *size_x, *size_y, *at, *rotation_deg);
                (*layer, hole.is_some(), inner, vec![shape])
            }
            CopperItem::PolygonPad {
                layer,
                hole,
                inner,
                shapes,
                bottom: Some(_),
                ..
            } => (*layer, hole.is_some(), inner, shapes.clone()),
            _ => continue,
        };
        if through.get(layer) != Some(&true) {
            continue;
        }
        for layer in &on[usize::from(hole)] {
            if !inner.iter().any(|(said, _)| said == layer) {
                inner.push((*layer, shapes.clone()));
            }
        }
    }
}

/// Turns the layer table over, and gives the layer that takes the place of each one.
///
/// A copper layer goes to the row of the layer that is as far from the bottom as it is from the
/// top, so that a table in the order of the stack stays in that order. Every other layer keeps
/// its row and changes its side. The names of a copper row and of a sheet of the stack stay, as
/// they say the place in the stack.
fn turn_layers_over(board: &mut Board) -> Vec<usize> {
    let old = board.layers.clone();
    let mut mates: Vec<usize> = (0..old.len()).collect();
    let mut stack: Vec<(usize, StackPosition)> = old
        .iter()
        .enumerate()
        .filter(|(i, _)| copper_number(&old, *i).is_some())
        .filter_map(|(i, layer)| layer.position.map(|position| (i, position)))
        .collect();
    stack.sort_by(|(_, a), (_, b)| a.depth.total_cmp(&b.depth));
    for ((i, _), (mate, _)) in stack.iter().zip(stack.iter().rev()) {
        mates[*i] = *mate;
    }
    // Copper with a side and no place in the stack changes places with the other face.
    let face = |side: Side| {
        old.iter().position(|layer| {
            layer.kind == LayerKind::Copper && layer.position.is_none() && layer.side == Some(side)
        })
    };
    if let (Some(top), Some(bottom)) = (face(Side::Top), face(Side::Bottom)) {
        mates.swap(top, bottom);
    }
    // The planes of the board from its top face down, as the readers give them.
    let deepest = stack
        .iter()
        .map(|(_, p)| p.depth + p.thickness)
        .fold(0.0, f64::max);
    let body = board.stack.as_ref().map(|stack| stack.body_top);
    let total = body.or(board.thickness).unwrap_or(deepest);
    for (i, layer) in old.iter().enumerate() {
        let mate = mates[i];
        let mut over: Layer = layer.clone();
        over.side = layer.side.map(other);
        over.pair = layer
            .pair
            .map(|pair| mates.get(pair).copied().unwrap_or(pair));
        over.position = layer.position.map(|p| StackPosition {
            depth: total - p.depth - p.thickness,
            thickness: p.thickness,
        });
        over.name = if copper_number(&old, i).is_some() || mate != i {
            old[mate].name.clone()
        } else {
            other_name(layer)
        };
        board.layers[mate] = over;
    }
    let shown = std::mem::take(&mut board.shown_names);
    for (name, shown) in shown {
        let row = old.iter().position(|layer| layer.name == name);
        let name = row.map_or(name, |row| board.layers[mates[row]].name.clone());
        board.shown_names.insert(name, shown);
    }
    for layer in &mut board.unplaced_copper {
        *layer = mates.get(*layer).copied().unwrap_or(*layer);
    }
    for sheet in &mut board.strata {
        sheet.layer = sheet.layer.map(|l| mates.get(l).copied().unwrap_or(l));
    }
    // The name of a sheet says its place too, as "dielectric 1" does, so the names stay.
    let names: Vec<String> = board
        .strata
        .iter()
        .map(|sheet| sheet.name.clone())
        .collect();
    board.strata.reverse();
    for (sheet, name) in board.strata.iter_mut().zip(names) {
        sheet.name = name;
    }
    if let Some(stack) = &mut board.stack {
        stack.copper.reverse();
        stack.mask.reverse();
        let [top, bottom] = stack.part_plane;
        stack.part_plane = [stack.body_top - bottom, stack.body_top - top];
    }
    mates
}

/// `F.Paste` is `B.Paste` on the other side.
fn other_name(layer: &Layer) -> String {
    match side_name(layer) {
        Some(rest) if layer.name.starts_with("F.") => format!("B.{rest}"),
        Some(rest) => format!("F.{rest}"),
        None => layer.name.clone(),
    }
}

/// What the board says of its top and of its bottom, apart from layers and copper.
fn swap_sides(board: &mut Board) {
    for opening in &mut board.mask_openings {
        opening.side = other(opening.side);
    }
    for paste in board.hole_paste.values_mut() {
        paste.reverse();
    }
    board.fabrication.silkscreen_material.reverse();
    let look = &mut board.appearance;
    std::mem::swap(&mut look.top_solder_mask, &mut look.bottom_solder_mask);
    std::mem::swap(&mut look.top_silkscreen, &mut look.bottom_silkscreen);
    std::mem::swap(&mut look.top_finish, &mut look.bottom_finish);
    std::mem::swap(
        &mut look.top_mask_over_copper,
        &mut look.bottom_mask_over_copper,
    );
    std::mem::swap(
        &mut look.top_mask_over_pour,
        &mut look.bottom_mask_over_pour,
    );
    look.finish_names.reverse();
    let words = &mut look.color_words;
    std::mem::swap(&mut words.top_solder_mask, &mut words.bottom_solder_mask);
    std::mem::swap(&mut words.top_silkscreen, &mut words.bottom_silkscreen);
    // Mask top, mask bottom, silkscreen top, silkscreen bottom.
    words.names_only.swap(0, 1);
    words.names_only.swap(2, 3);
}

/// The same board with its copper, drawings, texts, parts, mask openings, keepouts, and net
/// classes listed from the last to the first. Three lists keep their order, because it means
/// something: the outline, the pours (of two equal ones the later is on top), and the design
/// rules.
pub fn reordered(board: &Board) -> Board {
    let mut board = board.clone();
    let copper = to_new(&copper_order(&board));
    let graphics = to_new(&backwards(board.graphics.len()));
    let texts = to_new(&backwards(board.texts.len()));
    let parts = to_new(&part_order(&board));
    let openings = to_new(&backwards(board.mask_openings.len()));
    let keepouts = to_new(&backwards(board.keepouts.len()));

    place(&mut board.copper, &copper);
    place(&mut board.graphics, &graphics);
    place(&mut board.texts, &texts);
    place(&mut board.components, &parts);
    place(&mut board.mask_openings, &openings);
    place(&mut board.keepouts, &keepouts);
    board.net_classes.reverse();

    for text in &mut board.texts {
        text.component = text.component.map(|part| at(&parts, part));
    }
    for class in &mut board.part_classes {
        class.parts = class.parts.iter().map(|&part| at(&parts, part)).collect();
    }
    for pour in &mut board.pours {
        pour.copper.iter_mut().for_each(|i| *i = at(&copper, *i));
        pour.copper.sort_unstable();
    }
    for size in &mut board.dimensions {
        size.graphics
            .iter_mut()
            .for_each(|i| *i = at(&graphics, *i));
        size.text = size.text.map(|text| at(&texts, text));
    }
    for table in &mut board.kept.tables {
        table
            .graphics
            .iter_mut()
            .for_each(|i| *i = at(&graphics, *i));
        table.texts.iter_mut().for_each(|i| *i = at(&texts, *i));
        table.graphics.sort_unstable();
        table.texts.sort_unstable();
    }
    for picture in &mut board.kept.pictures {
        picture.component = picture.component.map(|part| at(&parts, part));
    }
    for code in &mut board.kept.barcodes {
        code.component = code.component.map(|part| at(&parts, part));
    }
    for variant in board.kept.variants.values_mut() {
        rekey(&mut variant.parts, &parts);
    }
    rekey(&mut board.pad_paste, &copper);
    rekey(&mut board.hole_paste, &copper);
    rekey(&mut board.zone_settings.pads, &copper);
    rekey(&mut board.via_rings, &copper);
    rekey(&mut board.appearance.line_styles, &graphics);
    for own in [
        &mut board.footprint_mask,
        &mut board.footprint_paste,
        &mut board.further_layers,
        &mut board.outer_pads,
    ] {
        *own = own.iter().map(|&i| at(&copper, i)).collect();
    }

    let marks = &mut board.marks;
    rekey(&mut marks.parts, &parts);
    rekey(&mut marks.part_copper, &copper);
    rekey(&mut marks.part_mask_openings, &openings);
    rekey(&mut marks.part_graphics, &graphics);
    for owner in marks
        .part_copper
        .values_mut()
        .chain(marks.part_mask_openings.values_mut())
        .chain(marks.part_graphics.values_mut())
    {
        *owner = at(&parts, *owner);
    }
    let moved = |item: &MarkedItem| match *item {
        MarkedItem::Part(i) => MarkedItem::Part(at(&parts, i)),
        MarkedItem::Copper(i) => MarkedItem::Copper(at(&copper, i)),
        MarkedItem::Graphic(i) => MarkedItem::Graphic(at(&graphics, i)),
        MarkedItem::Text(i) => MarkedItem::Text(at(&texts, i)),
        MarkedItem::MaskOpening(i) => MarkedItem::MaskOpening(at(&openings, i)),
        MarkedItem::Keepout(i) => MarkedItem::Keepout(at(&keepouts, i)),
        MarkedItem::Pour(_) | MarkedItem::Group(_) => *item,
    };
    marks.locked = marks.locked.iter().map(moved).collect();
    for group in &mut marks.groups {
        group.members = group.members.iter().map(moved).collect();
    }
    board
}

fn backwards(count: usize) -> Vec<usize> {
    (0..count).rev().collect()
}

/// The copper from the last to the first, but the further layers of a pad stay behind it: the
/// board model says that an item before them holds the pad's first layer.
fn copper_order(board: &Board) -> Vec<usize> {
    let mut pads: Vec<Vec<usize>> = Vec::new();
    for i in 0..board.copper.len() {
        match pads.last_mut() {
            Some(pad) if board.further_layers.contains(&i) => pad.push(i),
            _ => pads.push(vec![i]),
        }
    }
    pads.into_iter().rev().flatten().collect()
}

/// The parts from the last to the first, but those with one designator keep their order among
/// themselves: a pad names its part by the designator, so the first of them gets the pads.
fn part_order(board: &Board) -> Vec<usize> {
    let mut named: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, part) in board.components.iter().enumerate() {
        named.entry(&part.designator).or_default().push(i);
    }
    // Backwards, each designator takes its own parts from the first on.
    let mut next: BTreeMap<&str, usize> = BTreeMap::new();
    let order = board.components.iter().rev().map(|part| {
        let name = part.designator.as_str();
        let taken = next.entry(name).or_default();
        let i = named[name][*taken];
        *taken += 1;
        i
    });
    order.collect()
}

/// The new place of each object, from the old place of each new one.
fn to_new(order: &[usize]) -> Vec<usize> {
    let mut places = vec![0; order.len()];
    for (new, &old) in order.iter().enumerate() {
        places[old] = new;
    }
    places
}

fn at(places: &[usize], old: usize) -> usize {
    // An index past the list stays what it is.
    places.get(old).copied().unwrap_or(old)
}

fn place<T>(items: &mut Vec<T>, places: &[usize]) {
    let mut placed: Vec<(usize, T)> = places.iter().copied().zip(std::mem::take(items)).collect();
    placed.sort_by_key(|(place, _)| *place);
    items.extend(placed.into_iter().map(|(_, item)| item));
}

fn rekey<T>(map: &mut BTreeMap<usize, T>, places: &[usize]) {
    let old = std::mem::take(map);
    map.extend(old.into_iter().map(|(i, value)| (at(places, i), value)));
}
