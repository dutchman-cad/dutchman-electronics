//! The board of a DipTrace XML file. Every fact about the format is in docs/diptrace/plan.md,
//! with the specification's text or the board of our own that shows it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use board_model::widen::{self, Widening};
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, HorizontalAnchor, Layer, LayerKind, MaskOpening,
    NetClass, Outline, PadPaste, PadShape, Placement, Point, Pour, PourFill, PourSettings,
    PourThermal, ReadError, ReadOutcome, Segment, Severity, Side, StackPosition, Stratum,
    StratumKind, StrokeFont, Text, TextAnchor, TextFont, VerticalAnchor, ViaProtection,
};

use crate::fill;
use crate::geom::{self, distance, Corner, Place};
use crate::invalid;
use crate::notes::{Kind, Notes};
use crate::xml::{Node, Tree};

/// The most elements in a file.
const MAX_ELEMENTS: usize = 4_000_000;
/// The most copper items, drawings, and texts of a board.
const MAX_ITEMS: usize = 2_000_000;
/// The most copper layers.
const MAX_COPPER: usize = 64;
/// The most loose pieces of cutouts, which are joined end to end.
const MAX_PIECES: usize = 5_000;
/// The most spokes from pours to pads.
const MAX_SPOKES: usize = 100_000;
/// Places and sizes beyond this, in millimeters, are not from a real board.
const MAX_PLACE: f64 = 1e5;
/// Longer names and values are cut.
const MAX_WORDS: usize = 200;

/// The thickness of a board whose file states no stack.
const BOARD_THICKNESS: f64 = 1.6;
const COPPER_THICKNESS: f64 = 0.035;
/// The height of a capital and the width of the pen, in millimeters for each point of the font
/// size (plan.md, "Texts").
const CAPITAL_PER_POINT: f64 = 0.255_23;
const PEN_PER_POINT: f64 = 0.039_216;
/// The height of the box around one line of text, about the middle of its capitals. A text whose
/// anchor is its top or bottom hangs on this box, not on its letters.
const BOX_PER_POINT: f64 = 0.493_5;

const TRACK: Kind = ("piece of a trace", "pieces of traces");
const VIA: Kind = ("via", "vias");
const PART: Kind = ("part", "parts");
const PAD: Kind = ("pad", "pads");
const HOLE: Kind = ("hole", "holes");
const DRAWING: Kind = ("drawing", "drawings");
const NAME: Kind = (
    "name or value beside a part",
    "names and values beside parts",
);
const TEXT: Kind = ("text", "texts");
const CUTOUT: Kind = ("piece of a board cutout", "pieces of board cutouts");
const POUR: Kind = ("copper pour", "copper pours");
const MASK: Kind = (
    "solder mask or paste setting of a pad style",
    "solder mask or paste settings of pad styles",
);
const LIST: Kind = ("object", "objects");

const NO_PLACE: &str = "its place or size is missing or unreadable";
const NO_LAYER: &str = "its copper layer is not in the file";

/// A number as DipTrace writes it: with a dot, but it reads a comma too.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let value: f64 = if text.contains(',') {
        text.replace(',', ".").parse().ok()?
    } else {
        text.parse().ok()?
    };
    value.is_finite().then_some(value)
}

fn plain(node: &Node, name: &str) -> Option<f64> {
    number(node.attribute(name)?)
}

fn index(node: &Node, name: &str) -> Option<usize> {
    node.attribute(name)?.trim().parse().ok()
}

fn is_yes(node: &Node, name: &str) -> bool {
    node.attribute(name) == Some("Y")
}

fn degrees(node: &Node, name: &str) -> f64 {
    plain(node, name).map_or(0.0, f64::to_degrees)
}

/// Names and values, cut to a length that no real one reaches.
fn words(text: &str) -> String {
    text.trim().chars().take(MAX_WORDS).collect()
}

/// The indexes of the drawn layers in the board, after the copper layers.
#[derive(Clone, Copy)]
struct Drawn {
    copper: usize,
}

impl Drawn {
    fn bottom_copper(self) -> usize {
        self.copper.saturating_sub(1)
    }

    fn all_copper(self) -> usize {
        self.copper
    }

    fn silk(self, side: Side) -> usize {
        self.copper.saturating_add(match side {
            Side::Top => 1,
            Side::Bottom => 2,
        })
    }

    fn outer(self, side: Side) -> usize {
        match side {
            Side::Top => 0,
            Side::Bottom => self.bottom_copper(),
        }
    }
}

fn other(side: Side) -> Side {
    match side {
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
    }
}

/// The size of a via and the copper layers it joins.
struct ViaStyle {
    size: f64,
    hole: f64,
    layers: Option<(usize, usize)>,
}

/// The shape of a pad's copper, before it is placed.
enum Shape {
    Plain(PadShape, f64, f64),
    /// An outline of its own about the pad's center.
    Drawn(Contour),
}

struct PadStyle {
    shape: Shape,
    /// How far the copper's center lies from the pad's place.
    offset: Point,
    /// The hole of a pad through the board.
    hole: Option<Hole>,
    is_through: bool,
    tented: [Option<bool>; 2],
    swell: Option<f64>,
    paste: [Option<bool>; 2],
    shrink: Option<f64>,
}

struct Reader<'t> {
    tree: &'t Tree,
    board: &'t Node,
    /// Millimeters for each unit of the file.
    unit: f64,
    on: Drawn,
    /// The copper layers that are planes.
    planes: BTreeSet<usize>,
    /// The width of silkscreen lines that state none.
    silk_pen: Option<f64>,
    /// The nets' names, by `Id`.
    nets: HashMap<&'t str, String>,
    vias: Vec<Option<ViaStyle>>,
    styles: HashMap<&'t str, Option<PadStyle>>,
    patterns: HashMap<&'t str, &'t Node>,
    out: Board,
    notes: Notes,
}

pub(crate) fn read(bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
    let tree = Tree::parse(bytes, MAX_ELEMENTS)?;
    let root = tree.root().ok_or_else(|| invalid("the file is empty"))?;
    let kind = root.attribute("Type").unwrap_or("");
    if root.name != "Source" || kind != "DipTrace-PCB" {
        return Err(invalid(if kind.starts_with("DipTrace") {
            format!("the file is a {kind} file, not a board")
        } else {
            "the file does not start as a DipTrace board".to_owned()
        }));
    }
    let unit = match root.attribute("Units") {
        Some("mm") => 1.0,
        Some("inch") => 25.4,
        Some("mil") => 0.0254,
        other => {
            return Err(invalid(format!(
                "the file's units ({}) are not mm, inch, or mil",
                words(other.unwrap_or("none"))
            )))
        }
    };
    let board = tree
        .find(root, &["Board"])
        .ok_or_else(|| invalid("the file has no board"))?;
    let mut reader = Reader {
        tree: &tree,
        board,
        unit,
        on: Drawn { copper: 0 },
        planes: BTreeSet::new(),
        silk_pen: None,
        nets: HashMap::new(),
        vias: Vec::new(),
        styles: HashMap::new(),
        patterns: HashMap::new(),
        out: Board::default(),
        notes: Notes::default(),
    };
    reader.layers()?;
    reader.nets();
    reader.library(root);
    reader.outline()?;
    reader.parts()?;
    reader.traces()?;
    reader.pours()?;
    reader.shapes()?;
    reader.left_out();
    let Reader { out, notes, .. } = reader;
    Ok(ReadOutcome {
        board: out,
        notes: notes.finish(),
        models: Vec::new(),
        fonts: Vec::new(),
    })
}

impl<'t> Reader<'t> {
    /// The children named `item` of the board's list `list`.
    fn list(&self, list: &'t str, item: &'t str) -> Vec<&'t Node> {
        let tree = self.tree;
        tree.find(self.board, &[list])
            .map(|list| tree.all(list, item).collect())
            .unwrap_or_default()
    }

    fn text(&self, node: &'t Node, name: &'t str) -> String {
        self.tree
            .find(node, &[name])
            .map(|n| words(&n.text))
            .unwrap_or_default()
    }

    /// A length of the file in millimeters.
    fn length(&self, node: &Node, name: &str) -> Option<f64> {
        plain(node, name)
            .map(|v| v * self.unit)
            .filter(|v| v.abs() <= MAX_PLACE)
    }

    fn size(&self, node: &Node, name: &str) -> Option<f64> {
        self.length(node, name).filter(|v| *v > 1e-6)
    }

    fn at(&self, node: &Node) -> Option<Point> {
        Some(Point {
            x: self.length(node, "X")?,
            y: self.length(node, "Y")?,
        })
    }

    /// The corners in a node's `Points`; `None` when one of them is unreadable.
    fn corners(&self, node: &'t Node) -> Option<Vec<Corner>> {
        let points = self.tree.find(node, &["Points"])?;
        self.tree
            .all(points, "Point")
            .map(|p| Some((self.at(p)?, is_yes(p, "Arc"))))
            .collect()
    }

    fn net(&self, node: &Node) -> Option<String> {
        self.nets.get(node.attribute("NetId")?.trim()).cloned()
    }

    fn room(&self) -> Result<(), ReadError> {
        let items = (self.out.copper.len())
            .saturating_add(self.out.graphics.len())
            .saturating_add(self.out.texts.len())
            .saturating_add(self.out.mask_openings.len());
        if items > MAX_ITEMS {
            return Err(invalid("the board has too many objects"));
        }
        Ok(())
    }

    /// The copper layers with their places in the stack, and the drawn layers after them.
    fn layers(&mut self) -> Result<(), ReadError> {
        let copper = self.list("CopperLayers", "Lay");
        if copper.len() < 2 || copper.len() > MAX_COPPER {
            return Err(invalid(format!(
                "the board has {} copper layers",
                copper.len()
            )));
        }
        for (i, lay) in copper.iter().enumerate() {
            // References name a layer by its Id, which is its position in the list.
            if index(lay, "Id") != Some(i) {
                return Err(invalid(
                    "the copper layers are not in the order of their Ids",
                ));
            }
            if lay.attribute("Type") == Some("Plane") {
                self.planes.insert(i);
                self.notes.add(
                    Severity::Dropped,
                    format!(
                        "the copper of plane layer {} is omitted: DipTrace does not save it",
                        self.text(lay, "Name")
                    ),
                );
            }
        }
        self.on = Drawn {
            copper: copper.len(),
        };
        let last = copper.len().saturating_sub(1);
        let places = self.stack(copper.len());
        let name = |i: usize| {
            copper
                .get(i)
                .map(|lay| self.text(lay, "Name"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Layer {}", i.saturating_add(1)))
        };
        let layer = |name: String, kind: LayerKind, side: Option<Side>| Layer {
            name,
            kind,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        };
        let mut layers: Vec<Layer> = places
            .iter()
            .enumerate()
            .map(|(i, place)| Layer {
                position: Some(*place),
                ..layer(
                    name(i),
                    LayerKind::Copper,
                    match i {
                        0 => Some(Side::Top),
                        i if i == last => Some(Side::Bottom),
                        _ => None,
                    },
                )
            })
            .collect();
        let silk = LayerKind::Silkscreen;
        layers.push(layer("all copper layers".into(), LayerKind::Copper, None));
        layers.push(layer("Top Silk".into(), silk, Some(Side::Top)));
        layers.push(layer("Bottom Silk".into(), silk, Some(Side::Bottom)));
        self.out.layers = layers;
        self.silk_pen = self
            .tree
            .find(self.board, &["Settings", "LineWidth", "Silk"])
            .and_then(|n| number(&n.text))
            .map(|v| v * self.unit)
            .filter(|v| *v > 1e-6 && *v <= MAX_PLACE);
        self.out.solder_mask_expansion = self
            .tree
            .find(self.board, &["Settings", "SolderMaskSwell"])
            .and_then(|n| number(&n.text))
            .map(|v| v * self.unit)
            .filter(|v| v.abs() <= MAX_PLACE);
        Ok(())
    }

    /// Where each copper layer lies, from the top face of the top copper. The board's thickness
    /// runs from there to the bottom face of the bottom copper; the solder resist is outside.
    fn stack(&mut self, copper: usize) -> Vec<StackPosition> {
        let mut strata = Vec::new();
        for item in self.list("LayerStackItems", "LayerStackItem") {
            let Some(material) = self.tree.find(item, &["Material"]) else {
                continue;
            };
            let Some(thickness) = self.size(material, "Thickness") else {
                // A sheet without thickness adds nothing.
                continue;
            };
            let layer = index(item, "Lay").filter(|i| *i < copper);
            strata.push(Stratum {
                kind: if layer.is_some() {
                    StratumKind::Copper
                } else {
                    StratumKind::Dielectric
                },
                name: self.text(material, "Name"),
                thickness,
                layer,
                material: None,
                dielectric_type: None,
                dielectric_constant: plain(material, "Constant")
                    .filter(|c| layer.is_none() && *c > 0.0),
                loss_tangent: None,
                finish: None,
                color: None,
                locked: false,
            });
        }
        let first = strata.iter().position(|s| s.layer.is_some()).unwrap_or(0);
        let last = strata.iter().rposition(|s| s.layer.is_some()).unwrap_or(0);
        let mut depth = 0.0;
        let mut places = Vec::new();
        let mut in_order = true;
        for (i, sheet) in strata.iter_mut().enumerate() {
            if i < first || i > last {
                sheet.kind = StratumKind::SolderMask;
                continue;
            }
            if let Some(layer) = sheet.layer {
                in_order &= layer == places.len();
                places.push(StackPosition {
                    depth,
                    thickness: sheet.thickness,
                });
            }
            depth += sheet.thickness;
        }
        if in_order && places.len() == copper {
            self.out.thickness = Some(depth);
            self.out.strata = strata;
            return places;
        }
        self.notes.add(
            Severity::Warning,
            "the file's layer stack does not name each copper layer once, from top to bottom: a \
             board 1.6 mm thick with evenly spaced copper is assumed",
        );
        self.out.thickness = Some(BOARD_THICKNESS);
        let gaps = u32::try_from(copper.saturating_sub(1)).unwrap_or(1).max(1);
        let step = (BOARD_THICKNESS - COPPER_THICKNESS) / f64::from(gaps);
        (0..u32::try_from(copper).unwrap_or(0))
            .map(|i| StackPosition {
                depth: step * f64::from(i),
                thickness: COPPER_THICKNESS,
            })
            .collect()
    }

    fn nets(&mut self) {
        let mut classes: Vec<NetClass> = (self.list("NetClasses", "NetClass").into_iter())
            .map(|class| NetClass {
                name: self.text(class, "Name"),
                nets: BTreeSet::new(),
            })
            .collect();
        for net in self.list("Nets", "Net") {
            let Some(id) = net.attribute("Id") else {
                continue;
            };
            let name = Some(self.text(net, "Name"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Net {id}"));
            // The class is a position in the list, not an Id.
            if let Some(class) = index(net, "NetClass").and_then(|i| classes.get_mut(i)) {
                class.nets.insert(name.clone());
            }
            self.nets.insert(id.trim(), name);
        }
        // The first class is DipTrace's own, for every net without another one.
        self.out.net_classes = classes.into_iter().skip(1).collect();
        self.out.nets_stated = true;
    }

    /// The via styles of the board, and the pad styles and patterns of its library.
    fn library(&mut self, root: &'t Node) {
        let copper = self.on.copper;
        self.vias = (self.list("ViaStyles", "ViaStyle").into_iter())
            .map(|style| {
                let (size, hole) = (self.size(style, "Size")?, self.size(style, "HoleSize")?);
                let layers = match (index(style, "Lay1"), index(style, "Lay2")) {
                    (Some(a), Some(b)) => Some((a.min(b), a.max(b)))
                        .filter(|(a, b)| *b < copper && a < b)
                        .filter(|span| *span != (0, copper.saturating_sub(1))),
                    _ => None,
                };
                Some(ViaStyle { size, hole, layers })
            })
            .collect();
        let tree = self.tree;
        let Some(library) = tree.find(root, &["Library", "Library"]) else {
            return;
        };
        if let Some(styles) = tree.find(library, &["PadStyles"]) {
            for style in tree.all(styles, "PadStyle") {
                if let Some(name) = style.attribute("Name") {
                    self.unknown_mask(style);
                    // Every file has an unused style with sizes below zero.
                    self.styles.insert(name, self.pad_style(style));
                }
            }
        }
        if let Some(patterns) = tree.find(library, &["Patterns"]) {
            for pattern in tree.all(patterns, "Pattern") {
                if let Some(name) = pattern.attribute("PatternStyle") {
                    self.patterns.insert(name, pattern);
                }
            }
        }
    }

    /// Says when a pad style asks for a solder mask or paste that no board of ours shows.
    fn unknown_mask(&mut self, style: &'t Node) {
        let Some(mask) = self.tree.find(style, &["MaskPaste"]) else {
            return;
        };
        for name in ["TopMask", "BotMask", "TopPaste", "BotPaste"] {
            let word = mask.attribute(name).unwrap_or("N");
            if !matches!(
                word,
                "N" | "Common" | "Open" | "Tented" | "Solder" | "No Solder"
            ) {
                let what = format!("its value {} is not one we read", words(word));
                self.notes.omit(MASK, &what);
            }
        }
    }

    fn pad_style(&self, style: &'t Node) -> Option<PadStyle> {
        let stack = self.tree.find(style, &["MainStack"])?;
        let w = self.size(stack, "Width")?;
        let h = match stack.attribute("Shape") {
            Some("Fiducial") => w,
            _ => self.size(stack, "Height")?,
        };
        let is_round = (w - h).abs() < 1e-6;
        let shape = match stack.attribute("Shape")? {
            // A fiducial states its width only.
            "Fiducial" | "Ellipse" if is_round => Shape::Plain(PadShape::Round, w, h),
            "Ellipse" => Shape::Drawn(ellipse(w, h)?),
            "Obround" if is_round => Shape::Plain(PadShape::Round, w, h),
            "Obround" => Shape::Plain(PadShape::Oval, w, h),
            "Rectangle" => {
                // The corner is a part of the shorter side, in percent.
                let ratio = plain(stack, "Corner").unwrap_or(0.0) / 100.0;
                if ratio > 0.0 {
                    let radius_ratio = ratio.min(0.5);
                    Shape::Plain(PadShape::RoundedRectangle { radius_ratio }, w, h)
                } else {
                    Shape::Plain(PadShape::Rectangle, w, h)
                }
            }
            "Polygon" => Shape::Drawn(geom::outline(&self.corners(stack)?)?),
            "D-shape" => Shape::Drawn(d_shape(w, h)?),
            _ => return None,
        };
        let is_through = style.attribute("Type") == Some("Through");
        let hole = if is_through {
            let across = self.size(style, "Hole")?;
            Some(match style.attribute("HoleType") {
                Some("Obround") => Hole::slot(self.size(style, "HoleH")?, across, 0.0).0,
                Some("Round") => Hole::Round { diameter: across },
                _ => return None,
            })
        } else {
            None
        };
        let mask = self.tree.find(style, &["MaskPaste"]);
        let word = |name: &str| mask.and_then(|m| m.attribute(name));
        let tented = |name: &str| match word(name) {
            Some("Open") => Some(false),
            Some("Tented") => Some(true),
            _ => None,
        };
        let paste = |name: &str| match word(name) {
            Some("Solder") => Some(true),
            Some("No Solder") => Some(false),
            _ => None,
        };
        Some(PadStyle {
            shape,
            offset: Point {
                x: self.length(stack, "XOff").unwrap_or(0.0),
                y: self.length(stack, "YOff").unwrap_or(0.0),
            },
            hole,
            is_through,
            tented: [tented("TopMask"), tented("BotMask")],
            swell: mask.and_then(|m| self.length(m, "CustomSwell")),
            paste: [paste("TopPaste"), paste("BotPaste")],
            shrink: mask.and_then(|m| self.length(m, "CustomShrink")),
        })
    }

    fn outline(&mut self) -> Result<(), ReadError> {
        let edge = self
            .tree
            .find(self.board, &["BoardOutline"])
            .and_then(|node| self.corners(node))
            .and_then(|corners| geom::outline(&corners))
            .ok_or_else(|| invalid("the board has no readable outline"))?;
        let mut cutouts = Vec::new();
        let mut pieces = Vec::new();
        for shape in self.list("Shapes", "Shape") {
            if shape.attribute("Layer") != Some("Board Cutout") {
                continue;
            }
            let Some(corners) = self.corners(shape) else {
                self.notes.omit(CUTOUT, NO_PLACE);
                continue;
            };
            let kind = shape.attribute("Type").unwrap_or("");
            match closed_shape(kind, &corners, &Place::NONE) {
                Some(contour) => cutouts.push(contour),
                None if matches!(kind, "Line" | "Arc" | "Polyline") => {
                    pieces.extend(open_shape(kind, &corners));
                }
                None => self.notes.omit(CUTOUT, "its shape is not one we read"),
            }
        }
        if pieces.len() > MAX_PIECES {
            return Err(invalid("the board has too many pieces of cutouts"));
        }
        let (closed, open) = geom::close(pieces);
        cutouts.extend(closed);
        for _ in 0..open {
            self.notes.omit(CUTOUT, "it does not close an area");
        }
        self.out.outline = Outline {
            outer: edge,
            cutouts,
        };
        Ok(())
    }

    fn parts(&mut self) -> Result<(), ReadError> {
        for part in self.list("Components", "Component") {
            self.room()?;
            let kind = part.attribute("Type");
            let Some(at) = self.at(part) else {
                self.notes.omit(PART, NO_PLACE);
                continue;
            };
            if kind == Some("Via") {
                let pad = self.tree.find(part, &["Pads", "Pad"]);
                let net = pad.and_then(|pad| self.net(pad));
                self.via(index(part, "ViaStyle"), at, net);
                continue;
            }
            let pattern = part
                .attribute("PatternStyle")
                .and_then(|name| self.patterns.get(name).copied());
            let Some(pattern) = pattern else {
                self.notes.omit(PART, "its pattern is not in the file");
                continue;
            };
            let side = match part.attribute("Side") {
                Some("Bottom") => Side::Bottom,
                _ => Side::Top,
            };
            if is_yes(part, "HorzFlip") {
                self.notes.add(
                    Severity::Warning,
                    "a part has DipTrace's HorzFlip mark, which we do not know: it is placed as \
                     if it had none",
                );
            }
            let place = Place {
                at,
                turn_deg: degrees(part, "Angle"),
                mirrored: side == Side::Bottom,
            };
            // Free pads, mounting holes, and fiducials are no parts of their own.
            let owner = kind
                .is_none()
                .then(|| self.place_part(part, pattern, &place, side));
            if owner.is_some() {
                self.part_names(part, pattern, &place, side);
            }
            self.pads(part, pattern, &place, side, owner.as_deref());
            self.pattern_drawings(pattern, &place, side, owner.as_deref())?;
        }
        Ok(())
    }

    /// Adds the part and gives back its designator.
    fn place_part(
        &mut self,
        part: &'t Node,
        pattern: &'t Node,
        place: &Place,
        side: Side,
    ) -> String {
        let designator = Some(self.text(part, "RefDes"))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("Part {}", self.out.components.len().saturating_add(1)));
        let mut properties = BTreeMap::new();
        for name in ["Name", "Manufacturer", "Datasheet"] {
            let value = self.text(part, name);
            if !value.is_empty() {
                properties.insert(name.to_owned(), value);
            }
        }
        let model = self.tree.find(pattern, &["Model3D"]);
        let mut height = None;
        if let Some(model) = model {
            let file = self.tree.find(model, &["Filename", "Path"]);
            if let Some(file) = file.map(|f| words(&f.text)).filter(|f| !f.is_empty()) {
                // The file names a place on the designer's computer; its name is enough.
                let name = file.rsplit(['/', '\\']).next().unwrap_or(&file);
                properties.insert("3D model".to_owned(), name.to_owned());
            }
            if model.attribute("Type") == Some("Outline") {
                height = self.size(model, "AutoHeight");
            }
        }
        self.out.components.push(Placement {
            designator: designator.clone(),
            footprint: self.text(pattern, "Name"),
            at: place.at,
            // DipTrace mirrors a bottom part left to right, the neutral model top to bottom:
            // half a turn apart.
            rotation_deg: geom::tidy_turn(match side {
                Side::Top => place.turn_deg,
                Side::Bottom => place.turn_deg + 180.0,
            }),
            side,
            models: Vec::new(),
            models_hidden: false,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: self.text(part, "Value"),
            fitted: true,
            height,
            properties,
        });
        designator
    }

    fn pads(
        &mut self,
        part: &'t Node,
        pattern: &'t Node,
        place: &Place,
        side: Side,
        owner: Option<&str>,
    ) {
        let tree = self.tree;
        let mut nets: HashMap<&str, Option<String>> = HashMap::new();
        if let Some(pads) = tree.find(part, &["Pads"]) {
            for pad in tree.all(pads, "Pad") {
                if let Some(id) = pad.attribute("Id") {
                    nets.insert(id, self.net(pad));
                }
            }
        }
        let default = tree
            .find(pattern, &["DefPad"])
            .and_then(|d| d.attribute("Style"));
        if let Some(pads) = tree.find(pattern, &["Pads"]) {
            for pad in tree.all(pads, "Pad") {
                let own = if is_yes(pad, "DefStyle") {
                    default
                } else {
                    pad.attribute("Style").or(default)
                };
                let net = (pad.attribute("Id"))
                    .and_then(|id| nets.get(id).cloned())
                    .flatten();
                let Some(at) = self.at(pad) else {
                    self.notes.omit(PAD, NO_PLACE);
                    continue;
                };
                let Some(style) = own.and_then(|name| self.styles.get(name)?.as_ref()) else {
                    self.notes.omit(PAD, "its style is not one we read");
                    continue;
                };
                let face = match pad.attribute("Side") {
                    Some("Bottom") => other(side),
                    _ => side,
                };
                let number = Some(self.text(pad, "Number"));
                let turn = degrees(pad, "Angle");
                let (item, paste) =
                    pad_item(style, at, turn, place, face, self.on, (number, net, owner));
                let index = self.out.copper.len();
                if let Some(paste) = paste {
                    self.out.pad_paste.insert(index, paste);
                }
                self.out.copper.push(item);
            }
        }
        if let Some(holes) = tree.find(pattern, &["Holes"]) {
            for hole in tree.all(holes, "Hole") {
                let (Some(at), Some(drill)) = (self.at(hole), self.size(hole, "HoleDiam")) else {
                    self.notes.omit(HOLE, NO_PLACE);
                    continue;
                };
                self.out.copper.push(CopperItem::Pad {
                    number: Some(String::new()),
                    net: None,
                    inner: Vec::new(),
                    layer: self.on.all_copper(),
                    at: place.point(at),
                    shape: PadShape::Round,
                    size_x: drill,
                    size_y: drill,
                    bottom: None,
                    rotation_deg: 0.0,
                    hole: Some(Hole::Round { diameter: drill }),
                    plated: false,
                    owner: owner.map(str::to_owned),
                    tented: [None, None],
                    mask_expansion: [None, None],
                });
            }
        }
    }

    fn via(&mut self, style: Option<usize>, at: Point, net: Option<String>) {
        let Some(style) = style.and_then(|i| self.vias.get(i)?.as_ref()) else {
            self.notes.omit(VIA, "its style is not in the file");
            return;
        };
        self.out.copper.push(CopperItem::Via {
            protection: ViaProtection::default(),
            net,
            at,
            diameter: style.size.max(style.hole),
            drill: style.hole,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: style.layers,
        });
    }

    /// Tracks and vias. A piece's layer, width, and arc stand on the point where it ends. The
    /// mark of a via is left on points where nothing changes, so it is a via only where pieces
    /// on two layers meet, and two traces meet only where the file joins one of them to something
    /// (plan.md, "Vias").
    fn traces(&mut self) -> Result<(), ReadError> {
        let tree = self.tree;
        // A via that the file also lists as an object, or a pad with a hole, is there already.
        let drilled: BTreeSet<(i64, i64)> = (self.out.copper.iter())
            .filter_map(|item| match item {
                CopperItem::Via { at, .. }
                | CopperItem::Pad {
                    at, hole: Some(_), ..
                }
                | CopperItem::PolygonPad {
                    at, hole: Some(_), ..
                } => Some(cell(*at)),
                _ => None,
            })
            .collect();
        for net in self.list("Nets", "Net") {
            let name = net
                .attribute("Id")
                .and_then(|id| self.nets.get(id.trim()).cloned());
            let mut meeting: BTreeMap<(i64, i64), Meeting> = BTreeMap::new();
            let Some(traces) = tree.find(net, &["Traces"]) else {
                continue;
            };
            for trace in tree.all(traces, "Trace") {
                self.room()?;
                self.trace(trace, name.as_deref(), &mut meeting);
            }
            for (cell, place) in meeting {
                let is_via = place.is_joined && place.layers.len() > 1 && !drilled.contains(&cell);
                if let (Some(style), true) = (place.style, is_via) {
                    self.via(Some(style), place.at, name.clone());
                }
            }
        }
        Ok(())
    }

    fn trace(
        &mut self,
        trace: &'t Node,
        net: Option<&str>,
        meeting: &mut BTreeMap<(i64, i64), Meeting>,
    ) {
        let tree = self.tree;
        let Some(points) = tree.find(trace, &["Points"]) else {
            return;
        };
        let points: Vec<&Node> = tree.all(points, "Point").collect();
        for (i, point) in points.iter().enumerate() {
            let Some(at) = self.at(point) else { continue };
            let next = points.get(i.saturating_add(1));
            let place = meeting.entry(cell(at)).or_insert_with(|| Meeting::new(at));
            let before = (i > 0).then(|| index(point, "Lay")).flatten();
            let after = next.and_then(|next| index(next, "Lay"));
            place.layers.extend(before);
            place.layers.extend(after);
            let end = match (i, next) {
                (0, _) => Some("Connected1"),
                (_, None) => Some("Connected2"),
                _ => None,
            };
            let is_linked =
                end.is_some_and(|end| !matches!(trace.attribute(end), None | Some("Free")));
            place.is_joined |= is_linked || (end.is_none() && before != after);
            place.style = place.style.or_else(|| index(point, "ViaStyle"));
        }
        let mut rest = points.iter();
        let mut from = rest.next().and_then(|p| self.at(p));
        while let Some(point) = rest.next() {
            let end = if is_yes(point, "Arc") {
                rest.next()
            } else {
                None
            };
            let to = self.at(end.unwrap_or(point));
            let start = std::mem::replace(&mut from, to);
            if point.attribute("Jumper").is_some_and(|j| j != "0") {
                self.notes.omit(TRACK, "it is a jumper wire, not copper");
                continue;
            }
            let (Some(start), Some(to)) = (start, to) else {
                self.notes.omit(TRACK, NO_PLACE);
                continue;
            };
            let Some(width) = self.size(point, "Width") else {
                self.notes.omit(TRACK, "it has no width");
                continue;
            };
            let Some(layer) = index(point, "Lay").filter(|l| *l < self.on.copper) else {
                self.notes.omit(TRACK, NO_LAYER);
                continue;
            };
            let corners = match end {
                Some(_) => match self.at(point) {
                    Some(middle) => vec![(start, false), (middle, true), (to, false)],
                    None => vec![(start, false), (to, false)],
                },
                None => vec![(start, false), (to, false)],
            };
            for piece in geom::path(&corners, false) {
                let net = net.map(str::to_owned);
                self.out.copper.push(track(piece, layer, width, net));
            }
        }
    }

    /// The pours: their boundaries, their settings, and the copper that DipTrace saved for them.
    fn pours(&mut self) -> Result<(), ReadError> {
        let mut without_copper = 0usize;
        let pours = self.list("CopperPours", "CopperPour");
        let packed = self.tree.find(self.board, &["CopperPourFillsZ"]);
        let mut fills = Vec::new();
        if let Some(packed) = packed {
            fills = (!packed.is_cut)
                .then(|| fill::unpack(&packed.text, pours.len()))
                .flatten()
                .unwrap_or_else(|| {
                    self.notes.add(
                        Severity::Warning,
                        "the saved copper of the pours is not in the form we read",
                    );
                    Vec::new()
                });
        }
        let mut fills = fills.into_iter();
        let mut limits = Limits::default();
        for pour in pours {
            self.room()?;
            let fill = fills.next().unwrap_or_default();
            let outline = self.corners(pour).and_then(|c| geom::outline(&c));
            let Some(outline) = outline else {
                self.notes.omit(POUR, NO_PLACE);
                continue;
            };
            let Some(layer) = index(pour, "Lay").filter(|l| *l < self.on.copper) else {
                self.notes.omit(POUR, NO_LAYER);
                continue;
            };
            let net = self.net(pour);
            let width = self.size(pour, "LineWidth");
            let copper = self.pour_copper(&fill, width, layer, net.as_deref(), &mut limits);
            let is_filled = !copper.is_empty();
            if !is_filled {
                without_copper = without_copper.saturating_add(1);
            }
            let clearance = if is_yes(pour, "UseNetClearance") {
                None
            } else {
                self.size(pour, "Clearance")
            };
            let spoke_width = self.size(pour, "SpokeWidth");
            let spokes = match pour.attribute("Spoke") {
                Some(text) if text.starts_with('2') => Some(2),
                Some(text) if text.starts_with('4') => Some(4),
                _ => None,
            };
            let thermal = match (spokes, clearance, spoke_width) {
                _ if pour.attribute("Spoke") == Some("Direct") => Some(PourThermal::Solid),
                (Some(spoke_count), Some(gap), Some(spoke_width)) => Some(PourThermal::Relief {
                    gap,
                    spoke_width,
                    spoke_count,
                }),
                _ => None,
            };
            let kind = pour.attribute("Type").unwrap_or("");
            let turn = match kind {
                "Cross 90" => Some(0.0),
                "Cross 45" => Some(45.0),
                _ => None,
            };
            if turn.is_none() && kind != "Solid" {
                self.notes.add(
                    Severity::Warning,
                    format!(
                        "a copper pour is filled with lines ({}): its saved copper is read, but \
                         a program that fills it again makes it solid",
                        words(kind)
                    ),
                );
            }
            let settings = PourSettings {
                locked: is_yes(pour, "Locked"),
                thermal_gap: clearance,
                spoke_width,
                hatch: (turn.zip(width).zip(self.size(pour, "LineSpacing")))
                    .map(|((turn, width), gap)| [width, gap, turn]),
                ..PourSettings::default()
            };
            (self.out.zone_settings.pours).insert(self.out.pours.len(), settings);
            self.out.pours.push(Pour {
                outline,
                layers: BTreeSet::from([layer]),
                net,
                fill: PourFill::Solid,
                copper,
                clearance,
                thermal,
                min_width: width,
                islands: None,
                priority: None,
            });
        }
        if without_copper > 0 {
            let left_out = format!(
                "the filled copper of {without_copper} copper pour(s) is omitted: it is not in the \
                 file. Fill the pours in DipTrace and save the board again"
            );
            let kept = format!(
                "DipTrace: {without_copper} copper pour(s) come without their filled copper, \
                 which is not in the file: fill the zones"
            );
            let read = self.notes.add(Severity::Dropped, left_out);
            self.out.zone_settings.unfilled_read_notes.insert(read);
            (self.out.zone_settings.unfilled_kept_notes).insert(kept.clone());
            self.out.pour_notes.push(board_model::Note {
                severity: Severity::Warning,
                message: kept,
            });
        }
        Ok(())
    }

    /// Adds what DipTrace draws for a pour, merged into areas, and gives back their indexes.
    fn pour_copper(
        &mut self,
        fill: &fill::Fill,
        width: Option<f64>,
        layer: usize,
        net: Option<&str>,
        limits: &mut Limits,
    ) -> Vec<usize> {
        let unit = self.unit;
        let Some(width) = width.filter(|_| !fill.lines.is_empty() || !fill.edges.is_empty()) else {
            return Vec::new();
        };
        let mm = |p: &Point| Point {
            x: p.x * unit,
            y: p.y * unit,
        };
        let lines: Vec<(Point, Point)> = fill.lines.iter().map(|(a, b)| (mm(a), mm(b))).collect();
        let mut runs: Vec<(Vec<Point>, f64)> = (fill.edges.iter())
            .map(|edge| (edge.iter().map(mm).collect(), width))
            .collect();
        let edges: Vec<(Point, Point)> = (runs.iter())
            .flat_map(|(run, _)| run.windows(2))
            .filter_map(|pair| match pair {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
            .collect();
        runs.extend(lines.iter().map(|(a, b)| (vec![*a, *b], width)));
        let mut spokes: Vec<(Vec<Point>, f64)> = (fill.spokes.iter())
            .map(|(a, b, width)| (vec![mm(a), mm(b)], width * unit))
            .collect();
        spokes.sort_by(|a, b| a.1.total_cmp(&b.1));
        limits.spokes = limits.spokes.saturating_add(spokes.len());
        runs.extend(spokes);
        let by = width / 2.0;
        let is_plain = runs
            .iter()
            .all(|(run, _)| (run.iter()).all(|p| p.x.abs() <= MAX_PLACE && p.y.abs() <= MAX_PLACE))
            && limits.spokes <= MAX_SPOKES
            && limits.lines.allows_lines(&lines, by)
            && limits.edges.allows_lines(&edges, by);
        let Some(pieces) = is_plain.then(|| widen::draw(&runs)).flatten() else {
            self.notes.add(
                Severity::Warning,
                "the saved copper of a pour is too large or too tangled to read",
            );
            return Vec::new();
        };
        let first = self.out.copper.len();
        self.out.copper.extend(
            pieces
                .into_iter()
                .map(|(contour, holes)| CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    net: net.map(str::to_owned),
                }),
        );
        (first..self.out.copper.len()).collect()
    }

    fn shapes(&mut self) -> Result<(), ReadError> {
        for shape in self.list("Shapes", "Shape") {
            if shape.attribute("Layer") != Some("Board Cutout") {
                self.shape(shape, &Place::NONE, Side::Top, None)?;
            }
        }
        Ok(())
    }

    fn pattern_drawings(
        &mut self,
        pattern: &'t Node,
        place: &Place,
        side: Side,
        owner: Option<&str>,
    ) -> Result<(), ReadError> {
        let tree = self.tree;
        if let Some(shapes) = tree.find(pattern, &["Shapes"]) {
            for shape in tree.all(shapes, "Shape") {
                self.shape(shape, place, side, owner)?;
            }
        }
        Ok(())
    }

    /// One drawing of the board, or of a pattern whose part sits on `side`.
    fn shape(
        &mut self,
        shape: &'t Node,
        place: &Place,
        side: Side,
        owner: Option<&str>,
    ) -> Result<(), ReadError> {
        self.room()?;
        let layer = shape.attribute("Layer").unwrap_or("");
        let kind = shape.attribute("Type").unwrap_or("");
        let facing = |face: Side| match side {
            Side::Top => face,
            Side::Bottom => other(face),
        };
        let Some(corners) = self.corners(shape) else {
            self.notes.omit(DRAWING, NO_PLACE);
            return Ok(());
        };
        let target = match layer {
            "Top Silk" => Target::Silk(facing(Side::Top)),
            "Bottom Silk" => Target::Silk(facing(Side::Bottom)),
            "Top Mask" => Target::Mask(facing(Side::Top)),
            "Bottom Mask" => Target::Mask(facing(Side::Bottom)),
            "Top" | "Bottom" => {
                let face = if layer == "Top" {
                    Side::Top
                } else {
                    Side::Bottom
                };
                Target::Copper(vec![self.on.outer(facing(face))])
            }
            "Signal/Plane" if is_yes(shape, "AllLayers") => {
                Target::Copper((0..self.on.copper).collect())
            }
            "Signal/Plane" if index(shape, "LayId").is_some_and(|l| self.planes.contains(&l)) => {
                self.notes.omit(
                    DRAWING,
                    "it is on a plane layer, and no board of ours shows if it is copper there",
                );
                return Ok(());
            }
            "Signal/Plane" => match index(shape, "LayId").filter(|l| *l < self.on.copper) {
                Some(l) if side == Side::Bottom => {
                    Target::Copper(vec![self.on.bottom_copper().saturating_sub(l)])
                }
                Some(l) => Target::Copper(vec![l]),
                None => {
                    self.notes.omit(DRAWING, NO_LAYER);
                    return Ok(());
                }
            },
            other => {
                let kind = if kind == "Text" { TEXT } else { DRAWING };
                self.notes.omit(
                    kind,
                    &format!("it is on {}, which we do not draw", words(other)),
                );
                return Ok(());
            }
        };
        if kind == "Text" {
            self.shape_text(shape, &corners, place, &target);
            return Ok(());
        }
        // A drawing without a width of its own has the width of its layer.
        let width = self.size(shape, "LineWidth").or_else(|| match target {
            Target::Silk(_) => self.silk_pen,
            _ => None,
        });
        let filled = matches!(kind, "FillRect" | "FillObround" | "Polygon");
        let area = closed_shape(kind, &corners, place);
        if filled {
            let Some(contour) = area else {
                self.notes.omit(DRAWING, NO_PLACE);
                return Ok(());
            };
            self.area(contour, &target, shape, owner);
            return Ok(());
        }
        let pieces = match (area, kind) {
            (Some(contour), "Rectangle" | "Obround") => contour.segments,
            (_, "Line" | "Arc" | "Polyline") => {
                let placed: Vec<Corner> =
                    corners.iter().map(|(p, m)| (place.point(*p), *m)).collect();
                open_shape(kind, &placed)
            }
            _ => {
                let what = format!("its kind ({}) is not one we read", words(kind));
                self.notes.omit(DRAWING, &what);
                return Ok(());
            }
        };
        let Some(width) = width else {
            self.notes.omit(DRAWING, "it has no line width");
            return Ok(());
        };
        match target {
            Target::Silk(face) => {
                let layer = self.on.silk(face);
                let owner = owner.map(str::to_owned);
                self.out.graphics.extend(
                    pieces
                        .into_iter()
                        .map(|piece| stroke(piece, layer, width, owner.clone())),
                );
            }
            Target::Copper(layers) => {
                let net = self.net(shape);
                for layer in layers {
                    let items = pieces.iter().cloned();
                    self.out
                        .copper
                        .extend(items.map(|piece| track(piece, layer, width, net.clone())));
                }
            }
            Target::Mask(_) => {
                self.notes
                    .omit(DRAWING, "it is a line on the solder mask, not an area");
            }
        }
        Ok(())
    }

    fn area(&mut self, contour: Contour, target: &Target, shape: &Node, owner: Option<&str>) {
        match target {
            Target::Silk(face) => self.out.graphics.push(Graphic::Area {
                layer: self.on.silk(*face),
                contour,
                holes: Vec::new(),
                owner: owner.map(str::to_owned),
            }),
            Target::Mask(side) => self.out.mask_openings.push(MaskOpening {
                side: *side,
                contour,
                holes: Vec::new(),
            }),
            Target::Copper(layers) => {
                let net = self.net(shape);
                (self.out.copper).extend(layers.iter().map(|layer| CopperItem::Region {
                    layer: *layer,
                    contour: contour.clone(),
                    holes: Vec::new(),
                    net: net.clone(),
                }));
            }
        }
    }

    fn shape_text(&mut self, shape: &'t Node, corners: &[Corner], place: &Place, target: &Target) {
        let (layers, face) = match target {
            Target::Silk(face) => (vec![self.on.silk(*face)], *face),
            Target::Copper(layers) => {
                let bottom = layers.first() == Some(&self.on.bottom_copper());
                (
                    layers.clone(),
                    if bottom { Side::Bottom } else { Side::Top },
                )
            }
            Target::Mask(_) => {
                self.notes.omit(TEXT, "it is on the solder mask");
                return;
            }
        };
        let points = plain(shape, "FontSizeFloat").or_else(|| plain(shape, "FontSize"));
        let (Some((at, _)), Some(points)) =
            (corners.first(), points.filter(|p| *p > 0.0 && *p < 1e4))
        else {
            self.notes.omit(TEXT, NO_PLACE);
            return;
        };
        let long = (self.tree.find(shape, &["TextLines"]).into_iter())
            .flat_map(|list| self.tree.all(list, "TextLine"))
            .any(|line| line.is_cut);
        if long {
            self.notes.omit(TEXT, "it is too long");
            return;
        }
        let lines: Vec<&str> = (self.tree.find(shape, &["TextLines"]).into_iter())
            .flat_map(|list| self.tree.all(list, "TextLine"))
            .map(|line| line.text.as_str())
            .collect();
        let content = lines.join("\n");
        if content.trim().is_empty() {
            return;
        }
        // Below zero the pen follows the size of the font; above, it is a width of its own.
        let pen = self
            .size(shape, "FontWidth")
            .unwrap_or(points * PEN_PER_POINT);
        let font = if is_yes(shape, "FontVector") {
            TextFont::Stroke {
                width: pen,
                font: StrokeFont::Default,
            }
        } else {
            TextFont::TrueType {
                name: self.text(shape, "FontName"),
                bold: false,
                italic: false,
            }
        };
        let height = points * CAPITAL_PER_POINT;
        let half = self
            .size(shape, "TextHeight")
            .unwrap_or(points * BOX_PER_POINT * f64::from(u32::try_from(lines.len()).unwrap_or(1)))
            / 2.0;
        let scale = plain(shape, "FontScale").filter(|s| *s > 0.0 && (s - 1.0).abs() > 1e-6);
        let mirrored = face == Side::Bottom;
        let angle = geom::tidy_turn(place.turn_deg + degrees(shape, "Angle"));
        let at = hung(place.point(*at), angle, half, shape.attribute("VertAlign"));
        for layer in layers {
            self.out.texts.push(Text {
                knockout: is_yes(shape, "Inverted"),
                knockout_margin: None,
                knockout_shape: None,
                knockout_frame: None,
                layer,
                at,
                content: content.clone(),
                height,
                width: scale.map(|s| s * height),
                rotation_deg: angle,
                mirrored,
                anchor: TextAnchor {
                    horizontal: across(shape.attribute("HorzAlign")),
                    vertical: VerticalAnchor::Center,
                },
                line_pitch: None,
                wrap_width: None,
                font: font.clone(),
                component: None,
            });
        }
    }

    /// The name, value, and so on that DipTrace prints beside a part (plan.md, "Names beside
    /// parts").
    fn part_names(&mut self, part: &'t Node, pattern: &'t Node, place: &Place, side: Side) {
        let tree = self.tree;
        let Some(rules) = tree.find(self.board, &["Settings", "Markings"]) else {
            return;
        };
        let turns = self.text(rules, "CompRotate") == "Y";
        let turn = if turns { place.turn_deg } else { 0.0 };
        // Half of the part's box, seen along the axes that its texts follow.
        let half = |name: &str| self.length(pattern, name).unwrap_or(0.0).abs() / 2.0;
        let (mut w, mut h) = (half("Width"), half("Height"));
        if !turns {
            let (sin, cos) = place.turn_deg.to_radians().sin_cos();
            (w, h) = (
                (w * cos).abs() + (h * sin).abs(),
                (w * sin).abs() + (h * cos).abs(),
            );
        }
        // The size that a part states holds only when it has a font of its own.
        let own = is_yes(part, "CustomMarkingFont")
            .then(|| plain(part, "MarkingFontSizeFloat"))
            .flatten();
        let global = |name: &str| tree.find(rules, &[name]).and_then(|n| number(&n.text));
        let Some(points) = own
            .or_else(|| global("FontSizeFloat"))
            .or_else(|| global("FontSize"))
            .filter(|p| *p > 0.0 && *p < 1e4)
        else {
            return;
        };
        let line = points * BOX_PER_POINT / 2.0;
        let mut has_side_text = false;
        for field in [
            "RefDes",
            "Name",
            "Value",
            "Pattern",
            "Manufacturer",
            "Datasheet",
        ] {
            let content = if field == "Pattern" {
                self.text(pattern, "Name")
            } else {
                self.text(part, field)
            };
            let marking = format!("{field}Marking");
            let rule = format!("{field}Global");
            let mark = (tree.children(part).find(|n| n.name == marking))
                .and_then(|mark| tree.find(mark, &["Silk"]));
            let rule = tree.children(rules).find(|n| n.name == rule);
            let (Some(mark), Some(rule)) = (mark, rule) else {
                continue;
            };
            let either = |name: &str, rule_name: &str| match mark.attribute(name) {
                None | Some("Common") => rule.attribute(rule_name).unwrap_or(""),
                Some(own) => own,
            };
            match either("Show", "SilkShow") {
                _ if content.is_empty() => continue,
                "Show" => {}
                "Hide" => continue,
                _ => {
                    self.notes
                        .omit(NAME, "the board does not say if it is printed");
                    continue;
                }
            }
            let align = either("Align", "SilkAlign");
            let anchor = match align {
                "Position" => across(mark.attribute("Horz")),
                "Corner" => HorizontalAnchor::Left,
                _ => HorizontalAnchor::Center,
            };
            let (x, y, own_turn) = match align {
                "Position" => {
                    let Some(at) = self.at(mark) else {
                        self.notes.omit(NAME, NO_PLACE);
                        continue;
                    };
                    (at.x, at.y, degrees(mark, "Angle"))
                }
                "Top" | "Auto" => (0.0, h + line, 0.0),
                "Bottom" => (0.0, -h - line, 0.0),
                "Left" => (-w - line, 0.0, 90.0),
                "Right" => (w + line, 0.0, 270.0),
                "Center" => (0.0, 0.0, 0.0),
                "Corner" => (w, h + line, 0.0),
                other => {
                    let what = format!("its place ({}) is not one we read", words(other));
                    self.notes.omit(NAME, &what);
                    continue;
                }
            };
            if align != "Position" && std::mem::replace(&mut has_side_text, true) {
                self.notes
                    .omit(NAME, "no board of ours shows two of them beside one part");
                continue;
            }
            // The place turns with the part, but a part on the bottom does not mirror it.
            let around = Place {
                at: place.at,
                turn_deg: turn,
                mirrored: false,
            };
            let angle = geom::tidy_turn(turn + own_turn);
            let mut at = around.point(Point { x, y });
            if align == "Position" {
                at = hung(at, angle, line, mark.attribute("Vert"));
            }
            let pen = global("FontWidth")
                .filter(|w| *w > 0.0)
                .map_or(points * PEN_PER_POINT, |w| w * self.unit);
            let font = if self.text(rules, "FontVector") == "N" {
                TextFont::TrueType {
                    name: self.text(rules, "FontName"),
                    bold: false,
                    italic: false,
                }
            } else {
                TextFont::Stroke {
                    width: pen,
                    font: StrokeFont::Default,
                }
            };
            let height = points * CAPITAL_PER_POINT;
            self.out.texts.push(Text {
                knockout: false,
                knockout_margin: None,
                knockout_shape: None,
                knockout_frame: None,
                layer: self.on.silk(side),
                at,
                content,
                height,
                width: global("FontScale")
                    .filter(|s| *s > 0.0 && (s - 1.0).abs() > 1e-6)
                    .map(|s| s * height),
                rotation_deg: angle,
                mirrored: side == Side::Bottom,
                anchor: TextAnchor {
                    horizontal: anchor,
                    vertical: VerticalAnchor::Center,
                },
                line_pitch: None,
                wrap_width: None,
                font,
                component: self.out.components.len().checked_sub(1),
            });
        }
    }

    /// Lists of the board that this reader leaves out whole.
    fn left_out(&mut self) {
        for (list, item, what) in [
            ("Dimensions", "Dimension", "dimensions are not read"),
            ("Tables", "Table", "tables are not read"),
            (
                "DifferentialPairs",
                "DifferentialPair",
                "differential pairs are not read",
            ),
        ] {
            for _ in self.list(list, item) {
                self.notes.omit(LIST, what);
            }
        }
        let texts = self.out.texts.iter();
        if texts
            .clone()
            .any(|t| matches!(t.font, TextFont::Stroke { .. }))
        {
            self.notes.add(
                Severity::Info,
                "texts in DipTrace's own line font are drawn in ours: their height and pen are \
                 the file's, the letters' widths are close to it",
            );
        }
    }
}

/// What is left for merging the pours of one board: a file made for it could take hours.
#[derive(Default)]
struct Limits {
    lines: Widening,
    edges: Widening,
    spokes: usize,
}

fn across(word: Option<&str>) -> HorizontalAnchor {
    match word {
        Some("Center") => HorizontalAnchor::Center,
        Some("Right") => HorizontalAnchor::Right,
        _ => HorizontalAnchor::Left,
    }
}

/// The middle of a text that hangs on its place by the top or bottom of its box, `half` a box
/// away.
fn hung(at: Point, turn_deg: f64, half: f64, word: Option<&str>) -> Point {
    let up = match word {
        Some("Center") => 0.0,
        Some("Bottom") => half,
        _ => -half,
    };
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    Point {
        x: at.x - up * sin,
        y: at.y + up * cos,
    }
}

/// What a drawing is on.
enum Target {
    Silk(Side),
    Mask(Side),
    Copper(Vec<usize>),
}

/// The pieces of one net's traces that meet at a place.
struct Meeting {
    at: Point,
    /// Whether one trace goes on here on another layer, or a trace ends here joined to something.
    is_joined: bool,
    layers: BTreeSet<usize>,
    style: Option<usize>,
}

impl Meeting {
    fn new(at: Point) -> Self {
        Self {
            at,
            is_joined: false,
            layers: BTreeSet::new(),
            style: None,
        }
    }
}

/// The cell of a place: two points that only rounding keeps apart are in one, but for the few
/// that a cell's edge runs between.
#[allow(clippy::cast_possible_truncation)]
fn cell(at: Point) -> (i64, i64) {
    // MAX_PLACE keeps these far inside the range of an i64.
    let cell = |v: f64| (v / 0.01).round() as i64;
    (cell(at.x), cell(at.y))
}

fn track(piece: Segment, layer: usize, width: f64, net: Option<String>) -> CopperItem {
    match piece {
        Segment::Line { from, to } => CopperItem::Track {
            layer,
            from,
            to,
            width,
            net,
        },
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => {
            let (start_deg, end_deg) = counter_clockwise(start_deg, end_deg, clockwise);
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                net,
            }
        }
    }
}

fn stroke(piece: Segment, layer: usize, width: f64, owner: Option<String>) -> Graphic {
    match piece {
        Segment::Line { from, to } => Graphic::Line {
            layer,
            from,
            to,
            width,
            owner,
        },
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => {
            let (start_deg, end_deg) = counter_clockwise(start_deg, end_deg, clockwise);
            Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner,
            }
        }
    }
}

fn counter_clockwise(start: f64, end: f64, clockwise: bool) -> (f64, f64) {
    if clockwise {
        (end, start)
    } else {
        (start, end)
    }
}

/// The pieces of a line, an arc, or a run of lines.
fn open_shape(kind: &str, corners: &[Corner]) -> Vec<Segment> {
    match (kind, corners) {
        ("Arc", [(a, _), (m, _), (b, _)]) => {
            geom::path(&[(*a, false), (*m, true), (*b, false)], false)
        }
        ("Arc", _) => Vec::new(),
        _ => geom::path(
            &corners.iter().map(|(p, _)| (*p, false)).collect::<Vec<_>>(),
            false,
        ),
    }
}

/// The outline of a shape that closes an area: a box or slot shape between two opposite corners,
/// a polygon, or a run of lines that comes back to its start.
fn closed_shape(kind: &str, corners: &[Corner], place: &Place) -> Option<Contour> {
    let points: Vec<Point> = corners.iter().map(|(p, _)| *p).collect();
    let placed =
        |points: &[Point]| -> Vec<Point> { points.iter().map(|p| place.point(*p)).collect() };
    match (kind, points.as_slice()) {
        ("Rectangle" | "FillRect", [a, b]) => {
            let (low, high) = geom::span(*a, *b);
            let corner = |x, y| Point { x, y };
            geom::polygon(&placed(&[
                low,
                corner(high.x, low.y),
                high,
                corner(low.x, high.y),
            ]))
        }
        ("Obround" | "FillObround", [a, b]) => {
            let (low, high) = geom::span(*a, *b);
            let (w, h) = (high.x - low.x, high.y - low.y);
            let middle = place.point(Point {
                x: low.x + w / 2.0,
                y: low.y + h / 2.0,
            });
            (w > 1e-6 && h > 1e-6)
                .then(|| board_model::pad_outline(PadShape::Oval, w, h, middle, place.turn(0.0)))
        }
        ("Polygon", _) => geom::polygon(&placed(&points)),
        ("Polyline", [first, .., last]) if points.len() > 3 => (distance(*first, *last)
            <= geom::SAME_POINT)
            .then(|| geom::polygon(&placed(&points)))
            .flatten(),
        _ => None,
    }
}

/// An ellipse as 48 straight sides, whose corners are on it.
fn ellipse(w: f64, h: f64) -> Option<Contour> {
    let points: Vec<Point> = (0..48u8)
        .map(|i| {
            let (sin, cos) = (f64::from(i) * 7.5).to_radians().sin_cos();
            Point {
                x: w / 2.0 * cos,
                y: h / 2.0 * sin,
            }
        })
        .collect();
    geom::polygon(&points)
}

/// A D-shape: a half circle over the whole width on top of straight sides. `None` when the pad
/// is too low for its half circle: no board of ours shows that one.
fn d_shape(w: f64, h: f64) -> Option<Contour> {
    let (x, y) = (w / 2.0, h / 2.0);
    let shoulder = y - x;
    if shoulder < -y {
        return None;
    }
    let corner = |x, y| (Point { x, y }, false);
    geom::outline(&[
        corner(-x, -y),
        corner(x, -y),
        corner(x, shoulder),
        (Point { x: 0.0, y }, true),
        corner(-x, shoulder),
    ])
}

fn moved(contour: &Contour, map: impl Fn(Point) -> Point, turn: f64, mirrored: bool) -> Contour {
    let angle = |deg: f64| (if mirrored { 180.0 - deg } else { deg } + turn).rem_euclid(360.0);
    Contour {
        segments: (contour.segments.iter())
            .map(|segment| match *segment {
                Segment::Line { from, to } => Segment::Line {
                    from: map(from),
                    to: map(to),
                },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise,
                } => Segment::Arc {
                    center: map(center),
                    radius,
                    start_deg: angle(start_deg),
                    end_deg: angle(end_deg),
                    clockwise: clockwise != mirrored,
                },
            })
            .collect(),
    }
}

/// A pad on the board, and its paste when the file states it.
fn pad_item(
    style: &PadStyle,
    at: Point,
    turn: f64,
    place: &Place,
    face: Side,
    on: Drawn,
    (number, net, owner): (Option<String>, Option<String>, Option<&str>),
) -> (CopperItem, Option<PadPaste>) {
    let layer = if style.is_through {
        on.all_copper()
    } else {
        on.outer(face)
    };
    let owner = owner.map(str::to_owned);
    let center = place.point(at);
    let (side, away) = match face {
        Side::Top => (0, 1),
        Side::Bottom => (1, 0),
    };
    // The settings of a style name the sides of the pattern, which a bottom part turns over.
    let faces = |of: [Option<bool>; 2]| if place.mirrored { [of[1], of[0]] } else { of };
    let mut tented = faces(style.tented);
    let mut mask_expansion = [style.swell; 2];
    if !style.is_through {
        // A pad on one face has a mask opening on that face only.
        if let (Some(tented), Some(expansion)) =
            (tented.get_mut(away), mask_expansion.get_mut(away))
        {
            (*tented, *expansion) = (None, None);
        }
    }
    let paste = (!style.is_through)
        .then(|| {
            match (
                faces(style.paste).get(side).copied().flatten(),
                style.shrink,
            ) {
                (Some(false), _) => Some(PadPaste::Off),
                (_, Some(shrink)) => Some(PadPaste::Own(-shrink)),
                _ => None,
            }
        })
        .flatten();
    let turned = place.turn(turn);
    let is_centered = style.offset.x == 0.0 && style.offset.y == 0.0;
    let item = match &style.shape {
        Shape::Plain(shape, size_x, size_y) if is_centered => CopperItem::Pad {
            number,
            net,
            inner: Vec::new(),
            layer,
            at: center,
            shape: *shape,
            size_x: *size_x,
            size_y: *size_y,
            bottom: None,
            rotation_deg: turned,
            hole: style.hole,
            plated: style.hole.is_some(),
            owner,
            tented,
            mask_expansion,
        },
        shape => {
            let outline = match shape {
                Shape::Plain(shape, x, y) => {
                    board_model::pad_outline(*shape, *x, *y, Point { x: 0.0, y: 0.0 }, 0.0)
                }
                Shape::Drawn(outline) => outline.clone(),
            };
            // The pad's own turn comes first, then the part's.
            let own = Place {
                at,
                turn_deg: turn,
                mirrored: false,
            };
            let map = |p: Point| {
                place.point(own.point(Point {
                    x: p.x + style.offset.x,
                    y: p.y + style.offset.y,
                }))
            };
            CopperItem::PolygonPad {
                number,
                net,
                inner: Vec::new(),
                layer,
                at: center,
                shapes: vec![moved(&outline, map, turned, place.mirrored)],
                bottom: None,
                hole: style.hole.map(|hole| hole.turned(turned)),
                plated: style.hole.is_some(),
                owner,
                tented,
                mask_expansion,
            }
        }
    };
    (item, paste)
}
