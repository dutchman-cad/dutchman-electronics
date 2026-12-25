//! The packages and devices of a project's own library, and the shapes that boards and packages
//! share. The proof of each record is in `docs/librepcb/plan.md`, "Records" and "Pads".

use crate::{
    bad,
    geometry::{circle, vertex, vertices, Vertex},
    notes::Tally,
    sexpr::{is_id, number, parse, Node},
    Version,
};
use board_model::{PadShape, Point, ReadError};
use std::collections::BTreeMap;

/// A mask or paste setting: `auto`, `off`, or a length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    Rule,
    Off,
    Own(f64),
}

pub fn setting(node: &Node, name: &str) -> Result<Setting, ReadError> {
    Ok(match node.get(name) {
        None | Some("auto") => Setting::Rule,
        Some("off") => Setting::Off,
        Some(n) => Setting::Own(number(n, name)?),
    })
}

/// A hole: the tool's diameter and the path of its center.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleSpec {
    pub diameter: f64,
    pub path: Vec<Vertex>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PadForm {
    Plain(PadShape),
    /// The share of half the shorter side that rounds its corners.
    Octagon(f64),
    /// An outline about the pad's own center.
    Custom(Vec<Vertex>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PadSpec {
    pub id: String,
    pub at: Point,
    pub turn: f64,
    pub width: f64,
    pub height: f64,
    pub form: PadForm,
    pub bottom: bool,
    /// Copper on every layer.
    pub through: bool,
    pub holes: Vec<HoleSpec>,
    pub mask: Setting,
    pub paste: Setting,
    pub clearance: f64,
    /// The pad of the package that it belongs to; `None` when it belongs to none.
    pub package_pad: Option<String>,
}

/// A polygon or a circle.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub layer: String,
    pub width: f64,
    pub fill: bool,
    pub path: Vec<Vertex>,
    /// The path goes back to its first vertex although it does not repeat it.
    pub round: bool,
}

/// An unplated hole.
#[derive(Clone, Debug, PartialEq)]
pub struct BareHole {
    pub hole: HoleSpec,
    pub mask: Setting,
    pub locked: bool,
}

/// A keepout.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// The layers it names itself (a zone of a board).
    pub layers: Vec<String>,
    /// Top, inner, and bottom copper (a zone of a footprint).
    pub sides: [bool; 3],
    pub no_copper: Option<bool>,
    pub no_planes: Option<bool>,
    pub no_exposure: Option<bool>,
    pub no_devices: Option<bool>,
    pub path: Vec<Vertex>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footprint {
    pub name: String,
    pub pads: Vec<PadSpec>,
    pub drawings: Vec<Drawing>,
    pub holes: Vec<BareHole>,
    pub zones: Vec<Zone>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub name: String,
    /// The number of each package pad, by its identifier.
    pub numbers: BTreeMap<String, String>,
    pub footprints: BTreeMap<String, Footprint>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub package: String,
    /// The component's signal of each package pad; pads on none are not in it.
    pub signals: BTreeMap<String, String>,
}

/// A pad of a footprint, or of the board itself.
pub fn pad(node: &Node, version: Version, tally: &mut Tally) -> Result<PadSpec, ReadError> {
    let size = node.pair("size")?;
    let (width, height) = (size.x, size.y);
    if width <= 0.0 || height <= 0.0 {
        return Err(bad("a pad has no size"));
    }
    let side = node.need("side")?;
    let shape = node.need("shape")?;
    let round = || {
        if width == height {
            PadShape::Round
        } else {
            PadShape::Oval
        }
    };
    let mut spec = PadSpec {
        id: node.id()?.to_string(),
        at: node.pair("position")?,
        turn: node.number("rotation")?,
        width,
        height,
        form: PadForm::Plain(PadShape::Rectangle),
        bottom: side == "bottom",
        through: false,
        holes: Vec::new(),
        mask: Setting::Rule,
        paste: Setting::Rule,
        clearance: 0.0,
        package_pad: None,
    };
    if version == Version::V0_1 {
        tally.others(
            node,
            &["side", "shape", "position", "rotation", "size", "drill"],
        );
        if !matches!(side, "top" | "bottom" | "tht") {
            return Err(bad("a pad is on no side we know"));
        }
        spec.form = match shape {
            "rect" => PadForm::Plain(PadShape::Rectangle),
            "round" => PadForm::Plain(round()),
            "octagon" => PadForm::Octagon(0.0),
            _ => return Err(bad("a pad has a shape we do not know")),
        };
        let drill = node.length("drill")?;
        if drill > 0.0 {
            spec.holes.push(HoleSpec {
                diameter: drill,
                path: vec![vertex(0.0, 0.0, 0.0)],
            });
        }
        spec.through = side == "tht" || drill > 0.0;
        // The pad and the package pad it belongs to share one identifier.
        spec.package_pad = Some(spec.id.clone());
        return Ok(spec);
    }
    tally.others(
        node,
        &[
            "side",
            "shape",
            "position",
            "rotation",
            "size",
            "radius",
            "stop_mask",
            "solder_paste",
            "clearance",
            "function",
            "lock",
            "package_pad",
            "hole",
            "vertex",
        ],
    );
    if !matches!(side, "top" | "bottom") {
        return Err(bad("a pad is on no side we know"));
    }
    let radius = node.number("radius")?;
    if !(0.0..=1.0).contains(&radius) {
        return Err(bad("a pad has a radius outside 0 to 1"));
    }
    spec.form = match shape {
        "roundrect" if radius >= 1.0 => PadForm::Plain(round()),
        "roundrect" if radius <= 0.0 => PadForm::Plain(PadShape::Rectangle),
        "roundrect" => PadForm::Plain(PadShape::RoundedRectangle {
            // Ours is a share of the shorter side, theirs of half of it.
            radius_ratio: radius / 2.0,
        }),
        "octagon" => PadForm::Octagon(radius),
        "custom" => PadForm::Custom(vertices(node)?),
        _ => return Err(bad("a pad has a shape we do not know")),
    };
    for hole in node.all("hole") {
        spec.holes.push(hole_spec(hole)?);
    }
    spec.through = !spec.holes.is_empty();
    spec.mask = setting(node, "stop_mask")?;
    spec.paste = setting(node, "solder_paste")?;
    if node.child("clearance").is_some() {
        spec.clearance = node.length("clearance")?;
    }
    if !matches!(
        node.get("function"),
        None | Some("standard" | "unspecified")
    ) {
        tally.dropped(
            1,
            "pad function(s), such as a test pad or a fiducial: omitted; the pads are kept",
        );
    }
    spec.package_pad = node
        .get("package_pad")
        .filter(|p| *p != "none")
        .map(str::to_string);
    Ok(spec)
}

fn hole_spec(node: &Node) -> Result<HoleSpec, ReadError> {
    let path = vertices(node)?;
    if path.is_empty() {
        return Err(bad("a hole has no place"));
    }
    Ok(HoleSpec {
        diameter: node.positive("diameter")?,
        path,
    })
}

/// An unplated hole of a footprint or of the board.
pub fn bare_hole(node: &Node, version: Version, tally: &mut Tally) -> Result<BareHole, ReadError> {
    if version == Version::V0_1 {
        tally.others(node, &["diameter", "position"]);
        let at = node.pair("position")?;
        return Ok(BareHole {
            hole: HoleSpec {
                diameter: node.positive("diameter")?,
                path: vec![vertex(at.x, at.y, 0.0)],
            },
            mask: Setting::Rule,
            locked: false,
        });
    }
    tally.others(node, &["diameter", "stop_mask", "lock", "vertex"]);
    Ok(BareHole {
        hole: hole_spec(node)?,
        mask: setting(node, "stop_mask")?,
        locked: node.flag("lock")?.unwrap_or(false),
    })
}

/// Counts a drawing that says where a click selects its part; the drawing itself is read.
fn grab_area(node: &Node, tally: &mut Tally) -> Result<(), ReadError> {
    if node.flag("grab_area")?.unwrap_or(false) {
        tally.dropped(
            1,
            "drawing(s) marked as a place to click on in the editor: the mark is omitted",
        );
    }
    Ok(())
}

/// What a library item says about itself, such as its description, is no part of a board.
fn about(tally: &mut Tally) {
    tally.dropped(
        1,
        "library item(s) with facts about themselves (description, keywords, author, parts to order): omitted",
    );
}

pub fn polygon(node: &Node, tally: &mut Tally) -> Result<Drawing, ReadError> {
    grab_area(node, tally)?;
    tally.others(
        node,
        &["layer", "width", "fill", "grab_area", "lock", "vertex"],
    );
    Ok(Drawing {
        layer: node.need("layer")?.to_string(),
        width: node.length("width")?,
        fill: node.flag("fill")?.unwrap_or(false),
        path: vertices(node)?,
        round: false,
    })
}

pub fn circle_of(node: &Node, tally: &mut Tally) -> Result<Drawing, ReadError> {
    grab_area(node, tally)?;
    tally.others(
        node,
        &[
            "layer",
            "width",
            "fill",
            "grab_area",
            "lock",
            "diameter",
            "position",
        ],
    );
    Ok(Drawing {
        layer: node.need("layer")?.to_string(),
        width: node.length("width")?,
        fill: node.flag("fill")?.unwrap_or(false),
        path: circle(node.pair("position")?, node.positive("diameter")?),
        round: true,
    })
}

pub fn zone(node: &Node, tally: &mut Tally) -> Result<Zone, ReadError> {
    tally.others(
        node,
        &[
            "layer",
            "top",
            "inner",
            "bottom",
            "no_copper",
            "no_planes",
            "no_exposure",
            "no_devices",
            "lock",
            "vertex",
        ],
    );
    let on = |name: &str| Ok::<_, ReadError>(node.flag(name)?.unwrap_or(false));
    Ok(Zone {
        layers: node
            .all("layer")
            .filter_map(|l| l.word(0))
            .map(str::to_string)
            .collect(),
        sides: [on("top")?, on("inner")?, on("bottom")?],
        no_copper: node.flag("no_copper")?,
        no_planes: node.flag("no_planes")?,
        no_exposure: node.flag("no_exposure")?,
        no_devices: node.flag("no_devices")?,
        path: vertices(node)?,
    })
}

/// Reads `library/pkg/<id>/package.lp`.
pub fn package(bytes: &[u8], version: Version, tally: &mut Tally) -> Result<Package, ReadError> {
    let root = parse(bytes, "librepcb_package", "a package.lp")?;
    about(tally);
    tally.others(
        &root,
        &[
            "name",
            "description",
            "keywords",
            "author",
            "version",
            "created",
            "deprecated",
            "generated_by",
            "category",
            "assembly_type",
            "grid_interval",
            "min_copper_clearance",
            "approved",
            "pad",
            "3d_model",
            "footprint",
            "alternative_name",
        ],
    );
    let mut out = Package {
        name: root.get("name").unwrap_or_default().to_string(),
        ..Package::default()
    };
    for p in root.all("pad") {
        out.numbers.insert(
            p.id()?.to_string(),
            p.get("name").unwrap_or_default().to_string(),
        );
    }
    if root.child("min_copper_clearance").is_some() && root.length("min_copper_clearance")? > 0.0 {
        tally.dropped(1, "copper clearance(s) of a package: omitted");
    }
    for f in root.all("footprint") {
        // The texts of a footprint are only a pattern: a part lists the texts it has.
        tally.others(
            f,
            &[
                "name",
                "description",
                "3d_position",
                "3d_rotation",
                "3d_model",
                "tag",
                "pad",
                "polygon",
                "circle",
                "hole",
                "zone",
                "stroke_text",
            ],
        );
        let mut footprint = Footprint {
            name: f.get("name").unwrap_or_default().to_string(),
            ..Footprint::default()
        };
        for list in &f.lists {
            match list.name {
                "pad" => footprint.pads.push(pad(list, version, tally)?),
                "polygon" => footprint.drawings.push(polygon(list, tally)?),
                "circle" => footprint.drawings.push(circle_of(list, tally)?),
                "hole" => footprint.holes.push(bare_hole(list, version, tally)?),
                "zone" => footprint.zones.push(zone(list, tally)?),
                _ => {}
            }
        }
        out.footprints.insert(f.id()?.to_string(), footprint);
    }
    Ok(out)
}

/// Reads `library/dev/<id>/device.lp`.
pub fn device(bytes: &[u8], tally: &mut Tally) -> Result<Device, ReadError> {
    let root = parse(bytes, "librepcb_device", "a device.lp")?;
    about(tally);
    tally.others(
        &root,
        &[
            "name",
            "description",
            "keywords",
            "author",
            "version",
            "created",
            "deprecated",
            "generated_by",
            "category",
            "resource",
            "approved",
            "component",
            "package",
            "pad",
            "part",
        ],
    );
    let package = root.need("package")?;
    if !is_id(package) {
        return Err(bad("a device names no package"));
    }
    let mut signals = BTreeMap::new();
    for p in root.all("pad") {
        if let Some(signal) = p.get("signal").filter(|s| *s != "none") {
            signals.insert(p.id()?.to_string(), signal.to_string());
        }
    }
    Ok(Device {
        package: package.to_string(),
        signals,
    })
}
