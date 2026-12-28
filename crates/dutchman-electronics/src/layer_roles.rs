//! `--layer NAME=ROLE` and `--layer-map FILE`, as `read`, `layers`, and `convert` take them, and what a
//! mapping makes of a `layers` listing.
use board_model::{DrawnAs, Layer, LayerKind, LayerListing, LayerMap, StackPosition};
use std::io::Read;

/// Reads the value of `--layer` or `--layer-map` from the words after it, and adds it to `map`.
pub fn take_option(
    word: &str,
    rest: &mut std::slice::Iter<'_, &str>,
    map: &mut LayerMap,
) -> Result<(), String> {
    if word == "--layer" {
        return map.push(rest.next().ok_or("--layer needs layer=role")?);
    }
    let path = rest.next().ok_or("--layer-map needs a file")?;
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(65537).read_to_string(&mut text))
        .map_err(|e| format!("layer map {path}: {e}"))?;
    for (name, role) in LayerMap::parse(&text)?.0 {
        map.push(&format!("{name}={role}"))?;
    }
    Ok(())
}

/// The listed layer as a mapping resolves it: its kind, its side, and its place among the copper.
fn as_layer(row: &LayerListing) -> Layer {
    let (kind, side) = match row.drawn_as {
        DrawnAs::Copper(_) | DrawnAs::AllCopper => (LayerKind::Copper, row.side),
        DrawnAs::Silkscreen(side) => (LayerKind::Silkscreen, side),
        DrawnAs::Mask(side) => (LayerKind::SolderMask, Some(side)),
        DrawnAs::Paste(side) => (LayerKind::Paste, Some(side)),
        DrawnAs::Outline => (LayerKind::Outline, row.side),
        DrawnAs::PlatedHoles | DrawnAs::UnplatedHoles | DrawnAs::LeftOut => {
            (LayerKind::Other, row.side)
        }
    };
    let position = match row.drawn_as {
        // The number stands for the depth: a mapping only counts the layers from the top.
        DrawnAs::Copper(Some(n)) => Some(StackPosition {
            depth: n as f64,
            thickness: 0.0,
        }),
        _ => None,
    };
    Layer {
        name: row.name.clone(),
        kind,
        side,
        position,
        purpose: row.purpose.clone(),
        pair: None,
        counts: None,
    }
}

/// The listing with each mapped layer's new role and side. The counts stay those of the file.
pub(crate) fn mapped(
    mut listed: Vec<LayerListing>,
    map: &LayerMap,
) -> Result<Vec<LayerListing>, String> {
    let mut map = map.clone();
    for (name, _) in &mut map.0 {
        // A name the user gave a layer, as `read` takes it: when one layer alone has it.
        if !listed.iter().any(|row| row.name == *name) {
            let mut found = listed
                .iter()
                .filter(|row| row.user_name.as_ref() == Some(name));
            if let (Some(row), None) = (found.next(), found.next()) {
                name.clone_from(&row.name);
            }
        }
    }
    // The hole roles belong to drill files. No other layer takes them.
    let holes = |role: &str| match role {
        "plated-holes" => Some(DrawnAs::PlatedHoles),
        "unplated-holes" => Some(DrawnAs::UnplatedHoles),
        _ => None,
    };
    let (drills, layers): (Vec<_>, Vec<_>) = map.0.into_iter().partition(|(name, role)| {
        holes(role).is_some()
            && listed
                .iter()
                .any(|row| row.name == *name && row.kind.as_deref() == Some("drill"))
    });
    let rows: Vec<Layer> = listed.iter().map(as_layer).collect();
    let resolved = LayerMap(layers)
        .resolve(&rows, &mut Vec::new())
        .map_err(|e| e.to_string())?;
    for (index, layer) in resolved {
        let Some(row) = listed.get_mut(index) else {
            continue;
        };
        row.side = layer.side;
        row.drawn_as = match (layer.kind, layer.side) {
            (LayerKind::Copper | LayerKind::Plane, _) => DrawnAs::Copper(
                // The depths above are the numbers themselves.
                layer
                    .position
                    .and_then(|p| (1..=rows.len()).find(|n| *n as f64 == p.depth)),
            ),
            (LayerKind::Silkscreen, side) => DrawnAs::Silkscreen(side),
            (LayerKind::SolderMask, Some(side)) => DrawnAs::Mask(side),
            (LayerKind::Paste, Some(side)) => DrawnAs::Paste(side),
            _ => DrawnAs::LeftOut,
        };
    }
    for (name, role) in drills {
        for row in listed.iter_mut().filter(|row| row.name == name) {
            if let Some(role) = holes(&role) {
                row.drawn_as = role;
            }
        }
    }
    Ok(listed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::{LayerCounts, Side};

    fn row(name: &str, drawn_as: DrawnAs, side: Option<Side>) -> LayerListing {
        LayerListing {
            name: name.into(),
            drawn_as,
            side,
            kind: None,
            pair: None,
            user_name: None,
            purpose: None,
            role_source: None,
            counts: LayerCounts::default(),
        }
    }

    fn listed() -> Vec<LayerListing> {
        vec![
            row("F.Cu", DrawnAs::Copper(Some(1)), Some(Side::Top)),
            row("B.Cu", DrawnAs::Copper(Some(2)), Some(Side::Bottom)),
            LayerListing {
                user_name: Some("Notes".into()),
                ..row("User.1", DrawnAs::LeftOut, None)
            },
            LayerListing {
                kind: Some("drill".into()),
                ..row("holes.drl", DrawnAs::UnplatedHoles, None)
            },
        ]
    }

    #[test]
    fn a_listing_shows_the_roles_of_a_mapping() {
        let map =
            LayerMap::parse("F.Cu=copper-2\nB.Cu=none\nNotes=paste-bottom\nholes.drl=plated-holes")
                .unwrap();
        let out = mapped(listed(), &map).unwrap();
        let roles: Vec<String> = out.iter().map(|row| row.drawn_as.name()).collect();
        assert_eq!(
            roles,
            ["copper-2", "left-out", "paste-bottom", "plated-holes"]
        );
        assert_eq!(out[0].side, Some(Side::Bottom));
        assert_eq!(out[1].side, None);
        assert_eq!(out[2].name, "User.1");
        assert_eq!(mapped(listed(), &LayerMap::default()).unwrap(), listed());
        let unknown = LayerMap::parse("Nope=silkscreen-top").unwrap();
        let why = mapped(listed(), &unknown).unwrap_err();
        assert!(why.contains("layer mapping: no layer named Nope"), "{why}");
    }

    #[test]
    fn both_options_add_to_one_map_and_need_a_value() {
        let words = ["User.1=mask-top"];
        let mut map = LayerMap::default();
        take_option("--layer", &mut words.iter(), &mut map).unwrap();
        assert_eq!(map.0, [("User.1".to_string(), "mask-top".to_string())]);
        assert!(take_option("--layer", &mut [].iter(), &mut map).is_err());
        assert!(take_option("--layer-map", &mut [].iter(), &mut map).is_err());
        let missing = ["no-such-file.map"];
        let why = take_option("--layer-map", &mut missing.iter(), &mut map).unwrap_err();
        assert!(why.starts_with("layer map no-such-file.map: "), "{why}");
    }
}
