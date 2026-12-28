//! Explicit layer roles, resolved against the board's own layer table.
use crate::{Layer, LayerKind, LayerPurpose, Note, ReadError, Severity, Side};

/// Repeatable board-layer and role pairs. A source is a layer's name, or `purpose:` and a
/// [`LayerPurpose::key`] with an optional `Top` or `Bottom` (`purpose:CourtyardTop`), which maps
/// every layer of that purpose (and side). An entry naming a layer by its name wins over any
/// purpose entry; otherwise later entries win.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerMap(pub Vec<(String, String)>);

/// The prefix of a source that names a purpose rather than a layer.
const PURPOSE: &str = "purpose:";

/// A `purpose:` source read: the purpose and, if given, the side. `None` when the source names a
/// layer by name; an error when it starts with `purpose:` but names no purpose a mapping takes.
fn purpose_source(source: &str) -> Option<Result<(LayerPurpose, Option<Side>), String>> {
    let rest = source
        .get(..PURPOSE.len())
        .filter(|p| p.eq_ignore_ascii_case(PURPOSE))
        .and_then(|_| source.get(PURPOSE.len()..))?;
    let lower = rest.to_ascii_lowercase();
    let (key, side) = if let Some(key) = lower.strip_suffix("top") {
        (key, Some(Side::Top))
    } else if let Some(key) = lower.strip_suffix("bottom") {
        (key, Some(Side::Bottom))
    } else {
        (lower.as_str(), None)
    };
    Some(
        LayerPurpose::from_key(key)
            .map(|purpose| (purpose, side))
            .ok_or_else(|| {
                format!(
                    "unknown layer purpose {rest}; expected purpose: and one of {}, optionally \
                     followed by Top or Bottom",
                    LayerPurpose::keys().collect::<Vec<_>>().join(", ")
                )
            }),
    )
}

/// The `purpose:` source naming this purpose and side (`purpose:CourtyardTop`), as the `layers`
/// listing shows it; `None` when the layer has no purpose a mapping can name.
pub fn purpose_source_of(purpose: Option<&LayerPurpose>, side: Option<Side>) -> Option<String> {
    let key = purpose?.key()?;
    let side = match side {
        Some(Side::Top) => "Top",
        Some(Side::Bottom) => "Bottom",
        None => "",
    };
    Some(format!("{PURPOSE}{key}{side}"))
}

impl LayerMap {
    /// Parses one `layer = role` entry, bounding user-controlled allocations.
    pub fn push(&mut self, entry: &str) -> Result<(), String> {
        let (name, role) = entry.split_once('=').ok_or("expected layer = role")?;
        let (name, role) = (name.trim(), role.trim());
        if name.is_empty() || name.len() > 1024 || role.len() > 1024 || self.0.len() >= 1024 {
            return Err("layer mapping exceeds the name or entry limit".into());
        }
        if let Some(Err(e)) = purpose_source(name) {
            return Err(e);
        }
        if !matches!(role, "plated-holes" | "unplated-holes")
            && role_kind(role).is_none()
            && !role.strip_prefix("copper-").is_some_and(|s| !s.is_empty())
        {
            return Err(format!("unknown layer role {role}"));
        }
        self.0.push((name.into(), role.into()));
        Ok(())
    }

    /// Parses a small UTF-8 file with one entry per line; blank lines and `#` comments are allowed.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 64 * 1024 {
            return Err("layer map exceeds 65536 bytes".into());
        }
        let mut map = Self::default();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            map.push(line)?;
        }
        Ok(map)
    }

    /// Whether an entry names this layer, by its name or by its purpose and side. A reader that
    /// adds a layer to its table only when a mapping asks for it calls this with the layer's
    /// purpose and side set.
    pub fn names(&self, layer: &Layer) -> bool {
        self.names_by_name(&layer.name) || self.0.iter().any(|(s, _)| purpose_matches(s, layer))
    }

    /// Whether an entry names this layer by its name.
    pub fn names_by_name(&self, name: &str) -> bool {
        self.0.iter().any(|(source, _)| source == name)
    }

    /// The role that the mapping gives this layer: that of the last entry with its name, else of the
    /// last one with its purpose and side.
    pub fn role_of(&self, layer: &Layer) -> Option<&str> {
        let last = |matches: &dyn Fn(&str) -> bool| {
            let mut entries = self.0.iter().rev();
            entries.find(|(source, _)| matches(source))
        };
        last(&|source| source == layer.name)
            .or_else(|| last(&|source| purpose_matches(source, layer)))
            .map(|(_, role)| role.as_str())
    }

    /// Whether the mapping draws this layer: it gives it a role, and not one that leaves it out.
    pub fn draws(&self, layer: &Layer) -> bool {
        self.role_of(layer).is_some_and(|role| {
            Self::courtyard_side(role).is_some()
                || !matches!(role_kind(role), Some((LayerKind::Other, _)))
        })
    }

    /// The entries with the file's own name where the user's name for a layer was given, and only
    /// the last entry for each layer. An unknown name is an error. `listed` is the listing without
    /// a mapping.
    pub fn checked(&self, listed: &[crate::LayerListing]) -> Result<LayerMap, ReadError> {
        let mut checked = LayerMap::default();
        for (name, role) in &self.0 {
            if purpose_source(name).is_some() {
                checked.0.push((name.clone(), role.clone()));
                continue;
            }
            // A name the user gave a layer counts when one layer alone has it.
            let mut shown = listed
                .iter()
                .filter(|row| row.user_name.as_ref() == Some(name));
            let own = match (shown.next(), shown.next()) {
                _ if listed.iter().any(|row| row.name == *name) => name,
                (Some(row), None) => &row.name,
                _ => {
                    let all: Vec<&str> = listed.iter().map(|row| row.name.as_str()).collect();
                    return Err(ReadError::Invalid(format!(
                        "layer mapping: no layer named {name}; available layers: {}",
                        all.join(", ")
                    )));
                }
            };
            checked.0.retain(|(earlier, _)| earlier != own);
            checked.0.push((own.clone(), role.clone()));
        }
        Ok(checked)
    }

    /// Resolves every override before objects are read. Copper numbers are one-based stack order.
    /// Purpose entries apply first, in order, to every layer of that purpose (and side) that no
    /// entry names by name; then name entries, in order. So a name entry wins over a purpose
    /// entry whatever the order, and among either kind the last entry wins. A name that several
    /// layers have means each of them, but as a copper target it is an error. A layer name the
    /// board does not have is an error; a purpose no layer has is a note, since one mapping file
    /// may serve boards whose layers differ.
    pub fn resolve(
        &self,
        layers: &[Layer],
        notes: &mut Vec<Note>,
    ) -> Result<Vec<(usize, Layer)>, ReadError> {
        if self.0.len() > 1024 {
            return Err(ReadError::Invalid("too many layer mappings".into()));
        }
        let mut resolved: Vec<(usize, Layer)> = Vec::new();
        for (source, role) in &self.0 {
            let Some(parsed) = purpose_source(source) else {
                continue;
            };
            parsed.map_err(|e| ReadError::Invalid(format!("layer mapping: {e}")))?;
            let mut matched = false;
            for (index, layer) in layers.iter().enumerate() {
                if !purpose_matches(source, layer) {
                    continue;
                }
                matched = true;
                if self.names_by_name(&layer.name) {
                    continue;
                }
                let why = format!("mapping, {source}");
                let target = map_one(layers, index, role, &why, notes)?;
                resolved.retain(|(i, _)| *i != index);
                resolved.push((index, target));
            }
            if !matched {
                notes.push(Note {
                    severity: Severity::Info,
                    message: format!("layer mapping: no layer on this board matches {source}"),
                });
            }
        }
        for (name, role) in &self.0 {
            if purpose_source(name).is_some() {
                continue;
            }
            // A board may have two layers with one name; the entry means them all.
            let mut matched = false;
            for (source, _) in layers.iter().enumerate().filter(|(_, l)| l.name == *name) {
                matched = true;
                let target = map_one(layers, source, role, "mapping", notes)?;
                resolved.retain(|(i, _)| *i != source);
                resolved.push((source, target));
            }
            if !matched {
                return Err(ReadError::Invalid(format!(
                    "layer mapping: no layer named {name}"
                )));
            }
        }
        Ok(resolved)
    }
}

/// Whether a `purpose:` source names this layer: the same purpose, and the same side when the
/// source gives one.
fn purpose_matches(source: &str, layer: &Layer) -> bool {
    let Some(Ok((purpose, side))) = purpose_source(source) else {
        return false;
    };
    layer.purpose.as_ref() == Some(&purpose) && (side.is_none() || side == layer.side)
}

/// One layer drawn as a role, with its note; `why` closes the note ("mapping").
fn map_one(
    layers: &[Layer],
    source: usize,
    role: &str,
    why: &str,
    notes: &mut Vec<Note>,
) -> Result<Layer, ReadError> {
    let original = layers
        .get(source)
        .ok_or_else(|| ReadError::Invalid("missing mapped layer".into()))?;
    let name = &original.name;
    let mut target = original.clone();
    if let Some(copper) = role.strip_prefix("copper-") {
        let candidates = crate::layer_list::copper_stack(layers);
        let found = match copper.parse::<usize>() {
            Ok(n) => n.checked_sub(1).and_then(|i| candidates.get(i).copied()),
            Err(_) => {
                let mut named = layers.iter().filter(|l| {
                    l.name == copper && matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                });
                let first = named.next();
                if named.next().is_some() {
                    return Err(ReadError::Invalid(format!(
                        "layer mapping: more than one copper layer is named {copper}; give its \
                         number instead, as in copper-1"
                    )));
                }
                first
            }
        }
        .ok_or_else(|| ReadError::Invalid(format!("layer mapping: no copper layer {copper}")))?;
        target.kind = LayerKind::Copper;
        target.side = found.side;
        target.position = found.position;
        if !matches!(original.kind, LayerKind::Copper | LayerKind::Plane) {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{name} mapped to copper geometry with no net, no plating, and no mask \
                     opening ({why})"
                ),
            });
        }
    } else {
        let (kind, side) = role_kind(role)
            .ok_or_else(|| ReadError::Invalid(format!("unknown layer role {role}")))?;
        target.kind = kind;
        if LayerMap::courtyard_side(role).is_some() {
            target.purpose = Some(LayerPurpose::Courtyard);
            target.pair = None;
        }
        target.side = side;
        target.position = None;
    }
    let description = match role {
        "silkscreen-top" => "top silkscreen",
        "silkscreen-bottom" => "bottom silkscreen",
        "none" => "switched off",
        "mechanical" => "mechanical (left out)",
        other => other,
    };
    notes.push(Note {
        severity: Severity::Info,
        message: format!("{name} drawn as {description} ({why})"),
    });
    Ok(target)
}

fn role_kind(role: &str) -> Option<(LayerKind, Option<Side>)> {
    Some(match role {
        "courtyard" => (LayerKind::Other, None),
        "courtyard-top" => (LayerKind::Other, Some(Side::Top)),
        "courtyard-bottom" => (LayerKind::Other, Some(Side::Bottom)),
        "silkscreen-top" => (LayerKind::Silkscreen, Some(Side::Top)),
        "silkscreen-bottom" => (LayerKind::Silkscreen, Some(Side::Bottom)),
        "mask-top" => (LayerKind::SolderMask, Some(Side::Top)),
        "mask-bottom" => (LayerKind::SolderMask, Some(Side::Bottom)),
        "paste-top" => (LayerKind::Paste, Some(Side::Top)),
        "paste-bottom" => (LayerKind::Paste, Some(Side::Bottom)),
        "left-out" | "mechanical" | "none" => (LayerKind::Other, None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(name: &str, purpose: Option<LayerPurpose>, side: Option<Side>) -> Layer {
        Layer {
            name: name.into(),
            kind: LayerKind::Other,
            side,
            position: None,
            purpose,
            pair: None,
            counts: None,
        }
    }

    #[test]
    fn a_name_two_layers_have_means_both_and_is_no_copper_target() {
        let copper = |depth: f64| Layer {
            kind: LayerKind::Copper,
            position: Some(crate::StackPosition {
                depth,
                thickness: 0.035,
            }),
            ..layer("Copper", None, None)
        };
        let layers = [
            copper(0.0),
            copper(1.5),
            layer("Mill", None, None),
            layer("Mill", None, None),
        ];
        let resolve = |text: &str| {
            LayerMap::parse(text)
                .unwrap()
                .resolve(&layers, &mut Vec::new())
        };
        let both = resolve("Mill=silkscreen-top").unwrap();
        let at: Vec<usize> = both.iter().map(|(i, _)| *i).collect();
        assert_eq!(at, [2, 3]);
        assert!(both.iter().all(|(_, l)| l.kind == LayerKind::Silkscreen));
        let why = resolve("Mill=copper-Copper").unwrap_err().to_string();
        assert!(why.contains("more than one copper layer"), "{why}");
        let second = resolve("Mill=copper-2").unwrap();
        assert_eq!(second[0].1.position, layers[1].position);
    }

    #[test]
    fn validates_and_resolves_last_override() {
        assert!(LayerMap::parse("bad").is_err());
        assert!(LayerMap::parse("User.1=bad").is_err());
        let map = LayerMap::parse("# art\nUser.1=silkscreen-top\nUser.1=none").unwrap();
        let layer = layer("User.1", None, None);
        let mut notes = Vec::new();
        let result = map.resolve(&[layer], &mut notes).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].1.kind, LayerKind::Other);
        assert_eq!(notes.len(), 2);
        assert!(map.resolve(&[], &mut notes).is_err());
    }

    #[test]
    fn the_role_of_a_layer_is_that_of_its_name_before_its_purpose() {
        let map = LayerMap::parse(
            "Mech 13=none\npurpose:Courtyard=silkscreen-top\npurpose:CourtyardBottom=mask-top\n\
             Mech 2=mask-top\nMech 2=copper-1",
        )
        .unwrap();
        let layers = mechanical();
        let roles: Vec<_> = layers.iter().map(|l| map.role_of(l)).collect();
        assert_eq!(
            roles,
            [Some("none"), Some("mask-top"), Some("copper-1"), None]
        );
        let drawn: Vec<_> = layers.iter().map(|l| map.draws(l)).collect();
        assert_eq!(drawn, [false, true, true, false]);
    }

    /// Two courtyards and an assembly layer, as a board with Altium mechanical layer types has.
    fn mechanical() -> Vec<Layer> {
        vec![
            layer("Mech 13", Some(LayerPurpose::Courtyard), Some(Side::Top)),
            layer("Mech 15", Some(LayerPurpose::Courtyard), Some(Side::Bottom)),
            layer("Mech 2", Some(LayerPurpose::Assembly), Some(Side::Top)),
            layer("Mech 9", Some(LayerPurpose::Other("die".into())), None),
        ]
    }

    #[test]
    fn purpose_sources_parse_in_any_case_with_an_optional_side() {
        assert_eq!(
            purpose_source("purpose:CourtyardTop"),
            Some(Ok((LayerPurpose::Courtyard, Some(Side::Top))))
        );
        assert_eq!(
            purpose_source("Purpose:body3dbottom"),
            Some(Ok((LayerPurpose::Body3D, Some(Side::Bottom))))
        );
        assert_eq!(
            purpose_source("PURPOSE:GLUEPOINTS"),
            Some(Ok((LayerPurpose::GluePoints, None)))
        );
        assert_eq!(purpose_source("Mechanical 13"), None);
        assert_eq!(purpose_source("purpose"), None);
        let map = LayerMap::parse("purpose:AssemblyTop = silkscreen-top\n").unwrap();
        assert_eq!(map.0[0].0, "purpose:AssemblyTop");
        // Every key the listing prints reads back to its purpose and side.
        for key in LayerPurpose::keys() {
            let purpose = LayerPurpose::from_key(key).unwrap();
            for side in [Some(Side::Top), Some(Side::Bottom), None] {
                let source = purpose_source_of(Some(&purpose), side).unwrap();
                assert_eq!(purpose_source(&source), Some(Ok((purpose.clone(), side))));
            }
        }
        assert_eq!(
            purpose_source_of(Some(&LayerPurpose::Other("die".into())), None),
            None
        );
        assert_eq!(purpose_source_of(None, Some(Side::Top)), None);
    }

    #[test]
    fn an_unknown_purpose_is_an_error_naming_the_valid_ones() {
        for wrong in [
            "purpose:Courtyards=silkscreen-top",
            "purpose:=silkscreen-top",
            "purpose:Top=silkscreen-top",
            "purpose:die=silkscreen-top",
            "purpose:Other=silkscreen-top",
        ] {
            let e = LayerMap::parse(wrong).unwrap_err();
            assert!(e.starts_with("unknown layer purpose"), "{e}");
            assert!(e.contains("Body3D, Courtyard, Assembly"), "{e}");
            assert!(e.contains("GoldPlating"), "{e}");
        }
        // A map built by hand is checked again when resolved.
        let map = LayerMap(vec![("purpose:Nope".into(), "none".into())]);
        assert!(map.resolve(&mechanical(), &mut Vec::new()).is_err());
    }

    #[test]
    fn a_purpose_without_a_side_maps_both_sides_and_one_with_a_side_one() {
        let layers = mechanical();
        let mut notes = Vec::new();
        let map = LayerMap::parse("purpose:Courtyard=silkscreen-top").unwrap();
        let result = map.resolve(&layers, &mut notes).unwrap();
        let indices: Vec<usize> = result.iter().map(|(i, _)| *i).collect();
        assert_eq!(indices, [0, 1]);
        assert!(result
            .iter()
            .all(|(_, l)| l.kind == LayerKind::Silkscreen && l.side == Some(Side::Top)));
        assert_eq!(
            notes[0].message,
            "Mech 13 drawn as top silkscreen (mapping, purpose:Courtyard)"
        );

        let map = LayerMap::parse("purpose:courtyardbottom=silkscreen-bottom").unwrap();
        let result = map.resolve(&layers, &mut Vec::new()).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0, 1);
        assert_eq!(result[0].1.side, Some(Side::Bottom));
        assert!(map.names(&layers[1]));
        assert!(!map.names(&layers[0]));
    }

    #[test]
    fn a_name_entry_wins_over_a_purpose_entry_in_either_order() {
        let layers = mechanical();
        for text in [
            "Mech 13=none\npurpose:Courtyard=silkscreen-top",
            "purpose:Courtyard=silkscreen-top\nMech 13=none",
        ] {
            let mut notes = Vec::new();
            let map = LayerMap::parse(text).unwrap();
            let result = map.resolve(&layers, &mut notes).unwrap();
            let top = result.iter().find(|(i, _)| *i == 0).unwrap();
            assert_eq!(top.1.kind, LayerKind::Other, "{text}");
            let bottom = result.iter().find(|(i, _)| *i == 1).unwrap();
            assert_eq!(bottom.1.kind, LayerKind::Silkscreen, "{text}");
            // No purpose note for the layer the name entry maps.
            assert_eq!(notes.len(), 2, "{notes:?}");
            assert!(notes
                .iter()
                .any(|n| n.message == "Mech 13 drawn as switched off (mapping)"));
        }
        // Among purpose entries the last one wins.
        let map =
            LayerMap::parse("purpose:Courtyard=silkscreen-top\npurpose:CourtyardTop=mask-top")
                .unwrap();
        let result = map.resolve(&layers, &mut Vec::new()).unwrap();
        assert_eq!(result.len(), 2);
        let top = result.iter().find(|(i, _)| *i == 0).unwrap();
        assert_eq!(top.1.kind, LayerKind::SolderMask);
    }

    #[test]
    fn a_purpose_no_layer_has_is_a_note_not_an_error() {
        let mut notes = Vec::new();
        let map = LayerMap::parse("purpose:GoldPlating=silkscreen-top").unwrap();
        let result = map.resolve(&mechanical(), &mut notes).unwrap();
        assert!(result.is_empty());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].severity, Severity::Info);
        assert_eq!(
            notes[0].message,
            "layer mapping: no layer on this board matches purpose:GoldPlating"
        );
        // A name the board lacks stays an error.
        let map = LayerMap::parse("Mech 99=silkscreen-top").unwrap();
        assert!(map.resolve(&mechanical(), &mut Vec::new()).is_err());
    }
}

#[cfg(test)]
#[test]
fn listing_role_names_are_accepted() {
    assert!(LayerMap::parse("art=left-out").is_ok());
    assert_eq!(role_kind("left-out"), Some((LayerKind::Other, None)));
    assert!(LayerMap::parse("edge=outline").is_err());
}

#[cfg(test)]
#[test]
fn a_crlf_mapping_file_reads_as_an_lf_one() {
    let lf = "# a comment\nart=left-out\n\npurpose:GoldPlating=silkscreen-top\n";
    let crlf = lf.replace('\n', "\r\n");
    assert_eq!(LayerMap::parse(&crlf), LayerMap::parse(lf));
    assert_eq!(LayerMap::parse(lf).map(|m| m.0.len()), Ok(2));
}
