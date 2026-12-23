//! Placement and BOM joins measured from our CC0 exports.
use super::*;
use std::collections::BTreeSet;

/// The most bytes of BOM values copied onto the parts of their BOM items.
const MAX_COPIED_VALUE_BYTES: usize = 64 * 1024 * 1024;

/// Counts one record that is left out.
fn lose(lost: &mut BTreeMap<&'static str, usize>, kind: &'static str) {
    let n = lost.entry(kind).or_default();
    *n = n.saturating_add(1);
}

const BAD_LOCATION: &str = "components without a readable Location";
const BAD_XFORM: &str = "components with an unsupported Xform mirror, scale, or rotation";

/// Reads the parts and returns the designators of those that are left out.
pub(super) fn read(bytes: &[u8], out: &mut ReadOutcome) -> Result<BTreeSet<String>, ReadError> {
    let mut r = Reader::from_reader(bytes);
    let layers: BTreeMap<_, _> = out
        .board
        .layers
        .iter()
        .map(|l| (l.name.clone(), l.side))
        .collect();
    let mut packages = BTreeSet::new();
    let mut package = String::new();
    let mut pins = BTreeMap::<String, BTreeSet<String>>::new();
    let mut used_pins = BTreeSet::new();
    let mut components = BTreeMap::<String, (Attrs, Point, f64, bool)>::new();
    let mut current = None::<String>;
    let mut bom = BTreeMap::<String, (String, bool)>::new();
    let mut refs = Vec::<(String, bool)>::new();
    let mut value = String::new();
    let mut values = Budget::new(MAX_COPIED_VALUE_BYTES, "copied BOM value limit");
    let mut quantity = None;
    let mut lost = BTreeMap::<&'static str, usize>::new();
    // Components whose place or transform cannot be used, with why.
    let mut spoiled = BTreeMap::<String, &'static str>::new();
    let mut in_bom = false;
    // BOM entries that disagree with themselves are counted and the read goes on.
    let mut bad_quantity = 0usize;
    let mut bad_populate = 0usize;
    let mut duplicate_bom = 0usize;
    loop {
        match r.read_event().map_err(bad)? {
            Event::Start(e) | Event::Empty(e) => {
                let a = attrs(&e, r.decoder())?;
                match e.name().as_ref() {
                    b"PinRef" => {
                        if let Some((part, pin)) = a.get("componentRef").zip(a.get("pin")) {
                            used_pins.insert((part.clone(), pin.clone()));
                        }
                    }
                    b"Pin" => {
                        if let Some(number) = a.get("number") {
                            pins.entry(package.clone())
                                .or_default()
                                .insert(number.clone());
                        } else {
                            lose(&mut lost, "package pins without a number");
                        }
                    }
                    b"Package" => {
                        package = a.get("name").cloned().unwrap_or_default();
                        if !a.contains_key("name") {
                            lose(&mut lost, "packages without a name");
                        } else if packages.len() >= 100_000 || !packages.insert(package.clone()) {
                            return Err(bad("duplicate or excessive packages"));
                        }
                    }
                    b"Component" => {
                        let Some(id) = a.get("refDes").cloned() else {
                            lose(&mut lost, "components without a refDes");
                            current = None;
                            continue;
                        };
                        if components.len() >= 100_000
                            || components
                                .insert(id.clone(), (a, Point::default(), 0.0, false))
                                .is_some()
                        {
                            return Err(bad("duplicate or excessive component refDes"));
                        }
                        current = Some(id);
                    }
                    b"Location" if current.is_some() => {
                        if let Some((id, c)) = current
                            .as_ref()
                            .and_then(|id| components.get_mut(id).map(|c| (id, c)))
                        {
                            if let Ok(at) = point(&a, "x", "y") {
                                c.1 = at;
                                c.3 = true;
                            } else {
                                spoiled.insert(id.clone(), BAD_LOCATION);
                            }
                        }
                    }
                    b"Xform" if current.is_some() => {
                        if let Some((id, c)) = current
                            .as_ref()
                            .and_then(|id| components.get_mut(id).map(|c| (id, c)))
                        {
                            let bottom =
                                c.0.get("layerRef")
                                    .and_then(|layer| layers.get(layer))
                                    .is_some_and(|s| *s == Some(Side::Bottom));
                            let mirror = a.get("mirror").map(String::as_str).unwrap_or("false");
                            if mirror != if bottom { "true" } else { "false" }
                                || a.get("scale").is_some_and(|s| s != "1" && s != "1.0")
                                || a.keys()
                                    .any(|k| !matches!(k.as_str(), "rotation" | "mirror" | "scale"))
                            {
                                spoiled.insert(id.clone(), BAD_XFORM);
                            }
                            match a.get("rotation").map_or(Ok(0.0), |s| num(s)) {
                                Ok(rotation) => c.2 = rotation,
                                Err(_) => {
                                    spoiled.insert(id.clone(), BAD_XFORM);
                                }
                            }
                        }
                    }
                    b"BomItem" => {
                        quantity = a.get("quantity").and_then(|q| q.parse::<usize>().ok());
                        if quantity.is_none() {
                            lose(&mut lost, "BOM quantities that cannot be read");
                        }
                        if quantity.is_some_and(|q| q > 100_000) {
                            return Err(bad("BOM quantity limit"));
                        }
                        refs.clear();
                        value.clear();
                        in_bom = true;
                    }
                    b"RefDes" if in_bom => {
                        if refs.len() >= 100_000 {
                            return Err(bad("BOM reference limit"));
                        }
                        let fitted = match a.get("populate").map(String::as_str) {
                            Some("false") => false,
                            Some("true") => true,
                            _ => {
                                bad_populate = bad_populate.saturating_add(1);
                                true
                            }
                        };
                        if let Some(id) = a.get("name") {
                            refs.push((id.clone(), fitted));
                        } else {
                            lose(&mut lost, "BOM RefDes without a name");
                        }
                    }
                    b"Textual"
                        if in_bom
                            && a.get("textualCharacteristicName")
                                .is_some_and(|s| s == "Value") =>
                    {
                        if let Some(text) = a.get("textualCharacteristicValue") {
                            value = text.clone();
                        } else {
                            lose(&mut lost, "BOM values that cannot be read");
                        }
                    }
                    _ => (),
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"Component" => current = None,
                b"BomItem" => {
                    if quantity.is_some_and(|q| q != refs.len()) {
                        bad_quantity = bad_quantity.saturating_add(1);
                    }
                    for (id, fitted) in refs.drain(..) {
                        if bom.len() >= 100_000 {
                            return Err(bad("BOM reference limit"));
                        }
                        // The first entry for a designator is kept.
                        match bom.entry(id) {
                            std::collections::btree_map::Entry::Occupied(_) => {
                                duplicate_bom = duplicate_bom.saturating_add(1);
                            }
                            std::collections::btree_map::Entry::Vacant(v) => {
                                v.insert((values.copy(&value)?, fitted));
                            }
                        }
                    }
                    in_bom = false;
                }
                _ => (),
            },
            Event::Eof => break,
            _ => (),
        }
    }
    let mut missing_bom = 0usize;
    let mut missing_pads = 0usize;
    let mut kinds = BTreeSet::new();
    let mut pin_work = 0usize;
    let mut left_out = BTreeSet::new();
    for (id, (a, at, rotation, located)) in components {
        let package = a.get("packageRef").filter(|p| packages.contains(*p));
        let side = a
            .get("layerRef")
            .and_then(|layer| layers.get(layer).copied().flatten());
        let why = match (package, side) {
            _ if spoiled.contains_key(&id) => spoiled.get(&id).copied(),
            _ if !located => Some(BAD_LOCATION),
            (None, _) => Some("components whose packageRef is missing or unknown"),
            (_, None) => Some("components on a layer that has no side"),
            _ => None,
        };
        let (Some(package), Some(side), None) = (package, side, why) else {
            lose(&mut lost, why.unwrap_or(BAD_LOCATION));
            bom.remove(&id);
            left_out.insert(id);
            continue;
        };
        let package = package.as_str();
        let (comment, fitted) = bom.remove(&id).unwrap_or_else(|| {
            missing_bom += 1;
            (String::new(), true)
        });
        if let Some(numbers) = pins.get(package) {
            for pin in numbers {
                pin_work += 1;
                if pin_work > 1_000_000 {
                    return Err(bad("package pin join work limit"));
                }
                if !used_pins.contains(&(id.clone(), pin.clone())) {
                    missing_pads += 1;
                }
            }
        }
        kinds.insert(package.to_string());
        out.board.components.push(Placement {
            designator: id,
            footprint: package.into(),
            at,
            rotation_deg: (rotation + 180.0).rem_euclid(360.0) - 180.0,
            side,
            models: Vec::new(),
            models_hidden: false,
            source_kind: String::new(),
            comment,
            fitted,
            height: None,
        });
    }
    for kind in kinds {
        out.notes.push(Note {
            severity: Severity::Info,
            message: format!("No 3D body available for package {kind}"),
        });
    }
    for (count, label) in [
        (missing_pads, "package pins without pads"),
        (missing_bom, "components without BOM entries"),
        (bom.len(), "BOM RefDes without components"),
        (
            bad_quantity,
            "BOM items whose quantity differs from their RefDes count",
        ),
        (
            bad_populate,
            "BOM RefDes without a readable populate value (read as fitted)",
        ),
        (duplicate_bom, "repeated BOM RefDes (the first is kept)"),
    ] {
        if count > 0 {
            out.notes.push(Note {
                severity: Severity::Dropped,
                message: format!("{count} {label}"),
            });
        }
    }
    for (kind, count) in lost {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} {kind} omitted"),
        });
    }
    Ok(left_out)
}
