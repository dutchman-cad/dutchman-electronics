//! One board of a project, read into the neutral model. Each record's proof is in
//! `docs/librepcb/plan.md`; the comments here name its section.

use crate::{
    bad,
    circuit::{Circuit, Component},
    geometry::{area, closed, contains, corners, distance, is_closed, open, Frame, Vertex, SAME},
    layers::{flipped, Layers, Role, THICKNESS},
    library::{self, BareHole, Drawing, Footprint, HoleSpec, Package, PadForm, PadSpec, Setting},
    notes::Tally,
    rules::{self, Rules},
    sexpr::{is_id, parse, Node},
    texts::{self, Fields},
    Budget, Tree, Version, MAX_FILE_BYTES,
};
use board_model::{
    pad_outline, ColorWords, Contour, CopperItem, Graphic, Hole, Keepout, MarkedItem, MaskOpening,
    Note, PadPaste, PadShape, PadZone, Placement, Point, Pour, PourFill, PourIslands, PourSettings,
    PourThermal, ReadError, ReadOutcome, Segment, Severity, Side, ViaProtection,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// The most pieces of shapes one board may hold after its parts are placed.
const MAX_PIECES: usize = 2_000_000;
/// The most bytes of names copied onto the objects that carry them.
const MAX_NAME_BYTES: usize = 64 * 1024 * 1024;
/// The most bytes of library files one board may use.
const MAX_LIBRARY_BYTES: usize = 128 * 1024 * 1024;
/// The width of a line of a documentation layer to which the file gives none.
const HAIRLINE: f64 = 0.05;
/// How far a hole may lie from the middle of its pad and still count as in the middle.
const CENTERED: f64 = 1e-6;

/// The project around a board.
pub struct Project<'a> {
    pub version: Version,
    pub name: Option<String>,
    pub revision: Option<String>,
    pub circuit: &'a Circuit,
}

impl Project<'_> {
    /// What the fields of a text stand for, on a part or on the board.
    fn fields<'f>(&'f self, part: Option<&'f Component>) -> Fields<'f> {
        Fields {
            part,
            project: self.name.as_deref(),
            version: self.revision.as_deref(),
        }
    }
}

/// A part whose shapes are being placed.
#[derive(Clone, Copy)]
struct Part<'a> {
    index: usize,
    name: &'a str,
}

/// A device's footprint, with what its pads are called and joined to.
#[derive(Clone)]
struct Library {
    package: Rc<Package>,
    device: Rc<library::Device>,
}

struct Reader<'a> {
    tree: &'a dyn Tree,
    project: &'a Project<'a>,
    rules: Rules,
    layers: Layers,
    out: ReadOutcome,
    tally: Tally,
    pieces: Budget,
    names: Budget,
    library: Budget,
    devices: BTreeMap<String, Option<Library>>,
    packages: BTreeMap<String, Option<Rc<Package>>>,
    /// The centers of the parts' pads, by part and pad.
    pads: BTreeMap<(String, String), Point>,
    /// The closed outlines on the outline layer, with their line widths, and the cutouts.
    edges: Vec<(Vec<Vertex>, f64)>,
    cutouts: Vec<Vec<Vertex>>,
    /// Whether each piece of copper has a net we could look up.
    nets_known: bool,
    locks: usize,
}

/// Reads `board.lp` with the files that it needs.
pub fn read(
    bytes: &[u8],
    tree: &dyn Tree,
    project: &Project<'_>,
    mut tally: Tally,
) -> Result<ReadOutcome, ReadError> {
    let root = parse(bytes, "librepcb_board", "board.lp")?;
    let thickness = match root.child("thickness") {
        Some(_) => root.positive("thickness")?,
        None => THICKNESS,
    };
    if !(0.1..=100.0).contains(&thickness) {
        return Err(bad("the board has an unusable thickness"));
    }
    let mut r = Reader {
        tree,
        project,
        rules: rules::read(&root, project.version, &mut tally)?,
        layers: Layers::new(&root, project.version, thickness)?,
        out: ReadOutcome::default(),
        tally,
        pieces: Budget::new(MAX_PIECES, "the board holds too many shapes"),
        names: Budget::new(MAX_NAME_BYTES, "the names of the board take too much room"),
        library: Budget::new(MAX_LIBRARY_BYTES, "the board's library is too large"),
        devices: BTreeMap::new(),
        packages: BTreeMap::new(),
        pads: BTreeMap::new(),
        edges: Vec::new(),
        cutouts: Vec::new(),
        nets_known: true,
        locks: 0,
    };
    r.settings(&root, thickness);
    // Parts first: traces end at their pads.
    for list in root.all("device") {
        r.device(list)?;
    }
    for list in &root.lists {
        match list.name {
            "netsegment" => r.segment(list)?,
            "plane" => r.plane(list)?,
            "polygon" => {
                let drawing = library::polygon(list, &mut r.tally)?;
                r.lock(list)?;
                r.drawing(&drawing, &Frame::BOARD, None)?;
            }
            "circle" => {
                let drawing = library::circle_of(list, &mut r.tally)?;
                r.lock(list)?;
                r.drawing(&drawing, &Frame::BOARD, None)?;
            }
            "hole" => {
                let hole = library::bare_hole(list, project.version, &mut r.tally)?;
                r.bare_hole(&hole, &Frame::BOARD, None)?;
            }
            "zone" => {
                let zone = library::zone(list, &mut r.tally)?;
                r.lock(list)?;
                r.zone(&zone, &Frame::BOARD, None)?;
            }
            "stroke_text" => r.text(list, None)?,
            _ => {}
        }
    }
    Ok(r.finish())
}

impl<'a> Reader<'a> {
    /// The records that are not shapes. Section "Records".
    fn settings(&mut self, root: &Node, thickness: f64) {
        self.tally.others(
            root,
            &[
                "name",
                "default_font",
                "grid",
                "layers",
                "thickness",
                "solder_resist",
                "silkscreen",
                "silkscreen_layers_top",
                "silkscreen_layers_bot",
                "design_rules",
                "design_rule_check",
                "fabrication_output_settings",
                "preferred_footprint_tags",
                "device",
                "netsegment",
                "plane",
                "polygon",
                "circle",
                "hole",
                "zone",
                "stroke_text",
            ],
        );
        let editor = ["grid", "default_font", "preferred_footprint_tags"]
            .into_iter()
            .filter(|name| root.child(name).is_some())
            .count();
        let width = root
            .child("design_rules")
            .is_some_and(|rules| rules.child("default_trace_width").is_some());
        self.tally.dropped(
            editor.saturating_add(usize::from(width)),
            "setting(s) of the editor (grid, font, preferred footprints, width of new traces): omitted",
        );
        self.tally.dropped(
            root.all("fabrication_output_settings").count(),
            "group(s) of export settings: omitted",
        );
        for check in root.all("design_rule_check") {
            self.tally
                .dropped(1, "group(s) of limits of the design check: omitted");
            self.tally.dropped(
                check.all("approved").count(),
                "accepted warning(s) of the design check: omitted",
            );
        }
        if root.child("thickness").is_none() {
            self.tally
                .assumed(1, "board thickness not in the file: 1.6 mm assumed");
        }
        self.tally.info(
            self.layers.copper,
            "copper layer(s) whose depth and thickness are not in the file: 0.035 mm thick and evenly spaced",
        );
        let word = |name: &str| root.get(name).filter(|w| *w != "none").map(str::to_string);
        let (mask, legend) = (word("solder_resist"), word("silkscreen"));
        self.out.board.appearance.color_words = ColorWords {
            names_only: [
                mask.is_some(),
                mask.is_some(),
                legend.is_some(),
                legend.is_some(),
            ],
            top_solder_mask: mask.clone(),
            bottom_solder_mask: mask,
            top_silkscreen: legend.clone(),
            bottom_silkscreen: legend,
        };
        self.out.board.thickness = Some(thickness);
        self.out.board.thickness_assumed = root.child("thickness").is_none();
        self.out.board.solder_mask_expansion = self.rules.mask.fixed();
        self.out.board.net_classes = self.project.circuit.net_classes();
        let board = root.get("name").unwrap_or_default();
        self.out.board.name = match &self.project.name {
            Some(project) if !project.is_empty() => project.clone(),
            _ => board.to_string(),
        };
    }

    fn lock(&mut self, node: &Node) -> Result<(), ReadError> {
        if node.flag("lock")?.unwrap_or(false) {
            self.locks = self.locks.saturating_add(1);
        }
        Ok(())
    }

    // --- parts -------------------------------------------------------------------------------

    /// The package of a device, read once; `None` when the project's library does not have it.
    fn library_of(&mut self, id: &str) -> Result<Option<Library>, ReadError> {
        if let Some(found) = self.devices.get(id) {
            return Ok(found.clone());
        }
        let found = self.load(id)?;
        self.devices.insert(id.to_string(), found.clone());
        Ok(found)
    }

    fn load(&mut self, id: &str) -> Result<Option<Library>, ReadError> {
        // An identifier holds only hexadecimal digits and dashes, so it cannot leave the folder.
        if !is_id(id) {
            return Err(bad("a part names no device"));
        }
        let Some(bytes) = self
            .tree
            .file(&format!("library/dev/{id}/device.lp"), MAX_FILE_BYTES)?
        else {
            return Ok(None);
        };
        self.library.spend(bytes.len())?;
        let device = library::device(&bytes, &mut self.tally)?;
        let package = match self.packages.get(&device.package) {
            Some(known) => known.clone(),
            None => {
                let path = format!("library/pkg/{}/package.lp", device.package);
                let read = match self.tree.file(&path, MAX_FILE_BYTES)? {
                    Some(bytes) => {
                        self.library.spend(bytes.len())?;
                        let version = self.project.version;
                        Some(Rc::new(library::package(&bytes, version, &mut self.tally)?))
                    }
                    None => None,
                };
                self.packages.insert(device.package.clone(), read.clone());
                read
            }
        };
        Ok(package.map(|package| Library {
            package,
            device: Rc::new(device),
        }))
    }

    /// A placed part. Section "Placement".
    fn device(&mut self, node: &Node) -> Result<(), ReadError> {
        self.tally.others(
            node,
            &[
                "lib_device",
                "lib_footprint",
                "lib_3d_model",
                "position",
                "rotation",
                "flip",
                "mirror",
                "lock",
                "glue",
                "stroke_text",
            ],
        );
        let id = node.id()?;
        let project = self.project;
        let Some(component) = project.circuit.components.get(id) else {
            self.tally
                .dropped(1, "part(s) that the circuit does not have: omitted");
            return Ok(());
        };
        let old = project.version == Version::V0_1;
        let flip = node
            .flag(if old { "mirror" } else { "flip" })?
            .unwrap_or(false);
        let stored = node.number("rotation")?;
        // Version 0.1 turns a mirrored part the other way.
        let sign = if old && flip { -1.0 } else { 1.0 };
        let turn = (sign * stored).rem_euclid(360.0);
        let frame = Frame {
            at: node.pair("position")?,
            turn,
            flip,
        };
        let library = self.library_of(node.need("lib_device")?)?;
        let footprint_id = node.need("lib_footprint")?;
        let footprint = library
            .as_ref()
            .and_then(|l| l.package.footprints.get(footprint_id));
        let index = self.out.board.components.len();
        let package = match (&library, footprint) {
            (Some(l), Some(f)) if l.package.footprints.len() > 1 => {
                // The footprints of one package are different shapes.
                format!("{} ({})", l.package.name, f.name)
            }
            (Some(l), _) => l.package.name.clone(),
            (None, _) => String::new(),
        };
        let comment = project
            .fields(Some(component))
            .fill(&component.value, &mut self.tally);
        for text in [&component.name, &package, &comment] {
            self.names.spend(text.len())?;
        }
        for (name, value) in &component.fields {
            self.names.spend(name.len().saturating_add(value.len()))?;
        }
        self.out.board.components.push(Placement {
            designator: component.name.clone(),
            footprint: package,
            at: frame.at,
            // The model turns a bottom part and then flips it about its own X axis (y to -y).
            // LibrePCB turns x to -x first: the same as half a turn more in the model.
            rotation_deg: if flip {
                (turn + 180.0).rem_euclid(360.0)
            } else {
                turn
            },
            side: if flip { Side::Bottom } else { Side::Top },
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment,
            fitted: true,
            height: None,
            properties: component.fields.clone(),
        });
        if node.flag("lock")?.unwrap_or(false) {
            self.out.board.marks.locked.insert(MarkedItem::Part(index));
        }
        if node.flag("glue")?.unwrap_or(false) {
            self.tally
                .dropped(1, "part(s) with a setting for glue: the setting is omitted");
        }
        if !matches!(node.get("lib_3d_model"), None | Some("none")) {
            self.tally.dropped(
                1,
                "part(s) with a 3D model in the project: the model is omitted",
            );
        }
        let part = Part {
            index,
            name: &component.name,
        };
        match (&library, footprint) {
            (Some(library), Some(footprint)) => {
                self.footprint(id, component, library, footprint, &frame, part)?;
            }
            _ => self.tally.dropped(
                1,
                "part(s) whose device, package, or footprint is not in the project's library: their pads and drawings are omitted",
            ),
        }
        for text in node.all("stroke_text") {
            self.text(text, Some((part, component)))?;
        }
        Ok(())
    }

    fn footprint(
        &mut self,
        id: &str,
        component: &Component,
        library: &Library,
        footprint: &Footprint,
        frame: &Frame,
        part: Part<'_>,
    ) -> Result<(), ReadError> {
        for pad in &footprint.pads {
            let package_pad = pad.package_pad.as_deref().unwrap_or_default();
            let number = library
                .package
                .numbers
                .get(package_pad)
                .map(String::as_str)
                .unwrap_or_default();
            // Package pad, device pad, signal of the component, net.
            let net = library
                .device
                .signals
                .get(package_pad)
                .and_then(|signal| component.nets.get(signal))
                .cloned();
            let net = self.net(net.as_deref());
            self.pads
                .insert((id.to_string(), pad.id.clone()), frame.point(pad.at));
            self.pad(pad, frame, Some(part), number, net)?;
        }
        for drawing in &footprint.drawings {
            self.drawing(drawing, frame, Some(part))?;
        }
        for hole in &footprint.holes {
            self.bare_hole(hole, frame, Some(part))?;
        }
        for zone in &footprint.zones {
            self.zone(zone, frame, Some(part))?;
        }
        Ok(())
    }

    /// The name of a net given by its identifier.
    fn net(&mut self, id: Option<&str>) -> Option<String> {
        let id = id.filter(|id| *id != "none")?;
        let name = self.project.circuit.net_name(id).map(str::to_string);
        if name.is_none() {
            self.nets_known = false;
            self.tally.assumed(
                1,
                "object(s) on a net that the circuit does not have: read without a net",
            );
        }
        name
    }

    fn room(&mut self, owner: Option<Part<'_>>, net: Option<&String>) -> Result<(), ReadError> {
        self.pieces.spend(1)?;
        let bytes = owner.map_or(0, |o| o.name.len());
        self.names
            .spend(bytes.saturating_add(net.map_or(0, String::len)))
    }

    // --- pads and holes ----------------------------------------------------------------------

    /// How the mask of each side opens over a shape: covered, and how far past the edge.
    fn mask(&self, setting: Setting, size: f64) -> (Option<bool>, Option<f64>) {
        match setting {
            // One value for all is the board's own rule.
            Setting::Rule if self.rules.mask.fixed().is_some() => (None, None),
            Setting::Rule => (None, Some(self.rules.mask.of(size))),
            Setting::Off => (Some(true), None),
            Setting::Own(n) => (Some(false), Some(n)),
        }
    }

    /// A pad of a part or of the board. Section "Pads".
    fn pad(
        &mut self,
        spec: &PadSpec,
        frame: &Frame,
        part: Option<Part<'_>>,
        number: &str,
        net: Option<String>,
    ) -> Result<(), ReadError> {
        self.room(part, net.as_ref())?;
        let own = frame.inside(spec.at, spec.turn);
        let bottom = spec.bottom != frame.flip;
        let short = spec.width.min(spec.height);
        let mut holes = Vec::new();
        for hole in &spec.holes {
            match drilled(hole, &own) {
                Some(found) => holes.push(found),
                None => self.tally.dropped(
                    1,
                    "bent slot(s) of pads: the hole is omitted, and the pad is kept",
                ),
            }
        }
        let mut holes = holes.into_iter();
        let first = holes.next();
        let layer = if spec.through {
            self.layers.all_copper()
        } else if bottom {
            self.layers.copper.saturating_sub(1)
        } else {
            0
        };
        let (covered, expansion) = self.mask(spec.mask, short);
        let faces = if spec.through {
            [true, true]
        } else {
            [!bottom, bottom]
        };
        let tented = faces.map(|on| covered.filter(|_| on));
        let mask_expansion = faces.map(|on| expansion.filter(|_| on));
        let owner = part.map(|p| p.name.to_string());
        let index = self.out.board.copper.len();
        let centered = first.is_none_or(|(at, _)| distance(at, own.at) < CENTERED);
        let item = match &spec.form {
            PadForm::Plain(shape) if centered => CopperItem::Pad {
                number: Some(number.to_string()),
                net: net.clone(),
                inner: Vec::new(),
                layer,
                at: own.at,
                shape: *shape,
                size_x: spec.width,
                size_y: spec.height,
                bottom: None,
                rotation_deg: own.turn,
                // A hole turns with its pad.
                hole: first.map(|(_, hole)| with_turn(hole, hole.rotation_deg() - own.turn)),
                plated: first.is_some(),
                owner: owner.clone(),
                tented,
                mask_expansion,
            },
            form => {
                let outline = match form {
                    PadForm::Plain(shape) => {
                        pad_outline(*shape, spec.width, spec.height, own.at, own.turn)
                    }
                    PadForm::Octagon(radius) => closed(&own.path(&crate::geometry::octagon(
                        spec.width,
                        spec.height,
                        *radius,
                    ))),
                    PadForm::Custom(path) => closed(&own.path(path)),
                };
                if outline.segments.len() < 2 {
                    self.tally
                        .dropped(1, "pad(s) whose outline holds no area: omitted");
                    return Ok(());
                }
                self.pieces.spend(outline.segments.len())?;
                CopperItem::PolygonPad {
                    number: Some(number.to_string()),
                    net: net.clone(),
                    inner: Vec::new(),
                    layer,
                    // The hole is drilled here, also when it is off the middle of the pad.
                    at: first.map_or(own.at, |(at, _)| at),
                    shapes: vec![outline],
                    bottom: None,
                    hole: first.map(|(_, hole)| hole),
                    plated: first.is_some(),
                    owner: owner.clone(),
                    tented,
                    mask_expansion,
                }
            }
        };
        self.out.board.copper.push(item);
        self.paste(spec, index, bottom, short);
        if spec.clearance > 0.0 {
            self.out.board.zone_settings.pads.insert(
                index,
                PadZone {
                    clearance: Some(spec.clearance),
                    ..PadZone::default()
                },
            );
        }
        if spec.through && self.layers.copper > 2 && self.rules.inner_auto {
            self.tally.assumed(
                1,
                "pad(s) with a shape of their own on inner layers, which the file does not give: the outer shape is used there",
            );
        }
        // The model's pad has one hole, so each further one is a pad as large as its hole. It
        // lies on the copper of the first.
        for (at, hole) in holes {
            self.room(part, net.as_ref())?;
            self.tally.info(
                1,
                "further hole(s) of a pad: each is read as a pad of its own",
            );
            self.out.board.copper.push(hole_pad(
                at,
                hole,
                layer,
                Some(number.to_string()),
                net.clone(),
                owner.clone(),
                tented,
                tented.map(|t| if t == Some(true) { None } else { Some(0.0) }),
            ));
        }
        Ok(())
    }

    /// Section "Rules": paste shrinks by its rule.
    fn paste(&mut self, spec: &PadSpec, index: usize, bottom: bool, short: f64) {
        let old = self.project.version == Version::V0_1;
        let paste = match spec.paste {
            Setting::Rule => PadPaste::Rule(-self.rules.paste.of(short)),
            Setting::Off => PadPaste::Off,
            Setting::Own(_) => {
                self.tally.dropped(
                    1,
                    "pad(s) with a paste setting in millimeters, which no file explains: omitted",
                );
                return;
            }
        };
        if !spec.through {
            if old {
                self.tally.assumed(
                    1,
                    "pad(s) of version 0.1, which says nothing of a pad's paste: paste by the board's rule is assumed",
                );
            }
            self.out.board.pad_paste.insert(index, paste);
        } else if !old {
            // Paste for a pin goes on the face opposite to the pad's side.
            let faces = if bottom {
                [paste, PadPaste::Off]
            } else {
                [PadPaste::Off, paste]
            };
            self.out.board.hole_paste.insert(index, faces.map(Some));
        }
    }

    fn bare_hole(
        &mut self,
        spec: &BareHole,
        frame: &Frame,
        part: Option<Part<'_>>,
    ) -> Result<(), ReadError> {
        self.room(part, None)?;
        let Some((at, hole)) = drilled(&spec.hole, frame) else {
            self.tally
                .dropped(1, "bent slot(s) without plating: omitted");
            return Ok(());
        };
        let (covered, expansion) = self.mask(spec.mask, spec.hole.diameter);
        let index = self.out.board.copper.len();
        let layer = self.layers.all_copper();
        let mut item = hole_pad(
            at,
            hole,
            layer,
            None,
            None,
            part.map(|p| p.name.to_string()),
            [covered; 2],
            [expansion; 2],
        );
        if let CopperItem::Pad { plated, .. } = &mut item {
            *plated = false;
        }
        self.out.board.copper.push(item);
        if spec.locked {
            self.out
                .board
                .marks
                .locked
                .insert(MarkedItem::Copper(index));
        }
        Ok(())
    }

    // --- drawings ----------------------------------------------------------------------------

    /// A polygon or a circle of a part or of the board.
    fn drawing(
        &mut self,
        spec: &Drawing,
        frame: &Frame,
        part: Option<Part<'_>>,
    ) -> Result<(), ReadError> {
        let layer = if frame.flip {
            flipped(&spec.layer)
        } else {
            Some(spec.layer.clone())
        };
        let role = match layer {
            Some(name) => self.layers.role(&name)?,
            None => Role::Unknown,
        };
        self.pieces.spend(spec.path.len().saturating_add(1))?;
        let path = frame.path(&spec.path);
        let loops = spec.round || is_closed(&path);
        match role {
            Role::Unknown => {
                self.tally
                    .dropped(1, "drawing(s) on a layer we cannot place: omitted");
                return Ok(());
            }
            Role::Hidden => {
                self.tally
                    .dropped(1, "hidden grab area(s) of the editor: omitted");
                return Ok(());
            }
            Role::Edge | Role::Cutout | Role::PlatedCutout => {
                if !loops {
                    self.tally.assumed(
                        1,
                        "outline(s) that do not end where they start: closed with a straight line",
                    );
                }
                if role == Role::Edge {
                    self.edges.push((path, spec.width));
                    return Ok(());
                }
                if role == Role::PlatedCutout {
                    self.tally.dropped(
                        1,
                        "plated cutout(s): cut out, and the plating of the edge is omitted",
                    );
                }
                self.cutouts.push(path);
                return Ok(());
            }
            Role::Copper(_) | Role::Made(_) | Role::Drawn(_) | Role::Mask(_) => {}
        }
        if spec.fill {
            let contour = closed(&path);
            if contour.segments.len() < 2 {
                self.tally
                    .dropped(1, "filled drawing(s) that hold no area: omitted");
            } else {
                self.fill(role, contour, part)?;
            }
        }
        let width = if spec.width > 0.0 {
            spec.width
        } else if spec.fill {
            return Ok(());
        } else if matches!(role, Role::Drawn(_)) {
            self.tally.assumed(
                1,
                "drawing(s) of a documentation layer with lines of no width: drawn 0.05 mm wide",
            );
            HAIRLINE
        } else {
            self.tally.dropped(
                1,
                "drawing(s) with lines of no width and no filling: omitted",
            );
            return Ok(());
        };
        let contour = if spec.round {
            closed(&path)
        } else {
            open(&path)
        };
        for segment in contour.segments {
            self.stroke(role, segment, width, part)?;
        }
        Ok(())
    }

    fn fill(
        &mut self,
        role: Role,
        contour: Contour,
        part: Option<Part<'_>>,
    ) -> Result<(), ReadError> {
        self.room(part, None)?;
        let holes = Vec::new();
        let board = &mut self.out.board;
        match role {
            Role::Copper(layer) => {
                if let Some(part) = part {
                    let index = board.copper.len();
                    board.marks.part_copper.insert(index, part.index);
                }
                board.copper.push(CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    net: None,
                });
            }
            Role::Mask(side) => {
                if let Some(part) = part {
                    let index = board.mask_openings.len();
                    board.marks.part_mask_openings.insert(index, part.index);
                }
                board.mask_openings.push(MaskOpening {
                    side,
                    contour,
                    holes,
                });
            }
            Role::Made(layer) | Role::Drawn(layer) => board.graphics.push(Graphic::Area {
                layer,
                contour,
                holes,
                owner: part.map(|p| p.name.to_string()),
            }),
            _ => {}
        }
        Ok(())
    }

    fn stroke(
        &mut self,
        role: Role,
        segment: Segment,
        width: f64,
        part: Option<Part<'_>>,
    ) -> Result<(), ReadError> {
        self.room(part, None)?;
        let owner = part.map(|p| p.name.to_string());
        let board = &mut self.out.board;
        match role {
            Role::Copper(layer) => {
                if let Some(part) = part {
                    let index = board.copper.len();
                    board.marks.part_copper.insert(index, part.index);
                }
                board.copper.push(match segment {
                    Segment::Line { from, to } => CopperItem::Track {
                        layer,
                        from,
                        to,
                        width,
                        net: None,
                    },
                    Segment::Arc {
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        clockwise,
                    } => {
                        let (start_deg, end_deg) = leftwards(start_deg, end_deg, clockwise);
                        CopperItem::TrackArc {
                            layer,
                            center,
                            radius,
                            start_deg,
                            end_deg,
                            width,
                            net: None,
                        }
                    }
                });
            }
            Role::Mask(side) => {
                for opening in MaskOpening::stroke(side, segment, width)? {
                    if let Some(part) = part {
                        let index = board.mask_openings.len();
                        board.marks.part_mask_openings.insert(index, part.index);
                    }
                    board.mask_openings.push(opening);
                }
            }
            Role::Made(layer) | Role::Drawn(layer) => board.graphics.push(match segment {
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
                    let (start_deg, end_deg) = leftwards(start_deg, end_deg, clockwise);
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
            }),
            _ => {}
        }
        Ok(())
    }

    /// Section "Texts".
    fn text(&mut self, node: &Node, part: Option<(Part<'_>, &Component)>) -> Result<(), ReadError> {
        self.pieces.spend(1)?;
        let project = self.project;
        let fields = project.fields(part.map(|(_, component)| component));
        let role = self.layers.role(node.need("layer")?)?;
        let read = texts::read(node, project.version, &fields, &mut self.tally)?;
        let Some(mut text) = read else {
            return Ok(());
        };
        self.names.spend(text.content.len())?;
        text.layer = match role {
            Role::Copper(layer) | Role::Made(layer) | Role::Drawn(layer) => layer,
            Role::Mask(_)
            | Role::Edge
            | Role::Cutout
            | Role::PlatedCutout
            | Role::Hidden
            | Role::Unknown => {
                self.tally.dropped(
                    1,
                    "text(s) on the mask, on an outline, or on a layer we cannot place: omitted",
                );
                return Ok(());
            }
        };
        text.component = part.map(|(p, _)| p.index);
        if node.flag("lock")?.unwrap_or(false) {
            let index = self.out.board.texts.len();
            self.out.board.marks.locked.insert(MarkedItem::Text(index));
        }
        self.out.board.texts.push(text);
        Ok(())
    }

    // --- nets --------------------------------------------------------------------------------

    /// The vias, board pads, and traces of one net. Section "Records".
    fn segment(&mut self, node: &Node) -> Result<(), ReadError> {
        self.tally
            .others(node, &["net", "junction", "via", "pad", "trace"]);
        let net_id = node.need("net")?;
        let net = self.net(Some(net_id));
        let mut ends: BTreeMap<(&str, &str), Point> = BTreeMap::new();
        for j in node.all("junction") {
            self.pieces.spend(1)?;
            ends.insert(("junction", j.id()?), j.pair("position")?);
        }
        for v in node.all("via") {
            ends.insert(("via", v.id()?), v.pair("position")?);
            self.via(v, net_id, net.clone())?;
        }
        for p in node.all("pad") {
            let spec = library::pad(p, self.project.version, &mut self.tally)?;
            self.lock(p)?;
            ends.insert(("pad", p.id()?), spec.at);
            self.pad(&spec, &Frame::BOARD, None, "", net.clone())?;
        }
        for t in node.all("trace") {
            self.trace(t, &ends, net.clone())?;
        }
        Ok(())
    }

    fn trace(
        &mut self,
        node: &Node,
        ends: &BTreeMap<(&str, &str), Point>,
        net: Option<String>,
    ) -> Result<(), ReadError> {
        self.room(None, net.as_ref())?;
        self.tally.others(node, &["layer", "width", "from", "to"]);
        let width = node.positive("width")?;
        let Some(layer) = self.layers.copper(node.need("layer")?) else {
            self.tally
                .dropped(1, "trace(s) on a layer the board does not have: omitted");
            return Ok(());
        };
        let (Some(from), Some(to)) = (self.end(node, "from", ends)?, self.end(node, "to", ends)?)
        else {
            self.tally.dropped(
                1,
                "trace(s) with an end we cannot find, such as a pad of a part that is not in the library: omitted",
            );
            return Ok(());
        };
        if distance(from, to) < SAME {
            self.tally.dropped(1, "trace(s) without a length: omitted");
            return Ok(());
        }
        self.out.board.copper.push(CopperItem::Track {
            layer,
            from,
            to,
            width,
            net,
        });
        Ok(())
    }

    /// Where a trace ends: at a junction, a via, a pad of the board, or a pad of a part.
    fn end(
        &self,
        trace: &Node,
        name: &str,
        ends: &BTreeMap<(&str, &str), Point>,
    ) -> Result<Option<Point>, ReadError> {
        let end = trace
            .child(name)
            .ok_or_else(|| bad(format!("a trace has no {name}")))?;
        if let (Some(device), Some(pad)) = (end.get("device"), end.get("pad")) {
            let key = (device.to_string(), pad.to_string());
            return Ok(self.pads.get(&key).copied());
        }
        Ok(["junction", "via", "pad"].into_iter().find_map(|kind| {
            let id = end.get(kind)?;
            ends.get(&(kind, id)).copied()
        }))
    }

    /// Section "Rules".
    fn via(&mut self, node: &Node, net_id: &str, net: Option<String>) -> Result<(), ReadError> {
        self.room(None, net.as_ref())?;
        self.tally.others(
            node,
            &[
                "from", "to", "position", "size", "drill", "exposure", "shape",
            ],
        );
        let at = node.pair("position")?;
        let drill = if node.need("drill")? == "auto" {
            let circuit = self.project.circuit;
            circuit
                .nets
                .get(net_id)
                .and_then(|n| circuit.classes.get(&n.class))
                .and_then(|c| c.via_drill)
                .or(self.rules.via_drill)
                .ok_or_else(|| bad("a via takes its drill from a rule the board does not have"))?
        } else {
            node.positive("drill")?
        };
        let diameter = if node.need("size")? == "auto" {
            drill + 2.0 * self.rules.via_ring.of(drill)
        } else {
            node.positive("size")?
        };
        if diameter < drill {
            return Err(bad("a via is smaller than its drill"));
        }
        if !matches!(node.get("shape"), None | Some("round")) {
            self.tally
                .assumed(1, "square or octagonal via(s): read as round");
        }
        let last = self.layers.copper.saturating_sub(1);
        let mut span = [0, last];
        for (layer, name) in span.iter_mut().zip(["from", "to"]) {
            if let Some(word) = node.get(name) {
                *layer = self
                    .layers
                    .copper(word)
                    .ok_or_else(|| bad("a via ends on a layer the board does not have"))?;
            }
        }
        let [from, to] = span;
        let (from, to) = (from.min(to), from.max(to));
        // Whether the mask covers it, and how far it opens past the ring.
        let small = drill <= self.rules.tented_drill;
        let (covered, expansion) = if self.project.version == Version::V0_1 {
            if small {
                (Some(true), None)
            } else {
                (Some(false), Some(self.rules.mask.of(diameter)))
            }
        } else {
            match library::setting(node, "exposure")? {
                Setting::Rule => (Some(false), Some(self.rules.mask.of(diameter))),
                Setting::Own(n) => (Some(false), Some(n)),
                Setting::Off if small => (Some(true), None),
                // Too large to cover: the mask opens around the drill, not around the ring.
                Setting::Off => (
                    Some(false),
                    Some((drill - diameter) / 2.0 + self.rules.mask.of(drill)),
                ),
            }
        };
        let faces = [from == 0, to == last];
        self.out.board.copper.push(CopperItem::Via {
            protection: ViaProtection::default(),
            net,
            at,
            diameter,
            drill,
            // A face that a buried via does not reach has nothing to open.
            tented: faces.map(|on| if on { covered } else { Some(true) }),
            mask_expansion: faces.map(|on| expansion.filter(|_| on)),
            layers: (from != 0 || to != last).then_some((from, to)),
        });
        Ok(())
    }

    // --- areas -------------------------------------------------------------------------------

    /// A pour: its outline and settings. The file never holds its copper.
    fn plane(&mut self, node: &Node) -> Result<(), ReadError> {
        self.tally.others(
            node,
            &[
                "layer",
                "net",
                "priority",
                "min_width",
                "min_clearance",
                "min_copper_clearance",
                "min_board_clearance",
                "min_npth_clearance",
                "connect_style",
                "thermal_gap",
                "thermal_spoke",
                "keep_islands",
                "keep_orphans",
                "lock",
                "vertex",
            ],
        );
        let net = self.net(Some(node.need("net")?));
        self.room(None, net.as_ref())?;
        let outline = closed(&crate::geometry::vertices(node)?);
        self.pieces.spend(outline.segments.len())?;
        let layer = self.layers.copper(node.need("layer")?);
        let (Some(layer), true) = (layer, outline.segments.len() > 1) else {
            self.tally.dropped(
                1,
                "plane(s) without an area or on a layer the board does not have: omitted",
            );
            return Ok(());
        };
        let clearance = if node.child("min_clearance").is_some() {
            node.length("min_clearance")?
        } else {
            node.length("min_copper_clearance")?
        };
        let mut settings = PourSettings {
            locked: node.flag("lock")?.unwrap_or(false),
            ..PourSettings::default()
        };
        for (name, key) in [
            ("min_board_clearance", "librepcb.min_board_clearance"),
            ("min_npth_clearance", "librepcb.min_npth_clearance"),
        ] {
            if node.child(name).is_some() {
                settings
                    .own
                    .insert(key.to_string(), node.length(name)?.to_string());
            }
        }
        let thermal = match node.need("connect_style")? {
            "none" => PourThermal::Isolated,
            "solid" => PourThermal::Solid,
            "thermal" => {
                let gap = node.length("thermal_gap")?;
                let spoke_width = node.length("thermal_spoke")?;
                settings.thermal_gap = Some(gap);
                settings.spoke_width = Some(spoke_width);
                PourThermal::Spokes { gap, spoke_width }
            }
            _ => return Err(bad("a plane joins its pads in a way we do not know")),
        };
        let keep = match node.flag("keep_islands")? {
            Some(keep) => Some(keep),
            None => node.flag("keep_orphans")?,
        };
        let index = self.out.board.pours.len();
        self.out.board.pours.push(Pour {
            outline,
            layers: BTreeSet::from([layer]),
            net,
            fill: PourFill::Solid,
            copper: Vec::new(),
            clearance: Some(clearance),
            thermal: Some(thermal),
            min_width: Some(node.length("min_width")?),
            islands: keep.map(|keep| {
                if keep {
                    PourIslands::Keep
                } else {
                    PourIslands::Remove
                }
            }),
            // Of two planes that overlap, the one with the higher number keeps the shared area.
            priority: Some(
                node.need("priority")?
                    .parse::<i32>()
                    .map_err(|_| bad("a plane has an unusable priority"))?,
            ),
        });
        self.out.board.zone_settings.pours.insert(index, settings);
        Ok(())
    }

    /// A keepout, of the board or of a part. Its settings are read by their names.
    fn zone(
        &mut self,
        spec: &library::Zone,
        frame: &Frame,
        part: Option<Part<'_>>,
    ) -> Result<(), ReadError> {
        self.room(part, None)?;
        self.pieces.spend(spec.path.len().saturating_add(1))?;
        let contour = closed(&frame.path(&spec.path));
        if contour.segments.len() < 2 {
            self.tally
                .dropped(1, "keepout zone(s) that hold no area: omitted");
            return Ok(());
        }
        let last = self.layers.copper.saturating_sub(1);
        let mut layers = BTreeSet::new();
        for name in &spec.layers {
            match self.layers.copper(name) {
                Some(layer) => {
                    layers.insert(layer);
                }
                None => self.tally.dropped(
                    1,
                    "layer(s) of a keepout zone that the board does not have: omitted",
                ),
            }
        }
        let [top, inner, bottom] = spec.sides;
        let (top, bottom) = if frame.flip {
            (bottom, top)
        } else {
            (top, bottom)
        };
        if top {
            layers.insert(0);
        }
        if inner {
            layers.extend(1..last);
        }
        if bottom {
            layers.insert(last);
        }
        if spec.no_exposure == Some(true) {
            self.tally.dropped(
                1,
                "keepout zone(s) that keep mask openings out: that setting is omitted",
            );
        }
        let layers: Vec<usize> = layers.into_iter().collect();
        self.pieces.spend(layers.len())?;
        if layers.is_empty() {
            self.tally.dropped(
                1,
                "keepout zone(s) on no copper layer of the board: omitted",
            );
            return Ok(());
        }
        self.tally.assumed(
            1,
            "keepout zone(s): what each setting keeps out is taken from its name",
        );
        let either = match (spec.no_copper, spec.no_planes) {
            (None, None) => None,
            (a, b) => Some(a == Some(true) || b == Some(true)),
        };
        self.out.board.keepouts.push(Keepout {
            contour,
            holes: Vec::new(),
            layers,
            tracks: spec.no_copper,
            vias: spec.no_copper,
            pads: spec.no_copper,
            pours: either,
            parts: spec.no_devices,
            owner: part.map(|p| p.name.to_string()),
            name: None,
        });
        Ok(())
    }

    // --- the end -----------------------------------------------------------------------------

    /// The board's edge is the largest outline. In version 0.1 the outlines inside it are its
    /// cutouts; later versions have a layer for those. Section "Records".
    fn outline(&mut self) {
        let mut rest = Vec::new();
        let mut best: Option<(f64, Vec<Point>, Vec<Vertex>, f64)> = None;
        for (path, width) in std::mem::take(&mut self.edges) {
            let points = corners(&path);
            let size = area(&points);
            if points.len() < 3 || size <= 0.0 {
                self.tally
                    .dropped(1, "outline(s) that hold no area: omitted");
                continue;
            }
            if best.as_ref().is_some_and(|(most, ..)| *most >= size) {
                rest.push((path, points));
            } else if let Some((_, points, path, _)) = best.replace((size, points, path, width)) {
                rest.push((path, points));
            }
        }
        let Some((_, edge, path, width)) = best else {
            self.tally
                .assumed(1, "board without an outline: its shape is not known");
            self.tally.dropped(
                self.cutouts.len(),
                "cutout(s) of a board without an outline: omitted",
            );
            return;
        };
        self.out.board.outline.outer = closed(&path);
        self.out.board.outline_width = (width > 0.0).then_some(width);
        for (path, points) in rest {
            // One corner that lies inside is enough: outlines do not cross.
            if points.first().is_some_and(|p| contains(&edge, *p)) {
                if self.project.version != Version::V0_1 {
                    self.tally
                        .assumed(1, "outline(s) inside the board's outline: read as cutouts");
                }
                self.out.board.outline.cutouts.push(closed(&path));
            } else {
                self.tally
                    .dropped(1, "outline(s) beside the board's largest one: omitted");
            }
        }
        for path in std::mem::take(&mut self.cutouts) {
            let contour = closed(&path);
            if contour.segments.len() < 2 {
                self.tally
                    .dropped(1, "cutout(s) that hold no area: omitted");
            } else {
                self.out.board.outline.cutouts.push(contour);
            }
        }
    }

    fn finish(mut self) -> ReadOutcome {
        self.outline();
        self.tally.dropped(
            self.locks,
            "lock(s) of drawings, zones, and pads against moving: omitted",
        );
        let mut out = self.out;
        out.board.layers = self.layers.list;
        out.board.nets_stated = self.nets_known;
        out.notes.extend(self.tally.into_notes());
        let locks = out.board.marks.locked.len();
        if locks > 0 {
            // An output that keeps marks leaves this note out.
            let message = format!("{locks} locked flag(s) (editor state is not retained)");
            out.board.marks.read_notes.insert(message.clone());
            out.notes.push(Note {
                severity: Severity::Info,
                message,
            });
        }
        let planes = out.board.pours.len();
        if planes > 0 {
            // Two notes for two kinds of output: one that keeps no planes, and one that does.
            let read = format!(
                "{planes} plane(s): the file never holds their copper, and no copper is made up, so it is omitted"
            );
            let kept = format!(
                "{planes} plane(s) kept without copper: they have none until you fill them"
            );
            let zones = &mut out.board.zone_settings;
            zones.unfilled_read_notes.insert(read.clone());
            zones.unfilled_kept_notes.insert(kept.clone());
            out.board.pour_notes.push(Note {
                severity: Severity::Warning,
                message: kept,
            });
            out.notes.push(Note {
                severity: Severity::Dropped,
                message: read,
            });
        }
        out
    }
}

/// The ends of an arc in the order that runs counter-clockwise.
fn leftwards(start: f64, end: f64, clockwise: bool) -> (f64, f64) {
    if clockwise {
        (end, start)
    } else {
        (start, end)
    }
}

/// A hole's place and shape on the board, with its turn in board coordinates. `None` for a slot
/// that is bent.
fn drilled(spec: &HoleSpec, frame: &Frame) -> Option<(Point, Hole)> {
    let path = frame.path(&spec.path);
    let round = Hole::Round {
        diameter: spec.diameter,
    };
    match path.as_slice() {
        [one] => Some((one.at, round)),
        [a, b] => {
            let length = distance(a.at, b.at);
            if length < SAME {
                return Some((a.at, round));
            }
            if a.angle != 0.0 {
                return None;
            }
            let middle = Point {
                x: (a.at.x + b.at.x) / 2.0,
                y: (a.at.y + b.at.y) / 2.0,
            };
            let turn = slot_turn((b.at.y - a.at.y).atan2(b.at.x - a.at.x).to_degrees());
            Some((
                middle,
                Hole::slot(spec.diameter, spec.diameter + length, turn).0,
            ))
        }
        _ => None,
    }
}

/// The turn of a slot, from 0 up to 180: a slot is the same after half a turn.
fn slot_turn(deg: f64) -> f64 {
    let turn = deg.rem_euclid(180.0);
    // A hair below zero is zero, not a hair below 180.
    if 180.0 - turn < 1e-9 {
        0.0
    } else {
        turn
    }
}

/// The same hole with another turn. A round one has none.
fn with_turn(hole: Hole, turn: f64) -> Hole {
    match hole {
        Hole::Slot { width, length, .. } => Hole::Slot {
            width,
            length,
            rotation_deg: slot_turn(turn),
        },
        other => other,
    }
}

/// A pad that is as large as its hole, plated until the caller says otherwise.
#[allow(clippy::too_many_arguments)]
fn hole_pad(
    at: Point,
    hole: Hole,
    layer: usize,
    number: Option<String>,
    net: Option<String>,
    owner: Option<String>,
    tented: [Option<bool>; 2],
    mask_expansion: [Option<f64>; 2],
) -> CopperItem {
    let (shape, size_x, size_y) = match hole {
        Hole::Slot { width, length, .. } => (PadShape::Oval, length, width),
        other => (PadShape::Round, other.width(), other.width()),
    };
    CopperItem::Pad {
        number,
        net,
        inner: Vec::new(),
        layer,
        at,
        shape,
        size_x,
        size_y,
        bottom: None,
        rotation_deg: hole.rotation_deg(),
        hole: Some(with_turn(hole, 0.0)),
        plated: true,
        owner,
        tented,
        mask_expansion,
    }
}
