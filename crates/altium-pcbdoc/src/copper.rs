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
//!   with a `COPTHICK` is copper, and its `LAYERID` gives its byte (see `layer_number.rs`). We
//!   match layers by that number only; a name is for people to read.
//! - `/Tracks6/Data`: records of type `0x04`, a `u32` length, then a body whose byte 0 is the
//!   layer, bytes 3..5 the net index (`ff ff` for none), and from byte 13 the start x, start y,
//!   end x, end y and width. `one-bottom-track` differs from `one-track` in the layer byte (32
//!   instead of 1) and in bytes 41..43, which are not read.
//! - `/Arcs6/Data` (`one-arc`): records of type `0x01`, a `u32` length, then a body whose byte 0
//!   is the layer, bytes 3..5 the net index, from byte 13 the center x and y, at byte 21 the
//!   radius, at bytes 25..33 and 33..41 two `f64` in degrees, and at byte 41 the width. Our arc
//!   runs from 0 to 90 degrees: bytes 33..41 hold 90.0 (the end angle) and bytes 25..33 hold 0.0.
//!   `one-overlay-arc` (30 to 300 degrees) confirms that bytes 25..33 are the start angle.
//! - Copper on no net has the net index `ff ff` and no polygon: bytes 5..7 are `ff ff` too on
//!   `one-track`, `one-arc`, `one-via`, `one-fill`, and `one-resistor`, whose README.txt gives them
//!   no net. The tracks of the hatched and outline-only pours of `pour-modes` also have the net
//!   index `ff ff`, but bytes 5..7 hold their polygon's record index in `/Polygons6/Data` (0 for
//!   None, 1 for 45 degrees, 2 for 90 degrees), and that record has `NET=0`, GND. Such a track is
//!   on its polygon's net, like the regions of a solid pour; a polygon without `NET` is no net. No
//!   board of ours has an arc, via, pad, or fill that names a polygon, so its net stays unknown.
//!   The tracks Altium draws on a plane layer hold `fe ff` in bytes 5..7 (`four-layer-planes`),
//!   which is no record; they are not copper. When every piece of copper names its net or is on
//!   no net, the board says so (`Board::nets_stated`).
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
//!   layers keeps that span, an internal plane included; one whose layer bytes name no copper
//!   layer is read as a through via, with a warning.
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
//!   and shape as the pad's bottom. Byte 62 is the stack mode: 1 on this pad and 0 on the simple
//!   ones. The middle size and shape are the pad's copper on each mid layer; a plane has no ring
//!   of a pad. No board of ours has such a pad and a mid layer. On an openly licensed board with
//!   pads that are square at the top and round in the middle, the saved pours of the mid layers
//!   keep clear of a circle there, and those of the outer layers of a square. A middle the reader
//!   cannot shape keeps the top (a note says so), and a bottom it cannot shape (a rounded
//!   rectangle's, or another shape under an octagon) is noted.
//!   Byte 62 is 2 on a pad with a full stack, whose block 5 has 29 `i32` x sizes (bytes 0..116),
//!   29 y sizes (116..232), and 29 shape bytes (232..261) for the mid layers. On an openly
//!   licensed board with such pads (6.350 at the top and bottom, all 29 entries and the block 4
//!   middle 3.683), a saved pour of another net on a mid layer comes within 1.942 of the pad's
//!   center, so the pad has no copper of its top size there. Which entry belongs to which layer is
//!   not read: the middle is used only when all 29 agree with it, and otherwise the pad keeps its
//!   top, with the note.
//!   Bytes 7..9 are the index of the component the pad belongs to (see `components.rs`);
//!   its designator becomes the pad's owner.
//!   Block 0 is the pad's name, its number or pin name: a length byte, then that many bytes. It
//!   holds `1` and `2` on `one-resistor`, `R`, `D`, and `N` on `plane-polygon-connect`, and `P1`
//!   to `P8` on `pad-mask-overrides`, the names README.txt gives those pads. Pads may share a
//!   name (the four `0` mounting pads of `dense-board`).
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
//!   read as no paste, not as an expansion; B has its own 0.100. A pad by the rule repeats the
//!   rule's value there (-0.050 on A and on R1's pads). A note counts the pads with a setting of
//!   their own, and `Board::pad_paste` has the paste of the pads without a hole (`mask.rs`).
//! - Copper that is not centered on its hole (Altium's "Copper Offset (X/Y)"). Right after the
//!   hole's turn, bytes 275..403 and 403..531 of block 5 are 32 `i32` each: the X and the Y
//!   offset per layer. `offset-pads` has seven pads with offsets along x, y, or both, turned by
//!   0, 20, 30, and 90 degrees, five with a hole and one on each outer layer without; all 32
//!   entries of a table are the same. In Altium's own Gerber X2 of both copper layers
//!   (`tests/gerber/offset-pads_Copper_Signal_*.gbr`) the copper lies at the offset turned by the
//!   pad's rotation, counterclockwise from the top and not mirrored on the bottom, and the holes
//!   stay at the pad's place. An openly licensed board (docs/provenance-log.md names it) shows the
//!   same for five through-hole pads with 0.750 along y, turned by 270. A pad without a hole is
//!   read at the place of its copper. Altium 26.12.2 has one offset per pad, and no board shows
//!   what entries that differ mean: those pads stay centered, and a note names them.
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
//!   A keepout is a rule for placing and routing, not something that is made. A read that keeps
//!   a design (`read_with_mechanical`) gives each one as a [`board_model::Keepout`] area, without
//!   what it keeps out, which no board shows; other reads leave both kinds
//!   left out, each kind with an Info note.
//! - Paste, drill, and mechanical layers: the region of `paste` on Top Paste is the record of
//!   `one-region` with layer byte 35, and the track, arcs, fill, text, and region of
//!   `mechanical-layers` are those of the copper and overlay boards with layer bytes 57, 58, and
//!   69. So a read that keeps a design reads all of these kinds on the paste layers (35 and 36,
//!   openings of the stencil), on Drill Guide (55), on Drill Drawing (73), and on the mechanical
//!   layers as drawings of their layer. A pad without a hole on an overlay, drill, or mechanical
//!   layer is a drawing of its shape there. Pads on a paste layer stay unread.
//! - A pad without a hole on Top Solder or Bottom Solder is an opening in that mask, of the pad's
//!   own shape, size, and turn. No board of ours has one; on an openly licensed board the maker's
//!   mask Gerber has such a pad's opening at the pad's own size (see `docs/provenance-log.md`). An
//!   expansion or a shift that such a pad states is not applied, with a note.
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
    Contour, CopperItem, Graphic, Hole, Keepout, Layer, LayerKind, LayerPurpose, Note, PadPaste,
    PadShape, Point, Segment, Severity, Side, StackPosition,
};

pub(crate) mod layer_list;

use crate::board::{OtherRegion, Properties, UnreadRegion, UnreadRegions};
use crate::components::{Components, NameCopies};
use crate::keepouts::{self, Area};
use crate::layer_number::{self, INTERNAL_PLANES, MULTI_LAYER};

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
/// Where a via's Manual expansion is repeated, when the byte before it is 0. On openly licensed
/// boards with 1 there, what follows is not a length.
const VIA_MASK_SECOND_AT: usize = 242;
const VIA_MASK_SECOND_KIND_AT: usize = 241;
/// 32 diameters, one a layer; a board of ours repeats the via's diameter in all of them.
const VIA_LAYER_DIAMETERS: std::ops::Range<usize> = 75..203;
/// A pad's tenting bits are in the same byte as a via's; the rest of its mask settings are in
/// the geometry block (see the module notes).
const PAD_FLAGS_AT: usize = 1;
const PAD_PASTE_EXPANSION_AT: usize = 86;
const PAD_MASK_TOP_AT: usize = 90;
const PAD_PASTE_MODE_AT: usize = 101;
/// The paste mode of a pad that follows the board's rule.
const PASTE_BY_RULE: u8 = 1;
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
/// The first and last of block 5's 32 shapes and 32 corner radii.
const LAYER_TABLE_SHAPE_ENDS: (usize, usize) = (532, 563);
const LAYER_TABLE_CORNER_ENDS: (usize, usize) = (564, 595);
/// Where in that block a hole that is not round keeps its type, a slot's length and its turn.
const LAYER_TABLE_HOLE_TYPE: usize = 262;
const LAYER_TABLE_SLOT_LENGTH: usize = 263;
const LAYER_TABLE_HOLE_ROTATION: usize = 267;
/// Two tables of 32 `i32` in that block: how far a pad's copper lies from its hole.
const LAYER_TABLE_SHIFTS_X: std::ops::Range<usize> = 275..403;
const LAYER_TABLE_SHIFTS_Y: std::ops::Range<usize> = 403..531;
const SQUARE_HOLE: u8 = 1;
const SLOT_HOLE: u8 = 2;
/// The most pads with a hole that is not round named one by one in the notes.
const MAX_NAMED_HOLES: usize = 20;
/// The most pads with a shape code that is not read named one by one in the notes.
const MAX_NAMED_CODES: usize = 20;
/// The most kinds of region, each on one layer, that get a note of their own. A region's kind is
/// text of the file, and the note adds the layer's name to it, which can be far longer.
const MAX_NAMED_KINDS: usize = 100;
/// The most copper layers without a number named one by one in their note.
const MAX_NAMED_LAYERS: usize = 20;
/// The shape code of a rounded rectangle in that block.
const ROUNDED_RECTANGLE: u8 = 9;
/// The most records read from one stream before the file is treated as hostile.
const MAX_RECORDS: usize = 10_000_000;
/// The most layers named in `/Board6/Data` that are looked at.
const MAX_LAYER_NUMBER: u8 = u8::MAX;
const NO_NET: u16 = 0xffff;
/// Where a record's body holds the index of the polygon it belongs to, `ff ff` for none.
const POLYGON_INDEX_AT: usize = 5;
/// Altium's mechanical layers: Mechanical 1 to 16.
const MAX_MECHANICAL: u8 = 16;
/// Byte 2 of a track, arc, fill or region body is [`KEEPOUT`] when Altium's Keepout box is ticked.
pub(crate) const KEEPOUT_AT: usize = 2;
pub(crate) const KEEPOUT: u8 = 2;
/// What the notes call Altium's Keep-Out layer (layer byte 56 on `keepouts`).
const KEEPOUT_LAYER: &str = "Keep-Out Layer";

/// The layer bytes of Altium's mid layers (Mid Layer 1 to 30).
const MID_LAYERS: std::ops::RangeInclusive<u8> = 2..=31;
/// Where a pad's geometry block says how its stack is given, and the Top-Middle-Bottom mode.
const PAD_STACK_MODE_AT: usize = 62;
const TOP_MIDDLE_BOTTOM: u8 = 1;
/// The stack mode of a pad with a size of its own on each layer.
const FULL_STACK: u8 = 2;
/// The bytes of block 5 with the x sizes, the y sizes, and the shapes of the 29 mid layers.
const LAYER_TABLE_X_SIZES: std::ops::Range<usize> = 0..116;
const LAYER_TABLE_Y_SIZES: std::ops::Range<usize> = 116..232;
const LAYER_TABLE_SHAPES: std::ops::Range<usize> = 232..261;
/// The most middle outlines read for the pads of one board. The pads past it are counted in the
/// note, so many pads on many layers cannot use up the memory.
const MAX_INNER_OUTLINES: usize = 200_000;

/// A line or arc drawn on an internal plane to split it: copper is missing `width` wide along it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaneLine {
    /// The plane's index in the board's layers.
    pub layer: usize,
    pub segment: Segment,
    pub width: f64,
}

/// The lines that split the planes, from `/Tracks6/Data` and `/Arcs6/Data`. The pull-back Altium
/// draws along the board edge is not among them. What cannot be read is noted by [`tracks`] and
/// [`arcs`], which read the same records.
pub(crate) fn plane_lines(
    tracks: Option<&[u8]>,
    arcs: Option<&[u8]>,
    layers: &CopperLayers,
) -> Result<Vec<PlaneLine>, String> {
    let splits = |body: &[u8]| {
        let layer = body.first().and_then(|&n| layers.plane_index(n));
        layer.filter(|_| read_u16(body, POLYGON_INDEX_AT) == Some(NO_NET))
    };
    let mut lines = Vec::new();
    let mut add = |layer: usize, segment: Segment, width: f64| {
        if width > 0.0 {
            lines.push(PlaneLine {
                layer,
                segment,
                width,
            });
        }
    };
    let mut noted = Vec::new();
    for body in records(
        tracks.unwrap_or_default(),
        TRACK_RECORD,
        "/Tracks6/Data",
        &mut noted,
    )? {
        if let Some(layer) = splits(body) {
            let (from, to) = (point(body, 13)?, point(body, 21)?);
            add(layer, Segment::Line { from, to }, length(body, 29)?);
        }
    }
    for body in records(
        arcs.unwrap_or_default(),
        ARC_RECORD,
        "/Arcs6/Data",
        &mut noted,
    )? {
        let Some(layer) = splits(body) else {
            continue;
        };
        let radius = length(body, 21)?;
        if let (Some(start_deg), Some(end_deg)) = (angle(body, 25)?, angle(body, 33)?) {
            if radius > 0.0 {
                let segment = Segment::Arc {
                    center: point(body, 13)?,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise: false,
                };
                add(layer, segment, length(body, 41)?);
            }
        }
    }
    Ok(lines)
}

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
    /// The layers the hole passes through, first and last index in the board's layers; `None`
    /// for a hole through the whole board.
    pub span: Option<(usize, usize)>,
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
    /// The index in `layers` of each layer there that is not copper, by layer byte.
    others: std::collections::BTreeMap<u8, usize>,
    /// The names of the copper records of the stack that give no layer number of their own.
    unnumbered: Vec<String>,
    /// For each layer byte, its name, when `/Board6/Data` names it.
    names: Vec<Option<String>>,
    /// The net names of `/Nets6/Data`, by net index.
    pub nets: Vec<String>,
    /// The net of each record of `/Polygons6/Data`, by record index (see [`polygon_net`]).
    polygon_nets: Vec<Result<Option<String>, ()>>,
    /// What copies of the net names may still take.
    pub(crate) net_copies: NameCopies,
    mapped: std::collections::BTreeMap<u8, usize>,
    /// Whether the objects on mechanical, drill, and paste layers are read as drawings.
    mechanical: bool,
    /// The paste layers whose pads are read as drawings, because a layer mapping
    /// gives the layer another role once a design is read (see [`Self::draw_named`]).
    pads_drawn: std::collections::BTreeSet<u8>,
    /// The keepout areas met so far, when the read keeps a design (see `mechanical`).
    pub(crate) keepouts: Vec<Keepout>,
    /// The indexes in `layers` of the stack's copper that has no side and no position.
    pub(crate) unplaced: Vec<usize>,
    pub(crate) original_layers: Vec<Layer>,
    /// Each plane layer's pull-back from the board edge (`PULLBACKDISTANCE` in the V9 stack), by
    /// layer byte, in mm.
    pull_backs: std::collections::BTreeMap<u8, f64>,
    /// For each layer byte, its mechanical layer kind, when `/Board6/Data` gives one.
    mech: Vec<Option<MechLayer>>,
    /// For each layer byte, the other layer of its mechanical pair (`MECHPAIRnL1`/`L2`), typed
    /// or not. The `layers` listing shows the pairs of typed layers only, as [`MechLayer`] keeps
    /// them; `Board::layers` gets them all.
    mech_pairs: Vec<Option<u8>>,
    /// Set when the net of a piece of copper is not known (see [`CopperLayers::nets_stated`]).
    net_unknown: std::cell::Cell<bool>,
    /// The layer bytes of the planes that `/Polygons6/Data` gives a split-plane region.
    region_planes: std::collections::BTreeSet<u8>,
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
        // The copper in stack order, from the V9 stack (a layer with COPTHICK is copper): its
        // layer byte, and where it lies: the stack's thicknesses above it added up, and its own.
        let mut copper: Vec<(Option<u8>, Option<StackPosition>)> = Vec::new();
        let mut names = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];
        let mut unnumbered = Vec::new();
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
            let missing = stack.is_some_and(|id| crate::board::left_out(board, n, id));
            if board.get(&format!("V9_STACK_LAYER{n}_COPTHICK")).is_none() {
                if !missing {
                    depth = depth.map(|d| d + dielectric);
                }
                continue;
            }
            // The number of a copper layer, unless an earlier record has it already.
            let number = layer_number::of_stack_record(board, n)
                .filter(|&b| layer_number::is_copper(b))
                .filter(|&b| copper.iter().all(|(other, _)| *other != Some(b)));
            match number {
                Some(number) => {
                    if let Some(slot) = names.get_mut(usize::from(number)) {
                        *slot = Some(name.to_string());
                    }
                    if let Some(pull_back) = length("PULLBACKDISTANCE") {
                        pull_backs.insert(number, pull_back);
                    }
                }
                None => unnumbered.push(name.to_string()),
            }
            if missing {
                copper.push((number, None));
                continue;
            }
            let thickness = length("COPTHICK");
            copper.push((
                number,
                depth
                    .zip(thickness)
                    .map(|(depth, thickness)| StackPosition { depth, thickness }),
            ));
            depth = depth.zip(thickness).map(|(d, t)| d + t + dielectric);
        }
        for n in 0..=MAX_LAYER_NUMBER {
            if let (Some(name), Some(slot)) = (
                board.get(&format!("LAYER{n}NAME")),
                names.get_mut(usize::from(n)),
            ) {
                *slot = Some(name.to_string());
            }
        }
        let mut layers = Vec::new();
        let mut unplaced = Vec::new();
        let mut by_number = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];
        for n in 0..=MAX_LAYER_NUMBER {
            let Some(name) = names.get(usize::from(n)).cloned().flatten() else {
                continue;
            };
            let place = copper.iter().position(|(number, _)| *number == Some(n));
            if place.is_none() && n != MULTI_LAYER {
                continue;
            }
            if let Some(slot) = by_number.get_mut(usize::from(n)) {
                *slot = Some(layers.len());
            }
            let index = layers.len();
            let layer = Layer {
                name: shown_name(n, &name),
                kind: if INTERNAL_PLANES.contains(&n) {
                    LayerKind::Plane
                } else {
                    LayerKind::Copper
                },
                side: match place {
                    Some(0) => Some(Side::Top),
                    Some(at) if at + 1 == copper.len() => Some(Side::Bottom),
                    _ => None,
                },
                position: place
                    .and_then(|at| copper.get(at))
                    .and_then(|(_, position)| *position),
                purpose: None,
                pair: None,
                counts: None,
            };
            if n != MULTI_LAYER && layer.side.is_none() && layer.position.is_none() {
                unplaced.push(index);
            }
            layers.push(layer);
        }
        let mut mech: Vec<Option<MechLayer>> = (0..=MAX_LAYER_NUMBER)
            .map(|n| {
                board
                    .get(&format!("LAYER{n}MECHKIND"))
                    .and_then(MechLayer::parse)
            })
            .collect();
        let mechanical = |value: Option<&str>| value.and_then(layer_number::of_mechanical);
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
            others: Default::default(),
            unnumbered,
            names,
            nets: Vec::new(),
            polygon_nets: Vec::new(),
            net_copies: NameCopies::default(),
            mapped: Default::default(),
            mechanical: false,
            pads_drawn: Default::default(),
            keepouts: Vec::new(),
            unplaced,
            original_layers: Vec::new(),
            pull_backs,
            mech,
            net_unknown: Default::default(),
            region_planes: Default::default(),
        }
    }

    /// Reads the objects on mechanical, drill, and paste layers as drawings from here on.
    pub(crate) fn draw_mechanical(&mut self) {
        self.mechanical = true;
    }

    /// Whether the file has a layer of this name, used or not.
    pub(crate) fn has_layer_named(&self, name: &str) -> bool {
        self.names.iter().flatten().any(|n| n == name)
    }

    /// Reads the objects on the layers that `mapping` draws and that a design leaves out: copper that
    /// the stack does not have, and the pads on a paste layer that gets another role. Each is on its
    /// own layer, and the mapping moves it once the board is read. What is on a solder mask is an
    /// opening of it in every read, and needs no layer here.
    pub(crate) fn draw_named(&mut self, mapping: &board_model::LayerMap) {
        for number in 0..=MAX_LAYER_NUMBER {
            let named = self.names.get(usize::from(number));
            if number == layer_number::KEEPOUT_NUMBER || !matches!(named, Some(Some(_))) {
                continue;
            }
            let mech = self.mech(number);
            let layer = Layer {
                name: self.name(number),
                kind: LayerKind::Other,
                side: mech.and_then(|m| m.side),
                position: None,
                purpose: mech.map(|m| LayerPurpose::from_words(&m.kind)),
                pair: None,
                counts: None,
            };
            if !mapping.draws(&layer) {
                continue;
            }
            if let Some(side) = layer_number::paste_side(number) {
                let own = match side {
                    Side::Top => "paste-top",
                    Side::Bottom => "paste-bottom",
                };
                if mapping.role_of(&layer) != Some(own) {
                    self.pads_drawn.insert(number);
                }
                continue;
            }
            if layer_number::solder_mask_side(number).is_some() {
                continue;
            }
            // As in `apply_mapping`: a name that a layer of the board has does not also mean
            // an unused layer.
            if self.is_drawing(number)
                || self.index_of(number).is_some()
                || self.layers.iter().any(|l| l.name == layer.name)
            {
                continue;
            }
            let index = self.add(number, layer);
            self.mapped.insert(number, index);
        }
    }

    /// Whether an area on this layer is a drawing.
    fn is_drawing(&self, number: u8) -> bool {
        self.mapped.contains_key(&number)
            || layer_number::overlay_side(number).is_some()
            || self.drawn_paste(number).is_some()
            || self.is_drawn_mechanical(number)
    }

    /// Whether this is a mechanical or a drill layer whose objects are read as drawings.
    fn is_drawn_mechanical(&self, number: u8) -> bool {
        self.mechanical
            && (layer_number::is_mechanical(number) || layer_number::is_drill_drawing(number))
    }

    /// The side of a paste layer whose objects are read as openings of the stencil.
    fn drawn_paste(&self, number: u8) -> Option<Side> {
        layer_number::paste_side(number).filter(|_| self.mechanical)
    }

    /// Whether a pad on this layer is read as a drawing. A pad on a paste layer is not, unless a
    /// layer mapping moves that layer: no board of ours shows whether Altium changes its size by an
    /// expansion. A pad on a solder mask layer is an opening instead (see [`pads`]).
    fn draws_pads(&self, number: u8) -> bool {
        self.mechanical
            && !self.mapped.contains_key(&number)
            && (layer_number::overlay_side(number).is_some()
                || self.is_drawn_mechanical(number)
                || self.pads_drawn.contains(&number))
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
        // An entry that names a copper layer of the stack does not also mean an unused layer
        // that has the same name.
        let mut added: Vec<(u8, Layer)> = Vec::new();
        for number in 0..=MAX_LAYER_NUMBER {
            let Some(name) = self.names.get(usize::from(number)).and_then(Option::as_ref) else {
                continue;
            };
            if self.index_of(number).is_some() || self.layers.iter().any(|l| l.name == *name) {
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
                added.push((number, layer));
                continue;
            }
            let Some(mech) = self.mech(number) else {
                continue;
            };
            layer.purpose = Some(LayerPurpose::from_words(&mech.kind));
            layer.side = mech.side;
            if mapping.names(&layer) {
                added.push((number, layer));
            }
        }
        for (number, layer) in added {
            self.add(number, layer);
        }
        self.original_layers = self.layers.clone();
        let resolved = mapping.resolve(&self.layers, notes)?;
        for (index, target) in resolved {
            if let Some(number) = self.number_of(index) {
                self.mapped.insert(number, index);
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
        layer_number::solder_mask_side(number)
    }

    /// The index in `layers` of the layer with this byte, copper or not, if it is there.
    fn index_of(&self, number: u8) -> Option<usize> {
        self.stack_index(number)
            .or_else(|| self.others.get(&number).copied())
    }

    /// The layer byte of the layer at `index` in `layers`.
    fn number_of(&self, index: usize) -> Option<u8> {
        (0..=MAX_LAYER_NUMBER).find(|&number| self.index_of(number) == Some(index))
    }

    /// The index in `layers` of a copper layer or a plane of the stack, whatever a mapping draws
    /// it as.
    pub(crate) fn stack_index(&self, number: u8) -> Option<usize> {
        self.by_number.get(usize::from(number)).copied().flatten()
    }

    /// Adds a layer that is not copper of the stack to `layers`, and gives its index.
    fn add(&mut self, number: u8, layer: Layer) -> usize {
        let index = self.layers.len();
        self.layers.push(layer);
        self.others.insert(number, index);
        index
    }

    /// A Dropped note for the copper of the stack that has no layer number of its own: nothing
    /// tells which objects lie on it.
    pub(crate) fn note_unnumbered(&self, notes: &mut Vec<Note>) {
        if self.unnumbered.is_empty() {
            return;
        }
        let mut named: Vec<String> = self
            .unnumbered
            .iter()
            .take(MAX_NAMED_LAYERS)
            .map(|name| format!("{name:?}"))
            .collect();
        let more = self.unnumbered.len().saturating_sub(MAX_NAMED_LAYERS);
        if more > 0 {
            named.push(format!("{more} more"));
        }
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{} copper layer(s) of the stack left out, with no layer number of their own: {}",
                self.unnumbered.len(),
                board_model::english_list(&named, board_model::Conjunction::And)
            ),
        });
    }

    /// For a copper layer or a plane that the stack does not have, its name for a note, with
    /// what Altium calls it: another layer may have the same name.
    pub(crate) fn off_stack_label(&self, number: u8) -> Option<String> {
        if self.stack_index(number).is_some() {
            return None;
        }
        let words = layer_number::copper_words(number)?;
        Some(format!(
            "{} ({words}, not in the layer stack)",
            self.name(number)
        ))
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
    /// saying that the stack does not have it, or that it is neither copper nor overlay.
    pub(crate) fn off_copper_label(&self, number: u8) -> String {
        self.kind_label(number)
            .or_else(|| self.off_stack_label(number))
            .unwrap_or_else(|| format!("{} (not a copper or overlay layer)", self.name(number)))
    }

    /// The pull-back from the board edge of the plane layer at `index` in `layers`, in mm, when
    /// the stack gives one.
    pub(crate) fn pull_back(&self, index: usize) -> Option<f64> {
        self.pull_backs.get(&self.number_of(index)?).copied()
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

    /// The index in `layers` for a text on layer byte `number`: a copper layer, an overlay layer
    /// (see [`Self::overlay_layer`]), or a solder mask layer, where its letters are openings.
    /// `None` for a layer whose drawings are not read.
    pub(crate) fn text_layer(&mut self, number: u8) -> Option<usize> {
        self.copper_index(number)
            .or_else(|| self.overlay_layer(number))
            .or_else(|| self.mask_layer(number))
    }

    /// The index in `layers` for a solder mask layer (byte 37 or 38), which is added the first
    /// time a text on it is read.
    fn mask_layer(&mut self, number: u8) -> Option<usize> {
        let side = self.mask_side(number)?;
        if let Some(index) = self.others.get(&number) {
            return Some(*index);
        }
        self.names.get(usize::from(number))?.as_ref()?;
        let layer = Layer {
            name: self.name(number),
            kind: LayerKind::SolderMask,
            side: Some(side),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        };
        Some(self.add(number, layer))
    }

    /// The index in `layers` for an overlay layer (byte 33 or 34), which is
    /// added as silkscreen the first time something on it is read, or for a mechanical, drill,
    /// or paste layer after [`Self::draw_mechanical`]. `None` for any other layer.
    pub(crate) fn overlay_layer(&mut self, number: u8) -> Option<usize> {
        if let Some(index) = self.mapped.get(&number) {
            return Some(*index);
        }
        let (kind, side) = match layer_number::overlay_side(number) {
            Some(side) => (LayerKind::Silkscreen, Some(side)),
            None if self.is_drawn_mechanical(number) => {
                (LayerKind::Other, self.mech(number).and_then(|m| m.side))
            }
            None => (LayerKind::Paste, Some(self.drawn_paste(number)?)),
        };
        if let Some(index) = self.others.get(&number) {
            return Some(*index);
        }
        self.names.get(usize::from(number))?.as_ref()?;
        let layer = Layer {
            name: self.name(number),
            kind,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        };
        Some(self.add(number, layer))
    }

    /// The net of a record whose body holds the net index at bytes 3..5: `Ok(None)` for no net,
    /// `Err(())` for a net index with no name in `/Nets6/Data`.
    fn net(&self, body: &[u8]) -> Result<Option<String>, ()> {
        self.net_index(read_u16(body, 3))
    }

    fn net_index(&self, index: Option<u16>) -> Result<Option<String>, ()> {
        match index {
            None | Some(NO_NET) => Ok(None),
            Some(i) => self
                .net_name(usize::from(i))
                .map(|name| Some(self.net_copies.copy(name)))
                .ok_or(()),
        }
    }

    /// Keeps the net of each record of `/Polygons6/Data`; `nets` must be read already.
    pub(crate) fn set_polygons(&mut self, polygons: &[Properties]) {
        self.polygon_nets = polygons.iter().map(|p| polygon_net(p, self)).collect();
        self.region_planes = polygons
            .iter()
            .filter(|p| p.get("POLYGONTYPE").map(str::trim) == Some("Split Plane"))
            .filter_map(|p| p.get("LAYER").and_then(layer_number::of_plane))
            .collect();
    }

    /// The net of the polygon with this record index: `Ok(None)` for a polygon on no net,
    /// `Err(())` for an index or a net the file does not have.
    fn net_of_polygon(&self, index: u16) -> Result<Option<String>, ()> {
        match self.polygon_nets.get(usize::from(index)) {
            Some(Ok(net)) => Ok(net.as_deref().map(|name| self.net_copies.copy(name))),
            _ => Err(()),
        }
    }

    /// Whether the file says of every piece of copper read so far which net it is on.
    pub(crate) fn nets_stated(&self) -> bool {
        !self.net_unknown.get()
    }

    /// Notes whether a record read as copper says which net it is on: a net with a name, or no
    /// net and no polygon.
    fn check_record_net(&self, body: &[u8]) {
        let stated = match read_u16(body, 3) {
            None => false,
            Some(NO_NET) => read_u16(body, POLYGON_INDEX_AT) == Some(NO_NET),
            Some(i) => self
                .net_name(usize::from(i))
                .is_some_and(|name| !name.is_empty()),
        };
        if !stated {
            self.net_unknown.set(true);
        }
    }

    /// Notes whether the net found for a piece of copper is known: a net with a name, or no net.
    pub(crate) fn check_net(&self, net: &Result<Option<String>, ()>) {
        let known = match net {
            Ok(None) => true,
            Ok(Some(name)) => !name.is_empty(),
            Err(()) => false,
        };
        if !known {
            self.net_unknown.set(true);
        }
    }

    /// The numbers of the mid layers the board has: Mid Layer n is layer byte n + 1.
    pub(crate) fn mid_layers(&self) -> std::collections::BTreeSet<u8> {
        (1..=30)
            .filter(|n| self.copper_index(n + 1).is_some())
            .collect()
    }

    /// The index in `layers` of a copper layer that is not a plane.
    pub(crate) fn copper_index(&self, number: u8) -> Option<usize> {
        if self.mapped.contains_key(&number) || INTERNAL_PLANES.contains(&number) {
            return None;
        }
        self.stack_index(number)
    }

    /// The index in `layers` of an internal plane layer of the stack.
    pub(crate) fn plane_index(&self, number: u8) -> Option<usize> {
        if self.mapped.contains_key(&number) || !INTERNAL_PLANES.contains(&number) {
            return None;
        }
        self.stack_index(number)
    }

    /// The net named by index `index` of `/Nets6/Data`.
    pub(crate) fn net_name(&self, index: usize) -> Option<&str> {
        self.nets.get(index).map(String::as_str)
    }

    /// A layer's name for a note: the file's, or its number.
    pub(crate) fn name(&self, number: u8) -> String {
        self.names
            .get(usize::from(number))
            .and_then(Option::as_ref)
            .map_or_else(
                || format!("layer {number}"),
                |name| shown_name(number, name),
            )
    }
}

/// What a layer is called on the board and in notes: its name, or its number when that is empty.
fn shown_name(number: u8, name: &str) -> String {
    if name.trim().is_empty() {
        format!("layer {number}")
    } else {
        name.to_string()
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
    /// Items without a net index whose polygon, or that polygon's net, is not in the file.
    broken_polygon: usize,
    /// Items without a net index that name a polygon, of a kind whose polygon is not looked up.
    unread_polygon: usize,
    /// Items left out because an angle in them is not a real angle.
    bad_angle: usize,
    /// Items on an internal plane layer, by layer name.
    on_plane: std::collections::BTreeMap<String, usize>,
    /// Whether the items on a plane are lines, which there mark where copper is left out and are
    /// already in the plane's split-plane regions; anything else on a plane is not read yet.
    plane_lines: bool,
    /// The layers of `on_plane` that have no split-plane region in the file.
    bare_planes: std::collections::BTreeSet<String>,
    /// Items on the Keep-Out layer.
    keepout_layer: usize,
    /// Items on a copper layer with the Keepout box ticked, by layer name.
    keepouts: std::collections::BTreeMap<String, usize>,
    /// Keepouts that a design read kept as areas.
    keepout_areas: usize,
    /// Keepouts that a design read could not give as an area.
    keepout_no_area: usize,
    /// Items of width zero on a solder mask layer, by layer name: how many, and where one is.
    bare_on_mask: std::collections::BTreeMap<String, (usize, Point)>,
}

impl Skipped {
    /// Counts an item on plane layer `number`, or returns false when that is not a plane layer.
    fn on_plane(&mut self, layers: &CopperLayers, number: u8) -> bool {
        if layers.plane_index(number).is_none() {
            return false;
        }
        *self.on_plane.entry(layers.name(number)).or_default() += 1;
        if !layers.region_planes.contains(&number) {
            self.bare_planes.insert(layers.name(number));
        }
        true
    }

    /// Counts the net of an item read as an opening of the paste stencil, which has none.
    fn net_on_paste(&mut self, layers: &CopperLayers, number: u8, net: bool) {
        self.with_net = self
            .with_net
            .saturating_add(usize::from(net && layers.drawn_paste(number).is_some()));
    }

    /// Counts an item of width zero on a solder mask layer, which opens nothing.
    fn bare_on_mask(&mut self, layer: String, at: Point) {
        let entry = self.bare_on_mask.entry(layer).or_insert((0, at));
        entry.0 = entry.0.saturating_add(1);
    }

    /// Skips a keepout: an item on the Keep-Out layer, or one on a copper layer whose Keepout
    /// box is ticked (`flagged`). A read that keeps a design also keeps its `area`; a read for a
    /// finished board only counts it. Returns false when the item is not a keepout.
    ///
    /// What the area keeps out is not stated by any test board, so no setting is filled in. No
    /// board shows which layers the Keep-Out layer stands for either, so an area from it names
    /// no layer.
    fn keepout(
        &mut self,
        layers: &mut CopperLayers,
        number: u8,
        flagged: bool,
        area: impl FnOnce() -> Option<Area>,
    ) -> bool {
        let on_layer = number == layer_number::KEEPOUT_NUMBER;
        let copper = layers.copper_index(number);
        if !on_layer && !(flagged && copper.is_some()) {
            return false;
        }
        if layers.mechanical {
            match area() {
                Some((contour, holes)) => {
                    layers.keepouts.push(Keepout {
                        contour,
                        holes,
                        layers: copper.filter(|_| !on_layer).into_iter().collect(),
                        ..Keepout::default()
                    });
                    self.keepout_areas += 1;
                }
                None => self.keepout_no_area += 1,
            }
        } else if on_layer {
            self.keepout_layer += 1;
        } else {
            *self.keepouts.entry(layers.name(number)).or_default() += 1;
        }
        true
    }

    fn into_notes(self, what: &str, notes: &mut Vec<Note>) {
        keepout_notes(what, self.keepout_layer, self.keepouts, notes);
        for (layer, (count, at)) in self.bare_on_mask {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{count} {what} on {layer} have a width of zero and are omitted: a line \
                     of no width states no opening of the solder mask. One is at ({:.3}, {:.3}) mm.",
                    at.x, at.y
                ),
            });
        }
        if self.keepout_areas > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} {what} that are keepouts read as keepout areas, not copper; Altium's \
                     settings for what they keep out are not read",
                    self.keepout_areas
                ),
            });
        }
        if self.keepout_no_area > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} keepout {what} left out: not a closed area that we can give exactly",
                    self.keepout_no_area
                ),
            });
        }
        for (layer, count) in self.on_plane {
            notes.push(if self.plane_lines && self.bare_planes.contains(&layer) {
                Note {
                    severity: Severity::Info,
                    message: format!(
                        "{count} {what} on plane layer {layer} are omitted: on a plane they mark \
                         where copper is left out, and the file holds no split-plane region for \
                         that plane"
                    ),
                }
            } else if self.plane_lines {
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
        if self.broken_polygon > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} {what} have a polygon reference that could not be resolved; read without \
                     a net",
                    self.broken_polygon
                ),
            });
        }
        if self.unread_polygon > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} {what} belong to a polygon, whose net is not read for them yet; read \
                     without a net",
                    self.unread_polygon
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
/// layers and on the other layers [`CopperLayers::overlay_layer`] draws into `graphics`, and those
/// on solder layers into mask openings.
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
        let flagged = body.get(KEEPOUT_AT) == Some(&KEEPOUT);
        if skipped.keepout(layers, layer_number, flagged, || {
            keepouts::track(from, to, width)
        }) || skipped.on_plane(layers, layer_number)
        {
            continue;
        }
        if let Some(layer) = layers.copper_index(layer_number) {
            let net = if let Some(index) = polygon_of(body) {
                let net = layers.net_of_polygon(index);
                layers.check_net(&net);
                net.unwrap_or_else(|()| {
                    skipped.broken_polygon += 1;
                    None
                })
            } else {
                layers.check_record_net(body);
                net
            };
            items.push(CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            });
        } else if let Some(side) = layers.mask_side(layer_number) {
            if width == 0.0 {
                skipped.bare_on_mask(layers.name(layer_number), from);
                continue;
            }
            skipped.with_net += usize::from(net.is_some());
            mask_openings.extend(
                board_model::MaskOpening::stroke(side, Segment::Line { from, to }, width)
                    .map_err(|e| e.to_string())?,
            );
        } else if let Some(layer) = layers.overlay_layer(layer_number) {
            skipped.net_on_paste(layers, layer_number, net.is_some());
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

/// A pad's number or pin name from its name block, as written. A name of length zero is
/// `Ok(Some(""))`: the file states that the pad has no number. `Ok(None)` without a name block,
/// `Err(())` for a name that is cut short or is not plain text.
fn pad_number(block: &[u8]) -> Result<Option<String>, ()> {
    let Some((&length, rest)) = block.split_first() else {
        return Ok(None);
    };
    let name = rest.get(..usize::from(length)).ok_or(())?;
    let name = std::str::from_utf8(name).map_err(|_| ())?;
    if name.chars().any(char::is_control) {
        return Err(());
    }
    Ok(Some(name.to_string()))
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
) -> Result<Pads, String> {
    let mut items = Vec::new();
    let mut paste = std::collections::BTreeMap::new();
    let mut drawings = Vec::new();
    let mut skipped = Skipped::default();
    let mut middle_own = 0usize;
    let mid_layers: Vec<usize> = MID_LAYERS.filter_map(|n| layers.copper_index(n)).collect();
    let mut inner_outlines = 0usize;
    let mut bottom_unread = 0usize;
    let mut bottom_in_table = 0usize;
    let mut shapes_elsewhere = 0usize;
    let mut unknown_paste = 0usize;
    let mut swapped_slots: Vec<String> = Vec::new();
    let mut below_zero: Vec<String> = Vec::new();
    let mut shifts = Shifts::default();
    let mut unread_slots = 0usize;
    let mut unread_names = 0usize;
    let mut unread_codes = 0usize;
    let mut own_masks = OwnMasks::default();
    let mut openings = Vec::new();
    // Pads on a solder mask layer that state what is not applied to their opening.
    let mut opening_expansions = 0usize;
    let mut opening_shifts = 0usize;
    // The regions that name a pad, by that pad and their layer, each list in the file's order.
    let mut regions_of: std::collections::BTreeMap<(usize, u8), Vec<(usize, &OtherRegion)>> =
        Default::default();
    for (i, region) in pad_regions.iter().enumerate() {
        if let Some(pad) = region.pad_index {
            regions_of
                .entry((pad, region.layer))
                .or_default()
                .push((i, region));
        }
    }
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
            // A pad with a hole stays unread there: no board of ours shows what its hole is.
            let side = layers.mask_side(layer_number);
            if (side.is_some() || layers.draws_pads(layer_number))
                && length(g, 45).is_ok_and(|hole| hole <= 0.0)
            {
                let own = regions_of.get(&(count, layer_number));
                let areas = match own {
                    Some(own) => Some(
                        own.iter()
                            .map(|(_, r)| (r.contour.clone(), r.holes.clone()))
                            .collect(),
                    ),
                    None => drawn_pad(g, layer_table),
                };
                if let Some(areas) = areas {
                    used_regions.extend(own.into_iter().flatten().map(|(i, _)| *i));
                    let Some(side) = side else {
                        drawings.push(PadDrawing {
                            layer: layer_number,
                            areas,
                            owner: components.owner(g),
                        });
                        continue;
                    };
                    let expansion = pad_mask(g).expansion;
                    opening_expansions +=
                        usize::from(expansion.is_some_and(|e| e.iter().any(|&v| v != 0.0)));
                    let mut shift = Shifts::default();
                    shift.read(layer_table, false, false, point(g, 13)?);
                    opening_shifts += shift.left.len();
                    skipped.with_net += usize::from(net.is_some());
                    openings.extend(areas.into_iter().map(|(contour, holes)| {
                        board_model::MaskOpening {
                            side,
                            contour,
                            holes,
                        }
                    }));
                    continue;
                }
            }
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
        // No copper has a size below zero, so such a pad keeps its hole and nothing else.
        let negative = |(x, y): (f64, f64)| x < 0.0 || y < 0.0;
        if sizes.into_iter().any(negative) {
            below_zero.push(format!("({:.3}, {:.3})", at_point.x, at_point.y));
        }
        let sizes = sizes.map(|size| if negative(size) { (0.0, 0.0) } else { size });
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
                span: None,
            });
        }
        let shapes = g.get(49..52).ok_or("pad shapes cut short")?;
        let Some(rotation) = angle(g, 52)? else {
            skipped.bad_angle += 1;
            continue;
        };
        layers.check_record_net(g);
        let number = pad_number(name_block).unwrap_or_else(|()| {
            unread_names += 1;
            None
        });
        // One rule for every pad: the hole turns with the pad, then by its own turn. A plain pad
        // carries the pad's turn in `rotation_deg`; a polygon pad has none, so its hole carries it.
        let polygon_hole = pad_hole.map(|h| h.turned(rotation));
        let plated = hole > 0.0 && g.get(60) == Some(&1);
        let own = pad_mask(g);
        own_masks.count(&own);
        // Every pad that gets this far adds one item.
        unknown_paste += usize::from(
            g.get(PAD_PASTE_MODE_AT)
                .is_some_and(|&mode| mode != PASTE_BY_RULE && mode != MASK_MANUAL),
        );
        if let Some(stated) = pad_paste(g) {
            paste.insert(items.len(), stated);
        }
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
        let rounded = top_corner(layer_table);
        let drawn_by_regions = regions_of.contains_key(&(count, layer_number));
        // The hole stays at the pad's place; its copper may lie beside it.
        let shift = if drawn_by_regions {
            None
        } else {
            let has_copper = size_x > 0.0 && size_y > 0.0;
            shifts.read(layer_table, has_copper, hole > 0.0, at_point)
        };
        let at_copper = shift.map_or(at_point, |by| beside(at_point, by, rotation));
        // Without a hole to keep, the pad is where its copper is.
        let at_item = if hole > 0.0 { at_point } else { at_copper };
        shifts.around_hole += usize::from(shift.is_some() && hole > 0.0 && own.from_hole_edge);
        let mut inner = Vec::new();
        let stack = g.get(PAD_STACK_MODE_AT);
        // A full stack's mid layers have their sizes in block 5, whatever block 4 says.
        let own_table = stack == Some(&FULL_STACK)
            && layer_number == MULTI_LAYER
            && !mid_layers.is_empty()
            && layer_table.get(LAYER_TABLE_SHAPES).is_some()
            && !all_mid_layers_are_the_middle(layer_table, g);
        if middle != top || middle_code != top_code || own_table {
            let read = layer_number == MULTI_LAYER
                && (stack == Some(&TOP_MIDDLE_BOTTOM)
                    || (stack == Some(&FULL_STACK)
                        && all_mid_layers_are_the_middle(layer_table, g)))
                && rounded.is_none()
                && !drawn_by_regions
                && !mid_layers.is_empty()
                && inner_outlines.saturating_add(mid_layers.len()) <= MAX_INNER_OUTLINES;
            match read
                .then(|| middle_copper(middle_code.copied(), middle, at_copper, rotation))
                .flatten()
            {
                Some(copper) => {
                    inner_outlines = inner_outlines.saturating_add(mid_layers.len());
                    inner.extend(mid_layers.iter().map(|&l| (l, copper.clone())));
                }
                None => middle_own += 1,
            }
        }
        // Copper that names this pad from another layer is not joined to it.
        shapes_elsewhere += usize::from(
            regions_of
                .range((count, 0)..=(count, u8::MAX))
                .any(|(&(_, of), _)| of != layer_number && layers.copper_index(of).is_some()),
        );
        // A chamfered or custom pad: its copper is the regions that name this pad.
        if let Some(own_regions) = regions_of.get(&(count, layer_number)) {
            used_regions.extend(own_regions.iter().map(|(i, _)| *i));
            items.push(CopperItem::PolygonPad {
                number,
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
        // `pad-stack-tmb`: a bottom side of its own (bytes 37..45 and the third shape byte) goes on
        // the pad's bottom; a rounded rectangle keeps its corner only in block 5, read for the top.
        let bottom_differs = bottom != top || bottom_code != top_code;
        let octagonal = top_code == Some(&3);
        // Round and rounded rectangle share a code in block 4, so only block 5 can tell the
        // bottom of such a pad apart.
        let ends_differ =
            |(first, last): (usize, usize)| layer_table.get(first) != layer_table.get(last);
        if !bottom_differs
            && layer_number == MULTI_LAYER
            && matches!(
                g.get(PAD_STACK_MODE_AT),
                Some(&TOP_MIDDLE_BOTTOM) | Some(&FULL_STACK)
            )
            && (ends_differ(LAYER_TABLE_SHAPE_ENDS)
                || (rounded.is_some() && ends_differ(LAYER_TABLE_CORNER_ENDS)))
        {
            bottom_in_table += 1;
        }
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
        let shape = match (plain_shape(top_code, rounded, top), top_code) {
            (Some(shape), _) => shape,
            (None, Some(3)) => {
                items.push(CopperItem::PolygonPad {
                    number,
                    net: net.clone(),
                    inner,
                    bottom: match (bottom_differs, bottom_code) {
                        (false, _) => None,
                        (true, Some(3)) => {
                            Some(vec![octagon(at_copper, bottom_x, bottom_y, rotation)])
                        }
                        (true, _) => {
                            bottom_unread += 1;
                            None
                        }
                    },
                    layer,
                    at: at_item,
                    shapes: vec![octagon(at_copper, size_x, size_y, rotation)],
                    hole: polygon_hole,
                    plated,
                    owner: components.owner(g),
                    tented,
                    mask_expansion,
                });
                continue;
            }
            (None, other) => {
                unread_codes = unread_codes.saturating_add(1);
                if unread_codes <= MAX_NAMED_CODES {
                    notes.push(Note {
                        severity: Severity::Warning,
                        message: format!(
                            "a pad at ({:.3}, {:.3}) has shape code {other:?}, not read yet; read \
                             as a rectangle",
                            at_point.x, at_point.y
                        ),
                    });
                }
                PadShape::Rectangle
            }
        };
        if shift.is_some() && hole > 0.0 {
            let outline = |shape, x: f64, y: f64| {
                if x > 0.0 && y > 0.0 {
                    vec![board_model::pad_outline(shape, x, y, at_copper, rotation)]
                } else {
                    Vec::new()
                }
            };
            items.push(CopperItem::PolygonPad {
                number,
                net: net.clone(),
                inner,
                bottom: bottom_shape.map(|s| outline(s, bottom_x, bottom_y)),
                layer,
                at: at_point,
                shapes: outline(shape, size_x, size_y),
                hole: polygon_hole,
                plated,
                owner: components.owner(g),
                tented,
                mask_expansion,
            });
            continue;
        }
        items.push(CopperItem::Pad {
            number,
            net: net.clone(),
            inner,
            bottom: bottom_shape.map(|s| (s, bottom_x, bottom_y)),
            layer,
            at: at_item,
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
    let more = unread_codes.saturating_sub(MAX_NAMED_CODES);
    if more > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "and {more} more pad(s) have a shape code that is not read; the shape is omitted, \
                 and each is read as a rectangle"
            ),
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
    if bottom_in_table > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{bottom_in_table} round or rounded pad(s) have a last layer shape or corner radius that \
                 differs from the first, likely a bottom shape of their own; it is omitted and \
                 the bottom is drawn like the top"
            ),
        });
    }
    if unknown_paste > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{unknown_paste} pad(s) have a solder paste setting of a kind that is not read; \
                 their paste is omitted"
            ),
        });
    }
    if shapes_elsewhere > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{shapes_elsewhere} pad(s) are named by a copper region on a layer other than \
                 their own; the joining is omitted: the pad keeps its plain size and the region \
                 is read as copper on its own"
            ),
        });
    }
    if !swapped_slots.is_empty() {
        let at = some_places(&swapped_slots);
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} pad(s) have a slot hole stored shorter than it is wide, read as the same slot \
                 turned 90 degrees: at {at}",
                swapped_slots.len()
            ),
        });
    }
    if !below_zero.is_empty() {
        let at = some_places(&below_zero);
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{} pad(s) have a copper size below zero, which is omitted; a hole is kept: at {at}",
                below_zero.len()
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
    if unread_names > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{unread_names} pad name(s) could not be read and were omitted; the pads are kept"
            ),
        });
    }
    if opening_expansions > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{opening_expansions} pad(s) on a solder mask layer have a mask expansion of \
                 their own, which is omitted: each opening has the pad's own size"
            ),
        });
    }
    if opening_shifts > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{opening_shifts} pad(s) on a solder mask layer state a shift that we cannot \
                 read for certain; it is omitted, so each opening is centered and may be out of \
                 place"
            ),
        });
    }
    own_masks.into_note(notes);
    shifts.into_notes(notes);
    skipped.into_notes("pad(s)", notes);
    Ok(Pads {
        items,
        paste,
        drawings,
        openings,
    })
}

/// The pads of a board, and what each says about its solder paste, by index into `items`.
#[derive(Debug)]
pub(crate) struct Pads {
    pub items: Vec<CopperItem>,
    pub paste: std::collections::BTreeMap<usize, PadPaste>,
    /// The pads that lie on a layer of drawings.
    pub drawings: Vec<PadDrawing>,
    /// The openings that the pads on a solder mask layer make.
    pub openings: Vec<board_model::MaskOpening>,
}

/// The outer edge of a filled area, and its holes.
type Filled = (Contour, Vec<Contour>);

/// A pad without a hole on a silkscreen, mechanical, or drill layer: no copper, but filled areas.
#[derive(Debug)]
pub(crate) struct PadDrawing {
    /// The layer byte.
    layer: u8,
    areas: Vec<Filled>,
    owner: Option<String>,
}

/// Puts the pads that are drawings into `graphics`, with a note by layer for what a drawing does
/// not keep of a pad.
pub(crate) fn draw_pads(
    drawings: Vec<PadDrawing>,
    layers: &mut CopperLayers,
    graphics: &mut Vec<Graphic>,
    notes: &mut Vec<Note>,
) {
    let mut drawn = std::collections::BTreeMap::<String, usize>::new();
    let mut unread = std::collections::BTreeMap::<String, usize>::new();
    for pad in drawings {
        let label = layers.name(pad.layer);
        let Some(layer) = layers.overlay_layer(pad.layer) else {
            // The file does not name the layer.
            *unread.entry(label).or_default() += 1;
            continue;
        };
        *drawn.entry(label).or_default() += 1;
        graphics.extend(pad.areas.into_iter().map(|(contour, holes)| Graphic::Area {
            layer,
            contour,
            holes,
            owner: pad.owner.clone(),
        }));
    }
    for (layer, count) in drawn {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{count} pad(s) on {layer}, which is not a copper layer, are read as drawings; \
                 the pad number, net, and mask and paste settings of each are omitted"
            ),
        });
    }
    for (layer, count) in unread {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} pad(s) on {layer} not read yet"),
        });
    }
}

/// The pads whose copper does not lie on their hole.
#[derive(Default)]
struct Shifts {
    moved: usize,
    moved_without_hole: usize,
    /// Moved pads whose mask opening is measured from the hole's edge.
    around_hole: usize,
    /// The places of the pads that stay centered, though their file states a shift.
    left: Vec<String>,
}
impl Shifts {
    /// How far a pad's copper lies from the pad's place along the pad's own x and y axes (see the
    /// module notes). `known` is a pad for which a board shows what the shift means.
    fn read(
        &mut self,
        layer_table: &[u8],
        known: bool,
        has_hole: bool,
        at: Point,
    ) -> Option<(f64, f64)> {
        // The one value that all entries of a table have.
        let stated = |table| {
            let bytes: &[u8] = layer_table.get(table).unwrap_or_default();
            let mut entries = (0..bytes.len() / 4).map(|i| length(bytes, i * 4).unwrap_or(0.0));
            let first = entries.next().unwrap_or(0.0);
            entries.all(|v| v == first).then_some(first)
        };
        let shift = stated(LAYER_TABLE_SHIFTS_X).zip(stated(LAYER_TABLE_SHIFTS_Y));
        if shift == Some((0.0, 0.0)) {
            return None;
        }
        if let (Some(by), true) = (shift, known) {
            let moved = if has_hole {
                &mut self.moved
            } else {
                &mut self.moved_without_hole
            };
            *moved += 1;
            return Some(by);
        }
        self.left.push(format!("({:.3}, {:.3})", at.x, at.y));
        None
    }
    fn into_notes(self, notes: &mut Vec<Note>) {
        if self.moved > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} pad(s) have copper that is not centered on their hole; it is read at its \
                     own place",
                    self.moved
                ),
            });
        }
        if self.moved_without_hole > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "{} pad(s) without a hole have copper that is not centered on their position; \
                     they are read at the place of their copper",
                    self.moved_without_hole
                ),
            });
        }
        if self.around_hole > 0 {
            notes.push(Note {
                severity: Severity::Warning,
                message: format!(
                    "{} of the pad(s) that are not centered on their hole have a mask opening \
                     measured from the hole's edge; it is read as an opening around the copper",
                    self.around_hole
                ),
            });
        }
        if !self.left.is_empty() {
            notes.push(Note {
                severity: Severity::Warning,
                message: format!(
                    "{} pad(s) have a shift of their copper that we cannot read for certain; it \
                     is omitted, so the copper is centered and may be out of place: at {}",
                    self.left.len(),
                    some_places(&self.left)
                ),
            });
        }
    }
}

/// The point `x` and `y` along the own axes of a pad turned by `rotation_deg`.
fn beside(at: Point, (x, y): (f64, f64), rotation_deg: f64) -> Point {
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    }
}

/// The first few of a list of places, and how many more there are.
fn some_places(places: &[String]) -> String {
    let more = places.len().saturating_sub(MAX_NAMED_HOLES);
    let mut shown: Vec<String> = places.iter().take(MAX_NAMED_HOLES).cloned().collect();
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    board_model::english_list(&shown, board_model::Conjunction::And)
}

/// The corner radius of a rounded rectangle, in percent of half the shorter side, from block 5.
/// `None` for a pad of any other shape.
fn top_corner(layer_table: &[u8]) -> Option<u8> {
    (layer_table.get(LAYER_TABLE_TOP_SHAPE) == Some(&ROUNDED_RECTANGLE))
        .then(|| layer_table.get(LAYER_TABLE_TOP_CORNER).copied())
        .flatten()
}

/// The shape a pad's shape code names, for a pad of this size. `None` for an octagon (code 3),
/// which [`octagon`] draws, and for a code no board of ours has.
fn plain_shape(code: Option<&u8>, rounded: Option<u8>, size: (f64, f64)) -> Option<PadShape> {
    match (code, rounded) {
        (Some(1), Some(corner)) => Some(PadShape::RoundedRectangle {
            // Percent of half the shorter side, as a share of the whole shorter side.
            radius_ratio: (f64::from(corner) / 200.0).clamp(0.0, 0.5),
        }),
        (Some(1), None) if size.0 == size.1 => Some(PadShape::Round),
        (Some(1), None) => Some(PadShape::Oval),
        (Some(2), _) => Some(PadShape::Rectangle),
        _ => None,
    }
}

/// The outline of a pad on one layer, from its blocks 4 and 5. `None` when they are cut short, or
/// the pad has no size, or its angle or its shape is not one we can read.
fn drawn_pad(g: &[u8], layer_table: &[u8]) -> Option<Vec<Filled>> {
    let at = point(g, 13).ok()?;
    let size = (length(g, 21).ok()?, length(g, 25).ok()?);
    let rotation = angle(g, 52).ok()??;
    if size.0 <= 0.0 || size.1 <= 0.0 {
        return None;
    }
    let code = g.get(49);
    match plain_shape(code, top_corner(layer_table), size) {
        Some(shape) => Some(vec![(
            board_model::pad_outline(shape, size.0, size.1, at, rotation),
            Vec::new(),
        )]),
        None if code == Some(&3) => Some(vec![(octagon(at, size.0, size.1, rotation), Vec::new())]),
        None => None,
    }
}

/// What a pad's geometry block says about its paste (see the module notes). `None` when the
/// block is too short or has a mode that no board of ours shows.
fn pad_paste(g: &[u8]) -> Option<PadPaste> {
    let expansion = length(g, PAD_PASTE_EXPANSION_AT).ok()?;
    match *g.get(PAD_PASTE_MODE_AT)? {
        PASTE_BY_RULE => Some(PadPaste::Rule(expansion)),
        MASK_MANUAL if expansion < PASTE_OFF_BELOW_MM => Some(PadPaste::Off),
        MASK_MANUAL => Some(PadPaste::Own(expansion)),
        _ => None,
    }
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
/// layers and on the other layers [`CopperLayers::overlay_layer`] draws into `graphics`, and those
/// on solder layers into mask openings.
pub(crate) fn arcs(
    data: &[u8],
    layers: &mut CopperLayers,
    components: &Components,
    graphics: &mut Vec<Graphic>,
    mask_openings: &mut Vec<board_model::MaskOpening>,
    notes: &mut Vec<Note>,
) -> Result<Vec<CopperItem>, String> {
    let mut items = Vec::new();
    // On an openly licensed board the split-plane outlines follow the arcs of the pull-back as
    // they follow its tracks, 0.002 from the edge of the line.
    let mut skipped = Skipped {
        plane_lines: true,
        ..Skipped::default()
    };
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
        let flagged = body.get(KEEPOUT_AT) == Some(&KEEPOUT);
        if skipped.keepout(layers, layer_number, flagged, || {
            keepouts::arc(center, radius, start_deg, end_deg, width)
        }) || skipped.on_plane(layers, layer_number)
        {
            continue;
        }
        if let Some(side) = layers.mask_side(layer_number) {
            if width == 0.0 {
                // The center: an arc's ends need its angles, and either places it.
                skipped.bare_on_mask(layers.name(layer_number), center);
                continue;
            }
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
                Some(layer) => {
                    skipped.net_on_paste(layers, layer_number, net.is_some());
                    graphics.push(Graphic::Arc {
                        layer,
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        width,
                        owner: components.owner(body),
                    });
                }
                None => {
                    *skipped
                        .off_copper
                        .entry(layers.off_copper_label(layer_number))
                        .or_default() += 1;
                }
            }
            continue;
        };
        layers.check_record_net(body);
        // No board of ours has an arc of a pour, so its polygon is not looked up.
        skipped.unread_polygon += usize::from(polygon_of(body).is_some());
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
    let (mut partial, mut spans, mut own_sizes) = (0usize, 0usize, 0usize);
    let mut second_expansions = 0usize;
    for body in records(data, VIA_RECORD, "/Vias6/Data", notes)? {
        let at = point(body, 13)?;
        let diameter = length(body, 21)?;
        let drill = length(body, 25)?;
        let ends = body.get(29..31).ok_or("via layers cut short")?;
        own_sizes += usize::from(body.get(VIA_LAYER_DIAMETERS).is_some_and(|sizes| {
            let one = body.get(21..25);
            sizes
                .as_chunks::<4>()
                .0
                .iter()
                .any(|size| Some(size.as_slice()) != one)
        }));
        let mut span = None;
        if let [a, b] = ends {
            if !layers.are_top_and_bottom(*a, *b) {
                // Only a copper layer or a plane with a place in the stack can end a via (not
                // Multi-Layer).
                let stacked = |n: u8| {
                    layers
                        .copper_index(n)
                        .or_else(|| layers.plane_index(n))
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
            let second = body.get(VIA_MASK_SECOND_AT..VIA_MASK_SECOND_AT + 4);
            second_expansions += usize::from(
                body.get(VIA_MASK_SECOND_KIND_AT) == Some(&0)
                    && second.is_some_and(|second| {
                        body.get(VIA_MASK_EXPANSION_AT..VIA_MASK_EXPANSION_AT + 4) != Some(second)
                    }),
            );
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
            span,
        });
        layers.check_record_net(body);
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
    if own_sizes > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{own_sizes} via(s) hold diameters that differ from layer to layer; they are \
                 omitted, and every layer has the via's one diameter"
            ),
        });
    }
    if second_expansions > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{second_expansions} via(s) hold a second solder mask expansion, likely the \
                 bottom's, that differs from the first; it is omitted and both sides have the \
                 first"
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
        let flagged = body.get(KEEPOUT_AT) == Some(&KEEPOUT);
        if skipped.keepout(layers, layer_number, flagged, || {
            Some((closed(&corners), Vec::new()))
        }) || skipped.on_plane(layers, layer_number)
        {
            continue;
        }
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
        layers.check_record_net(body);
        // As for arcs: no board of ours has a fill of a pour.
        skipped.unread_polygon += usize::from(polygon_of(body).is_some());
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
/// a filled silkscreen area (`overlay-region-fill`), and in a read that keeps a design an opening
/// of the paste stencil (`paste`). Any other region is left out with a note.
pub(crate) fn regions(
    others: &[OtherRegion],
    used_by_pads: &std::collections::BTreeSet<usize>,
    layers: &mut CopperLayers,
    graphics: &mut Vec<Graphic>,
    mask_openings: &mut Vec<board_model::MaskOpening>,
    poured_pieces: &mut Vec<(u16, usize)>,
    notes: &mut Vec<Note>,
) -> Vec<CopperItem> {
    let mut items = Vec::new();
    let mut poured = 0usize;
    let mut unresolved_nets = 0usize;
    let mut not_copper: std::collections::BTreeMap<String, usize> = Default::default();
    let mut other_kinds = 0usize;
    let mut on_paste = std::collections::BTreeMap::<String, usize>::new();
    let mut skipped = Skipped::default();
    for (n, region) in others.iter().enumerate() {
        // `cutouts.rs` reads the pour cutouts.
        if used_by_pads.contains(&n) || crate::cutouts::is_cutout(region, layers) {
            continue;
        }
        let layer = layers.copper_index(region.layer);
        if skipped.keepout(layers, region.layer, region.keepout, || {
            (region.kind.as_deref().map(str::trim) == Some("0"))
                .then(|| (region.contour.clone(), region.holes.clone()))
        }) {
            continue;
        }
        match (layer, region.kind.as_deref().map(str::trim)) {
            (Some(layer), Some("0")) => {
                if region.poured {
                    poured += 1;
                    if let Some(polygon) = region.polygon_index {
                        poured_pieces.push((polygon, items.len()));
                    }
                }
                let net = if region.net_index.is_some() {
                    layers.net_index(region.net_index)
                } else if let Some(index) = region.polygon_index {
                    layers.net_of_polygon(index)
                } else {
                    Ok(None)
                };
                layers.check_net(&net);
                let net = net.unwrap_or_else(|()| {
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
            (None, Some("0")) if layers.is_drawing(region.layer) => {
                if let Some(layer) = layers.overlay_layer(region.layer) {
                    skipped.net_on_paste(layers, region.layer, region.net_index.is_some());
                    graphics.push(Graphic::Area {
                        layer,
                        contour: region.contour.clone(),
                        holes: region.holes.clone(),
                        owner: None,
                    });
                } else {
                    // The file does not name the layer.
                    let what = format!("region(s) of KIND 0 on {}", layers.name(region.layer));
                    *not_copper.entry(what).or_default() += 1;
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
            (None, Some("0")) if layer_number::paste_side(region.layer).is_some() => {
                *on_paste.entry(layers.name(region.layer)).or_default() += 1;
            }
            (_, kind) => {
                let what = format!(
                    "region(s) of KIND {} on {}",
                    kind.unwrap_or("?"),
                    layers
                        .kind_label(region.layer)
                        .or_else(|| layers.off_stack_label(region.layer))
                        .unwrap_or_else(|| layers.name(region.layer))
                );
                if let Some(count) = not_copper.get_mut(&what) {
                    *count += 1;
                } else if not_copper.len() < MAX_NAMED_KINDS {
                    not_copper.insert(what, 1);
                } else {
                    other_kinds = other_kinds.saturating_add(1);
                }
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
    if other_kinds > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{other_kinds} region(s) of more kinds than the {MAX_NAMED_KINDS} listed are \
                 omitted"
            ),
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
    skipped.into_notes("region(s)", notes);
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

/// The most characters of a net's name shown for an unreadable region.
const MAX_SHOWN_NET: usize = 100;

/// A Dropped note for the regions whose outline could not be read, with the layer, the net, and
/// the place in the stream of the first ones: this copper is missing from the board.
pub(crate) fn note_unread_regions(
    unread: &UnreadRegions,
    layers: &CopperLayers,
    notes: &mut Vec<Note>,
) {
    if unread.count == 0 {
        return;
    }
    let mut named: Vec<String> = unread
        .first
        .iter()
        .map(|region| {
            format!(
                "region {} ({}{}, {}, byte {}) {}",
                region.record,
                layers.name(region.layer),
                if region.keepout { ", a keepout" } else { "" },
                unread_net(region, layers),
                region.at,
                region.why
            )
        })
        .collect();
    let more = unread.count.saturating_sub(unread.first.len());
    if more > 0 {
        named.push(format!("{more} more"));
    }
    notes.push(Note {
        severity: Severity::Dropped,
        message: format!(
            "/Regions6/Data: {} region(s) could not be read and are omitted: {}",
            unread.count,
            named.join("; ")
        ),
    });
}

/// The net of an unreadable region in words, found as [`regions`] finds it: its own, or its
/// polygon's.
fn unread_net(region: &UnreadRegion, layers: &CopperLayers) -> String {
    let net = if let Some(index) = region.net_index {
        layers.net_name(usize::from(index)).map(Some).ok_or(())
    } else if let Some(index) = region.polygon_index {
        match layers.polygon_nets.get(usize::from(index)) {
            Some(Ok(net)) => Ok(net.as_deref()),
            _ => Err(()),
        }
    } else {
        Ok(None)
    };
    match net {
        Ok(Some(name)) if !name.is_empty() => {
            let shown: String = name.chars().take(MAX_SHOWN_NET).collect();
            format!("net {shown:?}")
        }
        Ok(None) => "no net".to_string(),
        Ok(Some(_)) | Err(()) => "a net that the file does not name".to_string(),
    }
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
            .map(|name| Some(layers.net_copies.copy(name)))
            .ok_or(()),
    }
}

/// The record index of the polygon a record with no net index belongs to.
fn polygon_of(body: &[u8]) -> Option<u16> {
    if read_u16(body, 3) != Some(NO_NET) {
        return None;
    }
    read_u16(body, POLYGON_INDEX_AT).filter(|&index| index != NO_NET)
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

/// Whether block 5 of a pad with a full stack gives every mid layer the middle size and shape of
/// block 4. Which entry is which layer is not read, so only a table that says one thing is used.
fn all_mid_layers_are_the_middle(layer_table: &[u8], geometry: &[u8]) -> bool {
    let all = |table: std::ops::Range<usize>, size: std::ops::Range<usize>| {
        layer_table
            .get(table)
            .zip(geometry.get(size))
            .is_some_and(|(table, size)| {
                table
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|entry| entry.as_slice() == size)
            })
    };
    all(LAYER_TABLE_X_SIZES, 29..33)
        && all(LAYER_TABLE_Y_SIZES, 33..37)
        && layer_table
            .get(LAYER_TABLE_SHAPES)
            .is_some_and(|shapes| shapes.iter().all(|shape| geometry.get(50) == Some(shape)))
}

/// The copper of a pad's middle size on a mid layer, in board coordinates: none when the size is
/// zero, and `None` for a shape code that is not read.
fn middle_copper(
    code: Option<u8>,
    (size_x, size_y): (f64, f64),
    at: Point,
    rotation_deg: f64,
) -> Option<Vec<Contour>> {
    if size_x <= 0.0 || size_y <= 0.0 {
        return Some(Vec::new());
    }
    let contour = match code? {
        1 if size_x == size_y => Hole::Round { diameter: size_x }.outline(at, 0.0),
        1 => Hole::Slot {
            width: size_x.min(size_y),
            length: size_x.max(size_y),
            rotation_deg: if size_x > size_y { 0.0 } else { 90.0 },
        }
        .outline(at, rotation_deg),
        2 => {
            let (sin, cos) = rotation_deg.to_radians().sin_cos();
            let (a, b) = (size_x / 2.0, size_y / 2.0);
            closed(&[(-a, -b), (a, -b), (a, b), (-a, b)].map(|(x, y)| Point {
                x: at.x + x * cos - y * sin,
                y: at.y + x * sin + y * cos,
            }))
        }
        3 => octagon(at, size_x, size_y, rotation_deg),
        _ => return None,
    };
    Some(vec![contour])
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

    /// Copper beside its hole: one shift for all layers is read, along x and y.
    #[test]
    fn a_pad_whose_copper_lies_beside_its_hole() {
        let l = CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER1_NAME=Bottom Layer|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |V9_STACK_LAYER0_LAYERID=16777217|V9_STACK_LAYER1_LAYERID=16842751\
             |LAYER1NAME=Top Layer|LAYER32NAME=Bottom Layer|LAYER74NAME=Multi-Layer",
        ));
        let units = |mm: f64| ((mm / MM_PER_UNIT).round() as i32).to_le_bytes();
        // `shape` codes of the top and the bottom, and the tables of x and y shifts.
        let pad = |layer: u8, turn: f64, shape: [u8; 2], first: [f64; 32], second: [f64; 32]| {
            let mut g = vec![0u8; 130];
            g[0] = layer;
            g[3..5].copy_from_slice(&NO_NET.to_le_bytes());
            g[7..9].copy_from_slice(&NO_COMPONENT_INDEX.to_le_bytes());
            g[13..17].copy_from_slice(&units(20.0));
            g[17..21].copy_from_slice(&units(15.0));
            for at in (21..45).step_by(8) {
                g[at..at + 4].copy_from_slice(&units(1.6));
                g[at + 4..at + 8].copy_from_slice(&units(2.8));
            }
            let hole = if layer == MULTI_LAYER { 0.9 } else { 0.0 };
            g[45..49].copy_from_slice(&units(hole));
            g[49..52].copy_from_slice(&[shape[0], shape[0], shape[1]]);
            g[52..60].copy_from_slice(&turn.to_le_bytes());
            g[60] = 1;
            g[PAD_PASTE_MODE_AT] = PASTE_BY_RULE;
            let mut table = vec![0u8; 651];
            for (i, (x, y)) in first.into_iter().zip(second).enumerate() {
                table[275 + 4 * i..279 + 4 * i].copy_from_slice(&units(x));
                table[403 + 4 * i..407 + 4 * i].copy_from_slice(&units(y));
            }
            let mut data = vec![PAD_RECORD];
            for block in 0..PAD_BLOCKS {
                let body: &[u8] = match block {
                    PAD_GEOMETRY_BLOCK => &g,
                    PAD_LAYER_TABLE_BLOCK => &table,
                    _ => &[],
                };
                data.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
                data.extend_from_slice(body);
            }
            let mut notes = Vec::new();
            let mut items = pads(
                &data,
                &l,
                &Components::default(),
                &[],
                &mut Default::default(),
                &mut Vec::new(),
                &mut notes,
            )
            .unwrap()
            .items;
            assert_eq!(items.len(), 1);
            let said = |text: &str| notes.iter().any(|n| n.message.contains(text));
            (
                items.remove(0),
                said("own place") || said("place of their copper"),
                said("cannot read for certain"),
            )
        };
        let middle = |contour: &Contour| {
            let ends = contour.segments.iter().flat_map(|s| match *s {
                Segment::Line { from, to } => vec![from, to],
                Segment::Arc { center, .. } => vec![center],
            });
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in ends {
                lo = [lo[0].min(p.x), lo[1].min(p.y)];
                hi = [hi[0].max(p.x), hi[1].max(p.y)];
            }
            [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
        };
        let same = [0.6; 32];
        // Oval, rectangle, and octagon, at several turns.
        for shape in 1..=3u8 {
            for (turn, x, y) in [
                (0.0, 20.0, 15.6),
                (90.0, 19.4, 15.0),
                (180.0, 20.0, 14.4),
                (270.0, 20.6, 15.0),
                (30.0, 19.7, 15.519_615),
            ] {
                let (item, moved, left) = pad(MULTI_LAYER, turn, [shape; 2], [0.0; 32], same);
                assert!(moved && !left);
                let CopperItem::PolygonPad {
                    at,
                    shapes,
                    bottom: None,
                    hole: Some(Hole::Round { diameter }),
                    ..
                } = item
                else {
                    panic!("{item:?}");
                };
                assert!((at.x - 20.0).abs() < 0.001 && (at.y - 15.0).abs() < 0.001);
                assert!((diameter - 0.9).abs() < 0.001);
                let [contour] = shapes.as_slice() else {
                    panic!("{shapes:?}");
                };
                let [mx, my] = middle(contour);
                assert!(
                    (mx - x).abs() < 0.001 && (my - y).abs() < 0.001,
                    "{shape} {turn}: {mx} {my}"
                );
            }
        }
        // The bottom has a shape of its own, at the same shift.
        let (item, ..) = pad(MULTI_LAYER, 0.0, [2, 1], [0.0; 32], same);
        let CopperItem::PolygonPad {
            shapes,
            bottom: Some(bottom),
            ..
        } = item
        else {
            panic!("{item:?}");
        };
        assert_ne!(shapes, bottom);
        assert!((middle(&bottom[0])[1] - 15.6).abs() < 0.001);
        // No shift: a plain pad, and nothing to say.
        let (item, moved, left) = pad(MULTI_LAYER, 0.0, [1; 2], [0.0; 32], [0.0; 32]);
        assert!(matches!(item, CopperItem::Pad { .. }) && !moved && !left);
        // Both axes, turned with the pad.
        let (item, moved, left) = pad(MULTI_LAYER, 90.0, [2; 2], [0.3; 32], same);
        let CopperItem::PolygonPad { shapes, .. } = item else {
            panic!("{item:?}");
        };
        let [mx, my] = middle(&shapes[0]);
        assert!((mx - 19.4).abs() < 0.001 && (my - 15.3).abs() < 0.001);
        assert!(moved && !left);
        // Without a hole: a plain pad at the place of its copper, the same on both sides.
        for layer in [1, 32] {
            let (item, moved, left) = pad(layer, 90.0, [2; 2], [0.3; 32], same);
            let CopperItem::Pad { at, .. } = item else {
                panic!("{item:?}");
            };
            assert!((at.x - 19.4).abs() < 0.001 && (at.y - 15.3).abs() < 0.001);
            assert!(moved && !left);
        }
        // What no board shows for certain: layers that differ.
        let mut one = same;
        one[31] = 0.0;
        for (layer, first, second) in [
            (MULTI_LAYER, one, same),
            (MULTI_LAYER, [0.0; 32], one),
            (1, [0.0; 32], one),
        ] {
            let (item, moved, left) = pad(layer, 90.0, [1; 2], first, second);
            let CopperItem::Pad { at, .. } = item else {
                panic!("{item:?}");
            };
            assert!((at.x - 20.0).abs() < 0.001 && (at.y - 15.0).abs() < 0.001);
            assert!(!moved && left);
        }
    }

    /// A pad whose copper has a size below zero keeps its hole, has no copper, and is named.
    #[test]
    fn a_pad_with_a_size_below_zero_keeps_only_its_hole() {
        let l = CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER1_NAME=Bottom Layer|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |V9_STACK_LAYER0_LAYERID=16777217|V9_STACK_LAYER1_LAYERID=16842751\
             |LAYER1NAME=Top Layer|LAYER32NAME=Bottom Layer|LAYER74NAME=Multi-Layer",
        ));
        let pad = |size: f64| {
            let units = |mm: f64| ((mm / MM_PER_UNIT).round() as i32).to_le_bytes();
            let mut g = vec![0u8; 130];
            g[0] = MULTI_LAYER;
            g[3..5].copy_from_slice(&NO_NET.to_le_bytes());
            g[7..9].copy_from_slice(&NO_COMPONENT_INDEX.to_le_bytes());
            g[13..17].copy_from_slice(&units(20.0));
            g[17..21].copy_from_slice(&units(15.0));
            for at in (21..45).step_by(4) {
                g[at..at + 4].copy_from_slice(&units(size));
            }
            g[45..49].copy_from_slice(&units(3.0));
            g[49..52].copy_from_slice(&[1, 1, 1]);
            g[PAD_PASTE_MODE_AT] = PASTE_BY_RULE;
            let mut data = vec![PAD_RECORD];
            for block in 0..PAD_BLOCKS {
                let body: &[u8] = if block == PAD_GEOMETRY_BLOCK { &g } else { &[] };
                data.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
                data.extend_from_slice(body);
            }
            let mut notes = Vec::new();
            let items = pads(
                &data,
                &l,
                &Components::default(),
                &[],
                &mut Default::default(),
                &mut Vec::new(),
                &mut notes,
            )
            .unwrap()
            .items;
            (items, notes)
        };
        for (size, kept) in [(4.0, 4.0), (0.0, 0.0), (-1.0, 0.0)] {
            let (items, notes) = pad(size);
            let [CopperItem::Pad {
                size_x,
                size_y,
                hole: Some(Hole::Round { diameter }),
                ..
            }] = items.as_slice()
            else {
                panic!("{items:?}");
            };
            assert!((size_x - kept).abs() < 0.001 && (size_y - kept).abs() < 0.001);
            assert!((diameter - 3.0).abs() < 0.001);
            let named = notes.iter().any(|n| {
                n.message.contains("size below zero") && n.message.contains("(20.000, 15.000)")
            });
            assert_eq!(named, size < 0.0, "{notes:?}");
        }
    }

    #[test]
    fn a_pad_name_is_kept_as_written_or_reported() {
        assert_eq!(pad_number(b"\x021A"), Ok(Some("1A".into())));
        assert_eq!(pad_number(b"\x00"), Ok(Some(String::new())));
        assert_eq!(pad_number(b""), Ok(None));
        // Cut short, not UTF-8, and a control character.
        for block in [b"\x031A".as_slice(), b"\x01\xff", b"\x01\n"] {
            assert_eq!(pad_number(block), Err(()), "{block:?}");
        }
    }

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

    /// A pad record written by hand: a free round pad 1.600 mm across at (20, 15), without a
    /// hole, on layer byte `layer`.
    fn round_pad(layer: u8) -> Vec<u8> {
        let units = |mm: f64| ((mm / MM_PER_UNIT).round() as i32).to_le_bytes();
        let mut g = vec![0u8; 130];
        g[0] = layer;
        g[3..5].copy_from_slice(&NO_NET.to_le_bytes());
        g[7..9].copy_from_slice(&NO_COMPONENT_INDEX.to_le_bytes());
        g[13..17].copy_from_slice(&units(20.0));
        g[17..21].copy_from_slice(&units(15.0));
        for at in (21..45).step_by(4) {
            g[at..at + 4].copy_from_slice(&units(1.6));
        }
        g[49..52].copy_from_slice(&[1, 1, 1]);
        g[PAD_PASTE_MODE_AT] = PASTE_BY_RULE;
        let mut data = vec![PAD_RECORD];
        for block in 0..PAD_BLOCKS {
            let body: &[u8] = if block == PAD_GEOMETRY_BLOCK { &g } else { &[] };
            data.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
            data.extend_from_slice(body);
        }
        data
    }

    #[test]
    fn a_pad_on_a_solder_mask_layer_is_an_opening_on_its_side() {
        let mut data = round_pad(37);
        data.extend(round_pad(38));
        let mut notes = Vec::new();
        let read = pads(
            &data,
            &top_only(),
            &Components::default(),
            &[],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        assert!(read.items.is_empty() && read.drawings.is_empty());
        assert!(notes.is_empty(), "{notes:?}");
        let [top, bottom] = read.openings.as_slice() else {
            panic!("{:?}", read.openings)
        };
        assert_eq!((top.side, bottom.side), (Side::Top, Side::Bottom));
        let round = board_model::pad_outline(
            PadShape::Round,
            read_mm(1.6),
            read_mm(1.6),
            Point {
                x: read_mm(20.0),
                y: read_mm(15.0),
            },
            0.0,
        );
        assert_eq!(top.contour, round);
        assert_eq!(bottom.contour, round);
    }

    /// A length as the file's whole units give it back.
    fn read_mm(mm: f64) -> f64 {
        f64::from((mm / MM_PER_UNIT).round() as i32) * MM_PER_UNIT
    }

    fn top_only() -> CopperLayers {
        CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER0_LAYERID=16777217|V9_STACK_LAYER1_LAYERID=16842751\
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
        .unwrap()
        .items;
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
        // Top, bottom (which only the stack names), and Multi-Layer.
        assert_eq!(l.layers.len(), 3);
        assert_eq!(l.copper_index(1), Some(0));
        assert_eq!(l.layers[0].side, Some(Side::Top));
        assert_eq!(l.copper_index(32), Some(1));
        assert_eq!(l.layers[1].name, "Bottom Layer");
        assert_eq!(l.copper_index(74), Some(2));
        assert_eq!(l.copper_index(33), None);
        assert_eq!(l.name(33), "Top Overlay");
        assert_eq!(l.name(99), "layer 99");
    }

    /// The middle layer has no thickness we can read, so its place in the stack is not known. The
    /// layer that stands for all copper is known by its number, whatever its name is.
    #[test]
    fn copper_without_a_place_is_not_all_copper() {
        let l = CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER0_LAYERID=16777217\
             |V9_STACK_LAYER1_NAME=Signal|V9_STACK_LAYER1_COPTHICK=unknown\
             |V9_STACK_LAYER1_LAYERID=16777218\
             |V9_STACK_LAYER2_NAME=Bottom Layer|V9_STACK_LAYER2_COPTHICK=1.4mil\
             |V9_STACK_LAYER2_LAYERID=16842751|LAYER74NAME=Every Layer",
        ));
        assert_eq!(l.unplaced, [l.copper_index(2).unwrap()]);
        assert_eq!(
            l.layers[l.copper_index(MULTI_LAYER).unwrap()].position,
            None
        );
        assert!(top_only().unplaced.is_empty());
    }

    /// The number decides, whatever the names say: here they cross, repeat, or are empty.
    #[test]
    fn copper_is_matched_by_its_number_and_never_by_its_name() {
        let stack = |names: [&str; 4]| {
            let [top, plane, signal, bottom] = names;
            CopperLayers::new(&board(&format!(
                "|V9_STACK_LAYER0_NAME={top}|V9_STACK_LAYER0_COPTHICK=1mil\
                 |V9_STACK_LAYER0_LAYERID=16777217\
                 |V9_STACK_LAYER1_NAME={plane}|V9_STACK_LAYER1_COPTHICK=1mil\
                 |V9_STACK_LAYER1_LAYERID=16842753|V9_STACK_LAYER1_PULLBACKDISTANCE=20mil\
                 |V9_STACK_LAYER2_NAME={signal}|V9_STACK_LAYER2_COPTHICK=1mil\
                 |V9_STACK_LAYER2_LAYERID=16777218\
                 |V9_STACK_LAYER3_NAME={bottom}|V9_STACK_LAYER3_COPTHICK=1mil\
                 |V9_STACK_LAYER3_LAYERID=16842751\
                 |LAYER1NAME={top}|LAYER2NAME={signal}|LAYER3NAME={plane}|LAYER32NAME={bottom}\
                 |LAYER39NAME={plane}|LAYER40NAME={signal}|LAYER74NAME=Multi-Layer"
            )))
        };
        for names in [
            ["Top Layer", "Mid Layer 1", "Mid Layer 2", "Bottom Layer"],
            ["Copper", "Copper", "Copper", "Copper"],
            ["", "", "", ""],
            ["Multi-Layer", "Top Overlay", "Keep-Out Layer", "Top Solder"],
        ] {
            let l = stack(names);
            let depth = |index: usize| l.layers[index].position.unwrap().depth;
            // Bytes 1, 2, 32, 39, and 74; not the unused bytes 3 and 40.
            assert_eq!(l.layers.len(), 5, "{names:?}");
            for (number, index, mils) in [(1, 0, 0.0), (2, 1, 2.0), (32, 2, 3.0)] {
                assert_eq!(l.copper_index(number), Some(index), "{names:?}");
                assert!((depth(index) - mils * 0.0254).abs() < 1e-9, "{names:?}");
            }
            assert_eq!(l.plane_index(39), Some(3), "{names:?}");
            assert!((depth(3) - 0.0254).abs() < 1e-9, "{names:?}");
            assert!((l.pull_back(3).unwrap() - 0.508).abs() < 1e-9);
            assert_eq!(l.pull_back(1), None);
            assert_eq!((l.copper_index(3), l.plane_index(40)), (None, None));
            assert_eq!(
                [0, 1, 2, 3, 4].map(|i| l.layers[i].side),
                [Some(Side::Top), None, Some(Side::Bottom), None, None]
            );
        }
        assert_eq!(stack([""; 4]).layers[3].name, "layer 39");
        assert_eq!(
            stack(["T", "A", "B", "U"]).off_stack_label(40).as_deref(),
            Some("B (internal plane 2, not in the layer stack)")
        );
    }

    /// Copper of the stack without a number, or with one that another record has, is no layer.
    #[test]
    fn copper_without_a_number_of_its_own_is_left_out_with_a_note() {
        let l = CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=A|V9_STACK_LAYER0_COPTHICK=1mil\
             |V9_STACK_LAYER0_LAYERID=16777217\
             |V9_STACK_LAYER1_NAME=B|V9_STACK_LAYER1_COPTHICK=1mil\
             |V9_STACK_LAYER2_NAME=C|V9_STACK_LAYER2_COPTHICK=1mil\
             |V9_STACK_LAYER2_LAYERID=16777217\
             |LAYER1NAME=A|LAYER2NAME=B|LAYER3NAME=C",
        ));
        assert_eq!(l.layers.len(), 1);
        let mut notes = Vec::new();
        l.note_unnumbered(&mut notes);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(notes[0].severity, Severity::Dropped);
        assert_eq!(
            notes[0].message,
            "2 copper layer(s) of the stack left out, with no layer number of their own: \"B\" \
             and \"C\""
        );
        let mut notes = Vec::new();
        top_only().note_unnumbered(&mut notes);
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn a_mask_line_of_width_zero_is_omitted_with_a_note_and_the_rest_is_read() {
        let body = |body: &mut Vec<u8>| {
            body[0] = 37;
            body[3..5].copy_from_slice(&NO_NET.to_le_bytes());
        };
        let mut layers = top_only();
        let (mut graphics, mut openings, mut notes) = (Vec::new(), Vec::new(), Vec::new());
        let items = tracks(
            &record(TRACK_RECORD, 33, body),
            &mut layers,
            &Components::default(),
            &mut graphics,
            &mut openings,
            &mut notes,
        )
        .unwrap();
        assert!(items.is_empty());
        let items = arcs(
            &record(ARC_RECORD, 45, body),
            &mut layers,
            &Components::default(),
            &mut graphics,
            &mut openings,
            &mut notes,
        )
        .unwrap();
        assert!(items.is_empty() && graphics.is_empty() && openings.is_empty());
        let [track, arc] = notes.as_slice() else {
            panic!("{notes:?}")
        };
        for (note, what) in [(track, "1 track(s)"), (arc, "1 arc(s)")] {
            assert_eq!(note.severity, Severity::Dropped);
            for words in [what, "width of zero", "omitted", "(0.000, 0.000)"] {
                assert!(note.message.contains(words), "{words}: {}", note.message);
            }
        }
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
             |V9_STACK_LAYER0_LAYERID=16777217|V9_STACK_LAYER1_LAYERID=16842751\
             |V9_STACK_LAYER1_NAME=Bottom Layer|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |LAYER1NAME=Top Layer|LAYER32NAME=Bottom Layer|LAYER74NAME=Multi-Layer",
        ))
    }

    /// A Top-Middle-Bottom pad on a board with two mid layers and a plane: square 1.500 at the
    /// top and bottom, round 1.500 in the middle, hole 1.000. Each mid layer has the round
    /// middle, and the plane has no ring of the pad.
    #[test]
    fn a_middle_size_is_the_copper_of_the_mid_layers() {
        let l = CopperLayers::new(&board(
            "|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
             |V9_STACK_LAYER1_NAME=Mid 1|V9_STACK_LAYER1_COPTHICK=1.4mil\
             |V9_STACK_LAYER2_NAME=Plane|V9_STACK_LAYER2_COPTHICK=1.4mil\
             |V9_STACK_LAYER3_NAME=Mid 2|V9_STACK_LAYER3_COPTHICK=1.4mil\
             |V9_STACK_LAYER4_NAME=Bottom Layer|V9_STACK_LAYER4_COPTHICK=1.4mil\
             |V9_STACK_LAYER0_LAYERID=16777217|V9_STACK_LAYER1_LAYERID=16777218\
             |V9_STACK_LAYER2_LAYERID=16842753|V9_STACK_LAYER3_LAYERID=16777219\
             |V9_STACK_LAYER4_LAYERID=16842751\
             |LAYER1NAME=Top Layer|LAYER2NAME=Mid 1|LAYER3NAME=Mid 2|LAYER39NAME=Plane\
             |LAYER32NAME=Bottom Layer|LAYER74NAME=Multi-Layer",
        ));
        // `table`: the size and shape block 5 gives the last mid layer of a full stack.
        let pad = |mode: u8, middle_code: u8, table: Option<(f64, u8)>| {
            let units = |mm: f64| ((mm / MM_PER_UNIT).round() as i32).to_le_bytes();
            let mut g = vec![0u8; 130];
            g[0] = MULTI_LAYER;
            g[3..5].copy_from_slice(&NO_NET.to_le_bytes());
            g[7..9].copy_from_slice(&NO_COMPONENT_INDEX.to_le_bytes());
            g[13..17].copy_from_slice(&units(20.0));
            g[17..21].copy_from_slice(&units(15.0));
            for at in (21..45).step_by(4) {
                g[at..at + 4].copy_from_slice(&units(1.5));
            }
            g[45..49].copy_from_slice(&units(1.0));
            g[49..52].copy_from_slice(&[2, middle_code, 2]);
            g[60] = 1;
            g[PAD_STACK_MODE_AT] = mode;
            g[PAD_PASTE_MODE_AT] = PASTE_BY_RULE;
            let mut sizes = Vec::new();
            if let Some((last, code)) = table {
                for _ in 0..2 {
                    sizes.extend(units(1.5).repeat(28));
                    sizes.extend(units(last));
                }
                sizes.extend([middle_code; 28]);
                sizes.push(code);
            }
            let mut data = vec![PAD_RECORD];
            for block in 0..PAD_BLOCKS {
                let body: &[u8] = match block {
                    PAD_GEOMETRY_BLOCK => &g,
                    PAD_LAYER_TABLE_BLOCK => &sizes,
                    _ => &[],
                };
                data.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
                data.extend_from_slice(body);
            }
            let mut notes = Vec::new();
            let items = pads(
                &data,
                &l,
                &Components::default(),
                &[],
                &mut Default::default(),
                &mut Vec::new(),
                &mut notes,
            )
            .unwrap()
            .items;
            let [CopperItem::Pad { shape, inner, .. }] = items.as_slice() else {
                panic!("{items:?}");
            };
            assert_eq!(*shape, PadShape::Rectangle);
            (inner.clone(), notes)
        };
        let (inner, notes) = pad(TOP_MIDDLE_BOTTOM, 1, None);
        assert!(notes.is_empty(), "{notes:?}");
        let names: Vec<&str> = inner
            .iter()
            .map(|(layer, _)| l.layers[*layer].name.as_str())
            .collect();
        assert_eq!(names, ["Mid 1", "Mid 2"]);
        for (_, copper) in &inner {
            let [contour] = copper.as_slice() else {
                panic!("{copper:?}");
            };
            for segment in &contour.segments {
                let Segment::Arc { center, radius, .. } = segment else {
                    panic!("{contour:?}");
                };
                assert!((center.x - 20.0).abs() < 0.001 && (center.y - 15.0).abs() < 0.001);
                assert!((radius - 0.75).abs() < 0.001, "{radius}");
            }
        }
        // A full stack is read when its table gives every mid layer the middle of block 4.
        let (inner, notes) = pad(FULL_STACK, 1, Some((1.5, 1)));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(inner.len(), 2);
        for table in [Some((1.2, 1)), Some((1.5, 2)), None] {
            let (inner, notes) = pad(FULL_STACK, 1, table);
            assert!(inner.is_empty(), "{inner:?}");
            assert!(notes[0].message.contains("a middle size or shape"));
        }
        // The same middle has nothing to say in another stack mode, nor has an unknown shape.
        for (mode, code) in [(0, 1), (TOP_MIDDLE_BOTTOM, 9)] {
            let (inner, notes) = pad(mode, code, None);
            assert!(inner.is_empty(), "{inner:?}");
            assert!(notes[0].message.contains("a middle size or shape"));
        }
    }

    #[test]
    fn a_middle_shape_turns_with_its_pad() {
        let at = Point { x: 10.0, y: 5.0 };
        assert_eq!(middle_copper(Some(1), (0.0, 1.0), at, 0.0), Some(vec![]));
        assert_eq!(middle_copper(Some(7), (1.0, 1.0), at, 0.0), None);
        // 2.000 x 1.000 turned 90 degrees reaches 0.500 to the side and 1.000 up.
        for code in [2, 3] {
            let copper = middle_copper(Some(code), (2.0, 1.0), at, 90.0).unwrap();
            let reach = copper[0].segments.iter().fold((0.0f64, 0.0f64), |m, s| {
                let Segment::Line { from, .. } = s else {
                    panic!("{s:?}");
                };
                (m.0.max(from.x - at.x), m.1.max(from.y - at.y))
            });
            assert!((reach.0 - 0.5).abs() < 0.001 && (reach.1 - 1.0).abs() < 0.001);
        }
        // An oval 1.000 x 2.000 has its round ends 0.500 above and below the center.
        let oval = middle_copper(Some(1), (1.0, 2.0), at, 0.0).unwrap();
        for segment in &oval[0].segments {
            if let Segment::Arc { center, radius, .. } = segment {
                assert!((center.x - 10.0).abs() < 0.001 && (radius - 0.5).abs() < 0.001);
                assert!(((center.y - 5.0).abs() - 0.5).abs() < 0.001);
            }
        }
    }

    /// `four-layer-planes`: one split line on Layer 2 at x = 25, 0.5 wide. The four pull-back
    /// tracks of each plane are not split lines.
    #[test]
    fn a_split_line_is_told_from_the_pull_back() -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Read;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards/four-layer-planes.PcbDoc");
        let mut file = cfb::open(path)?;
        let mut stream = |name: &str| -> std::io::Result<Vec<u8>> {
            let mut data = Vec::new();
            file.open_stream(name)?.read_to_end(&mut data)?;
            Ok(data)
        };
        let layers = CopperLayers::new(&crate::board::board_record(&stream("/Board6/Data")?)?);
        let lines = plane_lines(Some(&stream("/Tracks6/Data")?), None, &layers)?;
        let [line] = lines.as_slice() else {
            panic!("{lines:?}");
        };
        assert_eq!(layers.layers[line.layer].name, "Layer 2");
        assert!((line.width - 0.5).abs() < 0.001, "{line:?}");
        let Segment::Line { from, to } = line.segment else {
            panic!("{line:?}");
        };
        assert!((from.x - 25.0).abs() < 0.001 && (to.x - 25.0).abs() < 0.001);
        Ok(())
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
    fn a_fill_that_names_a_polygon_is_noted() {
        let data = record(FILL_RECORD, 46, |b| {
            b[0] = 1;
            b[3..5].copy_from_slice(&NO_NET.to_le_bytes());
            b[5..7].copy_from_slice(&0u16.to_le_bytes());
        });
        let (mut graphics, mut openings, mut notes) = (Vec::new(), Vec::new(), Vec::new());
        let items = fills(
            &data,
            &mut top_only(),
            &Components::default(),
            &mut graphics,
            &mut openings,
            &mut notes,
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert!(
            notes
                .iter()
                .any(|n| n.message.contains("belong to a polygon")),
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

    /// We reuse the saved CC0 primitives and change only the layer byte of each in memory. This tests
    /// routing, without claiming an Altium-drawn solder track fixture.
    #[test]
    fn solder_primitives_become_openings_on_their_side() -> Result<(), Box<dyn std::error::Error>> {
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
            for (number, side) in [(37, Side::Top), (38, Side::Bottom)] {
                let mut layers = top_only();
                // The one record: a type byte, a `u32` length, and the body, whose byte 0 is
                // the layer.
                data[5] = number;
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

    /// A pad on Top Overlay whose shape is a region with a hole is drawn with that hole.
    #[test]
    fn a_pad_that_is_a_drawing_keeps_the_holes_of_its_regions() {
        let square = |from: f64, to: f64| {
            closed(&[
                Point { x: from, y: from },
                Point { x: to, y: from },
                Point { x: to, y: to },
                Point { x: from, y: to },
            ])
        };
        let mut data = turned_slot_pad(5.0, 1, 0.0, 0.0);
        let geometry = 1 + 4 * PAD_GEOMETRY_BLOCK + 4;
        data[geometry] = 33;
        data[geometry + 45..geometry + 49].fill(0);
        let regions = [OtherRegion {
            layer: 33,
            net_index: None,
            polygon_index: None,
            kind: Some("0".into()),
            poured: false,
            contour: square(0.0, 9.0),
            holes: vec![square(3.0, 6.0)],
            keepout: false,
            // Pads count from 1.
            pad_index: Some(1),
        }];
        let mut layers = top_only();
        layers.mechanical = true;
        let read = pads(
            &data,
            &layers,
            &Components::default(),
            &regions,
            &mut std::collections::BTreeSet::new(),
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .unwrap();
        let mut graphics = Vec::new();
        draw_pads(read.drawings, &mut layers, &mut graphics, &mut Vec::new());
        assert_eq!(graphics.len(), 1, "{graphics:?}");
        let Graphic::Area { contour, holes, .. } = &graphics[0] else {
            panic!("{graphics:?}");
        };
        assert_eq!(*contour, square(0.0, 9.0));
        assert_eq!(*holes, [square(3.0, 6.0)]);
    }

    /// Each pad gets the regions that name it on its own layer, in the file's order.
    #[test]
    fn regions_go_to_the_pad_they_name() {
        let corner = |x: f64| {
            closed(&[
                Point { x, y: 0.0 },
                Point { x: x + 1.0, y: 0.0 },
                Point { x, y: 1.0 },
            ])
        };
        let region = |pad: usize, layer: u8, x: f64| OtherRegion {
            layer,
            net_index: None,
            polygon_index: None,
            kind: Some("0".into()),
            poured: false,
            contour: corner(x),
            holes: Vec::new(),
            keepout: false,
            pad_index: Some(pad),
        };
        let regions = [
            region(3, 74, 10.0),
            region(1, 74, 20.0),
            region(3, 74, 30.0),
            region(2, 1, 40.0),
            region(9, 74, 50.0),
        ];
        let data = turned_slot_pad(5.0, 1, 0.0, 0.0).repeat(3);
        let mut used = std::collections::BTreeSet::new();
        let items = pads(
            &data,
            &top_only(),
            &Components::default(),
            &regions,
            &mut used,
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .unwrap()
        .items;
        let shapes: Vec<Option<Vec<Contour>>> = items
            .iter()
            .map(|item| match item {
                CopperItem::PolygonPad { shapes, .. } => Some(shapes.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            shapes,
            [
                Some(vec![corner(20.0)]),
                None,
                Some(vec![corner(10.0), corner(30.0)])
            ]
        );
        assert_eq!(used.into_iter().collect::<Vec<_>>(), [0, 1, 2]);
    }

    #[test]
    fn many_pads_with_an_unread_shape_code_share_a_note() {
        let data = turned_slot_pad(5.0, 77, 0.0, 0.0).repeat(MAX_NAMED_CODES + 5);
        let mut notes = Vec::new();
        let read = pads(
            &data,
            &top_only(),
            &Components::default(),
            &[],
            &mut Default::default(),
            &mut Vec::new(),
            &mut notes,
        )
        .unwrap();
        assert_eq!(read.items.len(), MAX_NAMED_CODES + 5);
        let said = |what: &str| notes.iter().filter(|n| n.message.contains(what)).count();
        assert_eq!(said("has shape code"), MAX_NAMED_CODES, "{notes:?}");
        assert_eq!(said("and 5 more pad(s) have a shape code"), 1, "{notes:?}");
    }

    #[test]
    fn regions_of_many_kinds_share_a_note() {
        let regions: Vec<OtherRegion> = (0..MAX_NAMED_KINDS + 7)
            .map(|n| OtherRegion {
                layer: 1,
                net_index: None,
                polygon_index: None,
                kind: Some(format!("k{n}")),
                poured: false,
                contour: closed(&[]),
                holes: Vec::new(),
                keepout: false,
                pad_index: None,
            })
            .collect();
        let mut notes = Vec::new();
        let items = super::regions(
            &regions,
            &Default::default(),
            &mut top_only(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut notes,
        );
        assert!(items.is_empty());
        assert_eq!(notes.len(), MAX_NAMED_KINDS + 1);
        assert!(notes
            .iter()
            .any(|n| n.message.starts_with("7 region(s) of more kinds")));
    }

    #[test]
    fn copies_of_net_names_stop_at_the_limit() {
        let mut layers = top_only();
        layers.nets = vec!["GND".into()];
        layers.net_copies = NameCopies::within(6);
        assert_eq!(layers.net_index(Some(0)), Ok(Some("GND".into())));
        assert_eq!(
            polygon_net(&board("|NET=0"), &layers),
            Ok(Some("GND".into()))
        );
        assert!(layers.net_copies.check().is_ok());
        let _ = layers.net_index(Some(0));
        assert!(layers.net_copies.check().is_err());
    }
}
