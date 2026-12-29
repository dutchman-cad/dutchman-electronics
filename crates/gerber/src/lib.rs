//! Gerber reader: reads one board's fab outputs (Gerber X2 layer files, Excellon (XNC) drill
//! files and the Gerber job file) into the neutral model in the `board-model` crate.
//!
//! Everything here comes from Ucamco's Gerber Layer Format Specification (2026.05), Gerber Job
//! Format Specification (2020.08) and XNC Format Specification (2021.11), and from fab outputs
//! we exported from our own test boards; docs/gerber-sources.md lists the documents and what
//! the exports taught us, LEGAL.md says why. Sections are cited as "Layer Format 4.10".
//!
//! A board is a folder of files: [`read_set`] takes them all, with the one the user named (the
//! job file or any X2 layer file). Each file gives its role by content first:
//! layer files by `.FileFunction` (or, failing that, the job file's `FilesAttributes`), drill files
//! by `TF.FileFunction` or Altium's `;TYPE=` comment. Plain artwork falls back to the
//! observed file names documented in docs/gerber-sources.md, with a Degraded note.
//!
//! A set where no file can be told to be copper, though some file's role is unknown, is refused
//! with the endings to rename to. When no copper layer states `.N`, each island of touching
//! copper with a pad, via, or hole is a net (`Net-1` and on). Flashes under a mask opening are
//! pads, and without component layers the `.P` attributes give the parts.
//!
//! A test netlist beside the set (IPC-D-356, see `netlist.rs`) gives the real net names, and the
//! pads of parts, of a set whose Gerber files state none. A placement file (`placement.rs`) gives
//! the parts of a set without component layers.
//!
//! What is read: the outline from the profile; each copper layer as filled areas
//! ([`board_model::CopperItem::Region`]), inner layers in `L` order; the legend as silkscreen
//! areas; the solder mask as mask openings; the holes from the drill files, round and slotted,
//! plated or not, blind and buried spans included; thickness, stack-up, finish and colors from the
//! job file. A drill file's round hole is square where an X2 drill file of the same plating
//! (`.FileFunction` `Plated` or `NonPlated`) flashes a square rectangle aperture at its center with
//! a side of the hole's diameter, both within the coarser of the two files' coordinate steps; a
//! flash that matches no hole so is named in an Info note, and a set with no X2 drill file says
//! that square holes read as round. Dark and clear polarity, negative layers, step-and-repeat and
//! block apertures are resolved into plain areas. Paste and other roles are left out with a note,
//! except by [`read_set_for_design`], which keeps paste and drawings, and the draws of a round
//! aperture on the silkscreen and the drawing layers as lines and arcs.
//!
//! Gerber X3 component layers (`.FileFunction` `Component,L<p>,(Top|Bot)`, Layer Format 6.9) give
//! the parts: one [`board_model::Placement`] per `ComponentMain` flash, from its object attributes
//! (`.C`, `.CFtp`, `.CVal`, `.CRot`, `.CHgt`; see `component.rs`), with no 3D models. A part's SMD
//! pads on the copper layer its component layer names, the flashes there with a `.P` attribute
//! naming it, become pads it owns ([`board_model::CopperItem::PolygonPad`]) instead of plain
//! copper, so the package can recognize its package; the copper drawn is the same. A part gets
//! all its pads or none: a pad drawn as a region, a pad a clear object touches, or a through-hole
//! pad whose lands are not found leaves the part without pads of its own, with a note.
//!
//! A plated through hole with a flashed land at its center on both outer layers is one
//! through-hole pad with the shape of each face (see `lands.rs`). A via (a `ViaDrill` tool, a
//! `ViaPad` flash, or a plain round land the mask does not open) takes the diameter of its lands
//! when every copper layer it spans flashes the same circle. Lands on planes, drawn lands and
//! lands set off from their hole stay plain copper.

mod aperture;
mod assemble;
mod component;
mod courtyard_mapping;
mod design;
mod design_mapping;
mod drill;
mod job;
mod lands;
mod layer;
mod listing;
mod net_index;
mod netlist;
mod placement;
mod region_net;
mod shape;

use board_model::{Detection, InputFormat, ReadError, ReadOutcome, MAX_INPUT_BYTES};

/// The most files of a set [`read_set`] looks at.
pub const MAX_SET_FILES: usize = 1000;

/// One file of a set: its name in the folder (no folder part) and its bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct SetFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Whether a file's first bytes look like one of a set's files (a job, layer, or drill file, a
/// test netlist, or a placement file), so a caller gathering a folder can leave the others unread.
pub fn is_set_file(head: &[u8]) -> bool {
    assemble::looks(head) != assemble::Looks::Other
}

/// What a set file is, by its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetFileKind {
    /// A Gerber job file.
    Job,
    /// A Gerber layer file; `function` when it states its `.FileFunction`, so it can enter a set.
    Layer { function: bool },
    /// A drill file.
    Drill,
    /// A test netlist (IPC-D-356), which names the nets of a set without net attributes.
    Netlist,
    /// A placement file (`.pos` or `.csv`), which has the parts of a set without component layers.
    Placement,
}

/// What a file is by its first bytes, for a caller that has to pick a set's entry itself (a
/// ZIP has no file the user named); `None` for a file that is not one of a set's.
pub fn set_file_kind(head: &[u8]) -> Option<SetFileKind> {
    match assemble::looks(head) {
        assemble::Looks::Job => Some(SetFileKind::Job),
        assemble::Looks::Layer => Some(SetFileKind::Layer {
            function: assemble::states_function(head),
        }),
        assemble::Looks::Drill => Some(SetFileKind::Drill),
        assemble::Looks::Netlist => Some(SetFileKind::Netlist),
        assemble::Looks::Placement => Some(SetFileKind::Placement),
        assemble::Looks::Other => None,
    }
}

/// The `.ProjectId` file attribute a layer file states in its first bytes, whole, as
/// [`read_set`] compares it to tell one board's files from another's.
pub fn layer_project(head: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(head);
    let (_, rest) = text.split_once("%TF.ProjectId,")?;
    let value = rest.split('*').next().unwrap_or_default().trim();
    Some(value.to_string())
}

/// Reads one board's fab files. `entry` is the name of the file the user gave, one of `files`:
/// a Gerber job file or an X2 layer file. Every other file is read when it says by its content
/// that it is a job, layer or drill file of the same board.
pub fn read_set(entry: &str, files: &[SetFile]) -> Result<ReadOutcome, ReadError> {
    check_set(files)?;
    assemble::read_set(entry, files, false, &Default::default())
}

/// Reads a set as [`read_set`] does, and also what a design file keeps and the solid of a board
/// does not show: the solder paste (on pads where an opening is the pad's shape, else drawn), the
/// glue, the drawings, and from the component layers the parts' outlines, pins, and data fields
/// (manufacturer, part number, mount type, and the like).
pub fn read_set_for_design(entry: &str, files: &[SetFile]) -> Result<ReadOutcome, ReadError> {
    check_set(files)?;
    assemble::read_set(entry, files, true, &Default::default())
}

fn check_set(files: &[SetFile]) -> Result<(), ReadError> {
    check_set_within(files, MAX_SET_FILES, MAX_INPUT_BYTES)
}

fn check_set_within(
    files: &[SetFile],
    max_files: usize,
    max_bytes: usize,
) -> Result<(), ReadError> {
    if files.len() > max_files {
        return Err(ReadError::Invalid(format!(
            "more than {max_files} files in the set"
        )));
    }
    let total = files.iter().fold(0usize, |n, f| {
        n.saturating_add(f.bytes.len()).saturating_add(f.name.len())
    });
    if total > max_bytes {
        return Err(ReadError::TooLarge { bytes: total });
    }
    Ok(())
}

/// Gerber X2 fab outputs, entered by the job file or one of the layer files.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gerber;

impl InputFormat for Gerber {
    fn id(&self) -> &'static str {
        "gerber_x2"
    }

    fn name(&self) -> &'static str {
        "Gerber X2 fab outputs (.gbrjob, .gbr)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["gbrjob", "gbr"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let looks = assemble::looks(head);
        if looks == assemble::Looks::Job || looks == assemble::Looks::Layer {
            return Detection::Yes;
        }
        match extension.map(str::to_ascii_lowercase).as_deref() {
            Some("gbrjob" | "gbr") => Detection::MaybeByName,
            _ => Detection::No,
        }
    }

    /// Reads one file on its own, as a set of one: a layer file gives a board with that layer
    /// only. A job file needs its folder: read it with [`read_set`].
    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(ReadError::TooLarge { bytes: bytes.len() });
        }
        let head = bytes.get(..65536).unwrap_or(bytes);
        if assemble::looks(head) == assemble::Looks::Job {
            return Err(ReadError::NotYet(
                "a Gerber job file read without its folder; give the file's path".into(),
            ));
        }
        let files = [SetFile {
            name: "layer.gbr".into(),
            bytes: bytes.to_vec(),
        }];
        assemble::read_set("layer.gbr", &files, false, &Default::default())
    }
}

/// Lists the files and the source of their roles (in `role_source`).
pub fn set_layers(files: &[SetFile]) -> Result<Vec<board_model::LayerListing>, ReadError> {
    set_layers_mapped(files, &board_model::LayerMap::default())
}

/// Lists artwork and drill files needing a role, including explicitly mapped drills.
/// Shared roles are listed without choosing between files or assembling a board; explicit
/// mappings show their effective roles, with Gerber copper numbers counted directly.
pub fn set_layers_mapped(
    files: &[SetFile],
    mapping: &board_model::LayerMap,
) -> Result<Vec<board_model::LayerListing>, ReadError> {
    use board_model::{DrawnAs, LayerListing, Side};
    check_set(files)?;
    let job = files
        .iter()
        .find(|f| assemble::looks(&f.bytes) == assemble::Looks::Job)
        .map(|f| job::read(&f.bytes))
        .transpose()
        .map_err(ReadError::Invalid)?;
    let bottom = assemble::bottom_by_name(files.iter().map(|f| f.name.as_str()));
    let mut result = Vec::new();
    for f in files {
        let looks = assemble::looks(&f.bytes);
        if looks == assemble::Looks::Drill {
            // A drill file without its header has no holes to list; reading the set says so.
            if !drill::looks_like_drill(&f.bytes) {
                continue;
            }
            let drill = drill::read(&f.bytes)
                .map_err(|e| ReadError::Invalid(format!("{}: {e}", f.name)))?;
            let known_job = job.as_ref().is_some_and(|j| {
                j.files.iter().any(|v| {
                    v.path.eq_ignore_ascii_case(&f.name)
                        && v.function.first().is_some_and(|v| {
                            ["Plated", "NonPlated", "MixedPlating"]
                                .iter()
                                .any(|p| v.eq_ignore_ascii_case(p))
                        })
                })
            });
            let unknown = drill.plating().is_none() && !drill.mixed() && !known_job;
            let by_name = unknown
                .then(|| assemble::drill_name_plating(&f.name))
                .flatten();
            if mapping.names_by_name(&f.name) || unknown {
                result.push(LayerListing {
                    name: f.name.clone(),
                    drawn_as: match mapping
                        .0
                        .iter()
                        .rev()
                        .find(|(n, _)| n == &f.name)
                        .map(|(_, r)| r.as_str())
                    {
                        Some("plated-holes") => DrawnAs::PlatedHoles,
                        Some("unplated-holes") => DrawnAs::UnplatedHoles,
                        Some("none" | "mechanical" | "left-out") => DrawnAs::LeftOut,
                        _ if by_name == Some(true) => DrawnAs::PlatedHoles,
                        _ => DrawnAs::UnplatedHoles,
                    },
                    side: None,
                    kind: Some("drill".into()),
                    role_source: Some(
                        if by_name.is_some() {
                            "file name"
                        } else {
                            "default"
                        }
                        .into(),
                    ),
                    pair: None,
                    user_name: None,
                    purpose: None,
                    counts: board_model::LayerCounts {
                        pads: drill.holes.len(),
                        ..Default::default()
                    },
                });
            }
            continue;
        }
        if looks != assemble::Looks::Layer {
            continue;
        }
        let l = layer::attributes(&f.bytes)
            .map_err(|e| ReadError::Invalid(format!("{}: {e}", f.name)))?;
        let (function, source) = {
            if let Some(function) = l.function.clone() {
                (Some(function), "attribute")
            } else if let Some(j) = job.as_ref().and_then(|j| {
                j.files
                    .iter()
                    .find(|j| j.path.eq_ignore_ascii_case(&f.name))
            }) {
                (Some(j.function.clone()), "job file")
            } else if let Some(function) = assemble::comment_function(&l, &f.name) {
                // Altium's own copper position beats a file-name guess: a `.G1` mid layer
                // sits below any plane above it.
                (Some(function), "layer comment")
            } else {
                (assemble::filename_function(&f.name), "file name")
            }
        };
        let function = function.map(|mut f| {
            if let Some(n) = f.get_mut(1) {
                if n == "Lbottom" {
                    *n = format!("L{bottom}");
                }
            }
            f
        });
        let side = function.as_ref().and_then(|f| {
            f.iter().find_map(|v| match v.as_str() {
                "Top" => Some(Side::Top),
                "Bot" => Some(Side::Bottom),
                _ => None,
            })
        });
        let drawn_as = match function.as_deref().and_then(assemble::role) {
            Some(assemble::Role::Copper { number, .. }) => {
                DrawnAs::Copper(usize::try_from(number).ok())
            }
            Some(assemble::Role::Mask(s)) => DrawnAs::Mask(s),
            Some(assemble::Role::Legend(s)) => DrawnAs::Silkscreen(Some(s)),
            Some(assemble::Role::Profile) => DrawnAs::Outline,
            _ => DrawnAs::LeftOut,
        };
        result.push(LayerListing {
            name: f.name.clone(),
            drawn_as,
            side,
            kind: None,
            role_source: function.map(|_| source.to_string()),
            pair: None,
            user_name: None,
            purpose: None,
            counts: l.drawing_counts,
        });
    }
    let last = result
        .iter()
        .filter_map(|l| match l.drawn_as {
            DrawnAs::Copper(Some(n)) => Some(n),
            _ => None,
        })
        .max();
    for l in &mut result {
        if l.role_source.as_deref() == Some("layer comment") {
            if let DrawnAs::Copper(Some(n)) = l.drawn_as {
                l.side = if n == 1 {
                    Some(Side::Top)
                } else if Some(n) == last {
                    Some(Side::Bottom)
                } else {
                    None
                };
            }
        }
    }
    let mut result = listing::mapped(result, files, mapping)?;
    courtyard_mapping::listing(&mut result, mapping);
    Ok(result)
}

/// The `.FileFunction` of an artwork file that a mapping gives this role.
fn function_of(role: &str) -> Result<String, ReadError> {
    Ok(match role {
        "outline" => "Profile".to_string(),
        "mask-top" => "Soldermask,Top".into(),
        "mask-bottom" => "Soldermask,Bot".into(),
        "silkscreen-top" => "Legend,Top".into(),
        "silkscreen-bottom" => "Legend,Bot".into(),
        "none" | "mechanical" | "left-out" => "Other".into(),
        "paste-top" => "Paste,Top".into(),
        "paste-bottom" => "Paste,Bot".into(),
        _ => {
            let n = role
                .strip_prefix("copper-")
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| ReadError::Invalid(format!("unsupported Gerber role {role}")))?;
            format!("Copper,L{n},Inr")
        }
    })
}

/// Reads with explicit file roles. Later entries win, as in other formats.
pub fn read_set_mapped(
    entry: &str,
    files: &[SetFile],
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, ReadError> {
    read_set_by_roles(entry, files, mapping, false)
}

/// [`read_set_for_design`] with explicit file roles. All that is not in a mapped file is as without
/// the mapping ([`board_model::map_design`]), but for a file that had no role: it is read as what
/// the mapping says it is. Two files may have one role when the mapping gives it to one of them.
pub fn read_set_for_design_mapped(
    entry: &str,
    files: &[SetFile],
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, ReadError> {
    read_set_by_roles(entry, files, mapping, true)
}

/// The job file that a read uses, as `assemble::read_set` chooses it: the entry when that is one,
/// else the only one.
fn job_of(entry: &str, files: &[SetFile]) -> Option<job::Job> {
    let mut jobs: Vec<(&str, job::Job)> = files
        .iter()
        .filter(|f| assemble::looks(&f.bytes) == assemble::Looks::Job)
        .filter_map(|f| Some((f.name.as_str(), job::read(&f.bytes).ok()?)))
        .collect();
    if jobs.iter().any(|(name, _)| *name == entry) {
        jobs.retain(|(name, _)| *name == entry);
    } else if jobs.len() > 1 {
        jobs.clear();
    }
    jobs.pop().map(|(_, job)| job)
}

/// The note for a mapped solder mask that does not say what it draws.
fn unstated_polarity(name: &str) -> board_model::Note {
    board_model::Note {
        severity: board_model::Severity::Info,
        message: format!(
            "{name} states no polarity (.FilePolarity): what it draws was read as the openings of \
             the solder mask"
        ),
    }
}

fn read_set_by_roles(
    entry: &str,
    files: &[SetFile],
    mapping: &board_model::LayerMap,
    design: bool,
) -> Result<ReadOutcome, ReadError> {
    check_set(files)?;
    let mut files = files.to_vec();
    // A source naming a purpose matches no Gerber file (a file has no purpose): a note, as in
    // the other formats, so one mapping file can serve boards whose layers differ.
    let is_purpose = |name: &str, files: &[SetFile]| {
        name.get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("purpose:"))
            && !files.iter().any(|f| f.name == name)
    };
    let mut notes = Vec::new();
    for (name, _) in &mapping.0 {
        if is_purpose(name, &files) {
            notes.push(board_model::Note {
                severity: board_model::Severity::Info,
                message: format!("layer mapping: no layer on this board matches {name}"),
            });
        }
    }
    // Later entries win: only a file's last entry is applied and noted.
    let effective: Vec<(&String, &String)> = mapping
        .0
        .iter()
        .enumerate()
        .filter(|(i, (name, _))| {
            !is_purpose(name, &files)
                && !mapping
                    .0
                    .iter()
                    .skip(i.saturating_add(1))
                    .any(|(n, _)| n == name)
        })
        .map(|(_, (name, role))| (name, role))
        .collect();
    let job = job_of(entry, &files);
    // What applies to the finished board of a design: all this read does with those files is to
    // draw them.
    let mut plan = if design {
        design_mapping::plan(entry, &files, job.as_ref(), &effective)?
    } else {
        design_mapping::Plan::default()
    };
    courtyard_mapping::plan(&files, &effective, &mut plan)?;
    // Files whose polarity the job file states: a mapping leaves that as it is.
    let job_polarity: std::collections::BTreeSet<String> = job
        .into_iter()
        .flat_map(|j| j.files)
        .filter(|f| f.polarity.is_some())
        .map(|f| f.path.to_ascii_lowercase())
        .collect();
    for (name, role) in effective.iter().copied() {
        if plan.later.contains(name) {
            continue;
        }
        let f = files
            .iter_mut()
            .find(|f| f.name == *name)
            .ok_or_else(|| ReadError::Invalid(format!("unknown layer {name}")))?;
        let looks = assemble::looks(&f.bytes);
        let hole_role = matches!(role.as_str(), "plated-holes" | "unplated-holes");
        if looks == assemble::Looks::Drill {
            if matches!(role.as_str(), "none" | "mechanical" | "left-out") {
                // Keep a recognizable empty drill, so the set remains detectable.
                f.bytes = b"M48\n; #@! TF.FileFunction,NonPlated\nMETRIC,TZ\n%\nM30\n".to_vec();
                continue;
            }
            if !hole_role {
                return Err(ReadError::Invalid(format!(
                    "{name} is a drill file; use plated-holes or unplated-holes"
                )));
            }
            let drill =
                drill::read(&f.bytes).map_err(|e| ReadError::Invalid(format!("{name}: {e}")))?;
            let plating = if role == "plated-holes" {
                "Plated"
            } else {
                "NonPlated"
            };
            let span = drill
                .span()
                .map(|(a, b)| format!(",{a},{b}"))
                .unwrap_or_default();
            let text = String::from_utf8_lossy(&f.bytes);
            let mut lines = text.lines();
            let first = lines.next().unwrap_or_default();
            f.bytes = format!(
                "{first}\n; #@! TF.FileFunction,{plating}{span}\n{}\n",
                lines
                    .filter(|l| !l.contains("TF.FileFunction"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
            .into_bytes();
            continue;
        }
        if hole_role {
            return Err(ReadError::Invalid(format!(
                "{name} is not a drill file; hole roles require a drill file"
            )));
        }
        if assemble::looks(&f.bytes) != assemble::Looks::Layer {
            return Err(ReadError::Invalid(format!(
                "{name} is not an artwork layer"
            )));
        }
        let function = function_of(role)?;
        // Mask artwork draws the openings, unless it says otherwise: the same default as for a
        // mask known by its file name (docs/gerber-sources.md).
        let mut polarity = "";
        if matches!(role.as_str(), "mask-top" | "mask-bottom")
            && !job_polarity.contains(&name.to_ascii_lowercase())
            && layer::attributes(&f.bytes)
                .map_err(|e| ReadError::Invalid(format!("{name}: {e}")))?
                .polarity
                .is_none()
        {
            polarity = "%TF.FilePolarity,Negative*%\n";
            notes.push(unstated_polarity(name));
        }
        // Place the explicit role last so it replaces an existing file attribute.
        let text = String::from_utf8_lossy(&f.bytes).replace("M02*", "");
        f.bytes = format!("{text}\n%TF.FileFunction,{function}*%\n{polarity}M02*\n").into_bytes();
    }
    // A drill file that is given its holes here is this board's, whatever its name.
    let given = assemble::Given {
        drills: effective
            .iter()
            .filter(|(_, role)| matches!(role.as_str(), "plated-holes" | "unplated-holes"))
            .map(|(name, _)| name.as_str())
            .collect(),
        drawn: plan.drawn.iter().map(|(n, o)| (n.as_str(), *o)).collect(),
    };
    check_set(&files)?;
    let mut outcome = assemble::read_set(entry, &files, design, &given)?;
    for f in &files {
        let opens = plan.drawn.get(&f.name) == Some(&true);
        if opens
            && !job_polarity.contains(&f.name.to_ascii_lowercase())
            && layer::attributes(&f.bytes).is_ok_and(|l| l.polarity.is_none())
        {
            notes.push(unstated_polarity(&f.name));
        }
    }
    outcome.notes.extend(notes);
    if !plan.later.is_empty() {
        let entries = effective.iter().filter(|(n, _)| plan.later.contains(*n));
        let entries = entries.map(|(name, role)| (name.to_string(), role.to_string()));
        let later = board_model::LayerMap(entries.collect());
        let listed = set_layers(&files)?;
        // The board names an inner copper layer by its place, and the listing by its file.
        let copper = listed.iter().filter(|row| plan.later.contains(&row.name));
        let listed_names = copper
            .filter_map(|row| {
                let board_model::DrawnAs::Copper(Some(number)) = row.drawn_as else {
                    return None;
                };
                let layer = outcome.board.layers.get(number.checked_sub(1)?)?;
                Some((layer.name.clone(), row.name.clone()))
            })
            .collect();
        let how = board_model::DesignMapping {
            listed_names,
            ..Default::default()
        };
        board_model::map_design(&mut outcome, &listed, &later, how)?;
    }
    for (name, role) in effective {
        // `map_design` has said it for those.
        if plan.later.contains(name) {
            continue;
        }
        outcome.notes.push(board_model::Note {
            severity: board_model::Severity::Info,
            message: format!("{name} drawn as {role} (mapping)"),
        });
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_set_entry_points_check_limits_before_parsing_or_cloning() {
        let files = vec![
            SetFile {
                name: "a".into(),
                bytes: vec![0],
            };
            MAX_SET_FILES + 1
        ];
        assert!(set_layers(&files).is_err());
        assert!(read_set("a", &files).is_err());
        assert!(read_set_mapped("a", &files, &board_model::LayerMap::default()).is_err());
        let small = [SetFile {
            name: "abc".into(),
            bytes: vec![0],
        }];
        assert!(check_set_within(&small, 1, 4).is_ok());
        assert!(matches!(
            check_set_within(&small, 1, 3),
            Err(ReadError::TooLarge { .. })
        ));
    }

    #[test]
    fn detects_by_content_and_name() {
        let g = Gerber;
        assert_eq!(
            g.detect(b"%TF.FileFunction,Copper,L1,Top*%\n%FSLAX46Y46*%", None),
            Detection::Yes
        );
        assert_eq!(g.detect(b"{\n \"Header\": {", Some("json")), Detection::Yes);
        // A layer file without attributes is a plain set's file: its role comes from its name.
        assert_eq!(g.detect(b"%FSLAX46Y46*%", Some("GTL")), Detection::Yes);
        assert_eq!(g.detect(b"%FSLAX46Y46*%", Some("GBR")), Detection::Yes);
        assert_eq!(g.detect(b"M48\nMETRIC\n", Some("drl")), Detection::No);
        assert!(is_set_file(b"M48\n"));
        assert!(!is_set_file(b"(kicad_pcb"));
    }

    // Original hand-written CC0 snippet; Layer Format's G75 may precede FS/MO.
    #[test]
    fn detects_multi_quadrant_header_without_attributes() {
        let source =
            b"G75*\n%MOIN*%\n%OFA0B0*%\n%FSLAX25Y25*%\n%IPPOS*%\n%ADD10C,0.01*%\nD10*X0Y0D03*M02*";
        assert_eq!(
            set_file_kind(source),
            Some(SetFileKind::Layer { function: false })
        );
        assert!(layer::read(source).is_ok());
        assert!(!is_set_file(b"README quotes G75* and %FSLAX25Y25*%"));
    }

    #[test]
    fn kinds_and_projects_by_content() {
        assert_eq!(set_file_kind(b"{\n \"Header\": {"), Some(SetFileKind::Job));
        assert_eq!(
            set_file_kind(b"%TF.FileFunction,Legend,Top*%\n%FSLAX46Y46*%"),
            Some(SetFileKind::Layer { function: true })
        );
        assert_eq!(
            set_file_kind(b"G04 x*\n%FSLAX46Y46*%"),
            Some(SetFileKind::Layer { function: false })
        );
        assert_eq!(set_file_kind(b"M48\n"), Some(SetFileKind::Drill));
        assert_eq!(set_file_kind(b"readme"), None);
        assert_eq!(
            layer_project(b"%TF.ProjectId,k10,0000,C1*%\n").as_deref(),
            Some("k10,0000,C1")
        );
        assert_eq!(layer_project(b"%FSLAX46Y46*%"), None);
    }

    #[test]
    fn one_layer_on_its_own() {
        let text = "%TF.FileFunction,Copper,L1,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n\
                    %ADD10C,1*%\nD10*\nX0Y0D03*\nM02*\n";
        let out = Gerber.read(text.as_bytes()).expect("reads");
        assert_eq!(out.board.copper.len(), 1);
        assert!(Gerber.read(b"{\"Header\":{}}").is_err());
    }
}

#[cfg(test)]
mod region_tests;
