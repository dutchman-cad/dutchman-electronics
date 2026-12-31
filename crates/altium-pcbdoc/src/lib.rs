//! Altium `.PcbDoc` reader: reads a board file into the neutral model in the `board-model` crate.
//! Roadmap steps 1 and 2 are done: open the container and list its streams; read the board
//! outline, its cutouts and the board thickness (`board.rs`). Step 3 has started: tracks, track
//! arcs, pads, vias, fills and copper regions (`copper.rs`). Step 5 has started: component placements
//! (`components.rs`) and their 3D models (`models.rs`). Step 4 has started: texts on overlay and copper layers (`texts.rs`) and their embedded fonts (`fonts.rs`). Of dimensions, only the numbers are drawn
//! (`dimensions.rs`). Everything else in the file is reported as a "not read yet" note.
//!
//! A `.PcbDoc` is an OLE / Compound File Binary container: a small file system inside one file,
//! with folders ("storages") and files ("streams"). The board's data lives in streams such as
//! `Board6/Data` and `Tracks6/Data`. The `cfb` crate (MIT) opens the container; what is inside
//! each stream is for you to find out from your own test boards (see CONTRIBUTING.md).

mod appearance;
mod board;
mod classes;
mod components;
mod container;
mod copper;
mod cutouts;
mod dimensions;
mod flex;
mod fonts;
mod keepouts;
mod layer_name;
mod layer_number;
mod legacy_stack;
mod mask;
mod models;
mod pairs;
mod planes;
mod pours;
pub mod privacy;
pub mod project;
mod rules;
mod shape_based;
pub mod special_strings;
mod strata;
mod texts;

/// Altium's checksum of a model file (also [`InputFormat::model_checksum`]).
pub use models::checksum as model_checksum;

use board_model::{
    Board, CopperItem, Detection, InputFormat, Layer, Note, PadPaste, ReadError, ReadOutcome,
    Severity, MAX_INPUT_BYTES,
};

/// The first eight bytes of every OLE / Compound File Binary file.
pub const OLE_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// The most streams and folders a file may hold before it is refused as hostile.
const MAX_ENTRIES: usize = 100_000;

/// The longest path of a stream or folder, in bytes. The container's own names are at most 31
/// characters and a board nests them two or three deep; folders nested without end would make
/// the paths together grow with the square of their number.
const MAX_PATH_BYTES: usize = 1_024;

/// Refuses a path longer than [`MAX_PATH_BYTES`].
pub(crate) fn check_path_length(path: &std::path::Path) -> Result<(), ReadError> {
    let bytes = path.as_os_str().len();
    if bytes > MAX_PATH_BYTES {
        return Err(ReadError::Invalid(format!(
            "a path in the container is {bytes} bytes long; the most read is {MAX_PATH_BYTES}"
        )));
    }
    Ok(())
}

/// One stream inside the container.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StreamInfo {
    /// The path inside the container, e.g. "/Board6/Data".
    pub path: String,
    /// Its size in bytes.
    pub len: u64,
}

/// Lists every stream in an OLE container, sorted by path.
pub fn list_streams(bytes: &[u8]) -> Result<Vec<StreamInfo>, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let (bytes, _) = container::normalized(bytes);
    let container = container::open(bytes.as_ref())?;
    let mut streams = Vec::new();
    let mut total = 0u64;
    for (seen, entry) in container.walk().enumerate() {
        if seen >= MAX_ENTRIES {
            return Err(ReadError::Invalid("too many entries".into()));
        }
        check_path_length(entry.path())?;
        if entry.is_stream() {
            total = total
                .checked_add(entry.len())
                .ok_or_else(|| ReadError::Invalid("compound stream size overflow".into()))?;
            if total > MAX_INPUT_BYTES as u64 {
                return Err(ReadError::Invalid(
                    "compound streams exceed shared byte limit".into(),
                ));
            }
            streams.push(StreamInfo {
                path: container_path(entry.path()),
                len: entry.len(),
            });
        }
    }
    streams.sort();
    Ok(streams)
}

/// Writes a path inside the container with `/` between the parts on every operating system.
/// (`Path::to_string_lossy` would give `\` on Windows, so `/Board6/Data` would not be found.)
pub(crate) fn container_path(path: &std::path::Path) -> String {
    let mut out = String::new();
    for part in path.components() {
        if let std::path::Component::Normal(name) = part {
            out.push('/');
            out.push_str(&name.to_string_lossy());
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// The Altium `.PcbDoc` format.
#[derive(Clone, Copy, Debug, Default)]
pub struct Altium;

impl InputFormat for Altium {
    fn id(&self) -> &'static str {
        "altium_pcbdoc"
    }

    fn name(&self) -> &'static str {
        "Altium PCB document (.PcbDoc)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["pcbdoc"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let named = extension.is_some_and(|e| e.eq_ignore_ascii_case("pcbdoc"));
        let ole = head.starts_with(&OLE_MAGIC);
        match (ole, named) {
            // Other programs use OLE too (old Office files), so the name decides in the end.
            (true, true) => Detection::Yes,
            (true, false) => Detection::No,
            (false, true) => Detection::MaybeByName,
            (false, false) => Detection::No,
        }
    }

    fn model_checksum(&self, file: &[u8]) -> Option<u32> {
        Some(models::checksum(file))
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        self.read_mapped(bytes, &board_model::LayerMap::default())
    }

    fn lists_layers(&self) -> bool {
        true
    }

    fn layers(&self, bytes: &[u8]) -> Result<Vec<board_model::LayerListing>, ReadError> {
        list_streams(bytes)?;
        let (bytes, _) = container::normalized(bytes);
        let mut container = container::Opened::new(bytes.as_ref())?;
        let board6 = read_stream(&mut container, "/Board6/Data")?
            .ok_or_else(|| ReadError::Invalid("no /Board6/Data stream".into()))?;
        let record = board::board_record(&board6).map_err(ReadError::Invalid)?;
        let layers = copper::CopperLayers::new(&record);
        let texts6 = read_stream(&mut container, "/Texts6/Data")?;
        let components = match (&texts6, read_stream(&mut container, "/Components6/Data")?) {
            (Some(texts6), Some(data)) => {
                let wide = read_stream(&mut container, "/WideStrings6/Data")?;
                components::read(&data, Some(texts6), wide.as_deref(), &mut Vec::new())
                    .map_err(ReadError::Invalid)?
            }
            _ => components::Components::default(),
        };
        let tally = count_objects(
            &Counted {
                tracks: read_stream(&mut container, "/Tracks6/Data")?.as_deref(),
                arcs: read_stream(&mut container, "/Arcs6/Data")?.as_deref(),
                fills: read_stream(&mut container, "/Fills6/Data")?.as_deref(),
                regions: read_stream(&mut container, "/Regions6/Data")?.as_deref(),
                polygons: read_stream(&mut container, "/Polygons6/Data")?.as_deref(),
                vias: read_stream(&mut container, "/Vias6/Data")?.as_deref(),
                pads: read_stream(&mut container, "/Pads6/Data")?.as_deref(),
                texts: texts6.as_deref(),
                bodies: read_stream(&mut container, "/ComponentBodies6/Data")?.as_deref(),
            },
            &components,
            &copper::CopperLayers::new(&record),
        )?;
        Ok(layers.listing(&record, &tally))
    }

    fn read_mapped(
        &self,
        bytes: &[u8],
        mapping: &board_model::LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        self.read_board(bytes, mapping, None)
    }
}

/// The rows for the names of `mapping` that the file has for a layer it neither uses nor switches
/// on, which the listing leaves out. A read takes such a name, so a design read does too.
fn unlisted_layers(
    bytes: &[u8],
    listed: &[board_model::LayerListing],
    mapping: &board_model::LayerMap,
) -> Result<Vec<board_model::LayerListing>, ReadError> {
    list_streams(bytes)?;
    let (bytes, _) = container::normalized(bytes);
    let mut container = container::Opened::new(bytes.as_ref())?;
    let board6 = read_stream(&mut container, "/Board6/Data")?
        .ok_or_else(|| ReadError::Invalid("no /Board6/Data stream".into()))?;
    let record = board::board_record(&board6).map_err(ReadError::Invalid)?;
    let layers = copper::CopperLayers::new(&record);
    let names: std::collections::BTreeSet<&String> = mapping.0.iter().map(|(n, _)| n).collect();
    Ok(names
        .into_iter()
        .filter(|name| !listed.iter().any(|row| row.name == **name))
        .filter(|name| layers.has_layer_named(name))
        .map(|name| board_model::LayerListing {
            name: name.clone(),
            drawn_as: board_model::DrawnAs::LeftOut,
            side: None,
            kind: None,
            pair: None,
            user_name: None,
            purpose: None,
            role_source: None,
            counts: Default::default(),
        })
        .collect())
}

impl Altium {
    /// Reads a board as [`InputFormat::read`] does, and also the drawings and texts on its
    /// mechanical and drill layers: courtyards, assembly drawings, and whatever else the designer
    /// drew there. Each is on its own layer of kind [`board_model::LayerKind::Other`]. What is
    /// drawn on Top Paste and Bottom Paste, openings of the solder paste stencil, is on a layer of
    /// kind [`board_model::LayerKind::Paste`]. A design file keeps them; the solid of a board does
    /// not show them.
    pub fn read_with_mechanical(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        let none = board_model::LayerMap::default();
        self.read_board(bytes, &none, Some(&none))
    }

    /// [`Altium::read_with_mechanical`] with explicit roles for the names that
    /// [`InputFormat::layers`] returns. All that is not on a mapped layer is as without the mapping
    /// ([`board_model::map_design`]): the other drawings, the keepout areas, and the polygon pours
    /// with their settings.
    pub fn read_for_design(
        &self,
        bytes: &[u8],
        mapping: &board_model::LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        if mapping.0.is_empty() {
            return self.read_with_mechanical(bytes);
        }
        let mut listed = self.layers(bytes)?;
        listed.extend(unlisted_layers(bytes, &listed, mapping)?);
        let named = mapping.checked(&listed)?;
        let none = board_model::LayerMap::default();
        let mut out = self.read_board(bytes, &none, Some(&named))?;
        let how = board_model::DesignMapping {
            // As without a design: a pad that changes its face takes its paste there.
            paste_moves: true,
            ..Default::default()
        };
        board_model::map_design(&mut out, &listed, mapping, how)?;
        Ok(out)
    }

    /// Reads a board with the roles of `mapping`. A design also gives `later`: the mapping that its
    /// finished board gets, whose layers are drawn here on their own layer first.
    fn read_board(
        &self,
        bytes: &[u8],
        mapping: &board_model::LayerMap,
        later: Option<&board_model::LayerMap>,
    ) -> Result<ReadOutcome, ReadError> {
        list_streams(bytes)?;
        let (bytes, repaired) = container::normalized(bytes);
        let mut container = container::Opened::new(bytes.as_ref())?;
        let board6 = read_stream(&mut container, "/Board6/Data")?
            .ok_or_else(|| ReadError::Invalid("no /Board6/Data stream".into()))?;
        let regions6 = read_stream(&mut container, "/Regions6/Data")?;
        let tracks6 = read_stream(&mut container, "/Tracks6/Data")?;
        let pads6 = read_stream(&mut container, "/Pads6/Data")?;
        let components6 = read_stream(&mut container, "/Components6/Data")?;
        let texts6 = read_stream(&mut container, "/Texts6/Data")?;
        let wide_strings6 = read_stream(&mut container, "/WideStrings6/Data")?;
        let arcs6 = read_stream(&mut container, "/Arcs6/Data")?;
        let vias6 = read_stream(&mut container, "/Vias6/Data")?;
        let fills6 = read_stream(&mut container, "/Fills6/Data")?;
        let bodies6 = read_stream(&mut container, "/ComponentBodies6/Data")?;
        let models6 = read_stream(&mut container, "/Models/Data")?;
        let linked6 = read_stream(&mut container, "/ModelsNoEmbed/Data")?;
        let board_regions = read_stream(&mut container, "/BoardRegions/Data")?;

        let mut notes = Vec::new();
        if repaired > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "the file's allocation table marked {repaired} sector(s) past its end as in \
                     use; they were treated as free (the file was written by a program other \
                     than Altium?)"
                ),
            });
        }
        // The shape-based streams repeat these two, with arcs where an outline has them (see
        // `shape_based.rs`). A region's arcs and a component body's are read from there.
        let mut region_arcs = Vec::new();
        let mut body_arcs = Vec::new();
        for (copy, plain, data, kind) in [
            (
                "/ShapeBasedComponentBodies6/Data",
                "/ComponentBodies6/Data",
                &bodies6,
                0x0c,
            ),
            (
                "/ShapeBasedRegions6/Data",
                "/Regions6/Data",
                &regions6,
                0x0b,
            ),
        ] {
            let Some(shape) = read_stream(&mut container, copy)?.filter(|s| !s.is_empty()) else {
                continue;
            };
            match shape_based::compare(&shape, data.as_deref().unwrap_or_default(), kind) {
                None => notes.push(Note {
                    severity: Severity::Warning,
                    message: format!("{copy} does not repeat {plain}; only {plain} was read"),
                }),
                Some(records) if kind == 0x0b => region_arcs = records,
                Some(records) => body_arcs = records,
            }
        }
        let record = board::board_record(&board6).map_err(ReadError::Invalid)?;
        board::note_stack_gap(&record, &mut notes);
        let appearance = appearance::read(&record, &mut notes);
        let board_regions = board_regions
            .map(|data| flex::read(&data, &mut notes))
            .unwrap_or_default();
        let stacks = flex::sub_stacks(&record);
        let stack = flex::chosen(&stacks, &board_regions);
        let stack_id = stack.map(|s| s.id.as_str());
        let shape = board::read(
            &record,
            stack_id,
            regions6.as_deref(),
            &region_arcs,
            &mut notes,
        )
        .map_err(ReadError::Invalid)?;
        flex::note(&record, &stacks, &board_regions, stack, &mut notes);
        let mut components = match &components6 {
            Some(data) => components::read(
                data,
                texts6.as_deref(),
                wide_strings6.as_deref(),
                &mut notes,
            )
            .map_err(ReadError::Invalid)?,
            None => components::Components::default(),
        };
        let mut embedded = Vec::new();
        if let Some(data) = &bodies6 {
            let stored = models::attach(
                data,
                &body_arcs,
                models6.as_deref(),
                linked6.as_deref(),
                &mut components,
                &mut notes,
            )
            .map_err(ReadError::Invalid)?;
            embedded = models::unpack(
                &mut components.placements,
                &mut components.free_models,
                &stored,
                |path| read_stream(&mut container, path).map_err(|e| e.to_string()),
                &mut notes,
            );
        }
        let mut layers = copper::CopperLayers::in_stack(&record, stack_id);
        if let Some(data) = read_stream(&mut container, "/Nets6/Data")? {
            layers.nets = components::text_records(&data, "/Nets6/Data")
                .map_err(ReadError::Invalid)?
                .iter()
                .map(|r| r.get("NAME").unwrap_or_default().trim().to_string())
                .collect();
        }
        let polygons6 = read_stream(&mut container, "/Polygons6/Data")?;
        if let Some(data) = &polygons6 {
            let polygons =
                components::text_records(data, "/Polygons6/Data").map_err(ReadError::Invalid)?;
            layers.set_polygons(&polygons);
        }
        layers.note_unnumbered(&mut notes);
        let mid_layers = layers.mid_layers();
        layers.apply_mapping(mapping, &mut notes)?;
        if let Some(later) = later {
            layers.draw_mechanical();
            layers.draw_named(later);
        }
        let mut copper = Vec::new();
        let mut graphics = Vec::new();
        let mut drills = Vec::new();
        let mut mask_openings = Vec::new();
        if let Some(data) = &tracks6 {
            copper.extend(
                copper::tracks(
                    data,
                    &mut layers,
                    &components,
                    &mut graphics,
                    &mut mask_openings,
                    &mut notes,
                )
                .map_err(ReadError::Invalid)?,
            );
        }
        if let Some(data) = &arcs6 {
            copper.extend(
                copper::arcs(
                    data,
                    &mut layers,
                    &components,
                    &mut graphics,
                    &mut mask_openings,
                    &mut notes,
                )
                .map_err(ReadError::Invalid)?,
            );
        }
        let mut pad_regions = std::collections::BTreeSet::new();
        let mut pad_paste = std::collections::BTreeMap::new();
        if let Some(data) = &pads6 {
            let pads = copper::pads(
                data,
                &layers,
                &components,
                &shape.other_regions,
                &mut pad_regions,
                &mut drills,
                &mut notes,
            )
            .map_err(ReadError::Invalid)?;
            let first = copper.len();
            pad_paste.extend(pads.paste.into_iter().map(|(i, p)| (first + i, p)));
            copper.extend(pads.items);
            mask_openings.extend(pads.openings);
            copper::draw_pads(pads.drawings, &mut layers, &mut graphics, &mut notes);
        }
        if let Some(data) = &vias6 {
            copper.extend(
                copper::vias(data, &layers, &mut drills, &mut notes).map_err(ReadError::Invalid)?,
            );
        }
        if let Some(data) = &fills6 {
            copper.extend(
                copper::fills(
                    data,
                    &mut layers,
                    &components,
                    &mut graphics,
                    &mut mask_openings,
                    &mut notes,
                )
                .map_err(ReadError::Invalid)?,
            );
        }
        copper::note_unread_regions(&shape.unread_regions, &layers, &mut notes);
        let unread_cutouts = cutouts::read(
            &shape.other_regions,
            &shape.unread_regions,
            &mut layers,
            &mut notes,
        );
        // Each saved piece of a pour: its polygon record and its place in `copper`.
        let mut poured_pieces = Vec::new();
        let first_region = copper.len();
        copper.extend(copper::regions(
            &shape.other_regions,
            &pad_regions,
            &mut layers,
            &mut graphics,
            &mut mask_openings,
            &mut poured_pieces,
            &mut notes,
        ));
        for (_, item) in &mut poured_pieces {
            *item += first_region;
        }
        let rules6 = read_stream(&mut container, "/Rules6/Data")?;
        let solder_mask_expansion =
            mask::expansion(rules6.as_deref(), &mut notes).map_err(ReadError::Invalid)?;
        // Paste is what the file says of a pad on its own layer, before any mapping.
        let file_layers = if mapping.0.is_empty() {
            &layers.layers
        } else {
            &layers.original_layers
        };
        let rules = rules6.as_deref();
        let mut pad_paste = mask::pad_paste(pad_paste, rules, &copper, file_layers, &mut notes)
            .map_err(ReadError::Invalid)?;
        let design_rules =
            rules::read(rules6.as_deref(), &mid_layers).map_err(ReadError::Invalid)?;
        let classes6 = read_stream(&mut container, "/Classes6/Data")?;
        let designators: Vec<&str> = (components.placements.iter())
            .map(|part| part.designator.as_str())
            .collect();
        let (net_classes, part_classes) =
            classes::read(classes6.as_deref(), &layers.nets, &designators, &mut notes);
        let mut kept = std::collections::BTreeSet::new();
        for found in [
            (net_classes.len(), "net class", "net classes"),
            (part_classes.len(), "component class", "component classes"),
        ] {
            classes::only_converted(found, &mut notes, &mut kept);
        }
        // A layer mapping reorders and splits the copper, so no pour can point at it then.
        let pours = pours::read(
            &pours::Streams {
                polygons: polygons6.as_deref(),
                tracks: tracks6.as_deref(),
                arcs: arcs6.as_deref(),
                fills: fills6.as_deref(),
                regions: regions6.as_deref(),
                unread_cutouts: &unread_cutouts,
            },
            &copper,
            &poured_pieces,
            &layers,
            &design_rules,
            &net_classes,
            !mapping.0.is_empty(),
        )
        .map_err(ReadError::Invalid)?;
        let mut polygon_pours = 0usize;
        if let Some(data) = polygons6.as_deref().filter(|d| !d.is_empty()) {
            let mut rule_notes = Vec::new();
            let rules =
                planes::rules(rules6.as_deref(), &mut rule_notes).map_err(ReadError::Invalid)?;
            let lines = copper::plane_lines(tracks6.as_deref(), arcs6.as_deref(), &layers)
                .map_err(ReadError::Invalid)?;
            let planes = planes::read(
                data,
                &layers,
                &lines,
                &drills,
                &shape.outline.cutouts,
                &rules,
                &mut notes,
            )
            .map_err(ReadError::Invalid)?;
            if !planes.copper.is_empty() {
                notes.extend(rule_notes);
            }
            copper.extend(planes.copper);
            polygon_pours = planes.others;
        }
        planes::note_bare(&layers, &copper, &mut notes);
        // Past the limit the copies are empty, so nothing made from them may be handed over.
        layers.net_copies.check().map_err(ReadError::Invalid)?;
        components.copies.check().map_err(ReadError::Invalid)?;
        if polygon_pours > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: "polygon pour settings (/Polygons6/Data) are not read; the copper each \
                          pour holds is read as regions"
                    .into(),
            });
        }
        let wide = match &wide_strings6 {
            Some(data) => components::wide_strings(data).map_err(ReadError::Invalid)?,
            None => Default::default(),
        };
        // The strings that a text record shows; a dimension's is none of them.
        let mut used_strings = Default::default();
        let mut texts = match &texts6 {
            Some(data) => {
                let read = texts::read(data, &wide, &components, &mut layers, &mut notes)
                    .map_err(ReadError::Invalid)?;
                for (index, comment) in read.comments {
                    if let Some(p) = components.placements.get_mut(index) {
                        p.comment = comment;
                    }
                }
                used_strings = read.used_strings;
                read.texts
            }
            None => Vec::new(),
        };
        if let Some(data) = read_stream(&mut container, "/Dimensions6/Data")? {
            texts.extend(dimensions::read(
                &data,
                &wide,
                &used_strings,
                &mut layers,
                &mut notes,
            ));
        }
        if !mapping.0.is_empty() {
            let after = board_model::map_pad_roles_tracked_with_unplaced(
                &mut copper,
                &mut graphics,
                &layers.original_layers,
                &layers.layers,
                &layers.unplaced,
                &mut notes,
            )?;
            let lost = follow_paste(&mut pad_paste, &after, &copper, &layers.layers);
            if lost > 0 {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "{lost} pad(s) that the layer mapping changes: their solder paste was \
                         omitted"
                    ),
                });
            }
        }
        let fonts_header = read_stream(&mut container, "/EmbeddedFonts6/Header")?;
        let fonts6 = read_stream(&mut container, "/EmbeddedFonts6/Data")?;
        let fonts = fonts::read(
            fonts_header.as_deref(),
            fonts6.as_deref(),
            &texts,
            &mut notes,
        );
        // Every layer the file names joins `Board::layers`, with its counts and purpose; the
        // counts are the `layers` command's (none when a stream the board was read from cannot
        // be counted, which the walks above would have refused already).
        let tally = count_objects(
            &Counted {
                tracks: tracks6.as_deref(),
                arcs: arcs6.as_deref(),
                fills: fills6.as_deref(),
                regions: regions6.as_deref(),
                polygons: polygons6.as_deref(),
                vias: vias6.as_deref(),
                pads: pads6.as_deref(),
                texts: texts6.as_deref(),
                bodies: bodies6.as_deref(),
            },
            &components,
            &copper::CopperLayers::new(&record),
        )
        .ok();
        layers.complete(&record, tally.as_ref());
        let strata = strata::read(&record, stack_id, &layers, &mut notes);
        let pairs_header = read_stream(&mut container, "/DifferentialPairs6/Header")?;
        let pairs6 = read_stream(&mut container, "/DifferentialPairs6/Data")?;
        let differential_pairs = pairs::read(
            pairs_header.as_deref(),
            pairs6.as_deref(),
            &layers.nets,
            &mut notes,
        );
        classes::only_converted(
            (
                differential_pairs.len(),
                "differential pair",
                "differential pairs",
            ),
            &mut notes,
            &mut kept,
        );
        // Copper mapped from another layer (artwork) has no net of its own.
        let nets_stated = mapping.0.is_empty() && layers.nets_stated();
        Ok(ReadOutcome {
            board: Board {
                outline: shape.outline,
                thickness: shape.thickness,
                layers: layers.layers,
                copper,
                graphics,
                mask_openings,
                texts,
                keepouts: layers.keepouts,
                unplaced_copper: layers.unplaced,
                components: components.placements,
                free_models: components.free_models,
                appearance,
                solder_mask_expansion,
                design_rules,
                net_classes,
                differential_pairs,
                part_classes,
                nets_stated,
                strata,
                pad_paste,
                pours: pours.pours,
                pour_notes: pours.notes,
                zone_settings: board_model::ZoneSettings {
                    notes: pours.own_notes,
                    ..Default::default()
                },
                shown_names: Default::default(),
                fabrication: Default::default(),
                outline_width: None,
                outline_segment_widths: Vec::new(),
                marks: board_model::Marks {
                    read_notes: kept,
                    ..Default::default()
                },
                ..Board::default()
            },
            notes,
            models: embedded,
            fonts,
        })
    }
}

/// Moves the paste of the pads, kept by copper index, to where a layer mapping put them. A pad
/// that is now on an outer face takes its paste there, and one on an inner layer of the stack has
/// none. Returns how many pads lost paste that may belong somewhere: those that are no longer a
/// pad, and those on a copper layer with no known place.
fn follow_paste(
    paste: &mut std::collections::BTreeMap<usize, PadPaste>,
    after: &board_model::MappedItems,
    copper: &[CopperItem],
    layers: &[Layer],
) -> usize {
    let mut old = std::mem::take(paste);
    for (from, to) in &after.kept {
        if let Some(value) = old.remove(from) {
            paste.insert(*to, value);
        }
    }
    for (from, to) in &after.moved {
        let Some(CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. }) =
            copper.get(*to)
        else {
            continue;
        };
        match layers.get(*layer) {
            Some(Layer { side: Some(_), .. }) => {
                if let Some(value) = old.remove(from) {
                    paste.insert(*to, value);
                }
            }
            Some(Layer {
                position: Some(_), ..
            }) => {
                old.remove(from);
            }
            _ => {}
        }
    }
    old.len()
}

/// The streams whose objects are counted per layer, for `layers` and for each layer in
/// [`Board::layers`].
struct Counted<'a> {
    tracks: Option<&'a [u8]>,
    arcs: Option<&'a [u8]>,
    fills: Option<&'a [u8]>,
    regions: Option<&'a [u8]>,
    polygons: Option<&'a [u8]>,
    vias: Option<&'a [u8]>,
    pads: Option<&'a [u8]>,
    texts: Option<&'a [u8]>,
    bodies: Option<&'a [u8]>,
}

/// Counts objects by layer byte, reusing resolved via spans and region framing.
/// Notes of these walks are not kept: `read` reports what it reads itself.
fn count_objects(
    streams: &Counted<'_>,
    components: &components::Components,
    layers: &copper::CopperLayers,
) -> Result<copper::layer_list::Tally, ReadError> {
    let invalid = ReadError::Invalid;
    let mut notes = Vec::new();
    let mut tally = copper::layer_list::Tally::default();
    for (data, stream, kind, what) in [
        (
            streams.tracks,
            "/Tracks6/Data",
            0x04,
            (|c| &mut c.lines) as fn(&mut board_model::LayerCounts) -> &mut usize,
        ),
        (streams.arcs, "/Arcs6/Data", 0x01, |c| &mut c.arcs),
        (streams.fills, "/Fills6/Data", 0x06, |c| &mut c.areas),
    ] {
        if let Some(data) = data {
            for body in copper::records(data, kind, stream, &mut notes).map_err(invalid)? {
                if let Some(&layer) = body.first() {
                    tally.add(layer, what);
                }
            }
        }
    }
    if let Some(data) = streams.bodies {
        for body in models::records(data, &mut notes).map_err(invalid)? {
            let layer = body.first().copied().ok_or_else(|| {
                ReadError::Invalid("/ComponentBodies6/Data: empty body record".into())
            })?;
            tally.add(layer, |c| &mut c.bodies);
        }
    }
    if let Some(data) = streams.regions {
        let found = board::regions(data, &[], &mut notes).map_err(invalid)?;
        // A region with a PADINDEX is a custom pad's copper, counted with its pad.
        for region in found.others.iter().filter(|r| r.pad_index.is_none()) {
            tally.add(region.layer, |c| &mut c.areas);
        }
    }
    if let Some(data) = streams.polygons {
        // A split plane's region (`planes.rs`): LAYER=PLANEn is layer byte 38 + n.
        for record in components::text_records(data, "/Polygons6/Data").map_err(invalid)? {
            let split = record.get("POLYGONTYPE").map(str::trim) == Some("Split Plane");
            let layer = record.get("LAYER").and_then(layer_number::of_plane);
            if let (true, Some(layer)) = (split, layer) {
                tally.add(layer, |c| &mut c.areas);
            }
        }
    }
    if let Some(data) = streams.vias {
        tally.count_vias(data, layers).map_err(invalid)?;
    }
    if let Some(data) = streams.pads {
        for layer in copper::layer_list::pad_layers(data).map_err(invalid)? {
            tally.add(layer, |c| &mut c.pads);
        }
    }
    if let Some(data) = streams.texts {
        for layer in texts::shown_layers(data, components).map_err(invalid)? {
            tally.add(layer, |c| &mut c.texts);
        }
    }
    Ok(tally)
}

/// Reads one stream, or `None` when the file has no such stream.
fn read_stream(
    container: &mut container::Opened<'_>,
    path: &str,
) -> Result<Option<Vec<u8>>, ReadError> {
    container.read(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    /// A tiny container with the same folder shape as a board: two folders, three streams.
    fn synthetic() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut cf = cfb::CompoundFile::create(Cursor::new(Vec::new()))?;
        cf.create_storage("/Board6")?;
        cf.create_storage("/Tracks6")?;
        cf.create_stream("/FileHeader")?.write_all(b"header")?;
        cf.create_stream("/Board6/Data")?
            .write_all(b"board bytes")?;
        cf.create_stream("/Tracks6/Data")?.write_all(&[0u8; 100])?;
        cf.flush()?;
        Ok(cf.into_inner().into_inner())
    }

    #[test]
    fn lists_the_streams_of_a_synthetic_container() -> Result<(), Box<dyn std::error::Error>> {
        let bytes = synthetic()?;
        let streams = list_streams(&bytes)?;
        let seen: Vec<(&str, u64)> = streams.iter().map(|s| (s.path.as_str(), s.len)).collect();
        assert_eq!(
            seen,
            vec![
                ("/Board6/Data", 11),
                ("/FileHeader", 6),
                ("/Tracks6/Data", 100)
            ]
        );
        Ok(())
    }

    #[test]
    fn detects_by_contents_and_name() -> Result<(), Box<dyn std::error::Error>> {
        let bytes = synthetic()?;
        assert_eq!(Altium.detect(&bytes, Some("PcbDoc")), Detection::Yes);
        assert_eq!(Altium.detect(&bytes, Some("doc")), Detection::No);
        assert_eq!(
            Altium.detect(b"text", Some("PcbDoc")),
            Detection::MaybeByName
        );
        Ok(())
    }

    #[test]
    fn declared_streams_share_one_budget() -> Result<(), Box<dyn std::error::Error>> {
        let mut bytes = synthetic()?;
        let name: Vec<u8> = "Data".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let offsets: Vec<_> = bytes
            .windows(name.len())
            .enumerate()
            .filter_map(|(i, b)| (b == name).then_some(i))
            .collect();
        assert_eq!(offsets.len(), 2);
        for at in offsets {
            bytes
                .get_mut(at + 120..at + 128)
                .ok_or("short directory entry")?
                .copy_from_slice(&(150u64 << 20).to_le_bytes());
        }
        assert!(list_streams(&bytes).is_err());
        Ok(())
    }

    #[test]
    fn oversized_declared_stream_is_refused() -> Result<(), Box<dyn std::error::Error>> {
        let mut bytes = synthetic()?;
        let name: Vec<u8> = "Data".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let at = bytes
            .windows(name.len())
            .position(|b| b == name)
            .ok_or("missing directory entry")?;
        let size = bytes
            .get_mut(at + 120..at + 128)
            .ok_or("short directory entry")?;
        size.copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(list_streams(&bytes).is_err());
        Ok(())
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(list_streams(b"not an ole file at all").is_err());
        assert!(list_streams(&[]).is_err());
        assert!(Altium.read(&OLE_MAGIC).is_err());
    }

    /// Paths built with the platform's own separator (`\` on Windows) still come out with `/`.
    #[test]
    fn container_paths_use_slashes_on_every_platform() {
        let stream = std::path::PathBuf::from("/").join("Board6").join("Data");
        assert_eq!(container_path(&stream), "/Board6/Data");
        let top = std::path::PathBuf::from("/").join("FileHeader");
        assert_eq!(container_path(&top), "/FileHeader");
        assert_eq!(container_path(std::path::Path::new("/")), "/");
    }

    /// Folders nested without end are refused by the length of their path, by the reader and by
    /// the privacy check, although none of them holds a stream.
    #[test]
    fn folders_nested_too_deep_are_refused() -> Result<(), Box<dyn std::error::Error>> {
        let nested = |depth: usize| -> std::io::Result<Vec<u8>> {
            let mut cf = cfb::CompoundFile::create(Cursor::new(Vec::new()))?;
            let mut path = String::new();
            for _ in 0..depth {
                path.push('/');
                path.push_str(&"n".repeat(31));
                cf.create_storage(&path)?;
            }
            cf.flush()?;
            Ok(cf.into_inner().into_inner())
        };
        // 32 folders of 32 bytes each make exactly the longest path.
        let longest = nested(32)?;
        assert!(list_streams(&longest)?.is_empty());
        assert!(privacy::check(&longest, &Default::default()).is_ok());
        let over = nested(33)?;
        assert!(list_streams(&over).is_err());
        assert!(privacy::check(&over, &Default::default()).is_err());
        Ok(())
    }
}
