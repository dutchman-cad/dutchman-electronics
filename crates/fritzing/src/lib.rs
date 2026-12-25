//! Fritzing reader: the board view of a sketch (`.fzz`, and `.fz` without its parts) into the
//! neutral board model.
//!
//! This reader is derived only from published sketches with open licenses and from the W3C's SVG
//! Recommendation (docs/fritzing/sources.md). docs/fritzing/plan.md lists every fact with the
//! sketch that shows it. Fritzing's own program is GPL and was not used.
//!
//! It reads the outline, traces, vias, holes, copper fills as saved, the areas that keep fills
//! out, texts and pictures, the place of each part, the pads and silkscreen of the parts that the
//! file carries, and the nets that its connections state. Pads of library parts are not in the file and are never guessed. Whatever
//! is left out is counted in a [`board_model::Note`].

use board_model::{Detection, InputFormat, ReadError, ReadOutcome, MAX_INPUT_BYTES};

mod geom;
mod nets;
mod notes;
mod parts;
mod sketch;
mod svg;
mod xml;
mod zip;

/// The Fritzing sketch format.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fritzing;

impl InputFormat for Fritzing {
    fn id(&self) -> &'static str {
        "fritzing"
    }

    fn name(&self) -> &'static str {
        "Fritzing sketch (.fzz, .fz)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["fzz", "fz"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let named = |wanted: &str| extension.is_some_and(|ext| ext.eq_ignore_ascii_case(wanted));
        if zip::is_zip(head) {
            // Any file in the archive may come first, and each kind has a name of its own.
            let is_ours = zip::first_name(head).is_some_and(|name| {
                name.ends_with(".fz")
                    || (name.starts_with("part.") && name.ends_with(".fzp"))
                    || (name.starts_with("svg.") && name.ends_with(".svg"))
            });
            return if is_ours || named("fzz") {
                Detection::Yes
            } else {
                Detection::No
            };
        }
        if is_sketch_xml(head) {
            Detection::Yes
        } else if named("fzz") || named("fz") {
            Detection::MaybeByName
        } else {
            Detection::No
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(ReadError::TooLarge { bytes: bytes.len() });
        }
        if zip::is_zip(bytes) {
            let mut archive = zip::Archive::open(bytes)?;
            let sketches: Vec<String> = archive
                .names()
                .filter(|name| name.ends_with(".fz"))
                .map(str::to_owned)
                .collect();
            let [sketch] = sketches.as_slice() else {
                return Err(invalid(format!(
                    "the .fzz archive holds {} sketches instead of one",
                    sketches.len()
                )));
            };
            let sketch = archive.read(sketch)?;
            sketch::read(&sketch, Some(&mut archive))
        } else {
            sketch::read(bytes, None)
        }
    }
}

/// Whether the text starts with the root of a sketch: a `module` with a `fritzingVersion`. A part
/// file has a `moduleId` instead.
fn is_sketch_xml(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    // Skip the XML declaration, a document type, and comments.
    loop {
        let end = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            ">"
        } else {
            break;
        };
        match rest.split_once(end) {
            Some((_, after)) => rest = after.trim_start(),
            None => return false,
        }
    }
    let Some(tag) = rest.strip_prefix("<module") else {
        return false;
    };
    let tag = tag.split('>').next().unwrap_or("");
    tag.starts_with(char::is_whitespace)
        && tag.contains("fritzingVersion")
        && !tag.contains("moduleId")
}

pub(crate) fn invalid(why: impl std::fmt::Display) -> ReadError {
    ReadError::Invalid(format!("Fritzing: {why}"))
}
