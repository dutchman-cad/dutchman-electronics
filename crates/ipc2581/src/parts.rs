//! Placement and BOM joins measured from our CC0 exports.
use super::*;
use board_model::{PartFields, MAX_PART_FIELDS};
use std::collections::BTreeSet;

/// The most bytes of BOM values and fields copied onto the parts of their BOM items.
const MAX_COPIED_VALUE_BYTES: usize = 64 * 1024 * 1024;
/// The most approved vendor list entries, and the most companies, that we keep.
const MAX_VENDOR_ENTRIES: usize = 100_000;

/// What one `BomItem` says of its parts.
#[derive(Default)]
struct Item {
    /// Its `OEMDesignNumberRef`, by which the approved vendor list names it.
    design: String,
    /// Its characteristics other than `Value`.
    fields: BTreeMap<String, String>,
}

/// One `AvlVmpn` of the approved vendor list.
#[derive(Default)]
struct Vendor {
    /// `AvlMpn`'s name: a part number.
    number: Option<String>,
    /// `AvlVendor`'s `enterpriseRef`.
    company: Option<String>,
}

/// Adds what the approved vendor list says of a part to its fields. A part number and a company
/// that the part's own fields both state already are not said a second time.
fn vendor_fields(
    vendors: &[Vendor],
    companies: &BTreeMap<String, String>,
    fields: &mut BTreeMap<String, String>,
    tally: &mut PartFields,
    budget: &mut Budget,
) -> Result<(), ReadError> {
    let stated: BTreeSet<&str> = fields.values().map(String::as_str).collect();
    let mut added = Vec::new();
    // A part keeps no more fields than this, so the entries past it are counted as omitted.
    let past = vendors.len().saturating_sub(MAX_PART_FIELDS);
    tally.omitted = tally.omitted.saturating_add(past);
    for (i, vendor) in vendors.iter().enumerate().take(MAX_PART_FIELDS) {
        let number = vendor.number.as_deref();
        let company = vendor
            .company
            .as_ref()
            .and_then(|id| companies.get(id))
            .map(String::as_str);
        if [number, company]
            .into_iter()
            .flatten()
            .all(|text| stated.contains(text))
        {
            continue;
        }
        let ending = match i {
            0 => String::new(),
            _ => format!("_{}", i.saturating_add(1)),
        };
        for (name, text) in [("AVL part number", number), ("AVL vendor", company)] {
            if let Some(text) = text {
                added.push((format!("{name}{ending}"), budget.copy(text)?));
            }
        }
    }
    drop(stated);
    for (name, text) in added {
        tally.add(fields, &name, &text);
    }
    Ok(())
}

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
    // Each part's value, fitted state, and BOM item.
    let mut bom = BTreeMap::<String, (String, bool, usize)>::new();
    let mut items = Vec::<Item>::new();
    let mut item = Item::default();
    let mut field_tally = PartFields::default();
    // The approved vendor list, by design number, and the companies it refers to.
    let mut vendors = BTreeMap::<String, Vec<Vendor>>::new();
    let mut companies = BTreeMap::<String, String>::new();
    let mut listed = None::<String>;
    let mut vendor = None::<Vendor>;
    let mut vendor_count = 0usize;
    let mut unplaced_vendor_entries = 0usize;
    let mut refs = Vec::<(String, bool)>::new();
    let mut value = String::new();
    let mut values = Budget::new(MAX_COPIED_VALUE_BYTES, "copied BOM value limit");
    let mut quantity = 0usize;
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
                        item = Item {
                            design: a.get("OEMDesignNumberRef").cloned().unwrap_or_default(),
                            fields: BTreeMap::new(),
                        };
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
                    b"Textual" if in_bom && a.contains_key("textualCharacteristicName") => {
                        let name = a.get("textualCharacteristicName");
                        let text = a.get("textualCharacteristicValue");
                        field_tally.add(
                            &mut item.fields,
                            name.map(String::as_str).unwrap_or_default(),
                            text.map(String::as_str).unwrap_or_default(),
                        );
                    }
                    b"Enterprise" => {
                        if let (Some(id), Some(name)) = (a.get("id"), a.get("name")) {
                            if companies.len() < MAX_VENDOR_ENTRIES {
                                companies.insert(id.clone(), name.clone());
                            } else {
                                unplaced_vendor_entries = unplaced_vendor_entries.saturating_add(1);
                            }
                        }
                    }
                    b"AvlItem" => listed = a.get("OEMDesignNumber").cloned(),
                    b"AvlVmpn" => vendor = Some(Vendor::default()),
                    b"AvlMpn" => match vendor.as_mut() {
                        Some(v) => v.number = a.get("name").cloned(),
                        None => {
                            unplaced_vendor_entries = unplaced_vendor_entries.saturating_add(1);
                        }
                    },
                    b"AvlVendor" => match vendor.as_mut() {
                        Some(v) => v.company = a.get("enterpriseRef").cloned(),
                        None => {
                            unplaced_vendor_entries = unplaced_vendor_entries.saturating_add(1);
                        }
                    },
                    _ => (),
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"Component" => current = None,
                b"BomItem" => {
                    if quantity != refs.len() {
                        bad_quantity = bad_quantity.saturating_add(1);
                    }
                    let index = items.len();
                    if index >= 100_000 {
                        return Err(bad("BOM item limit"));
                    }
                    items.push(std::mem::take(&mut item));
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
                                v.insert((values.copy(&value)?, fitted, index));
                            }
                        }
                    }
                    in_bom = false;
                }
                b"AvlVmpn" => {
                    if let Some(v) = vendor.take() {
                        match listed.as_ref() {
                            Some(design) if vendor_count < MAX_VENDOR_ENTRIES => {
                                vendor_count = vendor_count.saturating_add(1);
                                vendors.entry(design.clone()).or_default().push(v);
                            }
                            _ => {
                                unplaced_vendor_entries = unplaced_vendor_entries.saturating_add(1);
                            }
                        }
                    }
                }
                b"AvlItem" => listed = None,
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
    // The design numbers of the vendor list that some part took.
    let mut taken = BTreeSet::new();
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
        let (comment, fitted, index) = bom.remove(&id).unwrap_or_else(|| {
            missing_bom += 1;
            (String::new(), true, usize::MAX)
        });
        let mut properties = BTreeMap::new();
        if let Some(item) = items.get(index) {
            for (name, text) in &item.fields {
                properties.insert(values.copy(name)?, values.copy(text)?);
            }
            if let Some(list) = vendors.get(&item.design) {
                taken.insert(item.design.as_str());
                vendor_fields(
                    list,
                    &companies,
                    &mut properties,
                    &mut field_tally,
                    &mut values,
                )?;
            }
        }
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
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment,
            fitted,
            height: None,
            properties,
        });
    }
    out.notes.extend(field_tally.notes());
    for (design, list) in &vendors {
        if !taken.contains(design.as_str()) {
            unplaced_vendor_entries = unplaced_vendor_entries.saturating_add(list.len());
        }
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
        (
            unplaced_vendor_entries,
            "approved vendor list entries omitted: no part of the board takes them",
        ),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_entries_past_the_fields_of_a_part_are_counted() -> Result<(), ReadError> {
        let vendors: Vec<Vendor> = (0..MAX_PART_FIELDS + 3)
            .map(|i| Vendor {
                number: Some(format!("P{i}")),
                company: None,
            })
            .collect();
        let (mut fields, mut tally) = (BTreeMap::new(), PartFields::default());
        let mut budget = Budget::new(MAX_COPIED_VALUE_BYTES, "limit");
        vendor_fields(
            &vendors,
            &BTreeMap::new(),
            &mut fields,
            &mut tally,
            &mut budget,
        )?;
        assert_eq!((fields.len(), tally.omitted), (MAX_PART_FIELDS, 3));
        Ok(())
    }
}
