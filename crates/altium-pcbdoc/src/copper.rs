//! Roadmap step 3: tracks, track arcs, pads, vias, fills and copper regions on copper layers.
//!
//! Worked out from our own CC0 test boards (`one-track`, `outline-with-hole`, `one-resistor`,
//! `one-via`, `one-plated-pad`, `one-rotated-pad`, `one-oval-pad`, `one-bottom-track`, `one-arc`,
//! `one-fill`, `one-region`, `one-pour`)
//! by comparing each with `empty-outline`, and from the numbers in their README.txt (see
//! LEGAL.md). Coordinates and sizes are little-endian `i32` in 1/10000 mil, absolute (the boards'
//! origin is at 0, 0).
//!
//! The file stores whole units, so a typed length can come out a fraction of a micrometer off
//! (50 mm is 19685039.37 units, stored as 19685039, read as 49.99999906 mm). That is the file, not
//! a rounding bug; tests allow 0.001 mm.
//!
//! - A layer is one byte `n`; `/Board6/Data` names it in a `LAYERnNAME` key (`LAYER1NAME=Top
//!   Layer`, `LAYER32NAME=Bottom Layer`, `LAYER74NAME=Multi-Layer` on our boards). A stack layer
//!   with a `COPTHICK` is copper.
//! - `/Tracks6/Data`: records of type `0x04`, a `u32` length, then a body whose byte 0 is the
//!   layer, bytes 3..5 the net index (`ff ff` for none), and from byte 13 the start x, start y,
//!   end x, end y and width. `one-bottom-track` differs from `one-track` in the layer byte (32
//!   instead of 1) and in bytes 41..43, which are not read.
//! - `/Arcs6/Data` (`one-arc`): records of type `0x01`, a `u32` length, then a body whose byte 0
//!   is the layer, bytes 3..5 the net index, from byte 13 the center x and y, at byte 21 the
//!   radius, at bytes 25..33 and 33..41 two `f64` in degrees, and at byte 41 the width. Our arc
//!   runs from 0 to 90 degrees: bytes 33..41 hold 90.0 (the end angle) and bytes 25..33 hold 0.0.
//!   `one-overlay-arc` (30 to 300 degrees) confirms that bytes 25..33 are the start angle.
//! - Lines and arcs on the overlay layers (`one-overlay-line`, `one-overlay-arc`,
//!   `one-bottom-overlay-line`) are the same track and arc records on layer 33 (Top Overlay) or
//!   34 (Bottom Overlay). They become [`Graphic`]s on a silkscreen layer. Bytes 7..9 are the index
//!   of the component a line belongs to (0 for R1's line on `one-resistor-silkscreen`, `ff ff` for
//!   none), as for pads; its designator becomes the owner.
//! - `/Vias6/Data` (`one-via`): records of type `0x03`, a `u32` length, then a body whose byte 0
//!   is the layer (74, Multi-Layer), bytes 3..5 the net index, from byte 13 the center x and y, at
//!   byte 21 the diameter and at byte 25 the hole diameter. Bytes 29 and 30 are the layers the
//!   via joins, as layer bytes (see below): 1 and 32 for Top Layer to Bottom Layer on `one-via`;
//!   on `vias-blind-buried` 1 and 2 (Top Layer to Layer 1), 3 and 32 (Layer 2 to Bottom Layer),
//!   2 and 3 (Layer 1 to Layer 2) and 1 and 3. A via that does not join the top and bottom copper
//!   layers keeps that span; one whose layer bytes name no copper layer is read as a through via,
//!   with a warning.
//!   Solder mask (`vias-tenting`, `vias-tented-rule`, compared with `vias-sizes`): byte 1 holds
//!   flags, 0x20 when the mask covers (tents) the via on the top side and 0x40 on the bottom (12 on
//!   an open via, 44 tented on top, 76 on the bottom, 108 on both). Altium sets them both for a
//!   via tented by hand and for one tented by the board-wide rule (`ISTENTINGTOP=TRUE`), so they
//!   are read as they stand. Byte 66 is 1 when the mask expansion comes from the rule and 2 when
//!   it is given on the via (Manual); bytes 54..58 then hold it, as a length (0.200 on the `M0.2`
//!   via, and the same again at bytes 242..246, as top and bottom were linked). With the rule,
//!   bytes 54..58 hold the rule's value, or minus the via's diameter when the rule tents it, and
//!   are not read.
//! - `/Pads6/Data`: records of type `0x02` followed by six blocks, each a `u32` length and its
//!   bytes. Block 4 holds the geometry: byte 0 the layer, bytes 3..5 the net index, from byte 13
//!   the center x and y, then three (x, y) size pairs (top, middle, bottom), from byte 45 the hole
//!   diameter (0 for a pad without a hole), and at bytes 49..52 the shapes of the three size pairs
//!   (1 round, 2 rectangle). Bytes 52..60 are the rotation as an `f64` in degrees: 30.0 on
//!   `one-rotated-pad`, 0.0 on every other pad. Its sizes are stored before rotation (x 2.000,
//!   y 1.000, as typed). Round with unequal sizes is the oval of `one-oval-pad` (2.000 x 1.000).
//!   Byte 60 is 1 on the plated hole of `one-plated-pad` and 0 on the unplated hole of
//!   `outline-with-hole` and on every SMD pad.
//!   A pad of Altium's Top-Middle-Bottom stack (`pad-stack-tmb`: top round 2.000, middle round
//!   1.400, bottom rectangle 2.400 x 1.600) keeps its top as its shape and gets its bottom size
//!   and shape as the pad's bottom; a bottom the reader cannot shape (a rounded rectangle's, or
//!   another shape under an octagon) is noted. The middle is the copper on the inner layers. TMB
//!   on `all-features` (top round 1.400, middle round 1.000, bottom rectangle 2.000 x 1.200) has
//!   two of them, and its middle outline goes in the pad's `inner`, once for each inner copper
//!   layer, turned with the pad. `pad-stack-tmb` has no inner layer, so its middle has nowhere to
//!   show and nothing is lost. A middle is read with the shape codes the top and bottom prove
//!   (1 round or oval, 2 rectangle, 3 octagon) and only from a pad with an empty block 5, as both
//!   of ours have. Any other middle that has an inner layer to show on is counted in a note, and
//!   its inner layers keep the top size and shape.
//!   Bytes 7..9 are the index of the component the pad belongs to (see `components.rs`);
//!   its designator becomes the pad's owner.
//! - A pad's own solder and paste mask (`pad-mask-overrides`, each pad compared with its
//!   reference pad P1, which keeps the rule). The block lines up with the via body 36 bytes on
//!   (pad bytes 68..86 are via bytes 32..50). Byte 1 holds the via's tenting bits: 0x20 on P4,
//!   tented on top, 0x40 on P6, tented on the bottom. Byte 102 is the solder mask mode, 1 by the
//!   rule and 2 Manual (P2 to P6 and P8), like the via's byte 66; byte 101 the paste mode (2 on
//!   P7 only). Bytes 90..94 are the top mask expansion (0 on P2, 0.200 on P3 and P5), bytes
//!   121..125 the bottom one (0.050 on P5, whose top and bottom are unlinked) and bytes 86..90
//!   the paste expansion (0.050 on P7). With the rule they hold the rule's value (0.1 here, the
//!   `mask-expansion-*` values on those boards; 0 for paste on every pad), and a tented pad keeps
//!   its expansion. Byte 120 is 1 only on P5, so it is read as "bottom unlinked"; byte 1 has its
//!   0x01 bit set there too. On a linked pad bytes 121..125 are not kept in step (0.1 on P3,
//!   Manual 0.2), so the bottom takes the top's value. Byte 125 is 1 on P8, whose expansion is
//!   measured from the hole's edge. Bytes 97..100 are 1 on every pad but P1 and P8 here and on
//!   every pad of the older boards; not read. The tenting and the expansion go on the pad. An
//!   expansion measured from the hole's edge is turned into one from the pad's edge: the opening
//!   reaches `hole / 2 + e` from the center and the pad `size / 2`, so it is
//!   `(hole + 2 e - size) / 2`, with the shorter side as the size of a pad that is not round (P8:
//!   (1.000 + 0.200 - 2.000) / 2 = -0.400), and a note counts the pads whose opening ends up
//!   smaller than the pad. On `paste`, pad C has its paste turned off (Enabled unticked): mode
//!   byte 101 is 2 and bytes 86..90 hold -99999 mil, so a paste expansion below -1000 mm is
//!   read as no paste, not as an expansion; B has its own 0.100. The paste expansion has no
//!   place in the board model and is only
//!   counted in a note.
//! - Pad holes that are not round (`pad-hole-shapes`): the hole size at byte 45 of block 4 is a
//!   slot's width (0.800) or a square's side (1.000), and block 5 has its 651 bytes, with the
//!   hole type at byte 262 (1 square, 2 slot; a round hole has an empty block 5), the slot's
//!   length at bytes 263..267 (2.200) and the hole's turn at bytes 267..275 as an `f64` in degrees
//!   (45.0 on the turned slot, 0.0 on the others). Byte 60 is the plating as on a round hole. Such
//!   a pad is read with its square or slot hole, the turn as the hole's own, added to the pad's turn
//!   as on every pad: a plain pad keeps it in its `rotation_deg`, and a polygon pad (an octagon, a
//!   chamfered or custom pad) carries it in the hole, as the board model asks (the pads there are
//!   not turned, and no board has such a hole on a turned or bottom-side pad yet). A slot stored
//!   shorter than it is wide is read as the same slot turned 90 degrees, with a note. A plane
//!   keeps clear of such a hole in the hole's own shape (see `planes.rs`).
//! - Chamfered and custom pads (`pad-shapes-custom`): pad 2 (a rectangle with its two upper
//!   corners cut) and pad 3 (an L, 3 x 3) have a size of only 0.025 x 0.025 (1 mil) in block 4;
//!   their copper is a region on their layer in `/Regions6/Data` whose text ends in
//!   `PADINDEX=2` and `PADINDEX=1`: the pad's record number in `/Pads6/Data` counted from 1 (the
//!   records run pad 3, 2, 1 here, and the L is `PADINDEX=1`, the chamfered outline 2). Such a
//!   pad is read as a polygon pad of its region's outline, so its finish and mask opening follow
//!   that outline, not the 1 mil square; the region is not read a second time. A rounded
//!   rectangle (pad 1) keeps its own shape code, as on `pad-shapes`.
//! - Pad shapes (`pad-shapes`, checked against the Gerber file Altium wrote for its top copper):
//!   shape code 3 is an octagon, a rectangle of the pad's size with each corner cut off at 45
//!   degrees by a quarter of the shorter side (0.25 on a 2.000 x 1.000 pad, 0.375 on 1.500 x
//!   1.500). A rounded rectangle keeps code 1 (round) in block 4 and has a block 5 of 651 bytes,
//!   which no other pad on our boards has: 29 `i32` x sizes and 29 `i32` y sizes (bytes 0..232),
//!   29 shape bytes (1), 32 corner percentages (bytes 564..596), and at the end the top layer's
//!   shape (byte 640: 9, rounded rectangle), x size, y size (bytes 641..649) and corner percentage
//!   (byte 649: 50, 25 or 30 as set). The corner radius is that percentage of half the shorter
//!   side: 0.25 for 50% of a 2.000 x 1.000 pad, 0.125 for 25%, 0.24 for 30% of 1.600 x 1.600.
//! - Keepouts (`keepouts`): a track, arc, fill and region on the Keep-Out layer (layer byte 56,
//!   `Keep-Out Layer`), and a track, fill and region on Top Layer with Altium's Keepout box
//!   ticked. Byte 2 of the record body is 2 on the three ticked ones and 0 on every other track,
//!   arc, fill, region and via of every test board; the ticked track also has 31 at byte 45, the
//!   fill 31 at byte 46 and the region `KEEPOUTRESTRICTIONS=31` (Altium's default restrictions).
//!   A keepout is a rule for placing and routing, not something that is made, so both kinds are
//!   left out, each kind with an Info note.
//! - Mechanical layer kinds (`mech-layer-kinds`, one-resistor with four Component Layer Pairs
//!   added in View Configuration): `/Board6/Data` has `LAYERnMECHKIND` for each typed mechanical
//!   layer, `3DBodyTop` and `3DBodyBottom` on 58 and 59 (Mechanical 2 and 3, as on one-resistor),
//!   `CourtyardTop`, `CourtyardBottom`, `AssemblyTop`, `AssemblyBottom`, `ComponentOutlineTop`,
//!   `ComponentOutlineBottom`, `DesignatorTop` and `DesignatorBottom` on 60 to 67 (Mechanical 4
//!   to 11; Mechanical k is layer byte 56 + k), and the pairs as `MECHPAIRnL1`/`MECHPAIRnL2` =
//!   `MECHANICAL4`/`MECHANICAL5` and so on. The reader keeps each layer's kind, side and pair
//!   (no board model place yet), and the notes for what lies on such a layer name its kind:
//!   "on Bottom Courtyard (courtyard, bottom)".
//! - Nets (`one-net`): `/Nets6/Data` is a run of records, each a `u32` length and text with
//!   `NAME=GND`; the n-th record (from 0) is net n. Bytes 3..5 of a track's body are its net
//!   index: 0 on `one-net`'s track, `ff ff` for no net.
//! - `/Fills6/Data` (`one-fill`): records of type `0x06` and a `u32` length; in the body, byte 0
//!   is the layer, bytes 3..5 the net index, from byte 13 two corners (x1, y1, x2, y2), then at
//!   byte 29 the rotation as an `f64` in degrees: 0 on `one-fill`, 30 on `one-rotated-fill`, whose
//!   bounding box (x 18.17 to 31.83) shows it is turned counter-clockwise about its center.
//! - Copper regions (`one-region`) and the copper Altium poured for a polygon (`one-pour`) are
//!   region records in `/Regions6/Data` (see `board.rs`) with `KIND=0` and the layer in body
//!   byte 0; poured copper also has `SUBPOLYINDEX=0` (a free region has -1). The pour's own
//!   definition in `/Polygons6/Data` is not needed for its copper.
//! - Internal planes (`four-layer-planes`): its two plane layers are layer bytes 39 and 40
//!   (`LAYER39NAME=Layer 1`, `LAYER40NAME=Layer 2`), in the V9 stack like signal layers, with a
//!   `COPTHICK` and also a `PULLBACKDISTANCE`. A plane is copper wherever nothing is drawn, so
//!   what lies on it is where copper is left out: Altium drew the pull-back from the board edge as
//!   four tracks on each plane layer, 1.016 wide (twice the 0.508 pull-back) along the edges,
//!   and the split line we drew is a track too. The copper itself is in `/Polygons6/Data` (see
//!   `planes.rs`), which already leaves the pull-back and the split out, so tracks on a plane
//!   layer are not drawn. Bytes 39 to 54 are taken to be the 16 planes Altium offers.

use board_model::{
    Contour, CopperItem, Graphic, Hole, Layer, LayerKind, LayerPurpose, Note, PadShape, Point,
    Segment, Severity, Side, StackPosition,
};

pub(crate) mod layer_list;

use crate::board::{OtherRegion, Properties};
use crate::components::Components;

/// Millimeters per internal unit (1/10000 mil).
const MM_PER_UNIT: f64 = 0.0254 / 10_000.0;
const TRACK_RECORD: u8 = 0x04;
const PAD_RECORD: u8 = 0x02;
const ARC_RECORD: u8 = 0x01;
const VIA_RECORD: u8 = 0x03;
const FILL_RECORD: u8 = 0x06;
/// A via's flags byte; [`VIA_TENTED_TOP`] and [`VIA_TENTED_BOTTOM`] are its tenting bits.
const VIA_FLAGS_AT: usize = 1;
const VIA_TENTED_TOP: u8 = 0x20;
const VIA_TENTED_BOTTOM: u8 = 0x40;
/// Where a via's own mask expansion starts, and the byte that says whether it is used.
const VIA_MASK_EXPANSION_AT: usize = 54;
const VIA_MASK_MODE_AT: usize = 66;
/// A pad's tenting bits are in the same byte as a via's; the rest of its mask settings are in
/// the geometry block (see the module notes).
const PAD_FLAGS_AT: usize = 1;
const PAD_PASTE_EXPANSION_AT: usize = 86;
const PAD_MASK_TOP_AT: usize = 90;
const PAD_PASTE_MODE_AT: usize = 101;
const PAD_MASK_MODE_AT: usize = 102;
const PAD_MASK_UNLINKED_AT: usize = 120;
const PAD_MASK_BOTTOM_AT: usize = 121;
const PAD_MASK_FROM_HOLE_AT: usize = 125;
/// The mode byte of a mask expansion set on the object itself rather than by the rule.
const MASK_MANUAL: u8 = 2;
/// Angles beyond this many degrees (either way) are refused as not real.
const MAX_ANGLE_DEG: f64 = 360.0;
const PAD_BLOCKS: usize = 6;
const PAD_GEOMETRY_BLOCK: usize = 4;
/// The pad block with its designator: a length byte, then that many bytes (`\x01R` for "R").
const PAD_NAME_BLOCK: usize = 0;
/// Geometry bytes 7..9: the component index, `ff ff` for a free pad.
const COMPONENT_INDEX_AT: usize = 7;
const NO_COMPONENT_INDEX: u16 = 0xffff;
/// The pad block with a size, shape and corner per layer (only rounded rectangles have one).
const PAD_LAYER_TABLE_BLOCK: usize = 5;
/// Where in that block the top layer's shape is, and its corner percentage.
const LAYER_TABLE_TOP_SHAPE: usize = 640;
const LAYER_TABLE_TOP_CORNER: usize = 649;
/// Where in that block a hole that is not round keeps its type, a slot's length and its turn.
const LAYER_TABLE_HOLE_TYPE: usize = 262;
const LAYER_TABLE_SLOT_LENGTH: usize = 263;
const LAYER_TABLE_HOLE_ROTATION: usize = 267;
const SQUARE_HOLE: u8 = 1;
const SLOT_HOLE: u8 = 2;
/// The most pads with a hole that is not round named one by one in the notes.
const MAX_NAMED_HOLES: usize = 20;
/// The shape code of a rounded rectangle in that block.
const ROUNDED_RECTANGLE: u8 = 9;
/// The most records read from one stream before the file is treated as hostile.
const MAX_RECORDS: usize = 10_000_000;
/// The most layers named in `/Board6/Data` that are looked at.
const MAX_LAYER_NUMBER: u8 = u8::MAX;
const NO_NET: u16 = 0xffff;
/// Altium's mechanical layers: Mechanical 1 to 16.
const MAX_MECHANICAL: u8 = 16;
/// Byte 2 of a track, arc, fill or region body is [`KEEPOUT`] when Altium's Keepout box is ticked.
pub(crate) const KEEPOUT_AT: usize = 2;
pub(crate) const KEEPOUT: u8 = 2;
/// The name of Altium's Keep-Out layer (layer byte 56 on `keepouts`).
const KEEPOUT_LAYER: &str = "Keep-Out Layer";
/// The name of the layer that stands for all copper (layer byte 74).
const MULTI_LAYER: &str = "Multi-Layer";
/// The most inner-layer outlines read for the pads of one board. Pads past it are counted in the
/// note, so many pads on many layers cannot use up the memory.
const MAX_INNER_OUTLINES: usize = 200_000;
/// The layer bytes of Altium's internal planes (Internal Plane 1 to 16).
const INTERNAL_PLANES: std::ops::RangeInclusive<u8> = 39..=54;

/// A hole drilled through the board (a via's, or a through-hole pad's), with the net of its via
/// or pad, for the planes it passes through (see `planes.rs`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drill {
    pub at: Point,
    /// The hole's shape, its turn the one on the board (the pad's turn and the hole's own).
    pub hole: Hole,
    pub net: Option<String>,
    /// What the hole is, for the plane rules' scopes.
    pub of: DrillOf,
}

/// What a drilled hole belongs to, as a rule's scope sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DrillOf {
    Via,
    /// A pad with the name Altium's queries give it: `Free-` and its designator for a pad of no
    /// component (`plane-polygon-connect`: `Name = 'Free-D'` matched pad D).
    Pad(String),
    /// A pad of a component, whose name in a query no test board shows yet.
    ComponentPad,
}

/// The copper layers of a board, built from `/Board6/Data`.
pub(crate) struct CopperLayers {
    /// The layers in `Board::layers` order.
    pub layers: Vec<Layer>,
    /// For each layer byte (0..=255), its index in `layers`, if it is copper.
    by_number: Vec<Option<usize>>,
    /// For each layer byte, its name, when `/Board6/Data` names it.
    names: Vec<Option<String>>,
    /// The net names of `/Nets6/Data`, by net index.
    pub nets: Vec<String>,
    mapped: std::collections::BTreeMap<u8, usize>,
    pub(crate) original_layers: Vec<Layer>,
    /// Each plane layer's pull-back from the board edge (`PULLBACKDISTANCE` in the V9 stack), by
    /// the layer's name, in mm.
    pull_backs: std::collections::BTreeMap<String, f64>,
    /// For each layer byte, its mechanical layer kind, when `/Board6/Data` gives one.
    mech: Vec<Option<MechLayer>>,
    /// For each layer byte, the other layer of its mechanical pair (`MECHPAIRnL1`/`L2`), typed
    /// or not. The `layers` listing shows the pairs of typed layers only, as [`MechLayer`] keeps
    /// them; `Board::layers` gets them all.
    mech_pairs: Vec<Option<u8>>,
}

/// What a typed mechanical layer is for (`LAYERnMECHKIND`), and its pair.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MechLayer {
    /// The kind in words, from Altium's name for it: `CourtyardBottom` is "courtyard",
    /// `ComponentOutlineTop` "component outline", `3DBodyTop` "3D body".
    pub kind: String,
    /// `Top` or `Bottom` at the end of the kind; `None` for a kind with neither.
    pub side: Option<Side>,
    /// The layer byte of the other layer of its pair (`MECHPAIRnL1`/`L2`), if it has one.
    pub pair: Option<u8>,
}

impl MechLayer {
    fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let (base, side) = if let Some(b) = value.strip_suffix("Top") {
            (b, Some(Side::Top))
        } else if let Some(b) = value.strip_suffix("Bottom") {
            (b, Some(Side::Bottom))
        } else {
            (value, None)
        };
        if base.is_empty() {
            return None;
        }
        Some(Self {
            kind: kind_words(base),
            side,
            pair: None,
        })
    }
}

/// Altium's run-together kind name in words: a new word at each capital that follows a small
/// letter, or that starts a capitalized word; a word that is all capitals and digits ("3D")
/// keeps its case, the others are put in small letters.
fn kind_words(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|j| chars.get(j)).copied();
        let after = chars.get(i + 1).copied();
        let starts = c.is_uppercase()
            && (before.is_some_and(char::is_lowercase)
                || (before.is_some_and(|b| b.is_uppercase() || b.is_ascii_digit())
                    && after.is_some_and(char::is_lowercase)));
        if starts && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
        .into_iter()
        .map(|w| {
            if w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit()) {
                w
            } else {
                w.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl CopperLayers {
    pub(crate) fn new(board: &Properties) -> Self {
        Self::in_stack(board, None)
    }

    /// The layers as [`new`](Self::new) gives them, with the copper positions in sub-stack
    /// `stack` (see `flex.rs`): a stack layer left out of it adds no thickness, and copper left
    /// out of it has no position.
    pub(crate) fn in_stack(board: &Properties, stack: Option<&str>) -> Self {
        // Copper layer names in stack order, from the V9 stack (a layer with COPTHICK is copper),
        // with where each lies: the stack's thicknesses above it added up, and its own.
        let mut copper_names = Vec::new();
        let mut positions: Vec<Option<StackPosition>> = Vec::new();
        let mut depth = Some(0.0);
        let mut pull_backs = std::collections::BTreeMap::new();
        for n in 0..10_000usize {
            let Some(name) = board.get(&format!("V9_STACK_LAYER{n}_NAME")) else {
                break;
            };
            let length = |part: &str| {
                board
                    .length_mm(&format!("V9_STACK_LAYER{n}_{part}"))
                    .ok()
                    .flatten()
            };
            let dielectric = length("DIELHEIGHT").unwrap_or(0.0);
            if let Some(pull_back) = length("PULLBACKDISTANCE") {
                pull_backs.insert(name.to_string(), pull_back);
            }
            let missing = stack.is_some_and(|id| crate::board::left_out(board, n, id));
            if missing {
                if board.get(&format!("V9_STACK_LAYER{n}_COPTHICK")).is_some() {
                    copper_names.push(name.to_string());
                    positions.push(None);
                }
            } else if board.get(&format!("V9_STACK_LAYER{n}_COPTHICK")).is_some() {
                let thickness = length("COPTHICK");
                copper_names.push(name.to_string());
                positions.push(
                    depth
                        .zip(thickness)
                        .map(|(depth, thickness)| StackPosition { depth, thickness }),
                );
                depth = depth.zip(thickness).map(|(d, t)| d + t + dielectric);
            } else {
                depth = depth.map(|d| d + dielectric);
            }
        }
        let side_of = |name: &str| -> Option<Side> {
            let pos = copper_names.iter().position(|c| c == name)?;
            if pos == 0 {
                Some(Side::Top)
            } else if pos + 1 == copper_names.len() {
                Some(Side::Bottom)
            } else {
                None
            }
        };
        let mut layers = Vec::new();
        let mut by_number = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];
        let mut names = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];
        for n in 0..=MAX_LAYER_NUMBER {
            let Some(name) = board.get(&format!("LAYER{n}NAME")) else {
                continue;
            };
            if let Some(slot) = names.get_mut(usize::from(n)) {
                *slot = Some(name.to_string());
            }
            let multi = name == MULTI_LAYER;
            if multi || copper_names.iter().any(|c| c == name) {
                if let Some(slot) = by_number.get_mut(usize::from(n)) {
                    *slot = Some(layers.len());
                }
                let position = if multi {
                    None
                } else {
                    copper_names
                        .iter()
                        .position(|c| c == name)
                        .and_then(|i| positions.get(i).copied().flatten())
                };
                layers.push(Layer {
                    name: name.to_string(),
                    kind: if INTERNAL_PLANES.contains(&n) {
                        LayerKind::Plane
                    } else {
                        LayerKind::Copper
                    },
                    side: if multi { None } else { side_of(name) },
                    position,
                    purpose: None,
                    pair: None,
                    counts: None,
                });
            }
        }
        let mut mech: Vec<Option<MechLayer>> = (0..=MAX_LAYER_NUMBER)
            .map(|n| {
                board
                    .get(&format!("LAYER{n}MECHKIND"))
                    .and_then(MechLayer::parse)
            })
            .collect();
        // Mechanical k is layer byte 56 + k.
        let mechanical = |value: Option<&str>| -> Option<u8> {
            let k: u8 = value?.trim().strip_prefix("MECHANICAL")?.parse().ok()?;
            (1..=MAX_MECHANICAL).contains(&k).then(|| 56 + k)
        };
        let mut mech_pairs = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];
        for i in 0..=usize::from(MAX_MECHANICAL) {
            let (Some(a), Some(b)) = (
                mechanical(board.get(&format!("MECHPAIR{i}L1"))),
                mechanical(board.get(&format!("MECHPAIR{i}L2"))),
            ) else {
                continue;
            };
            for (this, other) in [(a, b), (b, a)] {
                if let Some(Some(m)) = mech.get_mut(usize::from(this)) {
                    m.pair = Some(other);
                }
                if let Some(slot) = mech_pairs.get_mut(usize::from(this)) {
                    *slot = Some(other);
                }
            }
        }
        Self {
            mech_pairs,
            layers,
            by_number,
            names,
            nets: Vec::new(),
            mapped: Default::default(),
            original_layers: Vec::new(),
            pull_backs,
            mech,
        }
    }

    pub(crate) fn apply_mapping(
        &mut self,
        mapping: &board_model::LayerMap,
        notes: &mut Vec<Note>,
    ) -> Result<(), board_model::ReadError> {
        if mapping.0.is_empty() {
            return Ok(());
        }
        // Only add non-stack layers for an explicit request, preserving the default layer list.
        // A layer named by name joins as before; one a `purpose:` entry names joins with its
        // purpose and side from its mechanical layer type, which that entry matches against.
        let mut added: Vec<Layer> = Vec::new();
        for (number, name) in self.names.iter().enumerate() {
            let Some(name) = name else { continue };
            if self.layers.iter().chain(&added).any(|l| l.name == *name) {
                continue;
            }
            let mut layer = Layer {
                name: name.clone(),
                kind: LayerKind::Other,
                side: None,
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            };
            if mapping.names_by_name(name) {
                added.push(layer);
                continue;
            }
            let Some(mech) = u8::try_from(number).ok().and_then(|n| self.mech(n)) else {
                continue;
            };
            layer.purpose = Some(LayerPurpose::from_words(&mech.kind));
            layer.side = mech.side;
            if mapping.names(&layer) {
                added.push(layer);
            }
        }
        self.layers.extend(added);
        self.original_layers = self.layers.clone();
        let resolved = mapping.resolve(&self.layers, notes)?;
        for (index, target) in resolved {
            for (number, name) in self.names.iter().enumerate() {
                if name.as_deref() == Some(target.name.as_str()) {
                    if let Ok(number) = u8::try_from(number) {
                        self.mapped.insert(number, index);
                    }
                }
            }
            if let Some(layer) = self.layers.get_mut(index) {
                *layer = target;
            }
        }
        Ok(())
    }

    fn mask_side(&self, number: u8) -> Option<Side> {
        if self.mapped.contains_key(&number) {
            return None;
        }
        solder_mask_side(&self.name(number))
    }

    /// The mechanical layer kind of a layer byte, when the file gives one.
    pub(crate) fn mech(&self, number: u8) -> Option<&MechLayer> {
        self.mech.get(usize::from(number))?.as_ref()
    }

    /// A layer's name for a note, with its mechanical kind and side when it has one
    /// ("Bottom Courtyard (courtyard, bottom)"); `None` when it has no kind.
    pub(crate) fn kind_label(&self, number: u8) -> Option<String> {
        let m = self.mech(number)?;
        let side = match m.side {
            Some(Side::Top) => ", top",
            Some(Side::Bottom) => ", bottom",
            None => "",
        };
        Some(format!("{} ({}{side})", self.name(number), m.kind))
    }

    /// A layer's name for a "not read yet" note: with its mechanical kind when it has one, else
    /// saying that it is neither copper nor overlay.
    pub(crate) fn off_copper_label(&self, number: u8) -> String {
        self.kind_label(number)
            .unwrap_or_else(|| format!("{} (not a copper or overlay layer)", self.name(number)))
    }

    /// The pull-back from the board edge of the plane layer at `index` in `layers`, in mm, when
    /// the stack gives one.
    pub(crate) fn pull_back(&self, index: usize) -> Option<f64> {
        self.layers
            .get(index)
            .and_then(|l| self.pull_backs.get(&l.name).copied())
    }

    /// Whether two layer bytes are the top and the bottom copper layer, in either order.
    fn are_top_and_bottom(&self, a: u8, b: u8) -> bool {
        let side = |n: u8| {
            self.copper_index(n)
                .and_then(|i| self.layers.get(i))
                .and_then(|l| l.side)
        };
        matches!(
            (side(a), side(b)),
            (Some(Side::Top), Some(Side::Bottom)) | (Some(Side::Bottom), Some(Side::Top))
        )
    }

    /// The index in `layers` for a text on layer byte `number`: a copper layer or an overlay layer
    /// (see [`Self::overlay_layer`]). `None` for any other layer.
    pub(crate) fn text_layer(&mut self, number: u8) -> Option<usize> {
        self.copper_index(number)
            .or_else(|| self.overlay_layer(number))
    }

    /// The index in `layers` for an overlay layer (named "… Overlay" in `/Board6/Data`), which is
    /// added as silkscreen the first time something on it is read. `None` for any other layer.
    pub(crate) fn overlay_layer(&mut self, number: u8) -> Option<usize> {
        if let Some(index) = self.mapped.get(&number) {
            return Some(*index);
        }
        let name = self.names.get(usize::from(number)).cloned().flatten()?;
        if !name.ends_with("Overlay") {
            return None;
        }
        if let Some(index) = self.layers.iter().position(|l| l.name == name) {
            return Some(index);
        }
        let side = if name.starts_with("Top") {
            Some(Side::Top)
        } else if name.starts_with("Bottom") {
            Some(Side::Bottom)
        } else {
            None
        };
        self.layers.push(Layer {
            name,
            kind: LayerKind::Silkscreen,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        Some(self.layers.len() - 1)
    }

    /// The net of a record whose body holds the net index at bytes 3..5: `Ok(None)` for no net,
    /// `Err(())` for a net index with no name in `/Nets6/Data`.
    fn net(&self, body: &[u8]) -> Result<Option<String>, ()> {
        self.net_index(read_u16(body, 3))
    }

    fn net_index(&self, index: Option<u16>) -> Result<Option<String>, ()> {
        match index {
            None | Some(NO_NET) => Ok(None),
            Some(i) => self.nets.get(usize::from(i)).cloned().map(Some).ok_or(()),
        }
    }

    /// The index in `layers` of a copper layer that is not a plane.
    fn copper_index(&self, number: u8) -> Option<usize> {
        if self.mapped.contains_key(&number) || INTERNAL_PLANES.contains(&number) {
            return None;
        }
        self.by_number.get(usize::from(number)).copied().flatten()
    }

    /// The index in `layers` of an internal plane layer of the stack.
    pub(crate) fn plane_index(&self, number: u8) -> Option<usize> {
        if self.mapped.contains_key(&number) || !INTERNAL_PLANES.contains(&number) {
            return None;
        }
        self.by_number.get(usize::from(number)).copied().flatten()
    }

    /// Whether layer byte `number` stands for all copper, and still does after layer mapping.
    fn is_all_copper(&self, number: u8) -> bool {
        self.copper_index(number).is_some() && self.name(number) == MULTI_LAYER
    }

    /// The indexes in `layers` of the inner copper layers, planes included, as the file defines
    /// them: a layer mapped to another role is still one, as the pad's artwork follows it there.
    fn inner_copper(&self) -> Vec<usize> {
        let layers = if self.original_layers.is_empty() {
            &self.layers
        } else {
            &self.original_layers
        };
        layers
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                    && l.side.is_none()
                    && l.name != MULTI_LAYER
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The net named by index `index` of `/Nets6/Data`.
    pub(crate) fn net_name(&self, index: usize) -> Option<&str> {
        self.nets.get(index).map(String::as_str)
    }

    fn name(&self, number: u8) -> String {
        self.names
            .get(usize::from(number))
            .cloned()
            .flatten()
            .unwrap_or_else(|| format!("layer {number}"))
    }
}

/// Counts of what was skipped, for the notes.
#[derive(Default)]
struct Skipped {
    /// Items on layers that are neither copper nor overlay, by layer name.
    off_copper: std::collections::BTreeMap<String, usize>,
    /// Items read as artwork, whose net is not kept.
    with_net: usize,
    /// Items whose net index has no name in `/Nets6/Data`.
    unnamed_net: usize,
    /// Items left out because an angle in them is not a real angle.
    bad_angle: usize,
    /// Items on an internal plane layer, by layer name.
    on_plane: std::collections::BTreeMap<String, usize>,
    /// Whether the items on a plane are lines, which there mark where copper is left out and are
    /// already in the plane's split-plane regions; anything else on a plane is not read yet.
    plane_lines: bool,
    /// Items on the Keep-Out layer.
    keepout_layer: usize,
    /// Items on a copper layer with the Keepout box ticked, by layer name.
    keepouts: std::collections::BTreeMap<String, usize>,
}

impl Skipped {
    /// Counts an item on plane layer `number`, or returns false when that is not a plane layer.
    fn on_plane(&mut self, layers: &CopperLayers, number: u8) -> bool {
        if layers.plane_index(number).is_none() {
            return false;
        }
        *self.on_plane.entry(layers.name(number)).or_default() += 1;
        true
    }

    /// Counts and skips a keepout: an item on the Keep-Out layer, or one on a copper layer with
    /// the Keepout box ticked (byte [`KEEPOUT_AT`] of `body`).
    fn keepout(&mut self, layers: &CopperLayers, number: u8, body: &[u8]) -> bool {
        let name = layers.name(number);
        if name == KEEPOUT_LAYER {
            self.keepout_layer += 1;
            return true;
        }
        if body.get(KEEPOUT_AT) == Some(&KEEPOUT) && layers.copper_index(number).is_some() {
            *self.keepouts.entry(name).or_default() += 1;
            return true;
        }
        false
    }

    fn into_notes(self, what: &str, notes: &mut Vec<Note>) {
        keepout_notes(what, self.keepout_layer, self.keepouts, notes);
        for (layer, count) in self.on_plane {
            notes.push(if self.plane_lines {
                Note {
                    severity: Severity::Info,
                    message: format!(
                        "{count} {what} on plane layer {layer} are not drawn: on a plane they \
                         mark where copper is left out (the pull-back from the board edge, split \
                         lines), which its split-plane regions already show"
                    ),
                }
            } else {
                Note {
                    severity: Severity::Dropped,
                    message: format!("{count} {what} on plane layer {layer} not read yet"),
                }
            });
        }
        for (layer, count) in self.off_copper {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!("{count} {what} on {layer} not read yet"),
            });
        }
        if self.bad_angle > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} {what} left out: an angle in them is not a number of degrees",
                    self.bad_angle
                ),
            });
        }
        if self.with_net > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} {what} belong to a net; the board model keeps no net for them",
                    self.with_net
                ),
            });
        }
        if self.unnamed_net > 0 {
            notes.push(Note {
                severity: Severity::Warning,
                message: format!(
                    "{} {what} name a net that /Nets6/Data does not have; read without a net",
                    self.unnamed_net
                ),
            });
        }
    }
}

/// The notes for keepouts left out: those on the Keep-Out layer, and those on copper layers by
/// layer name.
fn keepout_notes(
    what: &str,
    on_layer: usize,
    flagged: std::collections::BTreeMap<String, usize>,
    notes: &mut Vec<Note>,
) {
    if on_layer > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{on_layer} {what} on {KEEPOUT_LAYER} left out: a keepout is a rule for placing \
                 and routing, not part of the board"
            ),
        });
    }
    for (layer, count) in flagged {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{count} {what} on {layer} are keepouts (Altium's Keepout box), not copper; left \
                 out"
            ),
        });
    }
}

/// Reads the tracks from `/Tracks6/Data`: those on copper layers as copper, those on the overlay
/// layers into `graphics`, and those on solder layers into mask openings.
pub(crate) fn tracks(
    data: &[u8],
    layers: &mut CopperLayers,
    components: &Components,
    graphics: &mut Vec<Graphic>,
    mask_openings: &mut Vec<board_model::MaskOpening>,
    notes: &mut Vec<Note>,
) -> Result<Vec<CopperItem>, String> {
    let mut items = Vec::new();
    let mut skipped = Skipped {
        plane_lines: true,
        ..Skipped::default()
    };
    for body in records(data, TRACK_RECORD, "/Tracks6/Data", notes)? {
        let layer_number = *body.first().ok_or("track record is empty")?;
        let from = point(body, 13)?;
        let to = point(body, 21)?;
        let width = length(body, 29)?;
        let net = layers.net(body).unwrap_or_else(|()| {
            skipped.unnamed_net += 1;
            None
        });
        if skipped.keepout(layers, layer_number, body) || skipped.on_plane(layers, layer_number) {
            continue;
        }
        if let Some(layer) = layers.copper_index(layer_number) {
            items.push(CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            });
        } else if let Some(side) = layers.mask_side(layer_number) {
            skipped.with_net += usize::from(net.is_some());
            mask_openings.extend(
                board_model::MaskOpening::stroke(side, Segment::Line { from, to }, width)
                    .map_err(|e| e.to_string())?,
            );
        } else if let Some(layer) = layers.overlay_layer(layer_number) {
            graphics.push(Graphic::Line {
                layer,
                from,
                to,
                width,
                owner: components.owner(body),
            });
        } else {
            *skipped
                .off_copper
                .entry(layers.off_copper_label(layer_number))
                .or_default() += 1;
        }
    }
    skipped.into_notes("track(s)", notes);
    Ok(items)
}

/// A pad's designator from its name block: a length byte and that many bytes.
fn pad_designator(block: &[u8]) -> String {
    let n = block.first().copied().map_or(0, usize::from);
    String::from_utf8_lossy(block.get(1..1 + n).unwrap_or_default()).into_owned()
}

/// Reads the pads from `/Pads6/Data`. Each through-hole pad's hole also goes into `drills`.
pub(crate) fn pads(
    data: &[u8],
    layers: &CopperLayers,
    components: &Components,
    pad_regions: &[OtherRegion],
    used_regions: &mut std::collections::BTreeSet<usize>,
    drills: &mut Vec<Drill>,
    notes: &mut Vec<Note>,
) -> Result<Vec<CopperItem>, String> {
    let mut items = Vec::new();
    let mut skipped = Skipped::default();
    let inner_copper = layers.inner_copper();
    let mut inner_outlines = 0usize;
    let mut middle_own = 0usize;
    let mut bottom_unread = 0usize;
    let mut swapped_slots: Vec<String> = Vec::new();
    let mut unread_slots = 0usize;
    let mut own_masks = OwnMasks::default();
    let mut at = 0usize;
    let mut count = 0usize;
    while at < data.len() {
        count += 1;
        if count > MAX_RECORDS {
            return Err(format!("/Pads6/Data has more than {MAX_RECORDS} records"));
        }
        let kind = data.get(at).copied().ok_or("pad record cut short")?;
        if kind != PAD_RECORD {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "/Pads6/Data: unknown record type {kind:#04x} at byte {at}; the rest of the \
                     stream was not read"
                ),
            });
            break;
        }
        let mut cursor = at + 1;
        let mut geometry: Option<&[u8]> = None;
        let mut layer_table: &[u8] = &[];
        let mut name_block: &[u8] = &[];
        for block in 0..PAD_BLOCKS {
            let len = read_u32(data, cursor).ok_or("pad block length cut short")?;
            let start = cursor + 4;
            let end = start
                .checked_add(len)
                .filter(|&e| e <= data.len())
                .ok_or("pad block is longer than the stream")?;
            if block == PAD_NAME_BLOCK {
                name_block = data.get(start..end).unwrap_or_default();
            } else if block == PAD_GEOMETRY_BLOCK {
                geometry = data.get(start..end);
            } else if block == PAD_LAYER_TABLE_BLOCK {
                layer_table = data.get(start..end).unwrap_or_default();
            }
            cursor = end;
        }
        at = cursor;
        let g = geometry.ok_or("pad record has no geometry block")?;

        let layer_number = *g.first().ok_or("pad geometry block is empty")?;
        let net = layers.net(g).unwrap_or_else(|()| {
            skipped.unnamed_net += 1;
            None
        });
        let Some(layer) = layers
            .mapped
            .get(&layer_number)
            .copied()
            .or_else(|| layers.copper_index(layer_number))
        else {
            *skipped
                .off_copper
                .entry(layers.off_copper_label(layer_number))
                .or_default() += 1;
            continue;
        };
        let at_point = point(g, 13)?;
        let sizes = [
            (length(g, 21)?, length(g, 25)?),
            (length(g, 29)?, length(g, 33)?),
            (length(g, 37)?, length(g, 41)?),
        ];
        let hole = length(g, 45)?;
        let pad_hole = (hole > 0.0).then(|| {
            let (shaped, swapped, unread) = hole_of(layer_table, hole);
            if swapped {
                swapped_slots.push(format!("({:.3}, {:.3})", at_point.x, at_point.y));
            }
            unread_slots += usize::from(unread);
            shaped
        });
        if let Some(shaped) = pad_hole {
            // A pad whose turn is not read is left out below; its planes still keep clear of
            // the circle that holds its hole.
            let on_board = match angle(g, 52)? {
                Some(turn) => shaped.turned(turn),
                None => Hole::Round {
                    diameter: shaped.bounding_diameter(),
                },
            };
            drills.push(Drill {
                at: at_point,
                hole: on_board,
                net: layers.net(g).ok().flatten(),
                of: match read_u16(g, COMPONENT_INDEX_AT) {
                    Some(c) if c != NO_COMPONENT_INDEX => DrillOf::ComponentPad,
                    _ => DrillOf::Pad(format!("Free-{}", pad_designator(name_block))),
                },
            });
        }
        let shapes = g.get(49..52).ok_or("pad shapes cut short")?;
        let Some(rotation) = angle(g, 52)? else {
            skipped.bad_angle += 1;
            continue;
        };
        // One rule for every pad: the hole turns with the pad, then by its own turn. A plain pad
        // carries the pad's turn in `rotation_deg`; a polygon pad has none, so its hole carries it.
        let polygon_hole = pad_hole.map(|h| h.turned(rotation));
        let plated = hole > 0.0 && g.get(60) == Some(&1);
        let own = pad_mask(g);
        own_masks.count(&own);
        let tented = own.tented.map(|t| t.then_some(true));
        let [top, middle, bottom] = sizes;
        let (size_x, size_y) = top;
        let mask_expansion = match own.expansion {
            Some(sides) if own.from_hole_edge && hole > 0.0 => {
                let from_pad = sides.map(|e| from_hole_edge(e, hole, size_x, size_y));
                own_masks.inside_pad += usize::from(from_pad.iter().any(|&e| e < 0.0));
                from_pad.map(Some)
            }
            Some(sides) => sides.map(Some),
            None => [None, None],
        };
        let [top_code, middle_code, bottom_code] = [shapes.first(), shapes.get(1), shapes.get(2)];
        // A chamfered or custom pad: its copper is the regions that name this pad.
        let own_regions: Vec<(usize, &OtherRegion)> = pad_regions
            .iter()
            .enumerate()
            .filter(|(_, r)| r.pad_index == Some(count) && r.layer == layer_number)
            .collect();
        // `all-features`' TMB: a middle of its own is the pad's copper on the inner layers. A pad
        // that is on none of them loses nothing.
        let on_all = layers.is_all_copper(layer_number);
        let on_inner = if on_all {
            !inner_copper.is_empty()
        } else {
            inner_copper.contains(&layer)
        };
        let mut inner = Vec::new();
        if on_inner && (middle != top || middle_code != top_code) {
            let outlines = inner_outlines.saturating_add(inner_copper.len());
            let readable = on_all
                && own_regions.is_empty()
                && layer_table.is_empty()
                && outlines <= MAX_INNER_OUTLINES;
            let outline = readable
                .then(|| middle_outline(middle_code, middle, at_point, rotation))
                .flatten();
            if let Some(outline) = outline {
                inner_outlines = outlines;
                inner = inner_copper
                    .iter()
                    .map(|&i| (i, vec![outline.clone()]))
                    .collect();
            } else {
                middle_own += 1;
            }
        }
        if !own_regions.is_empty() {
            used_regions.extend(own_regions.iter().map(|(i, _)| *i));
            items.push(CopperItem::PolygonPad {
                net: net.clone(),
                inner: Vec::new(),
                bottom: None,
                layer,
                at: at_point,
                shapes: own_regions.iter().map(|(_, r)| r.contour.clone()).collect(),
                hole: polygon_hole,
                plated,
                owner: components.owner(g),
                tented,
                mask_expansion,
            });
            continue;
        }
        let rounded = (layer_table.get(LAYER_TABLE_TOP_SHAPE) == Some(&ROUNDED_RECTANGLE))
            .then(|| layer_table.get(LAYER_TABLE_TOP_CORNER).copied())
            .flatten();
        // `pad-stack-tmb`: a bottom side of its own (bytes 37..45 and the third shape byte) goes on
        // the pad's bottom; a rounded rectangle keeps its corner only in block 5, read for the top.
        let bottom_differs = bottom != top || bottom_code != top_code;
        let octagonal = top_code == Some(&3);
        let bottom_shape = if !bottom_differs || octagonal {
            None
        } else {
            match (bottom_code, rounded) {
                (Some(1), None) if bottom.0 == bottom.1 => Some(PadShape::Round),
                (Some(1), None) => Some(PadShape::Oval),
                (Some(2), _) => Some(PadShape::Rectangle),
                _ => {
                    bottom_unread += 1;
                    None
                }
            }
        };
        let (bottom_x, bottom_y) = bottom;
        let shape = match shapes.first() {
            Some(1) if rounded.is_some() => PadShape::RoundedRectangle {
                // Percent of half the shorter side, as a share of the whole shorter side.
                radius_ratio: (f64::from(rounded.unwrap_or_default()) / 200.0).clamp(0.0, 0.5),
            },
            Some(1) if size_x == size_y => PadShape::Round,
            Some(1) => PadShape::Oval,
            Some(2) => PadShape::Rectangle,
            Some(3) => {
                items.push(CopperItem::PolygonPad {
                    net: net.clone(),
                    inner,
                    bottom: match (bottom_differs, bottom_code) {
                        (false, _) => None,
                        (true, Some(3)) => {
                            Some(vec![octagon(at_point, bottom_x, bottom_y, rotation)])
                        }
                        (true, _) => {
                            bottom_unread += 1;
                            None
                        }
                    },
                    layer,
                    at: at_point,
                    shapes: vec![octagon(at_point, size_x, size_y, rotation)],
                    hole: polygon_hole,
                    plated,
                    owner: components.owner(g),
                    tented,
                    mask_expansion,
                });
                continue;
            }
            other => {
                notes.push(Note {
                    severity: Severity::Warning,
                    message: format!(
                        "a pad at ({:.3}, {:.3}) has shape code {other:?}, not read yet; read as a \
                         rectangle",
                        at_point.x, at_point.y
                    ),
                });
                PadShape::Rectangle
            }
        };
        items.push(CopperItem::Pad {
            net: net.clone(),
            inner,
            bottom: bottom_shape.map(|s| (s, bottom_x, bottom_y)),
            layer,
            at: at_point,
            shape,
            size_x,
            size_y,
            rotation_deg: rotation,
            hole: pad_hole,
            plated,
            owner: components.owner(g),
            tented,
            mask_expansion,
        });
    }
    if middle_own > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{middle_own} pad(s) have a middle size or shape of their own; inner layers are \
                 drawn with the top size and shape"
            ),
        });
    }
    if bottom_unread > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{bottom_unread} pad(s) have a bottom shape of their own that is not read yet; \
                 the bottom is drawn with the top size and shape"
            ),
        });
    }
    if !swapped_slots.is_empty() {
        let more = swapped_slots.len().saturating_sub(MAX_NAMED_HOLES);
        let mut shown = swapped_slots
            .iter()
            .take(MAX_NAMED_HOLES)
            .cloned()
            .collect::<Vec<_>>();
        if more > 0 {
            shown.push(format!("{more} more"));
        }
        let at = board_model::english_list(&shown, board_model::Conjunction::And);
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} pad(s) have a slot hole stored shorter than it is wide, read as the same slot \
                 turned 90 degrees: at {at}",
                swapped_slots.len()
            ),
        });
    }
    if unread_slots > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{unread_slots} pad(s) have a slot hole whose length could not be read; each is \
                 read as a round hole of the slot's width"
            ),
        });
    }
    own_masks.into_note(notes);
    skipped.into_notes("pad(s)", notes);
    Ok(items)
}

/// A pad's hole from its hole size (byte 45 of block 4: a round hole's diameter, a square's side
/// or a slot's width) and its block 5 (see the module notes). Also whether a slot was stored
/// shorter than wide (and so swapped), and whether a slot's length could not be read (it is then
/// read as round).
fn hole_of(layer_table: &[u8], width: f64) -> (Hole, bool, bool) {
    let turn = read_f64(layer_table, LAYER_TABLE_HOLE_ROTATION)
        .filter(|a| a.is_finite())
        .unwrap_or(0.0);
    let round = Hole::Round { diameter: width };
    match layer_table.get(LAYER_TABLE_HOLE_TYPE) {
        Some(&SQUARE_HOLE) => (
            Hole::Square {
                side: width,
                rotation_deg: turn,
            },
            false,
            false,
        ),
        Some(&SLOT_HOLE) => match length(layer_table, LAYER_TABLE_SLOT_LENGTH) {
            Ok(long) if long.is_finite() && long > 0.0 => {
                let (slot, swapped) = Hole::slot(width, long, turn);
                (slot, swapped, false)
            }
            _ => (round, false, true),
        },
        _ => (round, false, false),
    }
}

/// A pad's own solder and paste mask settings, from its geometry block (see the module notes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PadMask {
    /// The mask covers the pad: index 0 is the top side, 1 the bottom.
    pub tented: [bool; 2],
    /// The solder mask expansion set on the pad (Manual), top and bottom, in mm. `None` when
    /// the pad follows the rule.
    pub expansion: Option<[f64; 2]>,
    /// The expansion is measured from the hole's edge rather than the pad's.
    pub from_hole_edge: bool,
    /// The paste mask expansion set on the pad (Manual), in mm. `None` when it follows the rule.
    pub paste: Option<f64>,
}

/// Reads a pad's own mask settings. A block too short for a field leaves that field as if set by
/// the rule.
pub(crate) fn pad_mask(g: &[u8]) -> PadMask {
    let flags = g.get(PAD_FLAGS_AT).copied().unwrap_or_default();
    let manual = |mode_at: usize| g.get(mode_at) == Some(&MASK_MANUAL);
    let expansion = manual(PAD_MASK_MODE_AT)
        .then(|| {
            let top = length(g, PAD_MASK_TOP_AT).ok()?;
            let bottom = if g.get(PAD_MASK_UNLINKED_AT) == Some(&1) {
                length(g, PAD_MASK_BOTTOM_AT).ok()?
            } else {
                top
            };
            Some([top, bottom])
        })
        .flatten();
    PadMask {
        tented: [flags & VIA_TENTED_TOP != 0, flags & VIA_TENTED_BOTTOM != 0],
        expansion,
        from_hole_edge: expansion.is_some() && g.get(PAD_MASK_FROM_HOLE_AT) == Some(&1),
        paste: manual(PAD_PASTE_MODE_AT)
            .then(|| length(g, PAD_PASTE_EXPANSION_AT).ok())
            .flatten(),
    }
}

/// A solder mask expansion `e` measured from the edge of the pad's hole, as one from the pad's
/// edge: `(hole + 2 e - size) / 2`, with the shorter side as the size of a pad that is not round.
fn from_hole_edge(e: f64, hole: f64, size_x: f64, size_y: f64) -> f64 {
    (hole + 2.0 * e - size_x.min(size_y)) / 2.0
}

/// What the notes say about the pads' own mask settings: those whose expansion from the hole's
/// edge leaves the opening smaller than the pad, and the paste mask expansions, which the board
/// model has no place for (paste is not drawn).
#[derive(Default)]
struct OwnMasks {
    inside_pad: usize,
    paste: usize,
    paste_off: usize,
}

/// A paste expansion below this many mm is Altium's "no paste" (-99999 mil on `paste`'s pad C).
const PASTE_OFF_BELOW_MM: f64 = -1000.0;

impl OwnMasks {
    fn count(&mut self, mask: &PadMask) {
        match mask.paste {
            Some(e) if e < PASTE_OFF_BELOW_MM => self.paste_off += 1,
            Some(_) => self.paste += 1,
            None => {}
        }
    }

    fn into_note(self, notes: &mut Vec<Note>) {
        if self.inside_pad > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} pad(s) measure their solder mask expansion from the hole's edge, which \
                     leaves the opening smaller than the pad; read as the matching negative \
                     expansion from the pad's edge",
                    self.inside_pad
                ),
            });
        }
        if self.paste > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} pad(s) have a paste mask expansion of their own; the paste mask is not \
                     drawn",
                    self.paste
                ),
            });
        }
        if self.paste_off > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} pad(s) have their paste turned off; the paste mask is not drawn",
                    self.paste_off
                ),
            });
        }
    }
}

/// Reads the arcs from `/Arcs6/Data`: those on copper layers as track arcs, those on the overlay
/// layers into `graphics`, and those on solder layers into mask openings.
pub(crate) fn arcs(
    data: &[u8],
    layers: &mut CopperLayers,
    components: &Components,
    graphics: &mut Vec<Graphic>,
    mask_openings: &mut Vec<board_model::MaskOpening>,
    notes: &mut Vec<Note>,
) -> Result<Vec<CopperItem>, String> {
    let mut items = Vec::new();
    let mut skipped = Skipped::default();
    for body in records(data, ARC_RECORD, "/Arcs6/Data", notes)? {
        let layer_number = *body.first().ok_or("arc record is empty")?;
        let center = point(body, 13)?;
        let radius = length(body, 21)?;
        let width = length(body, 41)?;
        let (Some(start_deg), Some(end_deg)) = (angle(body, 25)?, angle(body, 33)?) else {
            skipped.bad_angle += 1;
            continue;
        };
        let net = layers.net(body).unwrap_or_else(|()| {
            skipped.unnamed_net += 1;
            None
        });
        if skipped.keepout(layers, layer_number, body) || skipped.on_plane(layers, layer_number) {
            continue;
        }
        if let Some(side) = layers.mask_side(layer_number) {
            skipped.with_net += usize::from(net.is_some());
            mask_openings.extend(
                board_model::MaskOpening::stroke(
                    side,
                    Segment::Arc {
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        clockwise: false,
                    },
                    width,
                )
                .map_err(|e| e.to_string())?,
            );
            continue;
        }
        let Some(layer) = layers.copper_index(layer_number) else {
            match layers.overlay_layer(layer_number) {
                Some(layer) => graphics.push(Graphic::Arc {
                    layer,
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    width,
                    owner: components.owner(body),
                }),
                None => {
                    *skipped
                        .off_copper
                        .entry(layers.off_copper_label(layer_number))
                        .or_default() += 1;
                }
            }
            continue;
        };
        items.push(CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            net,
        });
    }
    skipped.into_notes("arc(s)", notes);
    Ok(items)
}

/// Reads the vias from `/Vias6/Data`. Every via is read as running through the whole board, and
/// its hole also goes into `drills`.
pub(crate) fn vias(
    data: &[u8],
    layers: &CopperLayers,
    drills: &mut Vec<Drill>,
    notes: &mut Vec<Note>,
) -> Result<Vec<CopperItem>, String> {
    let mut items = Vec::new();
    let mut skipped = Skipped::default();
    let (mut partial, mut spans) = (0usize, 0usize);
    for body in records(data, VIA_RECORD, "/Vias6/Data", notes)? {
        let at = point(body, 13)?;
        let diameter = length(body, 21)?;
        let drill = length(body, 25)?;
        let ends = body.get(29..31).ok_or("via layers cut short")?;
        let mut span = None;
        if let [a, b] = ends {
            if !layers.are_top_and_bottom(*a, *b) {
                // Only a copper layer with a place in the stack can end a via (not Multi-Layer).
                let stacked = |n: u8| {
                    layers
                        .copper_index(n)
                        .filter(|&i| layers.layers.get(i).is_some_and(|l| l.position.is_some()))
                };
                match (stacked(*a), stacked(*b)) {
                    (Some(i), Some(j)) => {
                        span = Some((i.min(j), i.max(j)));
                        spans += 1;
                    }
                    _ => partial += 1,
                }
            }
        }
        let tented = match body.get(VIA_FLAGS_AT) {
            Some(flags) => [
                Some(flags & VIA_TENTED_TOP != 0),
                Some(flags & VIA_TENTED_BOTTOM != 0),
            ],
            None => [None, None],
        };
        let mask_expansion = if body.get(VIA_MASK_MODE_AT) == Some(&MASK_MANUAL) {
            Some(length(body, VIA_MASK_EXPANSION_AT)?)
        } else {
            None
        };
        let net = layers.net(body).unwrap_or_else(|()| {
            skipped.unnamed_net += 1;
            None
        });
        drills.push(Drill {
            at,
            hole: Hole::Round { diameter: drill },
            net: layers.net(body).ok().flatten(),
            of: DrillOf::Via,
        });
        items.push(CopperItem::Via {
            protection: Default::default(),
            net,
            at,
            diameter,
            drill,
            tented,
            mask_expansion: [mask_expansion, mask_expansion],
            layers: span,
        });
    }
    if spans > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{spans} blind or buried via(s) read with the copper layers they join"
            ),
        });
    }
    if partial > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{partial} via(s) name a layer that is not a copper layer of the stack; read as \
                 running through the whole board"
            ),
        });
    }
    skipped.into_notes("via(s)", notes);
    Ok(items)
}

/// Reads the fills from `/Fills6/Data` as rectangular copper regions, and those on an overlay
/// layer as filled silkscreen areas (`overlay-region-fill`). A rotated fill is the rectangle of
/// its two corners turned counter-clockwise about its center (`one-rotated-fill`).
/// Fills on solder layers become mask openings on that side.
pub(crate) fn fills(
    data: &[u8],
    layers: &mut CopperLayers,
    components: &Components,
    graphics: &mut Vec<Graphic>,
    mask_openings: &mut Vec<board_model::MaskOpening>,
    notes: &mut Vec<Note>,
) -> Result<Vec<CopperItem>, String> {
    let mut items = Vec::new();
    let mut skipped = Skipped::default();
    for body in records(data, FILL_RECORD, "/Fills6/Data", notes)? {
        let layer_number = *body.first().ok_or("fill record is empty")?;
        let a = point(body, 13)?;
        let b = point(body, 21)?;
        let Some(rotation) = angle(body, 29)? else {
            skipped.bad_angle += 1;
            continue;
        };
        let net = layers.net(body).unwrap_or_else(|()| {
            skipped.unnamed_net += 1;
            None
        });
        if skipped.keepout(layers, layer_number, body) || skipped.on_plane(layers, layer_number) {
            continue;
        }
        let center = Point {
            x: (a.x + b.x) / 2.0,
            y: (a.y + b.y) / 2.0,
        };
        let (sin, cos) = rotation.to_radians().sin_cos();
        let turn = |p: Point| Point {
            x: center.x + (p.x - center.x) * cos - (p.y - center.y) * sin,
            y: center.y + (p.x - center.x) * sin + (p.y - center.y) * cos,
        };
        let corners = [a, Point { x: b.x, y: a.y }, b, Point { x: a.x, y: b.y }].map(turn);
        if layers.copper_index(layer_number).is_none() {
            skipped.with_net += usize::from(net.is_some());
        }
        if let Some(side) = layers.mask_side(layer_number) {
            mask_openings.push(board_model::MaskOpening {
                side,
                contour: closed(&corners),
                holes: Vec::new(),
            });
            continue;
        }
        let Some(layer) = layers.copper_index(layer_number) else {
            match layers.overlay_layer(layer_number) {
                Some(layer) => graphics.push(Graphic::Area {
                    layer,
                    contour: closed(&corners),
                    holes: Vec::new(),
                    owner: components.owner(body),
                }),
                None => {
                    *skipped
                        .off_copper
                        .entry(layers.off_copper_label(layer_number))
                        .or_default() += 1;
                }
            }
            continue;
        };
        items.push(CopperItem::Region {
            layer,
            contour: closed(&corners),
            holes: Vec::new(),
            net,
        });
    }
    skipped.into_notes("fill(s)", notes);
    Ok(items)
}

/// Turns the non-cutout regions of `/Regions6/Data` into copper regions: `KIND=0` on a copper
/// layer is a solid copper region, or the poured copper of a polygon pour; on an overlay layer
/// a filled silkscreen area (`overlay-region-fill`). Any other region is left out with a note.
pub(crate) fn regions(
    others: &[OtherRegion],
    used_by_pads: &std::collections::BTreeSet<usize>,
    polygons: &[crate::board::Properties],
    layers: &mut CopperLayers,
    graphics: &mut Vec<Graphic>,
    mask_openings: &mut Vec<board_model::MaskOpening>,
    notes: &mut Vec<Note>,
) -> Vec<CopperItem> {
    let mut items = Vec::new();
    let mut poured = 0usize;
    let mut unresolved_nets = 0usize;
    let mut not_copper: std::collections::BTreeMap<String, usize> = Default::default();
    let mut on_paste = std::collections::BTreeMap::<String, usize>::new();
    let (mut keepout_layer, mut keepouts) = (0usize, std::collections::BTreeMap::new());
    for (n, region) in others.iter().enumerate() {
        if used_by_pads.contains(&n) {
            continue;
        }
        let layer = layers.copper_index(region.layer);
        let name = layers.name(region.layer);
        if name == KEEPOUT_LAYER {
            keepout_layer += 1;
            continue;
        }
        if region.keepout && layer.is_some() {
            *keepouts.entry(name).or_default() += 1;
            continue;
        }
        match (layer, region.kind.as_deref().map(str::trim)) {
            (Some(layer), Some("0")) => {
                if region.poured {
                    poured += 1;
                }
                let net = if region.net_index.is_some() {
                    layers.net_index(region.net_index)
                } else if let Some(index) = region.polygon_index {
                    polygons
                        .get(usize::from(index))
                        .ok_or(())
                        .and_then(|record| polygon_net(record, layers))
                } else {
                    Ok(None)
                }
                .unwrap_or_else(|()| {
                    unresolved_nets += 1;
                    None
                });
                items.push(CopperItem::Region {
                    layer,
                    contour: region.contour.clone(),
                    holes: region.holes.clone(),
                    net,
                });
            }
            (None, Some("0"))
                if layers.mapped.contains_key(&region.layer)
                    || is_overlay(&layers.name(region.layer)) =>
            {
                if let Some(layer) = layers.overlay_layer(region.layer) {
                    graphics.push(Graphic::Area {
                        layer,
                        contour: region.contour.clone(),
                        holes: region.holes.clone(),
                        owner: None,
                    });
                }
            }
            (None, Some("0")) if layers.mask_side(region.layer).is_some() => {
                // `solder-mask-region`: a solid region on Top Solder is an opening in the mask
                // drawn by hand.
                if let Some(side) = layers.mask_side(region.layer) {
                    mask_openings.push(board_model::MaskOpening {
                        side,
                        contour: region.contour.clone(),
                        holes: region.holes.clone(),
                    });
                }
            }
            (None, Some("0")) if is_paste(&layers.name(region.layer)) => {
                *on_paste.entry(layers.name(region.layer)).or_default() += 1;
            }
            (_, kind) => {
                let what = format!(
                    "region(s) of KIND {} on {}",
                    kind.unwrap_or("?"),
                    layers
                        .kind_label(region.layer)
                        .unwrap_or_else(|| layers.name(region.layer))
                );
                *not_copper.entry(what).or_default() += 1;
            }
        }
    }
    if poured > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("{poured} copper region(s) are the copper of a polygon pour"),
        });
    }
    for (what, count) in not_copper {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} {what} not read yet"),
        });
    }
    if unresolved_nets > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{unresolved_nets} region(s) have a net or polygon reference that could not be \
                 resolved; read without a net"
            ),
        });
    }
    keepout_notes("region(s)", keepout_layer, keepouts, notes);
    // `paste`: a solid region on Top Paste is an opening in the paste stencil.
    for (layer, count) in on_paste {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{count} region(s) on {layer} left out: the paste mask (the stencil) is not drawn"
            ),
        });
    }
    items
}

/// Resolves a polygon's documented `NET` index, distinguishing no net from a broken reference.
pub(crate) fn polygon_net(
    record: &Properties,
    layers: &CopperLayers,
) -> Result<Option<String>, ()> {
    match record.get("NET") {
        None => Ok(None),
        Some(value) => value
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|index| layers.net_name(index))
            .map(|name| Some(name.to_string()))
            .ok_or(()),
    }
}

/// Whether a layer is one of the paste layers, by its name (`Top Paste`, `Bottom Paste`).
fn is_paste(name: &str) -> bool {
    name == "Top Paste" || name == "Bottom Paste"
}

/// The side of a solder mask layer, by its name (`Top Solder`, `Bottom Solder`).
fn solder_mask_side(name: &str) -> Option<Side> {
    match name {
        "Top Solder" => Some(Side::Top),
        "Bottom Solder" => Some(Side::Bottom),
        _ => None,
    }
}

/// Whether a layer is one of the silkscreen layers, by its name.
fn is_overlay(name: &str) -> bool {
    name.ends_with("Overlay")
}

/// An octagonal pad: a `size_x` x `size_y` rectangle about `at` with each corner cut off at 45
/// degrees by a quarter of the shorter side, turned counter-clockwise by `rotation_deg`.
fn octagon(at: Point, size_x: f64, size_y: f64, rotation_deg: f64) -> Contour {
    let (a, b) = (size_x / 2.0, size_y / 2.0);
    let c = size_x.min(size_y) / 4.0;
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let corners = [
        (a, -b + c),
        (a, b - c),
        (a - c, b),
        (-a + c, b),
        (-a, b - c),
        (-a, -b + c),
        (-a + c, -b),
        (a - c, -b),
    ]
    .map(|(x, y)| Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    });
    closed(&corners)
}

/// The outline on the board of a pad's middle size and shape, turned `rotation_deg` with the pad:
/// codes 1 (round, or oval when the sizes differ), 2 (rectangle) and 3 (octagon). `None` for any
/// other code, and for a size that is not positive.
fn middle_outline(
    code: Option<&u8>,
    (size_x, size_y): (f64, f64),
    at: Point,
    rotation_deg: f64,
) -> Option<Contour> {
    if !(size_x > 0.0 && size_y > 0.0) {
        return None;
    }
    match code {
        // A round shape is a circle, or the outline of a slot of the same size.
        Some(1) => Some(Hole::slot(size_y, size_x, rotation_deg).0.outline(at, 0.0)),
        Some(2) => {
            let (a, b) = (size_x / 2.0, size_y / 2.0);
            let (sin, cos) = rotation_deg.to_radians().sin_cos();
            let corners = [(-a, -b), (a, -b), (a, b), (-a, b)].map(|(x, y)| Point {
                x: at.x + x * cos - y * sin,
                y: at.y + x * sin + y * cos,
            });
            Some(closed(&corners))
        }
        Some(3) => Some(octagon(at, size_x, size_y, rotation_deg)),
        _ => None,
    }
}

/// Joins the points with straight lines into a closed contour.
fn closed(points: &[Point]) -> Contour {
    let next = points.iter().skip(1).chain(points.first());
    Contour {
        segments: points
            .iter()
            .zip(next)
            .map(|(from, to)| Segment::Line {
                from: *from,
                to: *to,
            })
            .collect(),
    }
}

/// An `f64` angle in degrees at `at`: `None` when it is not a real angle (not finite, or more
/// than a full turn either way), an error when the record is too short.
fn angle(data: &[u8], at: usize) -> Result<Option<f64>, String> {
    let value = read_f64(data, at).ok_or_else(|| format!("record cut short at byte {at}"))?;
    Ok((value.is_finite() && value.abs() <= MAX_ANGLE_DEG).then_some(value))
}

/// Splits a stream of `[type byte][u32 length][body]` records into bodies.
pub(crate) fn records<'a>(
    data: &'a [u8],
    expected: u8,
    stream: &str,
    notes: &mut Vec<Note>,
) -> Result<Vec<&'a [u8]>, String> {
    let mut bodies = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        if bodies.len() >= MAX_RECORDS {
            return Err(format!("{stream} has more than {MAX_RECORDS} records"));
        }
        let kind = data.get(at).copied().ok_or("record cut short")?;
        if kind != expected {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{stream}: unknown record type {kind:#04x} at byte {at}; the rest of the \
                     stream was not read"
                ),
            });
            break;
        }
        let len = read_u32(data, at + 1).ok_or_else(|| format!("{stream}: length cut short"))?;
        let start = at + 5;
        let end = start
            .checked_add(len)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| format!("{stream}: record is longer than the stream"))?;
        bodies.push(data.get(start..end).ok_or("record out of range")?);
        at = end;
    }
    Ok(bodies)
}

pub(crate) fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

pub(crate) fn read_u32(data: &[u8], at: usize) -> Option<usize> {
    let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(bytes)).ok()
}

fn read_f64(data: &[u8], at: usize) -> Option<f64> {
    let bytes: [u8; 8] = data.get(at..at.checked_add(8)?)?.try_into().ok()?;
    Some(f64::from_le_bytes(bytes))
}

/// An `i32` in 1/10000 mil at `at`, in millimeters.
fn length(data: &[u8], at: usize) -> Result<f64, String> {
    let bytes: [u8; 4] = data
        .get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| format!("record cut short at byte {at}"))?;
    Ok(f64::from(i32::from_le_bytes(bytes)) * MM_PER_UNIT)
}

fn point(data: &[u8], at: usize) -> Result<Point, String> {
    Ok(Point {
        x: length(data, at)?,
        y: length(data, at + 4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pad's block 5 with a hole of `kind`, a slot length of `long` mm and a turn.
    fn hole_block(kind: u8, long: f64, turn: f64) -> Vec<u8> {
        let mut b = vec![0u8; 651];
        b[LAYER_TABLE_HOLE_TYPE] = kind;
        let units = (long / MM_PER_UNIT).round() as i32;
        b[LAYER_TABLE_SLOT_LENGTH..LAYER_TABLE_SLOT_LENGTH + 4]
            .copy_from_slice(&units.to_le_bytes());
        b[LAYER_TABLE_HOLE_ROTATION..LAYER_TABLE_HOLE_ROTATION + 8]
            .copy_from_slice(&turn.to_le_bytes());
        b
    }

    #[test]
    fn a_slot_stored_shorter_than_wide_is_turned_a_quarter() {
        let (hole, swapped, unread) = hole_of(&hole_block(SLOT_HOLE, 0.8, 30.0), 2.2);
        assert!(swapped && !unread);
        let Hole::Slot {
            width,
            length,
            rotation_deg,
        } = hole
        else {
            panic!("{hole:?}");
        };
        assert!((width - 0.8).abs() < 1e-6 && (length - 2.2).abs() < 1e-6);
        assert!((rotation_deg - 120.0).abs() < 1e-9);
        // No length: read as round, and counted.
        let (hole, swapped, unread) = hole_of(&hole_block(SLOT_HOLE, 0.0, 0.0), 0.8);
        assert!(!swapped && unread && hole == Hole::Round { diameter: 0.8 });
        // An empty block 5 is a round hole.
        assert_eq!(
            hole_of(&[], 1.0),
            (Hole::Round { diameter: 1.0 }, false, false)
        );
    }

    fn board(text: &str) -> Properties {
        Properties::parse(text.as_bytes())
    }

    fn top_only() -> CopperLayers {
        CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER1_NAME=Bottom Layer|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |LAYER1NAME=Top Layer|LAYER74NAME=Multi-Layer|LAYER33NAME=Top Overlay\
             |LAYER57NAME=Mechanical 1",
        ))
    }

    /// A pad record of `/Pads6/Data` written by hand as the module notes describe it: a free
    /// Multi-Layer pad at (x, 15) with no net, top, middle and bottom 2.000 x 2.000 of shape
    /// `code` (1 round, 3 octagon), turned `turn`, with a plated slot 0.800 by 2.200 turned
    /// `hole_turn` in its block 5.
    fn turned_slot_pad(x: f64, code: u8, turn: f64, hole_turn: f64) -> Vec<u8> {
        let units = |mm: f64| ((mm / MM_PER_UNIT).round() as i32).to_le_bytes();
        let mut g = vec![0u8; 130];
        g[0] = 74;
        g[3..5].copy_from_slice(&NO_NET.to_le_bytes());
        g[7..9].copy_from_slice(&NO_COMPONENT_INDEX.to_le_bytes());
        g[13..17].copy_from_slice(&units(x));
        g[17..21].copy_from_slice(&units(15.0));
        for at in (21..45).step_by(4) {
            g[at..at + 4].copy_from_slice(&units(2.0));
        }
        g[45..49].copy_from_slice(&units(0.8));
        g[49..52].copy_from_slice(&[code; 3]);
        g[52..60].copy_from_slice(&turn.to_le_bytes());
        g[60] = 1;
        let mut table = vec![0u8; 651];
        table[LAYER_TABLE_HOLE_TYPE] = SLOT_HOLE;
        table[LAYER_TABLE_SLOT_LENGTH..LAYER_TABLE_SLOT_LENGTH + 4].copy_from_slice(&units(2.2));
        table[LAYER_TABLE_HOLE_ROTATION..LAYER_TABLE_HOLE_ROTATION + 8]
            .copy_from_slice(&hole_turn.to_le_bytes());
        let mut record = vec![PAD_RECORD];
        for block in 0..PAD_BLOCKS {
            let body: &[u8] = match block {
                PAD_GEOMETRY_BLOCK => &g,
                PAD_LAYER_TABLE_BLOCK => &table,
                _ => &[],
            };
            record.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
            record.extend_from_slice(body);
        }
        record
    }

    /// A slot turned 15 degrees in a pad turned 30 lies at 45 on the board, whether the pad is a
    /// plain pad (its `rotation_deg` 30 plus the hole's own 15) or a polygon pad, the octagon
    /// (which has no turn of its own, so its hole carries both: 45).
    #[test]
    fn a_turned_hole_turns_with_its_pad_on_every_kind_of_pad() {
        let mut data = turned_slot_pad(10.0, 1, 30.0, 15.0);
        data.extend(turned_slot_pad(20.0, 3, 30.0, 15.0));
        let mut notes = Vec::new();
        let items = pads(
            &data,
            &top_only(),
            &Components::default(),
            &[],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        let on_board = |item: &CopperItem| match item {
            CopperItem::Pad {
                rotation_deg, hole, ..
            } => hole.map(|h| rotation_deg + h.rotation_deg()),
            CopperItem::PolygonPad { hole, .. } => hole.map(|h| h.rotation_deg()),
            _ => None,
        };
        let [plain @ CopperItem::Pad { .. }, octagon @ CopperItem::PolygonPad { .. }] =
            items.as_slice()
        else {
            panic!("{items:?}");
        };
        for item in [plain, octagon] {
            let turn = on_board(item).unwrap();
            assert!((turn - 45.0).abs() < 1e-9, "{item:?}");
        }
        let CopperItem::PolygonPad { hole, .. } = octagon else {
            panic!("{octagon:?}")
        };
        assert!(matches!(hole, Some(Hole::Slot { width, length, .. })
            if (width - 0.8).abs() < 1e-6 && (length - 2.2).abs() < 1e-6));
    }

    /// A pad record as the module notes describe it: free, no net, at (12, 21), turned `turn`, on
    /// layer byte `layer`, 4.000 x 4.000 round on top and bottom, with a `middle` of its own (code
    /// and sizes) and a block 5 of `table` bytes.
    fn middle_pad(layer: u8, turn: f64, middle: (u8, f64, f64), table: usize) -> Vec<u8> {
        let units = |mm: f64| ((mm / MM_PER_UNIT).round() as i32).to_le_bytes();
        let (code, x, y) = middle;
        let mut g = vec![0u8; 130];
        g[0] = layer;
        g[3..5].copy_from_slice(&NO_NET.to_le_bytes());
        g[7..9].copy_from_slice(&NO_COMPONENT_INDEX.to_le_bytes());
        for (i, mm) in [12.0, 21.0, 4.0, 4.0, x, y, 4.0, 4.0]
            .into_iter()
            .enumerate()
        {
            g[13 + 4 * i..17 + 4 * i].copy_from_slice(&units(mm));
        }
        g[49..52].copy_from_slice(&[1, code, 1]);
        g[52..60].copy_from_slice(&turn.to_le_bytes());
        let table = vec![0u8; table];
        let mut record = vec![PAD_RECORD];
        for block in 0..PAD_BLOCKS {
            let body: &[u8] = match block {
                PAD_GEOMETRY_BLOCK => &g,
                PAD_LAYER_TABLE_BLOCK => &table,
                _ => &[],
            };
            record.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
            record.extend_from_slice(body);
        }
        record
    }

    /// Four copper layers: a signal layer (byte 2) and a plane (byte 39) between the outer two.
    fn four_layers() -> CopperLayers {
        CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER1_NAME=Signal 1|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |V9_STACK_LAYER2_NAME=Plane 1|V9_STACK_LAYER2_COPTHICK=1.4mil\
             |V9_STACK_LAYER3_NAME=Bottom Layer|V9_STACK_LAYER3_COPTHICK=1.4mil\
             |LAYER1NAME=Top Layer|LAYER2NAME=Signal 1|LAYER32NAME=Bottom Layer\
             |LAYER39NAME=Plane 1|LAYER74NAME=Multi-Layer",
        ))
    }

    type Inner = Vec<(usize, Vec<Contour>)>;

    /// The inner copper of the one pad in `data`, and the notes.
    fn read_pad(data: &[u8], layers: &CopperLayers) -> (Inner, Vec<Note>) {
        let mut notes = Vec::new();
        let items = pads(
            data,
            layers,
            &Components::default(),
            &[],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        let [CopperItem::Pad { inner, .. }] = items.as_slice() else {
            panic!("{items:?}");
        };
        (inner.clone(), notes)
    }

    /// Each middle shape goes on both inner layers, about the pad's center (12, 21) and turned
    /// with it: at 90 degrees a middle 2.000 x 1.000 reaches 0.500 along x and 1.000 along y.
    #[test]
    fn a_middle_of_its_own_is_the_pads_inner_copper() {
        let layers = four_layers();
        let indexes: Vec<usize> = ["Signal 1", "Plane 1"]
            .iter()
            .map(|n| layers.layers.iter().position(|l| l.name == *n).unwrap())
            .collect();
        for (code, x, y, arcs) in [
            (1, 1.0, 1.0, 2),
            (1, 2.0, 1.0, 2),
            (1, 1.0, 2.0, 2),
            (2, 2.0, 1.0, 0),
            (3, 2.0, 1.0, 0),
        ] {
            for turn in [0.0, 90.0] {
                let (inner, notes) = read_pad(&middle_pad(74, turn, (code, x, y), 0), &layers);
                assert!(notes.is_empty(), "{notes:?}");
                assert_eq!(inner.iter().map(|(i, _)| *i).collect::<Vec<_>>(), indexes);
                for (_, contours) in &inner {
                    let [contour] = contours.as_slice() else {
                        panic!("{contours:?}");
                    };
                    // The farthest reach from the center along x and y: a line's ends, or a half
                    // circle's end on the side it bulges to.
                    let mut reach = (0.0f64, 0.0f64);
                    let mut found = 0;
                    for segment in &contour.segments {
                        let ends = match *segment {
                            Segment::Line { from, to } => vec![from, to],
                            Segment::Arc { center, radius, .. } => {
                                found += 1;
                                vec![
                                    Point {
                                        x: center.x + radius,
                                        y: center.y + radius,
                                    },
                                    Point {
                                        x: center.x - radius,
                                        y: center.y - radius,
                                    },
                                ]
                            }
                        };
                        for p in ends {
                            reach.0 = reach.0.max((p.x - 12.0).abs());
                            reach.1 = reach.1.max((p.y - 21.0).abs());
                        }
                    }
                    let want = if turn == 0.0 {
                        (x / 2.0, y / 2.0)
                    } else {
                        (y / 2.0, x / 2.0)
                    };
                    assert_eq!(found, arcs, "{contour:?}");
                    assert!(
                        (reach.0 - want.0).abs() <= 0.001 && (reach.1 - want.1).abs() <= 0.001,
                        "code {code}, {x} x {y}, turned {turn}: {reach:?}"
                    );
                }
            }
        }
    }

    /// A middle that is not read is counted: an unknown code, no size, a pad with a block 5, and
    /// a pad on one inner layer alone. A pad on the top alone, and a board with no inner layer,
    /// have nowhere to show a middle, so they lose nothing.
    #[test]
    fn only_a_middle_that_is_lost_is_counted() {
        let four = four_layers();
        let two = with_bottom();
        for (layers, layer, middle, table, lost) in [
            (&four, 74, (9, 1.0, 1.0), 0, true),
            (&four, 74, (1, 0.0, 0.0), 0, true),
            (&four, 74, (1, 1.0, 1.0), 651, true),
            (&four, 2, (1, 1.0, 1.0), 0, true),
            (&four, 1, (1, 1.0, 1.0), 0, false),
            (&two, 74, (1, 1.0, 1.0), 0, false),
        ] {
            let (inner, notes) = read_pad(&middle_pad(layer, 0.0, middle, table), layers);
            assert!(inner.is_empty(), "{inner:?}");
            let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
            let want: &[&str] = if lost {
                &[
                    "1 pad(s) have a middle size or shape of their own; inner layers are drawn \
                     with the top size and shape",
                ]
            } else {
                &[]
            };
            assert_eq!(messages, want, "layer {layer}, middle {middle:?}");
        }
    }

    /// One board with a middle that is read and three that are not: an unknown code, a pad with a
    /// block 5, and a custom pad, whose copper is a region. Reading the first does not take the
    /// note away from the others.
    #[test]
    fn the_note_stays_for_each_pad_whose_middle_is_not_read() {
        let layers = four_layers();
        let data = [
            middle_pad(74, 0.0, (1, 1.0, 1.0), 0),
            middle_pad(74, 0.0, (9, 1.0, 1.0), 0),
            middle_pad(74, 0.0, (1, 1.0, 1.0), 651),
            middle_pad(74, 0.0, (1, 1.0, 1.0), 0),
        ]
        .concat();
        let region = OtherRegion {
            layer: 74,
            net_index: None,
            polygon_index: None,
            kind: Some("0".to_string()),
            poured: false,
            contour: octagon(Point { x: 12.0, y: 21.0 }, 4.0, 4.0, 0.0),
            holes: Vec::new(),
            keepout: false,
            pad_index: Some(4),
        };
        let mut notes = Vec::new();
        let items = pads(
            &data,
            &layers,
            &Components::default(),
            &[region],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        let inner_layers: Vec<usize> = items
            .iter()
            .map(|item| match item {
                CopperItem::Pad { inner, .. } | CopperItem::PolygonPad { inner, .. } => inner.len(),
                _ => panic!("{item:?}"),
            })
            .collect();
        assert_eq!(inner_layers, [2, 0, 0, 0]);
        let middles: Vec<&str> = notes
            .iter()
            .map(|n| n.message.as_str())
            .filter(|m| m.contains("middle size"))
            .collect();
        assert_eq!(
            middles,
            [
                "3 pad(s) have a middle size or shape of their own; inner layers are drawn with \
                 the top size and shape"
            ]
        );
    }

    /// mech-layer-kinds: each typed mechanical layer's kind, side and pair, and the labels the
    /// notes use.
    #[test]
    fn mechanical_layers_keep_their_kind_side_and_pair() {
        let l = CopperLayers::new(&board(
            "|LAYER58NAME=Mechanical 2|LAYER58MECHKIND=3DBodyTop\
             |LAYER59NAME=Mechanical 3|LAYER59MECHKIND=3DBodyBottom\
             |LAYER60NAME=Top Courtyard|LAYER60MECHKIND=CourtyardTop\
             |LAYER61NAME=Bottom Courtyard|LAYER61MECHKIND=CourtyardBottom\
             |LAYER64NAME=Top Component Outline|LAYER64MECHKIND=ComponentOutlineTop\
             |LAYER65NAME=Bottom Component Outline|LAYER65MECHKIND=ComponentOutlineBottom\
             |LAYER57NAME=Mechanical 1\
             |MECHPAIR0L1=MECHANICAL2|MECHPAIR0L2=MECHANICAL3\
             |MECHPAIR1L1=MECHANICAL4|MECHPAIR1L2=MECHANICAL5\r",
        ));
        let mech = |n: u8| l.mech(n).map(|m| (m.kind.as_str(), m.side, m.pair));
        assert_eq!(mech(58), Some(("3D body", Some(Side::Top), Some(59))));
        assert_eq!(mech(59), Some(("3D body", Some(Side::Bottom), Some(58))));
        assert_eq!(mech(60), Some(("courtyard", Some(Side::Top), Some(61))));
        assert_eq!(mech(61), Some(("courtyard", Some(Side::Bottom), Some(60))));
        assert_eq!(mech(64), Some(("component outline", Some(Side::Top), None)));
        assert_eq!(mech(57), None);
        assert_eq!(
            l.off_copper_label(61),
            "Bottom Courtyard (courtyard, bottom)"
        );
        assert_eq!(
            l.off_copper_label(57),
            "Mechanical 1 (not a copper or overlay layer)"
        );
        assert_eq!(kind_words("GoldPlating"), "gold plating");
        assert_eq!(kind_words("Coating"), "coating");
        assert_eq!(MechLayer::parse("Top"), None);
    }

    #[test]
    fn layers_come_from_the_named_layer_numbers() {
        let l = top_only();
        assert_eq!(l.layers.len(), 2);
        assert_eq!(l.copper_index(1), Some(0));
        assert_eq!(l.layers[0].side, Some(Side::Top));
        assert_eq!(l.copper_index(74), Some(1));
        assert_eq!(l.copper_index(33), None);
        assert_eq!(l.name(33), "Top Overlay");
        assert_eq!(l.name(99), "layer 99");
    }

    #[test]
    fn a_synthetic_overlay_track_can_be_mapped_to_bottom_silkscreen() {
        let data = record(TRACK_RECORD, 33, |body| {
            body[0] = 33;
            body[3..5].copy_from_slice(&NO_NET.to_le_bytes());
        });
        let mut layers = top_only();
        let mut notes = Vec::new();
        layers
            .apply_mapping(
                &board_model::LayerMap::parse("Top Overlay=silkscreen-bottom").unwrap(),
                &mut notes,
            )
            .unwrap();
        let mut graphics = Vec::new();
        let items = tracks(
            &data,
            &mut layers,
            &Components::default(),
            &mut graphics,
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        assert!(items.is_empty());
        let [Graphic::Line { layer, .. }] = graphics.as_slice() else {
            panic!("missing mapped stroke")
        };
        assert_eq!(layers.layers[*layer].side, Some(Side::Bottom));
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn a_track_on_the_overlay_is_a_graphic_and_elsewhere_a_note() {
        let mut data = Vec::new();
        for layer in [33u8, 57] {
            let mut body = vec![layer, 0, 0, 0xff, 0xff];
            body.resize(33, 0);
            data.push(TRACK_RECORD);
            data.extend_from_slice(&(body.len() as u32).to_le_bytes());
            data.extend_from_slice(&body);
        }
        let mut l = top_only();
        let (mut graphics, mut notes) = (Vec::new(), Vec::new());
        let none = Components::default();
        assert!(tracks(
            &data,
            &mut l,
            &none,
            &mut graphics,
            &mut Vec::new(),
            &mut notes
        )
        .unwrap()
        .is_empty());
        let [Graphic::Line { layer, owner, .. }] = graphics.as_slice() else {
            panic!("{graphics:?}");
        };
        assert_eq!(l.layers[*layer].name, "Top Overlay");
        assert_eq!(l.layers[*layer].kind, LayerKind::Silkscreen);
        assert_eq!(*owner, None);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].message.contains("Mechanical 1"));
    }

    /// A record of `kind` whose body is `len` zero bytes, with `set` applied to the body.
    fn record(kind: u8, len: usize, set: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut body = vec![0u8; len];
        set(&mut body);
        let mut data = vec![kind];
        data.extend_from_slice(&(body.len() as u32).to_le_bytes());
        data.extend_from_slice(&body);
        data
    }

    fn with_bottom() -> CopperLayers {
        CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER1_NAME=Bottom Layer|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |LAYER1NAME=Top Layer|LAYER32NAME=Bottom Layer|LAYER74NAME=Multi-Layer",
        ))
    }

    #[test]
    fn a_via_to_a_layer_outside_the_stack_is_read_through_with_a_warning() {
        let l = with_bottom();
        assert!(l.are_top_and_bottom(32, 1));
        let data = record(VIA_RECORD, 31, |b| {
            b[0] = 74;
            b[3] = 0xff;
            b[4] = 0xff;
            b[29] = 1;
            b[30] = 74;
        });
        let mut notes = Vec::new();
        assert_eq!(
            vias(&data, &l, &mut Vec::new(), &mut notes).unwrap().len(),
            1
        );
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].severity, Severity::Warning);
    }

    #[test]
    fn an_arc_with_a_bad_angle_costs_that_arc_only() {
        let mut l = with_bottom();
        let mut data = record(ARC_RECORD, 45, |b| {
            b[0] = 1;
            b[25..33].copy_from_slice(&f64::NAN.to_le_bytes());
        });
        data.extend(record(ARC_RECORD, 45, |b| {
            b[0] = 1;
            b[25..33].copy_from_slice(&45.0f64.to_le_bytes());
            b[33..41].copy_from_slice(&90.0f64.to_le_bytes());
        }));
        let (mut graphics, mut notes) = (Vec::new(), Vec::new());
        let none = Components::default();
        let items = arcs(
            &data,
            &mut l,
            &none,
            &mut graphics,
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        let severities: Vec<Severity> = notes.iter().map(|n| n.severity).collect();
        assert!(severities.contains(&Severity::Dropped), "{notes:?}");
        // The arc that starts at 45 degrees gets no note about its start (`one-overlay-arc`).
        assert!(
            !notes.iter().any(|n| n.message.contains("start")),
            "{notes:?}"
        );
    }

    #[test]
    fn hostile_streams_are_errors_not_panics() {
        let l = top_only();
        let mut m = top_only();
        let mut g = Vec::new();
        let none = Components::default();
        let mut notes = Vec::new();
        assert!(tracks(
            &[TRACK_RECORD, 0xff, 0xff, 0xff, 0x7f],
            &mut m,
            &none,
            &mut g,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(tracks(
            &[TRACK_RECORD, 2, 0, 0, 0, 1, 0],
            &mut m,
            &none,
            &mut g,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(pads(
            &[PAD_RECORD, 0xff, 0xff, 0xff, 0x7f],
            &l,
            &none,
            &[],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        let mut few_blocks = vec![PAD_RECORD];
        few_blocks.extend_from_slice(&0u32.to_le_bytes());
        assert!(pads(
            &few_blocks,
            &l,
            &none,
            &[],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(arcs(
            &record(ARC_RECORD, 40, |_| ()),
            &mut m,
            &none,
            &mut g,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(vias(
            &record(VIA_RECORD, 30, |_| ()),
            &l,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(arcs(
            &[ARC_RECORD, 0xff, 0xff, 0xff, 0x7f],
            &mut m,
            &none,
            &mut g,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(vias(&[VIA_RECORD, 1, 0, 0, 0], &l, &mut Vec::new(), &mut notes).is_err());
        assert!(fills(
            &[FILL_RECORD, 0xff, 0xff, 0xff, 0x7f],
            &mut m,
            &none,
            &mut g,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(fills(
            &[FILL_RECORD, 2, 0, 0, 0, 1, 0],
            &mut m,
            &none,
            &mut g,
            &mut Vec::new(),
            &mut notes
        )
        .is_err());
        assert!(
            tracks(&[0x42], &mut m, &none, &mut g, &mut Vec::new(), &mut notes)
                .unwrap()
                .is_empty()
        );
        assert_eq!(notes.last().map(|n| n.severity), Some(Severity::Dropped));
    }

    /// We reuse the saved CC0 primitives and change only the layer classification in
    /// memory. This tests routing, without claiming an Altium-drawn solder track fixture.
    #[test]
    fn solder_primitives_become_openings_on_the_named_side(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Read;
        for (file, stream, kind) in [
            ("one-track.PcbDoc", "/Tracks6/Data", TRACK_RECORD),
            ("one-arc.PcbDoc", "/Arcs6/Data", ARC_RECORD),
            ("one-rotated-fill.PcbDoc", "/Fills6/Data", FILL_RECORD),
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/boards")
                .join(file);
            let mut cf = cfb::open(path)?;
            let mut data = Vec::new();
            cf.open_stream(stream)?.read_to_end(&mut data)?;
            for (name, side) in [("Top Solder", Side::Top), ("Bottom Solder", Side::Bottom)] {
                let mut layers = top_only();
                // The primitive remains unchanged; we classify its existing layer as solder.
                layers.names[1] = Some(name.into());
                layers.by_number[1] = None;
                let (mut graphics, mut openings, mut notes) = (Vec::new(), Vec::new(), Vec::new());
                let components = Components::default();
                let items = match kind {
                    TRACK_RECORD => tracks(
                        &data,
                        &mut layers,
                        &components,
                        &mut graphics,
                        &mut openings,
                        &mut notes,
                    )?,
                    ARC_RECORD => arcs(
                        &data,
                        &mut layers,
                        &components,
                        &mut graphics,
                        &mut openings,
                        &mut notes,
                    )?,
                    _ => fills(
                        &data,
                        &mut layers,
                        &components,
                        &mut graphics,
                        &mut openings,
                        &mut notes,
                    )?,
                };
                assert!(items.is_empty() && graphics.is_empty());
                assert!(!openings.is_empty(), "{file}");
                assert!(openings
                    .iter()
                    .all(|o| o.side == side && o.holes.is_empty()));
                assert!(
                    !notes.iter().any(|n| n.severity == Severity::Dropped),
                    "{notes:?}"
                );
                // We use README numbers, with the saved coordinates allowed 0.001 mm.
                let near = |a: f64, b: f64| (a - b).abs() < 0.001;
                match kind {
                    TRACK_RECORD => {
                        let caps: Vec<_> = openings[0]
                            .contour
                            .segments
                            .iter()
                            .filter_map(|s| match s {
                                Segment::Arc { center, radius, .. } => Some((*center, *radius)),
                                _ => None,
                            })
                            .collect();
                        assert_eq!(caps.len(), 2);
                        assert!(caps.iter().all(|(c, r)| near(c.y, 15.0) && near(*r, 0.25)));
                        assert!(near(caps[0].0.x, 20.0) && near(caps[1].0.x, 10.0));
                    }
                    ARC_RECORD => {
                        assert!(
                            matches!(openings[0].contour.segments[0], Segment::Arc { center, radius, start_deg, end_deg, clockwise: false } if near(center.x, 25.0) && near(center.y, 15.0) && near(radius, 5.25) && near(start_deg, 0.0) && near(end_deg, 90.0))
                        );
                    }
                    _ => {
                        // We rotate (20,10)..(30,20) by 30 degrees about (25,15).
                        let corners = [
                            (23.169873, 8.169873),
                            (31.830127, 13.169873),
                            (26.830127, 21.830127),
                            (18.169873, 16.830127),
                        ];
                        assert_eq!(openings[0].contour.segments.len(), 4);
                        for (s, (x, y)) in openings[0].contour.segments.iter().zip(corners) {
                            assert!(
                                matches!(s, Segment::Line { from, .. } if near(from.x, x) && near(from.y, y))
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The geometry block of every pad on a test board, sorted by x.
    fn pad_blocks(board: &str) -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
        use std::io::Read;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards")
            .join(board);
        let mut file = cfb::open(path)?;
        let mut data = Vec::new();
        file.open_stream("/Pads6/Data")?.read_to_end(&mut data)?;
        let mut blocks = Vec::new();
        let mut at = 0;
        while at < data.len() {
            let mut cursor = at + 1;
            for block in 0..PAD_BLOCKS {
                let len = read_u32(&data, cursor).ok_or("cut short")?;
                if block == PAD_GEOMETRY_BLOCK {
                    blocks.push(
                        data.get(cursor + 4..cursor + 4 + len)
                            .ok_or("cut short")?
                            .to_vec(),
                    );
                }
                cursor += 4 + len;
            }
            at = cursor;
        }
        blocks.sort_by(|a, b| {
            let x = |g: &[u8]| length(g, 13).unwrap_or_default();
            x(a).total_cmp(&x(b))
        });
        Ok(blocks)
    }

    /// tests/boards/README.txt, "Pad mask overrides": P1 to P8 at x 13 to 41, each with one
    /// mask setting changed by hand. Numbers to 0.001 mm.
    #[test]
    fn reads_each_pads_own_mask_settings() -> Result<(), Box<dyn std::error::Error>> {
        let near = |a: Option<[f64; 2]>, b: [f64; 2]| {
            a.is_some_and(|a| (a[0] - b[0]).abs() < 0.001 && (a[1] - b[1]).abs() < 0.001)
        };
        let masks: Vec<PadMask> = pad_blocks("pad-mask-overrides.PcbDoc")?
            .iter()
            .map(|g| pad_mask(g))
            .collect();
        let [p1, p2, p3, p4, p5, p6, p7, p8] = masks.as_slice() else {
            return Err(format!("{masks:?}").into());
        };
        assert_eq!(*p1, PadMask::default());
        assert!(near(p2.expansion, [0.0, 0.0]), "{p2:?}");
        assert!(near(p3.expansion, [0.2, 0.2]), "{p3:?}");
        assert_eq!(p4.tented, [true, false]);
        assert!(near(p4.expansion, [0.1, 0.1]), "{p4:?}");
        assert!(near(p5.expansion, [0.2, 0.05]), "{p5:?}");
        assert_eq!(p6.tented, [false, true]);
        assert!(near(p6.expansion, [0.1, 0.1]), "{p6:?}");
        assert_eq!(p7.expansion, None);
        assert!(p7.paste.is_some_and(|p| (p - 0.05).abs() < 0.001), "{p7:?}");
        assert!(
            p8.from_hole_edge && near(p8.expansion, [0.1, 0.1]),
            "{p8:?}"
        );
        for (i, m) in masks.iter().enumerate() {
            assert_eq!(m.from_hole_edge, i == 7, "{m:?}");
            assert_eq!(m.paste.is_some(), i == 6, "{m:?}");
            assert_eq!(m.tented.contains(&true), i == 3 || i == 5, "{m:?}");
        }
        Ok(())
    }

    #[test]
    fn a_short_block_reads_as_by_the_rule() {
        assert_eq!(pad_mask(&[]), PadMask::default());
        let mut g = vec![0u8; PAD_MASK_MODE_AT + 1];
        g[PAD_MASK_MODE_AT] = MASK_MANUAL;
        assert_eq!(pad_mask(&g).expansion, Some([0.0, 0.0]));
        g.truncate(PAD_MASK_TOP_AT + 2);
        assert_eq!(pad_mask(&g), PadMask::default());
    }
}
