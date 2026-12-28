//! KiCad `.kicad_pcb` reader: reads a board file into the neutral model in the `board-model`
//! crate.
//!
//! A `.kicad_pcb` is a text file of nested s-expressions. KiCad 4 through 10 files are read (those of
//! KiCad 4 and 5 through `kicad5.rs`); other version headers give an empty board with a note.
//! Everything here is derived from KiCad's published file-format
//! documentation and from boards we made ourselves (see README.md and LEGAL.md): never from
//! KiCad's source code.
//!
//! What is read: the outline from `Edge.Cuts` (lines, arcs, circles, rectangles, polygons) with
//! its cutouts; the thickness from the stack-up; the layer list in stack order; footprints with
//! placement, side, rotation and 3D model references; tracks, arcs, vias, pads and filled zones;
//! silkscreen lines, arcs, circles, polygons and texts, with their text variables filled in
//! ([`read_with`]); per-side stack-up mask and silk colors and copper finish. Anything else
//! becomes a note. Stack-up material names, electrical properties, coating specifications and
//! fabrication flags are retained as Info notes where the neutral model has no matching field.

mod appearance;
mod barcode;
mod copies;
mod dimensions;
mod embedded_models;
mod facts;
mod fonts;
mod geom;
mod kept;
mod kicad5;
mod marks;
mod outline;
mod outline_repair;
mod padshape;
mod project;
mod reader;
mod stackup;
mod text_vars;
mod zones;

pub use kicad_sexpr as sexpr;
pub use project::{has_custom_rules, project_rules, ProjectClass, ProjectRules};
pub use text_vars::{project_variables, Variables, MAX_DEPTH, MAX_LEN};

use board_model::{Detection, InputFormat, ReadError, ReadOutcome, MAX_INPUT_BYTES};

/// The names of a board's pins and libraries and its supply nets, which the board model does
/// not hold.
pub fn circuit_facts(bytes: &[u8]) -> Result<board_model::circuit::CircuitFacts, ReadError> {
    facts::read(bytes)
}

/// The KiCad `.kicad_pcb` format.
#[derive(Clone, Copy, Debug, Default)]
pub struct KiCad;

/// True when the text starts (after white space) with the `(kicad_pcb` token.
fn starts_like_a_board(head: &[u8]) -> bool {
    let text = head.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(head);
    let start = text
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(text.len());
    let rest = text.get(start..).unwrap_or(&[]);
    let Some(after) = rest.strip_prefix(b"(kicad_pcb") else {
        return false;
    };
    // The token ends at white space, a parenthesis or the end of what was given.
    after
        .first()
        .is_none_or(|b| b.is_ascii_whitespace() || *b == b'(' || *b == b')')
}

/// The most layers of a board. A real one lists a few dozen, and the check for connected copper
/// takes no more than this either.
const MAX_LAYERS: usize = 256;
/// The longest name of a layer, in bytes: 1,000 characters of any script, which our own writers
/// may give a layer, fit. The names are repeated for each text, zone, and sheet.
const MAX_LAYER_NAME_BYTES: usize = 4_096;

/// Whether a name in the layer table, or the name or type of a layer of the stack-up, is longer
/// than [`MAX_LAYER_NAME_BYTES`].
fn has_long_layer_name(root: &sexpr::Node) -> bool {
    let table = root.child("layers").map(sexpr::Node::args).unwrap_or(&[]);
    let named = table.iter().flat_map(|entry| match entry {
        sexpr::Node::List(items) => items.as_slice(),
        _ => &[],
    });
    let stack = root.child("setup").and_then(|s| s.child("stackup"));
    let sheets = stack
        .into_iter()
        .flat_map(|s| s.children("layer"))
        .flat_map(|l| {
            let kind = l.child("type").and_then(|t| t.args().first());
            l.args().first().into_iter().chain(kind)
        });
    named
        .chain(sheets)
        .filter_map(sexpr::Node::text)
        .any(|name| name.len() > MAX_LAYER_NAME_BYTES)
}

impl InputFormat for KiCad {
    fn id(&self) -> &'static str {
        "kicad_pcb"
    }

    fn name(&self) -> &'static str {
        "KiCad PCB (.kicad_pcb)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["kicad_pcb"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let named = extension.is_some_and(|e| e.eq_ignore_ascii_case("kicad_pcb"));
        match (starts_like_a_board(head), named) {
            (true, _) => Detection::Yes,
            (false, true) => Detection::MaybeByName,
            (false, false) => Detection::No,
        }
    }

    fn read_mapped(
        &self,
        bytes: &[u8],
        mapping: &board_model::LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        read_for_display(bytes, &Variables::default(), false, false, mapping)
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        read_with(bytes, &Variables::default())
    }

    fn lists_layers(&self) -> bool {
        true
    }

    fn layers(&self, bytes: &[u8]) -> Result<Vec<board_model::LayerListing>, ReadError> {
        match parse(bytes)? {
            Parsed::Board(root, _) => Ok(reader::layer_list::list(&root)),
            Parsed::Unsupported(message) => Err(ReadError::NotYet(message)),
        }
    }
}

/// Reads a board file like [`KiCad`]'s `read`, filling in its texts' text variables with what
/// `variables` adds to the board file (its file name and its project's variables).
pub fn read_with(bytes: &[u8], variables: &Variables) -> Result<ReadOutcome, ReadError> {
    read_for_display(
        bytes,
        variables,
        false,
        false,
        &board_model::LayerMap::default(),
    )
}

/// Reads a board file as [`read_with`] does, and also the drawings and texts on its fabrication,
/// courtyard, comment, drawing, eco, margin, and user layers. Each stays on its own layer of kind
/// [`board_model::LayerKind::Other`]. A design file keeps them; the solid of a board does not
/// show them.
pub fn read_for_design(bytes: &[u8], variables: &Variables) -> Result<ReadOutcome, ReadError> {
    read_for_display(
        bytes,
        variables,
        false,
        true,
        &board_model::LayerMap::default(),
    )
}

/// [`read_for_design`] with explicit board-layer roles. All that is not on a mapped layer is as
/// without the mapping ([`board_model::map_design`]): the notes for people, the zones and their
/// settings, the locks, and the groups.
pub fn read_for_design_mapped(
    bytes: &[u8],
    variables: &Variables,
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, ReadError> {
    if mapping.0.is_empty() {
        return read_for_design(bytes, variables);
    }
    let (root, old) = match parse(bytes)? {
        Parsed::Board(root, old) => (root, old),
        Parsed::Unsupported(message) => return Ok(unsupported(message)),
    };
    let listed = reader::layer_list::list(&root);
    let named = mapping.checked(&listed)?;
    let mut out = reader::read(root, old.as_ref(), variables, false, true, &named)?;
    let how = board_model::DesignMapping::default();
    board_model::map_design(&mut out, &listed, mapping, how)?;
    Ok(out)
}

/// Reads texts as KiCad STEP displays them: board-level properties are not expanded.
/// The ordinary reader retains the editor display behavior.
pub fn read_for_step(bytes: &[u8], variables: &Variables) -> Result<ReadOutcome, ReadError> {
    read_for_step_mapped(bytes, variables, &board_model::LayerMap::default())
}

/// Reads the STEP display with explicit board-layer roles.
pub fn read_for_step_mapped(
    bytes: &[u8],
    variables: &Variables,
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, ReadError> {
    read_for_display(bytes, variables, true, false, mapping)
}

fn read_for_display(
    bytes: &[u8],
    variables: &Variables,
    step: bool,
    design: bool,
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, ReadError> {
    match parse(bytes)? {
        Parsed::Board(root, old) => {
            reader::read(root, old.as_ref(), variables, step, design, mapping)
        }
        Parsed::Unsupported(message) => Ok(unsupported(message)),
    }
}

/// An empty board. The command line reports the Dropped note on it as the reason.
fn unsupported(message: String) -> ReadOutcome {
    ReadOutcome {
        notes: vec![board_model::Note {
            severity: board_model::Severity::Dropped,
            message,
        }],
        ..ReadOutcome::default()
    }
}

/// The net classes and minimums that a board of KiCad 4 or 5 holds in itself, as KiCad keeps them
/// in a project file today. `None` for a newer board, which has none, for one that states
/// none, and for a file that cannot be read.
pub fn board_rules(bytes: &[u8]) -> Option<ProjectRules> {
    let Ok(Parsed::Board(_, Some(old))) = parse(bytes) else {
        return None;
    };
    let rules = old.rules;
    (!rules.classes.is_empty() || !rules.minimums.is_empty()).then_some(rules)
}

/// A parsed board file, or why its version is not read.
enum Parsed {
    /// With what a board of KiCad 4 or 5 says beside the newer forms.
    Board(sexpr::Node, Option<kicad5::Old>),
    Unsupported(String),
}

/// Parses a board file and checks its version header.
fn parse(bytes: &[u8]) -> Result<Parsed, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text = String::from_utf8_lossy(bytes);
    let mut root = sexpr::parse(&text).map_err(ReadError::Invalid)?;
    if root.head() != Some("kicad_pcb") {
        return Err(ReadError::Invalid(
            "the file does not start with (kicad_pcb".into(),
        ));
    }
    let versions: Vec<_> = root.children("version").collect();
    let version = versions
        .first()
        .and_then(|v| v.str_at(0))
        .ok_or_else(|| ReadError::Invalid("KiCad board has no version header".into()))?;
    let number = version.parse::<u64>().ok();
    let old = number.is_some_and(|v| kicad5::VERSIONS.contains(&v));
    let supported = old || number.is_some_and(|v| (20_211_014..=20_260_206).contains(&v));
    if versions.len() != 1 || versions.first().is_some_and(|v| v.args().len() != 1) {
        return Err(ReadError::Invalid(
            "KiCad board has more than one version header".into(),
        ));
    }
    if !supported {
        return Ok(Parsed::Unsupported(format!(
            "This board's KiCad file version {version} is outside what we read (20211014 through 20260206, KiCad 6 to 10, and the KiCad 4 and 5 versions 4, 20160815, 20170123, 20170920, 20171114, and 20171130). Open it in KiCad 6 or newer, save it, and convert again."
        )));
    }
    // Every layer is compared with every other one, and an item on `*.Cu` lies on each.
    if root
        .child("layers")
        .is_some_and(|l| l.args().len() > MAX_LAYERS)
    {
        return Err(ReadError::Invalid(format!(
            "the board lists more than {MAX_LAYERS} layers"
        )));
    }
    if has_long_layer_name(&root) {
        return Err(ReadError::Invalid(format!(
            "a layer name of the board is longer than {MAX_LAYER_NAME_BYTES} bytes"
        )));
    }
    let old = old.then(|| kicad5::upgrade(&mut root));
    Ok(Parsed::Board(root, old))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_content_and_by_name() {
        let k = KiCad;
        assert_eq!(k.detect(b"(kicad_pcb (version 1)", None), Detection::Yes);
        assert_eq!(k.detect(b"\n  (kicad_pcb\n", Some("txt")), Detection::Yes);
        assert_eq!(k.detect(b"(kicad_pcbx", Some("txt")), Detection::No);
        assert_eq!(
            k.detect(b"(kicad_sch", Some("KiCad_PCB")),
            Detection::MaybeByName
        );
        assert_eq!(k.detect(b"hello", Some("pcbdoc")), Detection::No);
        assert_eq!(k.detect(b"", None), Detection::No);
    }
}
