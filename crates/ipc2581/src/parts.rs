//! Placement and BOM joins measured from our CC0 exports.
use super::*;
use std::collections::BTreeSet;

pub(super) fn read(bytes: &[u8], out: &mut ReadOutcome) -> Result<(), ReadError> {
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
    let mut quantity = 0usize;
    let mut in_bom = false;
    // BOM entries that disagree with themselves are counted and the read goes on.
    let mut bad_quantity = 0usize;
    let mut bad_populate = 0usize;
    let mut duplicate_bom = 0usize;
    // Part data the board model has no place for: BOM characteristics other than Value that
    // carry text (by name, counted per BOM item), and approved vendor list entries.
    let mut characteristics = BTreeMap::<String, usize>::new();
    let mut vendor_entries = 0usize;
    loop {
        match r.read_event().map_err(bad)? {
            Event::Start(e) | Event::Empty(e) => {
                let a = attrs(&e, r.decoder())?;
                match e.name().as_ref() {
                    b"PinRef" => {
                        used_pins.insert((
                            get(&a, "componentRef")?.to_string(),
                            get(&a, "pin")?.to_string(),
                        ));
                    }
                    b"Pin" => {
                        pins.entry(package.clone())
                            .or_default()
                            .insert(get(&a, "number")?.into());
                    }
                    b"Package" => {
                        package = get(&a, "name")?.into();
                        if packages.len() >= 100_000
                            || !packages.insert(get(&a, "name")?.to_string())
                        {
                            return Err(bad("duplicate or excessive packages"));
                        }
                    }
                    b"Component" => {
                        let id = get(&a, "refDes")?.to_string();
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
                        if let Some(c) = current.as_ref().and_then(|id| components.get_mut(id)) {
                            c.1 = point(&a, "x", "y")?;
                            c.3 = true;
                        }
                    }
                    b"Xform" if current.is_some() => {
                        if let Some(c) = current.as_ref().and_then(|id| components.get_mut(id)) {
                            let bottom = layers
                                .get(get(&c.0, "layerRef")?)
                                .is_some_and(|s| *s == Some(Side::Bottom));
                            let mirror = a.get("mirror").map(String::as_str).unwrap_or("false");
                            if mirror != if bottom { "true" } else { "false" }
                                || a.get("scale").is_some_and(|s| s != "1" && s != "1.0")
                                || a.keys()
                                    .any(|k| !matches!(k.as_str(), "rotation" | "mirror" | "scale"))
                            {
                                return Err(bad("unsupported component Xform mirror or scale"));
                            }
                            c.2 = a
                                .get("rotation")
                                .map(|s| num(s))
                                .transpose()?
                                .unwrap_or(0.0);
                        }
                    }
                    b"BomItem" => {
                        quantity = get(&a, "quantity")?.parse().map_err(bad)?;
                        if quantity > 100_000 {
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
                        refs.push((get(&a, "name")?.into(), fitted));
                    }
                    b"Textual"
                        if in_bom
                            && a.get("textualCharacteristicName")
                                .is_some_and(|s| s == "Value") =>
                    {
                        value = get(&a, "textualCharacteristicValue")?.into();
                    }
                    b"Textual"
                        if in_bom
                            && a.get("textualCharacteristicValue")
                                .is_some_and(|v| !v.is_empty()) =>
                    {
                        if let Some(name) = a.get("textualCharacteristicName") {
                            if characteristics.len() < 64 || characteristics.contains_key(name) {
                                let n = characteristics.entry(name.clone()).or_default();
                                *n = n.saturating_add(1);
                            }
                        }
                    }
                    b"AvlMpn" | b"AvlVmpn" | b"AvlMfg" | b"AvlVendor" => {
                        vendor_entries = vendor_entries.saturating_add(1);
                    }
                    _ => (),
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"Component" => current = None,
                b"BomItem" => {
                    if quantity != refs.len() {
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
                                v.insert((value.clone(), fitted));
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
    if !characteristics.is_empty() {
        let list: Vec<String> = characteristics
            .iter()
            .map(|(name, n)| format!("{name} ({n})"))
            .collect();
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "BOM characteristics with text are not kept in the board model: {}",
                list.join(", ")
            ),
        });
    }
    if vendor_entries > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{vendor_entries} approved vendor list manufacturer or part number entries \
                 are not kept in the board model"
            ),
        });
    }
    let mut missing_bom = 0usize;
    let mut missing_pads = 0usize;
    let mut kinds = BTreeSet::new();
    let mut pin_work = 0usize;
    for (id, (a, at, rotation, located)) in components {
        let package = get(&a, "packageRef")?;
        if !packages.contains(package) {
            return Err(bad(format!("unknown packageRef {package}")));
        }
        if !located {
            return Err(bad("component missing Location"));
        }
        let side = layers
            .get(get(&a, "layerRef")?)
            .copied()
            .flatten()
            .ok_or_else(|| bad("component layer has no side"))?;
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
    Ok(())
}
