//! Which entries of a layer mapping a design read applies to the files, and which to the finished
//! board.
//!
//! A role that a mapping gives a Gerber file says what the file is, so a file that had no role is
//! read as what the mapping calls it: a copper file gets its pads and nets, and a mask file opens
//! them. An entry that moves a file from one role to another must not change the rest of the board.
//! The mask that is drawn as ink still tells which flashes are pads, and the copper that goes to
//! another layer still has its nets. Such a file is read as without the mapping, and what it holds
//! moves afterwards ([`board_model::map_design`]). So does a file whose new role another file
//! already has: both then lie on one layer.
use std::collections::{BTreeMap, BTreeSet};

use board_model::ReadError;

use crate::assemble::{self, Role};
use crate::{design, function_of, job, layer, SetFile};

/// What a design read does with the mapped files.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// The files whose entry applies to the finished board.
    pub later: BTreeSet<String>,
    /// Those of them that are drawings and not copper or mask, and whether they are drawn as the
    /// openings of a solder mask.
    pub drawn: BTreeMap<String, bool>,
}

/// What a file is without the mapping.
struct Native {
    role: Option<Role>,
    /// The file is paste, or an assembly or fabrication drawing, which a design keeps. The other
    /// drawings that a design keeps have no role a mapping could take from them: an entry says what
    /// such a file is.
    kept: bool,
    project: Option<String>,
}

impl Native {
    /// Whether the file has no role of its own.
    fn left_out(&self) -> bool {
        !self.kept && matches!(self.role, None | Some(Role::Unused(_)))
    }

    fn copper(&self) -> Option<u32> {
        match self.role {
            Some(Role::Copper { number, .. }) => Some(number),
            _ => None,
        }
    }

    fn key(&self) -> Option<String> {
        self.role.as_ref().and_then(Role::key)
    }
}

fn natives<'a>(
    files: &'a [SetFile],
    job: Option<&job::Job>,
) -> Result<BTreeMap<&'a str, Native>, ReadError> {
    let mut found = BTreeMap::new();
    let bottom = assemble::bottom_by_name(files.iter().map(|f| f.name.as_str()));
    for f in files {
        if assemble::looks(&f.bytes) != assemble::Looks::Layer {
            continue;
        }
        let own = layer::attributes(&f.bytes)
            .map_err(|e| ReadError::Invalid(format!("{}: {e}", f.name)))?;
        let listed = job.and_then(|j| {
            let mut files = j.files.iter();
            files.find(|v| v.path.eq_ignore_ascii_case(&f.name))
        });
        let mut function = assemble::function_of(&own, &f.name, listed, true).map(|(f, _)| f);
        let number = function.as_mut().and_then(|f| f.get_mut(1));
        if let Some(number) = number.filter(|n| n.as_str() == "Lbottom") {
            *number = format!("L{bottom}");
        }
        let function = function.as_deref();
        found.insert(
            f.name.as_str(),
            Native {
                role: function.and_then(assemble::role),
                kept: function.is_some_and(|function| {
                    let what = function.first().map(|f| f.to_ascii_lowercase());
                    matches!(
                        what.as_deref(),
                        Some("paste" | "solderpaste" | "assemblydrawing" | "fabricationdrawing")
                    ) && design::meaning(function).is_some()
                }),
                project: own.project,
            },
        );
    }
    Ok(found)
}

/// Sorts the entries, one for each file. `job` is the job file that the read uses.
pub(crate) fn plan(
    entry: &str,
    files: &[SetFile],
    job: Option<&job::Job>,
    entries: &[(&String, &String)],
) -> Result<Plan, ReadError> {
    let natives = natives(files, job)?;
    let project = natives
        .get(entry)
        .and_then(|own| own.project.as_ref())
        .or_else(|| job.and_then(|j| j.project.as_ref()));
    let mine: BTreeMap<&str, &Native> = natives
        .iter()
        .filter(|(_, own)| !assemble::another_board(project, own.project.as_ref()))
        .map(|(name, own)| (*name, own))
        .collect();
    let mut holders: BTreeMap<String, usize> = BTreeMap::new();
    for key in mine.values().filter_map(|own| own.key()) {
        let count = holders.entry(key).or_default();
        *count = count.saturating_add(1);
    }
    let shared = |own: &Native| {
        own.key()
            .is_some_and(|key| holders.get(&key).is_some_and(|n| *n > 1))
    };
    let stack = mine
        .values()
        .filter_map(|own| own.copper())
        .chain(job.and_then(|j| j.layer_number))
        .max()
        .unwrap_or(0);
    let copper = |role: &str| role.strip_prefix("copper-")?.parse::<u32>().ok();
    // Copper files that get numbers which the set does not have are named anew, all together.
    let renumbered = entries.iter().any(|(name, role)| {
        mine.get(name.as_str()).is_some_and(|own| {
            own.copper().is_some() && copper(role).is_some_and(|n| n > stack || shared(own))
        })
    });

    let mut plan = Plan::default();
    let mut first: BTreeSet<&str> = BTreeSet::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    // The entries that apply to the files when no other file has the role.
    let mut open: Vec<(&str, &str, String)> = Vec::new();
    for (name, role) in entries {
        let (name, role) = (name.as_str(), role.as_str());
        let Some(own) = mine.get(name) else {
            // A drill file, another board's file, or an unknown name.
            first.insert(name);
            continue;
        };
        // The read refuses a hole role for artwork.
        if role.ends_with("-holes") {
            first.insert(name);
            continue;
        }
        if board_model::LayerMap::courtyard_side(role).is_some() {
            later(&mut plan, name, role, own);
            continue;
        }
        let function: Vec<String> = function_of(role)?.split(',').map(str::to_string).collect();
        let target = assemble::role(&function).and_then(|role| role.key());
        let applies_to_file = role == "outline"
            || shared(own)
            || match own.role {
                Some(Role::Copper { .. }) => renumbered && copper(role).is_some(),
                Some(Role::Profile | Role::Component { .. } | Role::Drill { .. }) => true,
                // Nothing of it is read, or it is paste.
                _ => own.left_out() && target.is_none(),
            };
        if applies_to_file {
            first.insert(name);
            taken.extend(target);
            continue;
        }
        if let Some(target) = target {
            if own.left_out() || (own.key().is_none() || is_legend(own)) && copper(role).is_some() {
                open.push((name, role, target));
                continue;
            }
        }
        later(&mut plan, name, role, own);
    }
    // What the files that keep their role, or lose it only later, hold.
    for (name, own) in &mine {
        if !first.contains(name) {
            taken.extend(own.key());
        }
    }
    for (name, role, target) in open {
        if taken.insert(target) {
            continue;
        }
        if let Some(own) = mine.get(name) {
            later(&mut plan, name, role, own);
        }
    }
    Ok(plan)
}

fn is_legend(own: &Native) -> bool {
    matches!(own.role, Some(Role::Legend(_)))
}

fn later(plan: &mut Plan, name: &str, role: &str, own: &Native) {
    plan.later.insert(name.to_string());
    if !matches!(own.role, Some(Role::Copper { .. } | Role::Mask(_))) {
        plan.drawn
            .insert(name.to_string(), matches!(role, "mask-top" | "mask-bottom"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layer file with this `.FileFunction`, or without one.
    fn file(name: &str, function: &str) -> SetFile {
        let function = if function.is_empty() {
            String::new()
        } else {
            format!("%TF.FileFunction,{function}*%\n")
        };
        let text = format!("{function}%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nX0Y0D03*\nM02*\n");
        SetFile {
            name: name.into(),
            bytes: text.into_bytes(),
        }
    }

    fn set() -> Vec<SetFile> {
        vec![
            file("top.gbr", "Copper,L1,Top"),
            file("inner.gbr", "Copper,L2,Inr"),
            file("bottom.gbr", "Copper,L3,Bot"),
            file("mask.gbr", "Soldermask,Top"),
            file("ink.gbr", "Legend,Top"),
            file("fab.gbr", "AssemblyDrawing,Top"),
            file("user.gbr", "Other,User"),
            file("plain.gbr", ""),
        ]
    }

    fn of(files: &[SetFile], map: &[(&str, &str)]) -> Plan {
        let owned: Vec<(String, String)> = map
            .iter()
            .map(|(name, role)| (name.to_string(), role.to_string()))
            .collect();
        let entries: Vec<(&String, &String)> = owned.iter().map(|(n, r)| (n, r)).collect();
        plan("top.gbr", files, None, &entries).unwrap()
    }

    #[test]
    fn a_file_with_a_role_moves_after_the_read() {
        for (name, role, drawn) in [
            ("inner.gbr", "copper-1", None),
            ("inner.gbr", "none", None),
            ("mask.gbr", "silkscreen-top", None),
            ("ink.gbr", "silkscreen-bottom", Some(false)),
            ("ink.gbr", "mask-bottom", Some(true)),
            ("fab.gbr", "silkscreen-top", Some(false)),
        ] {
            let plan = of(&set(), &[(name, role)]);
            assert!(plan.later.contains(name), "{name}={role}");
            assert_eq!(plan.drawn.get(name).copied(), drawn, "{name}={role}");
        }
    }

    #[test]
    fn a_file_without_a_role_is_read_as_what_the_mapping_calls_it() {
        for role in ["silkscreen-bottom", "mask-bottom", "paste-top", "outline"] {
            for name in ["user.gbr", "plain.gbr"] {
                assert_eq!(
                    of(&set(), &[(name, role)]),
                    Plan::default(),
                    "{name}={role}"
                );
            }
        }
        // Another file has that role already.
        let plan = of(&set(), &[("plain.gbr", "mask-top")]);
        assert_eq!(plan.drawn.get("plain.gbr"), Some(&true));
        // Of two such files, the first one gets it.
        let both = [
            ("plain.gbr", "silkscreen-bottom"),
            ("user.gbr", "silkscreen-bottom"),
        ];
        let plan = of(&set(), &both);
        assert_eq!(plan.later, BTreeSet::from(["user.gbr".to_string()]));
    }

    #[test]
    fn copper_files_get_the_numbers_of_a_larger_stack_together() {
        let map = [("bottom.gbr", "copper-4"), ("plain.gbr", "copper-3")];
        assert_eq!(of(&set(), &map), Plan::default());
        // Within the stack, the copper moves.
        let swap = [("top.gbr", "copper-3"), ("bottom.gbr", "copper-1")];
        assert_eq!(of(&set(), &swap).later.len(), 2);
    }

    #[test]
    fn a_role_that_two_files_have_is_settled_before_the_read() {
        let mut files = set();
        files.push(file("old.gbr", "Copper,L1,Top"));
        assert_eq!(of(&files, &[("old.gbr", "none")]), Plan::default());
    }
}
