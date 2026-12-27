//! The words for something that a writer leaves out. They are for people who never saw the
//! document, so no name of a field stands in them.

/// What a value that is left out means for the person who opens the file: the field, what
/// happens to its object, and what to look at.
type Said = (&'static str, &'static str, &'static str);

const SAID: &[Said] = &[
    (
        "absolute",
        "has no known margin for its solder mask or paste",
        CHECK_OPENING,
    ),
    (
        "affects",
        "loses part of what it keeps out",
        "Check there what it forbids.",
    ),
    ("aliases", "loses its other names", NOT_COPPER),
    (
        "allow_missing_courtyard",
        "loses its mark that it may have no courtyard",
        "The design check there may report it.",
    ),
    (
        "allow_solder_mask_bridges",
        "loses its mark that its mask openings may bridge",
        "The design check there may report it.",
    ),
    (
        "anchor",
        "loses the point it is placed by",
        "Check its place there.",
    ),
    ("appearance", "loses its color", NOT_COPPER),
    ("attributes", "loses its extra data fields", NOT_COPPER),
    ("backdrill", "loses the back-drill of its hole", TELL_MAKER),
    (
        "board_only",
        "loses its mark that it has no schematic symbol",
        "Check the board against the schematic there.",
    ),
    ("body_mode", "loses a setting of its 3D body", NOT_COPPER),
    (
        "bold",
        "loses its bold setting",
        "Its letters can look thinner or thicker.",
    ),
    (
        "cap",
        "loses the shape of its ends",
        "They can look different, such as round in place of square.",
    ),
    ("capped", "loses its capping setting", TELL_MAKER),
    (
        "classes",
        "loses a net class",
        "Check there which rules it follows.",
    ),
    (
        "clearance",
        "loses its own clearance",
        "Check its distance to other copper there.",
    ),
    ("copper_weight_oz", "loses its copper weight", TELL_MAKER),
    ("covered", "loses its covering setting", TELL_MAKER),
    (
        "dielectric_constant",
        "loses its dielectric constant",
        TELL_MAKER,
    ),
    (
        "dielectric_type",
        "loses its kind, such as core or prepreg",
        TELL_MAKER,
    ),
    (
        "drills",
        "loses a hole, or a setting of one",
        "Compare it with the original board.",
    ),
    (
        "engine",
        "loses the name of the program that filled it",
        NOT_COPPER,
    ),
    (
        "engine_version",
        "loses the version of the program that filled it",
        NOT_COPPER,
    ),
    (
        "exclude_from_bom",
        "loses its mark that keeps it out of the bill of materials",
        "Check your parts list.",
    ),
    (
        "exclude_from_position_files",
        "loses its mark that keeps it out of the position files",
        "Check your position file.",
    ),
    (
        "fill",
        "loses its saved copper, or a detail of it",
        "Fill the zones again there.",
    ),
    (
        "fill_style",
        "loses its fill pattern",
        "Check there how it is filled.",
    ),
    (
        "filled",
        "does not say whether it is filled",
        "Compare it with the original board.",
    ),
    ("finish", "loses its surface finish", TELL_MAKER),
    (
        "fitted",
        "does not say whether it is fitted",
        "Check your parts list.",
    ),
    (
        "font",
        "loses its font",
        "Its letters have another shape and size there.",
    ),
    ("function", "loses the name of its function", NOT_COPPER),
    ("gap", "loses the gap around its pads", CHECK_PADS),
    (
        "hatch",
        "loses the settings of its hatch",
        "Check there how it is filled.",
    ),
    (
        "input_digest",
        "loses the mark that tells whether its saved copper is up to date",
        "Fill the zones again there if you are not sure.",
    ),
    (
        "island_removal",
        "loses its setting for loose pieces of copper",
        CHECK_ISLANDS,
    ),
    (
        "italic",
        "loses its slant setting",
        "Its letters can look different.",
    ),
    (
        "join",
        "loses the shape of its corners",
        "They can look different, such as round in place of square.",
    ),
    (
        "knockout",
        "loses its setting for letters cut out of a filled box",
        "Compare it with the original board.",
    ),
    (
        "layers",
        "loses its own shape on a layer",
        "Compare that layer with the original board.",
    ),
    (
        "license",
        "loses its license text",
        "Keep that text with the file if you share it.",
    ),
    (
        "line_spacing",
        "loses its line spacing",
        "Its lines can sit closer together or farther apart.",
    ),
    (
        "locked",
        "does not say whether it is locked",
        "Lock it there if nobody should move it.",
    ),
    ("loss_tangent", "loses its loss tangent", TELL_MAKER),
    (
        "margins",
        "loses its own margin for the solder mask or paste",
        CHECK_OPENING,
    ),
    ("material", "loses its material", TELL_MAKER),
    (
        "min_area",
        "loses the smallest size of a loose piece of copper",
        CHECK_ISLANDS,
    ),
    (
        "min_width",
        "loses its smallest copper width",
        "Thin copper can look different after a new fill.",
    ),
    (
        "mirror",
        "does not say whether it is mirrored",
        "Check there that it reads the right way.",
    ),
    ("models", "loses a 3D model, or a detail of one", NOT_COPPER),
    ("name", "loses its name", NOT_COPPER),
    ("net", "has no net", "Set one there if it needs one."),
    (
        "net_tie_pad_groups",
        "loses its net tie",
        "The design check there may report a short.",
    ),
    (
        "number",
        "has no number",
        "Type it in there if you need it.",
    ),
    (
        "owner",
        "is not tied to its part",
        "It stays in place, but does not move with the part.",
    ),
    (
        "pad_nets",
        "has a pad without its net",
        "Set the net of that pad there if it needs one.",
    ),
    (
        "paste",
        "does not say whether it gets solder paste",
        CHECK_OPENING,
    ),
    (
        "pen_width",
        "loses its line width",
        "Its lines can look thinner or thicker.",
    ),
    (
        "pins",
        "loses its list of pins",
        "Pads keep their own nets.",
    ),
    (
        "plating",
        "does not say whether its hole is plated",
        TELL_MAKER,
    ),
    (
        "plating_thickness",
        "loses the thickness of the copper in its hole",
        TELL_MAKER,
    ),
    ("plugged", "loses its plugging setting", TELL_MAKER),
    (
        "priority",
        "loses its place in the fill order",
        "Where zones overlap, check there which one has the copper.",
    ),
    (
        "properties",
        "loses a data field",
        "Type it in there if you need it.",
    ),
    (
        "ratio",
        "loses the part of its mask or paste margin that grows with its size",
        CHECK_OPENING,
    ),
    ("roles", "loses a note about what it is for", NOT_COPPER),
    (
        "rule_overrides",
        "loses the rules of its own",
        "Check the design rules there.",
    ),
    ("schematic", "loses its link to the schematic", NOT_COPPER),
    (
        "size_meaning",
        "does not say whether its hole size is before or after plating",
        TELL_MAKER,
    ),
    (
        "source_id",
        "loses the ID it has in the original file",
        NOT_COPPER,
    ),
    (
        "source_ref",
        "loses the ID it has in the original file",
        NOT_COPPER,
    ),
    (
        "span",
        "does not say which layers its hole joins",
        TELL_MAKER,
    ),
    (
        "spoke_angle",
        "loses the angle of the spokes to its pads",
        CHECK_PADS,
    ),
    (
        "spoke_count",
        "loses the number of spokes to its pads",
        CHECK_PADS,
    ),
    (
        "spoke_width",
        "loses the width of the spokes to its pads",
        CHECK_PADS,
    ),
    (
        "style",
        "loses its line pattern",
        "A dashed line can look solid.",
    ),
    (
        "tenting",
        "does not say whether solder mask covers it on a side",
        CHECK_OPENING,
    ),
    (
        "thermal",
        "loses its settings for how pads and zones join",
        CHECK_PADS,
    ),
    (
        "tie",
        "loses its place in the fill order",
        "Where zones overlap, check there which one has the copper.",
    ),
    (
        "ties",
        "loses its list of joined nets",
        "Check there that those nets may touch.",
    ),
    (
        "transform",
        "loses a tilt, a scale, or a mirror",
        "Compare its place with the original board.",
    ),
    (
        "value",
        "loses its value",
        "Type it in there if you need it.",
    ),
    (
        "via_type",
        "loses its kind, such as blind or buried",
        TELL_MAKER,
    ),
    (
        "visible",
        "does not say whether it is shown",
        "Check it there.",
    ),
    (
        "wrap_width",
        "loses the width at which its lines wrap",
        "A long line can run past its place.",
    ),
    ("z", "loses its height above the board", NOT_COPPER),
];

const NOT_COPPER: &str = "The copper is not affected.";
const TELL_MAKER: &str = "Tell the board maker if it matters.";
const CHECK_OPENING: &str = "Check the opening there.";
const CHECK_PADS: &str = "Check there how pads and zones join.";
const CHECK_ISLANDS: &str = "Check for them after you fill the zones there.";

/// Fields whose members have free names, so nothing after them is a field.
const FREE_NAMES: &[&str] = &["attributes", "layers", "pad_nets", "properties", "tenting"];

/// Each list of a document: its field, one of its things, and all of them.
const THINGS: &[(&str, &str, &str)] = &[
    (
        "anchors",
        "A named point of a footprint",
        "The named points",
    ),
    ("barcodes", "A barcode", "The barcodes"),
    ("bodies", "A 3D body", "The 3D bodies"),
    (
        "boundary",
        "A part of the board outline",
        "The whole board outline",
    ),
    ("components", "A part", "The parts"),
    ("copper_regions", "A copper area", "The copper areas"),
    (
        "differential_pairs",
        "A differential pair",
        "The differential pairs",
    ),
    ("dimensions", "A dimension", "The dimensions"),
    ("drills", "A separate hole", "The separate holes"),
    ("footprints", "A footprint", "The footprints"),
    ("frames", "A drawing frame", "The drawing frames"),
    ("graphics", "A drawing", "The drawings"),
    ("groups", "A group", "The groups"),
    ("keepouts", "A keepout area", "The keepout areas"),
    ("layers", "A layer", "The layers"),
    ("netclasses", "A net class", "The net classes"),
    ("nets", "A net", "The nets"),
    ("pads", "A pad", "The pads"),
    ("resources", "An embedded file", "The embedded files"),
    ("routes", "A track", "The tracks"),
    (
        "rule_areas",
        "A keepout area of a part",
        "The keepout areas of parts",
    ),
    ("rules", "A design rule", "The design rules"),
    ("stackup", "A sheet of the layer stack", "The layer stack"),
    ("tables", "A table", "The tables"),
    ("texts", "A text", "The texts"),
    ("variants", "An assembly variant", "The assembly variants"),
    ("vias", "A via", "The vias"),
    ("zones", "A copper zone", "The copper zones"),
];

/// The lists that a part or a footprint holds in turn.
const INSIDE: &[&str] = &["anchors", "graphics", "pads", "rule_areas", "texts"];

/// The message for something that a writer leaves out: what is missing, what that means, and what
/// to do. `path` is the note's path, such as `/boards/ID/vias/ID/net`, and `target` names what is
/// written, such as "the KiCad board". The words are the same for every object of a kind, so that
/// [`crate::gather`] can count them in one note; the paths tell the objects apart.
pub fn not_written(target: &str, path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let mut rest = match parts.split_first() {
        Some((&"boards", [_, inside @ ..])) if !inside.is_empty() => inside,
        _ => parts.as_slice(),
    };
    let plain = |field: &str| field.replace('_', " ");
    let Some((&family, tail)) = rest.split_first() else {
        return format!("A detail of the board is not in {target}.");
    };
    if family == "extensions" {
        return format!(
            "Extra data that another program added is not in {target}. Compare it with the \
             original board."
        );
    }
    let Some(mut thing) = thing(family) else {
        // One value of the whole board or document.
        let last = tail
            .iter()
            .rev()
            .find(|p| p.parse::<u64>().is_err())
            .unwrap_or(&family);
        return format!(
            "This is not in {target}: the board's {}. Compare it with the original board.",
            plain(last)
        );
    };
    if tail.is_empty() {
        let (_, _, all) = thing;
        return format!(
            "{all} could not all be written to {target}. Compare the file with the original board."
        );
    }
    rest = tail;
    // A part's or a footprint's own list names a closer thing.
    if matches!(family, "components" | "footprints") {
        let own = rest.iter().enumerate().skip(1).find_map(|(at, part)| {
            let inner = INSIDE.contains(part).then(|| self::thing(part)).flatten()?;
            let after = rest.get(at.saturating_add(1)..)?;
            (!after.is_empty()).then_some((inner, after))
        });
        if let Some((inner, after)) = own {
            thing = inner;
            rest = after;
        }
    }
    let (_, one, _) = thing;
    // The first part is the object's ID, or the start of one that holds slashes.
    let fields = rest.get(1..).unwrap_or_default();
    let mut said = None;
    for field in fields {
        if let Some(found) = SAID.iter().find(|(name, _, _)| name == field) {
            said = Some(found);
        }
        if FREE_NAMES.contains(field) {
            break;
        }
    }
    match said {
        Some((_, what, then)) => format!("{one} {what} in {target}. {then}"),
        None if fields.is_empty() => format!(
            "{one} could not be written and is missing from {target}. Add it there if you need it."
        ),
        None => format!(
            "{one}, or a detail of it, is missing from {target}. Compare it with the original board."
        ),
    }
}

fn thing(family: &str) -> Option<(&'static str, &'static str, &'static str)> {
    THINGS.iter().copied().find(|(name, _, _)| *name == family)
}
