//! Layer evidence: the ten pinned SparkFun boards, documented in format-notes.md.
use super::*;
use copper::Attrs;
type PackageKey = (String, String);
type SavedObject = (String, Attrs, Option<PackageKey>);
/// The saved layers, ready to be drawn on.
pub(super) struct Prepared {
    /// The saved number of each layer of the board, by the layer's index.
    pub(super) ids: Vec<u8>,
    pub(super) listed: Vec<LayerListing>,
    /// The layers that only document something and that no mapping changes: their drawings are
    /// kept, on a mechanical or fabrication layer of the same name. For a design, also the layers
    /// that we draw only because the mapping gives them another role.
    pub(super) drawings: BTreeSet<usize>,
    pub(super) mapped: BTreeSet<usize>,
}
#[derive(Default)]
pub(super) struct Inventory {
    declared: BTreeMap<u8, Attrs>,
    objects: Vec<SavedObject>,
    elements: Vec<Attrs>,
    library: String,
    package: String,
    copied: crate::NameCopies,
}
impl Inventory {
    pub(super) fn capture(
        &mut self,
        path: &[String],
        tag: &str,
        a: &Attrs,
    ) -> Result<(), ReadError> {
        let parent = path.last().map(String::as_str);
        if tag == "layer" && parent == Some("layers") {
            if let Some(id) = a.get("number").and_then(|s| s.parse().ok()) {
                self.declared.insert(id, a.clone());
            }
        }
        if tag == "library" {
            self.library = crate::library_key(a, "name", "urn");
        }
        if tag == "package" {
            self.package = a.get("name").cloned().unwrap_or_default();
        }
        if tag == "element" && parent == Some("elements") {
            self.elements.push(a.clone());
        }
        if matches!(
            tag,
            "wire"
                | "circle"
                | "rectangle"
                | "polygon"
                | "text"
                | "attribute"
                | "smd"
                | "pad"
                | "via"
        ) && matches!(parent, Some("plain" | "signal" | "package" | "element"))
        {
            if parent == Some("package") {
                self.copied
                    .add(self.library.len().saturating_add(self.package.len()))?;
            }
            let package =
                (parent == Some("package")).then(|| (self.library.clone(), self.package.clone()));
            self.objects.push((tag.into(), a.clone(), package));
        }
        Ok(())
    }
    /// `mapping` changes the roles now. `later` is a mapping that applies to the finished board:
    /// what it moves is drawn on its own layer first.
    pub(super) fn prepare(
        self,
        ids: &[u8],
        mapping: &LayerMap,
        later: Option<&LayerMap>,
        out: &mut ReadOutcome,
    ) -> Result<Prepared, ReadError> {
        let mut order = ids.to_vec();
        for id in self.declared.keys() {
            if !order.contains(id) {
                order.push(*id);
            }
        }
        for id in order.iter().skip(ids.len()) {
            let a = self.declared.get(id).cloned().unwrap_or_default();
            let side = side(*id).or_else(|| {
                a.get("name")
                    .filter(|_| *id > LAST_STANDARD)
                    .and_then(|name| named_side(name))
            });
            let kind = match id {
                1..=16 => LayerKind::Copper,
                20 => LayerKind::Outline,
                21 | 22 | 25..=28 => LayerKind::Silkscreen,
                29 | 30 => LayerKind::SolderMask,
                31 | 32 => LayerKind::Paste,
                _ => LayerKind::Other,
            };
            out.board.layers.push(Layer {
                name: a.get("name").cloned().unwrap_or_default(),
                kind,
                side,
                position: None,
                purpose: match id {
                    25 | 26 => Some(LayerPurpose::Designator),
                    27 | 28 => Some(LayerPurpose::Value),
                    35 | 36 => Some(LayerPurpose::GluePoints),
                    23 | 24 => Some(LayerPurpose::ComponentCenter),
                    47 => Some(LayerPurpose::Dimensions),
                    51 | 52 => Some(LayerPurpose::Assembly),
                    _ => None,
                },
                pair: None,
                counts: Some(LayerCounts::default()),
            });
        }
        let mut counts = BTreeMap::<u8, LayerCounts>::new();
        // How many times each package is placed: as drawn, and mirrored. A package's shapes are
        // counted once for each, so the cost does not grow with the number of parts.
        let mut placements = BTreeMap::<(String, String), [usize; 2]>::new();
        for e in &self.elements {
            let key = (
                crate::library_key(e, "library", "library_urn"),
                e.get("package").cloned().unwrap_or_default(),
            );
            let [plain, mirrored] = placements.entry(key).or_default();
            let count = if e.get("rot").is_some_and(|r| r.contains('M')) {
                mirrored
            } else {
                plain
            };
            *count = count.saturating_add(1);
        }
        for (tag, a, package) in &self.objects {
            let [plain, mirrored] = match package {
                Some(key) => placements.get(key).copied().unwrap_or_default(),
                None => [1, 0],
            };
            for (mirror, placed) in [(false, plain), (true, mirrored)] {
                if placed == 0 {
                    continue;
                }
                if a.get("display").is_some_and(|s| s == "off") {
                    continue;
                }
                let targets: Vec<u8> = if tag == "via" {
                    a.get("extent")
                        .and_then(|s| s.split_once('-'))
                        .and_then(|(a, b)| Some((a.parse::<u8>().ok()?, b.parse::<u8>().ok()?)))
                        .map(|(a, b)| {
                            ids.iter()
                                .copied()
                                .filter(|id| *id >= a && *id <= b)
                                .collect()
                        })
                        .unwrap_or_default()
                } else if tag == "pad" {
                    ids.to_vec()
                } else {
                    a.get("layer")
                        .and_then(|s| s.parse::<u8>().ok())
                        .map(|id| vec![if mirror { paired(id).unwrap_or(id) } else { id }])
                        .unwrap_or_default()
                };
                for id in targets {
                    let c = counts.entry(id).or_default();
                    let n = match tag.as_str() {
                        "via" => &mut c.vias,
                        "pad" | "smd" => &mut c.pads,
                        "text" | "attribute" => &mut c.texts,
                        "circle" => &mut c.arcs,
                        "wire" if a.get("curve").is_some_and(|s| s != "0") => &mut c.arcs,
                        "wire" => &mut c.lines,
                        _ => &mut c.areas,
                    };
                    *n = n.saturating_add(placed);
                }
            }
        }
        let mut listed = Vec::new();
        for (i, id) in order.iter().enumerate() {
            // The model pairs layers by index; the listing names the paired layer.
            let pair = paired(*id).and_then(|p| order.iter().position(|n| *n == p));
            if let Some(l) = out.board.layers.get_mut(i) {
                l.pair = pair;
                l.counts = Some(counts.get(id).copied().unwrap_or_default());
            }
        }
        for id in self.declared.keys() {
            let Some(i) = order.iter().position(|n| n == id) else {
                continue;
            };
            let Some(l) = out.board.layers.get(i) else {
                continue;
            };
            let a = self.declared.get(id).cloned().unwrap_or_default();
            let drawn_as = match id {
                1..=16 => DrawnAs::Copper(
                    ids.iter()
                        .position(|n| n == id)
                        .map(|n| n.saturating_add(1)),
                ),
                20 => DrawnAs::Outline,
                21 | 22 | 25..=28 => DrawnAs::Silkscreen(l.side),
                29 => DrawnAs::Mask(Side::Top),
                30 => DrawnAs::Mask(Side::Bottom),
                _ => DrawnAs::LeftOut,
            };
            listed.push(LayerListing {
                name: l.name.clone(),
                drawn_as,
                side: l.side,
                kind: Some(format!(
                    "{} ({id})",
                    a.get("name").cloned().unwrap_or_default()
                )),
                pair: paired(*id)
                    .and_then(|p| self.declared.get(&p))
                    .and_then(|a| a.get("name"))
                    .cloned(),
                user_name: None,
                purpose: l.purpose.clone(),
                role_source: Some(format!(
                    "number={id}; active={}; visible={}; omitted shapes receive counted notes",
                    a.get("active").map(String::as_str).unwrap_or("unsaved"),
                    a.get("visible").map(String::as_str).unwrap_or("unsaved")
                )),
                counts: l.counts.unwrap_or_default(),
            });
        }
        let mut drawings: BTreeSet<usize> = order
            .iter()
            .enumerate()
            .filter(|(_, id)| documents(**id))
            .map(|(i, _)| i)
            .collect();
        let mut mapped = BTreeSet::new();
        for (i, target) in mapping.resolve(&out.board.layers, &mut out.notes)? {
            mapped.insert(i);
            drawings.remove(&i);
            if let Some(l) = out.board.layers.get_mut(i) {
                *l = target;
            }
        }
        for (i, layer) in out.board.layers.iter().enumerate() {
            let draws = later.is_some_and(|map| match layer.kind {
                LayerKind::Other => map.draws(layer),
                // A copper layer that the stack does not have.
                LayerKind::Copper => layer.position.is_none() && map.draws(layer),
                // The paste of the pads is a rule of theirs, unless it goes to another layer.
                LayerKind::Paste => map.role_of(layer).is_some_and(|role| {
                    let own = match layer.side {
                        Some(Side::Top) => "paste-top",
                        _ => "paste-bottom",
                    };
                    role != own
                }),
                _ => false,
            });
            if draws {
                drawings.insert(i);
            }
        }
        Ok(Prepared {
            ids: order,
            listed,
            drawings,
            mapped,
        })
    }
}
/// The last number of the standard layers; the boards we compared declare 1 to 52 under the
/// standard names, and higher numbers hold layers that a user or a program made.
pub(super) const LAST_STANDARD: u8 = 52;
/// Whether a layer only documents something: Measures, Document, Reference, tDocu, bDocu, and
/// the layers that are not standard ones.
fn documents(id: u8) -> bool {
    matches!(id, 47..=49 | 51 | 52) || id > LAST_STANDARD
}
/// The side a user layer's name states in the way the standard names do (`tDocu`, `bDocu`): a
/// small `t` or `b` before a capital letter, also after underscores.
fn named_side(name: &str) -> Option<Side> {
    let mut letters = name.trim_start_matches('_').chars();
    let side = match letters.next()? {
        't' => Side::Top,
        'b' => Side::Bottom,
        _ => return None,
    };
    letters
        .next()
        .is_some_and(|c| c.is_ascii_uppercase())
        .then_some(side)
}
fn side(id: u8) -> Option<Side> {
    match id {
        1 | 21 | 23 | 25 | 27 | 29 | 31 | 33 | 35 | 37 | 39 | 41 | 51 => Some(Side::Top),
        16 | 22 | 24 | 26 | 28 | 30 | 32 | 34 | 36 | 38 | 40 | 42 | 52 => Some(Side::Bottom),
        _ => None,
    }
}
pub(super) fn paired(id: u8) -> Option<u8> {
    match id {
        1..=16 => Some(17 - id),
        21..=42 => Some(if id % 2 == 1 { id + 1 } else { id - 1 }),
        51 => Some(52),
        52 => Some(51),
        _ => None,
    }
}
