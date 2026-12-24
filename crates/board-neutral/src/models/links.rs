//! Links of a KiCad board to model files, kept as linked resources. A link through a variable or
//! a relative path stays as the source has it. An absolute path, or one through a folder of the
//! kind that holds people's files, can name a person or a computer, so only its file name stays,
//! in the project's folder, as `privacy-check` counts such paths as personal traces.
use std::collections::{BTreeMap, BTreeSet};

use board_model as b;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model as n;
use sha2::{Digest, Sha256};

use super::{instance, media_type, STEP_TYPE};
use crate::dropped;

/// The longest link that is kept, in bytes.
const LONGEST: usize = 1024;
/// The most files and variables that the note names.
const MOST_NAMED: usize = 20;
/// The variable of the project's folder.
const PROJECT: &str = "KIPRJMOD";

/// Where a kept link leads.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    /// KiCad's own library, which every computer with KiCad has.
    Library,
    /// A folder variable of the designer's own.
    Own(String),
    /// A file that must go where the board goes.
    Beside,
    /// The same, after the folder part of the source's path was left out.
    Moved,
}

/// The links that end in one file name in the project's folder.
#[derive(Default)]
struct Name {
    /// The first link whose folder is left out, with `/` for each `\`.
    moved: Option<String>,
    /// Whether a different link also loses its folder.
    others: bool,
    /// Whether a link of the source already leads to this name in the project's folder.
    stays: bool,
}

impl Name {
    /// Whether a moved link would become one with a different link.
    fn shared(&self) -> bool {
        self.moved.is_some() && (self.others || self.stays)
    }
}

/// The links of one conversion.
#[derive(Default)]
pub(super) struct Links {
    /// The resource of each different link.
    resources: BTreeMap<String, String>,
    /// The links to files that must be brought along.
    copy: BTreeSet<String>,
    /// Those of them whose folder was left out.
    moved: BTreeSet<String>,
    variables: BTreeSet<String>,
    /// The file names in the project's folder, in lower case, since not every computer tells
    /// two cases apart.
    names: BTreeMap<String, Name>,
}

impl Links {
    /// Looks at one link of the source before any is kept, so that two different links never
    /// become one.
    pub(super) fn see(&mut self, file: &str) {
        let Some((uri, place)) = portable(file) else {
            return;
        };
        match place {
            Place::Moved => {
                let name = self.names.entry(last(&uri).to_lowercase()).or_default();
                let source = file.replace('\\', "/");
                match &name.moved {
                    None => name.moved = Some(source),
                    Some(first) => name.others |= *first != source,
                }
            }
            Place::Beside => {
                if let Some(top) = at_top(&uri) {
                    self.names.entry(top.to_lowercase()).or_default().stays = true;
                }
            }
            Place::Library | Place::Own(_) => {}
        }
    }

    /// Gives the part an instance of the linked file, or says why not in a note.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn keep(
        &mut self,
        model: &b::ModelRef,
        file: &str,
        transform: n::Transform3,
        hidden: bool,
        out: &mut Vec<n::ModelInstance>,
        doc: &mut n::Document,
        field: &str,
    ) {
        let Some((uri, place)) = portable(file) else {
            dropped(
                doc,
                field,
                format!(
                    "A link to a 3D model file is left out: it is longer than {LONGEST} bytes, \
                     holds control characters, or names no file."
                ),
            );
            return;
        };
        let name = last(&uri);
        if place == Place::Moved
            && self
                .names
                .get(&name.to_lowercase())
                .is_some_and(Name::shared)
        {
            dropped(
                doc,
                field,
                format!(
                    "A link to the 3D model file {name:?} is omitted: the board has a different \
                     link that ends in the same name, and without its folder, which can name a \
                     person or a computer, the two would be one. Add the right model here."
                ),
            );
            return;
        }
        match place {
            Place::Library => {}
            Place::Own(variable) => {
                self.variables.insert(variable);
            }
            Place::Beside => {
                self.copy.insert(uri.clone());
            }
            Place::Moved => {
                self.copy.insert(uri.clone());
                self.moved.insert(uri.clone());
            }
        }
        let next = self.resources.len();
        let resource = self
            .resources
            .entry(uri.clone())
            .or_insert_with(|| {
                let id = format!("link-{next}");
                doc.resources.insert(id.clone(), linked(&uri));
                id
            })
            .clone();
        let mut made = instance(resource, transform, hidden);
        made.appearance = model.opacity.map(opacity_appearance);
        out.push(made);
    }

    /// One note on what the user must do for the links to lead somewhere.
    pub(super) fn note(self, doc: &mut n::Document) {
        let mut message = String::new();
        if !self.copy.is_empty() {
            message.push_str(&format!(
                "These 3D model files are linked, not stored in the board. Copy them along with \
                 the new board, so that its links find them: {}.",
                named(&self.copy)
            ));
        }
        if !self.moved.is_empty() {
            message.push_str(&format!(
                " The folders of {} of these links are left out, since they can name a person or \
                 a computer: put those files into the project's folder.",
                self.moved.len()
            ));
        }
        if !self.variables.is_empty() {
            message.push_str(&format!(
                " Some links to 3D model files use folder variables of your own: {}. KiCad finds \
                 those files only where the variables are set.",
                named(&self.variables)
            ));
        }
        if !message.is_empty() {
            doc.notes.push(
                Note::new("resource.unresolved", Stage::Encode, message.trim_start())
                    .with_path("/resources"),
            );
        }
    }
}

fn named(all: &BTreeSet<String>) -> String {
    let mut names: Vec<String> = all
        .iter()
        .take(MOST_NAMED)
        .map(|name| format!("{name:?}"))
        .collect();
    let more = all.len().saturating_sub(names.len());
    if more > 0 {
        names.push(format!("and {more} more"));
    }
    names.join(", ")
}

/// Whether the source's link is a path, and not an address such as `kicad-embed://`.
pub(super) fn is_path(file: &str) -> bool {
    !file.contains("://")
}

/// Whether a note of the reader says what a kept link makes untrue: that the file is only
/// named, that a hidden link is left out, or that a scale needs the file rewritten.
pub(crate) fn kept_link_answers(message: &str) -> bool {
    [
        "3D model file(s) named by the board, not stored in it",
        "hidden 3D model(s) were omitted, as KiCad hides them",
        "non-uniform 3D model scale(s) require STEP geometry rewriting",
    ]
    .iter()
    .any(|said| message.contains(said))
}

/// The opacity of a model in KiCad's words, as the source's description of its appearance: the
/// file keeps its own colors, so there is no color to state.
pub(super) fn opacity_appearance(opacity: f64) -> n::Color {
    n::Color {
        source: Some(format!("(opacity {opacity})")),
        rgba: None,
    }
}

/// A resource for a link. We hold no bytes of it, so it states the length and the digest of no
/// bytes.
fn linked(uri: &str) -> n::Resource {
    let name = last(uri);
    let lower = name.to_ascii_lowercase();
    let media = if lower.ends_with(".step") || lower.ends_with(".stp") {
        STEP_TYPE
    } else {
        media_type(&[])
    };
    n::Resource {
        media_type: media.into(),
        byte_length: 0,
        sha256: Sha256::digest([])
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        original_name: Some(name.to_string()),
        data: n::ResourceData::Linked {
            uri: uri.to_string(),
        },
        native_checksum: None,
        license: None,
    }
}

/// What follows the last separator of a path.
fn last(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The name of the file that a link to a file beside the board leads to, when that file stands
/// in the project's folder itself.
fn at_top(uri: &str) -> Option<&str> {
    let mut at: Vec<&str> = Vec::new();
    for part in variable(uri).1.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                at.pop()?;
            }
            _ => at.push(part),
        }
    }
    match at.as_slice() {
        [name] => Some(*name),
        _ => None,
    }
}

/// The variable a path starts with, `${NAME}` or `$(NAME)`, and the rest of the path.
fn variable(file: &str) -> (Option<&str>, &str) {
    for (open, close) in [("${", '}'), ("$(", ')')] {
        if let Some((name, rest)) = file
            .strip_prefix(open)
            .and_then(|after| after.split_once(close))
        {
            return (Some(name), rest);
        }
    }
    (None, file)
}

/// The variables of KiCad's own model library, in the names of all its versions.
fn is_library(name: &str) -> bool {
    name == "KISYS3DMOD"
        || name
            .strip_prefix("KICAD")
            .and_then(|rest| rest.strip_suffix("_3DMODEL_DIR"))
            .is_some_and(|version| version.bytes().all(|b| b.is_ascii_digit()))
}

/// The link as it goes into the new board, and where it leads. `None` for one that we do not
/// keep.
fn portable(file: &str) -> Option<(String, Place)> {
    if file.is_empty() || file.len() > LONGEST || file.chars().any(char::is_control) {
        return None;
    }
    let (variable, rest) = variable(file);
    let absolute = variable.is_none()
        && (file.starts_with(['/', '\\', '~']) || file.chars().nth(1) == Some(':'));
    let mut parts = rest.rsplit(['/', '\\']);
    let name = parts.next()?;
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let personal = absolute
        || parts.any(|p| p.eq_ignore_ascii_case("home") || p.eq_ignore_ascii_case("users"));
    if personal {
        // A name that KiCad would read as a drive or a variable is no file name.
        if name.contains(':') || name.contains("${") {
            return None;
        }
        return Some((format!("${{{PROJECT}}}/{name}"), Place::Moved));
    }
    let place = match variable {
        Some(PROJECT) | None => Place::Beside,
        Some(library) if is_library(library) => Place::Library,
        Some(own) => Place::Own(own.to_string()),
    };
    Some((file.to_string(), place))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_keeps_its_form_and_loses_personal_folders() {
        for (link, place) in [
            ("${KICAD10_3DMODEL_DIR}/a.3dshapes/x.step", Place::Library),
            ("${KISYS3DMOD}/a.3dshapes/x.wrl", Place::Library),
            ("$(KICAD6_3DMODEL_DIR)/x.step", Place::Library),
            ("${MY_LIB}/x.step", Place::Own("MY_LIB".into())),
            ("${KIPRJMOD}/../shapes/x.step", Place::Beside),
            ("shapes\\x y.step", Place::Beside),
            ("x.step", Place::Beside),
        ] {
            assert_eq!(portable(link), Some((link.to_string(), place)), "{link}");
        }
        for link in [
            "/home/someone/x.step",
            "C:\\Users\\someone\\x.step",
            "\\\\computer\\share\\x.step",
            "~/x.step",
            "../../Users/someone/x.step",
            "${KIPRJMOD}/../../home/someone/x.step",
        ] {
            assert_eq!(
                portable(link),
                Some(("${KIPRJMOD}/x.step".to_string(), Place::Moved)),
                "{link}"
            );
        }
        let long = "a".repeat(LONGEST + 1);
        for link in ["", "a\nb.step", "a\u{0}.step", "/home/", "shapes/..", &long] {
            assert_eq!(portable(link), None, "{link:?}");
        }
    }
}
