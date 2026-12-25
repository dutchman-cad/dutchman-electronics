//! DipTrace reader: a board saved as DipTrace XML (`.dipxml`) into the neutral board model.
//!
//! This reader is derived only from the XML specification that DipTrace publishes and from test
//! boards of our own that DipTrace saved (docs/diptrace/sources.md). Where the two differ, we
//! follow the files: docs/diptrace/plan.md lists every fact with the text or board that shows it.
//!
//! It reads the outline, cutouts, the layer stack, tracks, vias, pads, holes, parts, nets, and the
//! drawings on silkscreen, copper, and solder mask. DipTrace does not save the filled copper of a
//! pour, only its boundary and settings, so a pour is kept without copper. Whatever is left out
//! is counted in a [`board_model::Note`].

use board_model::{Detection, InputFormat, ReadError, ReadOutcome, MAX_INPUT_BYTES};

mod fill;
mod geom;
mod notes;
mod read;
mod xml;

/// The DipTrace XML board format.
#[derive(Clone, Copy, Debug, Default)]
pub struct DipTrace;

impl InputFormat for DipTrace {
    fn id(&self) -> &'static str {
        "diptrace"
    }

    fn name(&self) -> &'static str {
        "DipTrace XML board (.dipxml)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["dipxml", "dip"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let named = |wanted: &str| extension.is_some_and(|ext| ext.eq_ignore_ascii_case(wanted));
        if source_type(head).is_some_and(|kind| kind == "DipTrace-PCB") {
            Detection::Yes
        } else if named("dipxml") || named("dip") {
            Detection::MaybeByName
        } else {
            Detection::No
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(ReadError::TooLarge { bytes: bytes.len() });
        }
        let start = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if start.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'<') {
            return Err(ReadError::NotYet(
                "this is DipTrace's own binary file: open it in DipTrace and choose File > \
                 Save As > DipTrace Files XML (*.dipxml), then give us that file"
                    .to_owned(),
            ));
        }
        read::read(bytes)
    }
}

/// The `Type` of the `Source` element that starts a DipTrace XML file.
fn source_type(head: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(head);
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    // Skip the XML declaration and comments.
    loop {
        let end = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<?") {
            "?>"
        } else {
            break;
        };
        rest = rest.split_once(end)?.1.trim_start();
    }
    let tag = rest.strip_prefix("<Source")?.split('>').next()?;
    let value = tag.split_once(" Type=\"")?.1;
    Some(value.split('"').next()?.to_owned())
}

pub(crate) fn invalid(why: impl std::fmt::Display) -> ReadError {
    ReadError::Invalid(format!("DipTrace: {why}"))
}
