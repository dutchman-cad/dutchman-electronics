# KiCad support

We read `.kicad_pcb` files saved by KiCad 4 through 10, as listed in
[our format table](../../README.md#formats); [boards of KiCad 4 and 5](#boards-of-kicad-4-and-5) have their own section. See the [label definitions](README.md).
We have KiCad 10.0.8 exports of our test boards. Our comparisons with those exports were withdrawn, because the tool that ran them depended on OpenCascade and Shapely, which this project no longer uses. We withdrew every pass and fail count, boundary difference, and measured height. Independent checks will return later using SolidCraft's own tools. The [layer comparison][layers] page says what stays.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read exactly | Tracks, arcs, pads, polygon pads, vias, and saved zone fills keep their explicit net names. Missing net links remain unspecified, except on KiCad 10 boards where only pads and zones lack one: [those are on no net](../neutral-format/adapters.md#copper-on-no-net). See the [net regressions](../../crates/kicad-pcb/tests/boards.rs). |
| Net classes and board minimums | Read in part | A KiCad 4 or 5 board holds them itself. For newer boards, `convert` reads them from the project file (`.kicad_pro`): each class's clearance, track width, via diameter, via drill, pair width, and pair gap, its nets, the minimums, and the check severities. Excluded violations are not read. Custom rules are noted, not converted, and some regular-expression patterns match only as wildcards. See [the project file](../neutral-format/kicad-writer.md#reading-a-kicad-project). |
| Board outline and cutouts | Read exactly | We retain line and circular geometry. Gaps up to 0.1 mm can be closed with a warning, even beside a closed hole or slot, when the [pad and crossing checks](../../crates/kicad-pcb/README.md#what-is-not-exact) establish a missing board edge. An intact edge holding all or nearly all of its pads stays unchanged, and each board in a file uses its own pads. Without pads, the new edge must enclose every closed contour. The [edge-opening derivation][edges] covers exact subtraction at the board edge, including slots. This does not establish a worst difference for every outline. |
| Round holes and oval drills | Read exactly | We retain centers, widths, lengths, rotation, and plating flags. The [drill tests][drills] check the known board values within 0.001 mm; this is a test tolerance. |
| Tracks, arcs, and ordinary pads | Approximated | Saved shapes become copper solids. Curves use a 0.0005 mm chord limit, which is an algorithm limit. No measured bound now. A track or track arc of width 0 is no copper, as KiCad 10.0.9 plots it, so it is left out and counted in a note (`k10-zero-strokes`). Custom-pad exceptions are below. |
| Custom pads and copper text | Approximated | We retain the file primitives instead of inventing the export's fitted circles. No measured bound now. |
| Zones and thermal reliefs | Read in part | We read the saved filled copper with the zone's net name, including hatch holes and bridges, and the settings KiCad fills it again from; `convert --to kicad` writes such a zone as a zone. We do not recalculate fills. See [zones of a KiCad board](../neutral-format/kicad-writer.md#zones-of-a-kicad-board). No measured bound now. |
| Footprint-owned zones in the STEP package | Noted and left out | We omit these to match KiCad STEP. The ordinary reader retains them. The [zone ownership probe][pads] describes the 100 mm² test fill in both paths. |
| Vias and plated lining | Approximated | We retain layer spans, and a conversion keeps the ring sizes a via's `padstack` gives by layer; a package draws each via at its top size, with a note. Unused rings that KiCad removes by connection are read as rings, with a note. Lining is clipped to the board body. Its endpoints are our geometry choice, with no measured worst difference from KiCad barrels. See [stack measurements][stack]. |
| Solder mask | Approximated | We use planar faces at the heights the layer rules set (see [layer comparison][layers]). A pad is open in the mask of a side only where it names that side's mask layer (or `*.Mask`), as KiCad plots it; elsewhere it is covered. A surface pad that names the mask of a side without its copper gets an opening there, of its shape grown by its margin. A track, arc, or copper drawing saved with `(layers "F.Cu" "F.Mask")` keeps its copper and opens the mask over it, wider by its `solder_mask_margin` on each side, else by the board's. No measured bound now. |
| Silkscreen graphics and stroke text | Approximated | We draw the saved graphics and newstroke text. No measured bound now. |
| Embedded TrueType fonts | Approximated | We build glyph outlines by the rules in the [font follow-up][fonts]. No measured bound now. |
| Named fonts not embedded | Approximated | We look for the family and style locally, then fall back to stroke text. No measured worst difference is documented for that fallback. See [font lookup](../../README.md#license). |
| Text variables | Read exactly | We resolve the documented title, board, footprint, cross-reference, and project variables. Undefined names stay as typed with a warning. The [text-variable fixture][vars] lists the cases; this does not establish arbitrary expression support. |
| Components and linked 3D models | Read exactly | We retain placement and model transforms for the [placement fixtures][placement]. We look for usable STEP files through the [documented model search][models], and we read models a board or footprint embeds (`kicad-embed://` links). We placed the bodies of every board in [Component bodies](#component-bodies) to agree with KiCad's own export; that comparison was withdrawn and has no measured bound now. This is no guarantee that a missing model has the right envelope. A conversion to KiCad [keeps the links][links] to files that the board does not hold. |
| Mesh-only model links and missing bodies | Approximated | We seek a same-name STEP file for WRL, WRZ, and STL links. Otherwise we use a recognized standard body or leave the part out with a report. No measured worst envelope difference is documented; see [model lookup][models] and [standard bodies](../../README.md#standard-bodies). |
| Footprint fields | Read exactly | Every field besides `Reference`, `Value`, and `Footprint` is a data field of the part, by name and value, empty ones too, in the [published form](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) `(property "KEY" "VALUE")`. A shown one is also one text, and a note says that the text no longer shows which field it is. In a KiCad 6 or 7 field without a place, the sheet's name and file, `ki_keywords`, `ki_fp_filters`, and `ki_locked` are no fields, and `ki_description` is `Description`, as KiCad 10.0.9 saves them. A second value under one name takes a number. See the [field tests](../../crates/kicad-pcb/tests/part_fields.rs). |
| Do-not-populate and variants | Read exactly | We read the DNP flag and the tested LITE variant, including fitted overrides and changed values. Other BOM/position exclusion flags do not imply DNP. See [variant tests][variants] and [package selection](../../README.md#module-interface). |
| Layer mapping and stack | Approximated | We map named copper layers and saved stack dimensions. With no stack, we assume evenly spaced copper and report it. See the [stack notes][stack] and [layer comparison][layers]. No measured bound now. |
| Layer list (`layers`) | Read exactly | `dutchman-electronics layers` lists every layer of the board's layer table in stack order, with its name for `--layer`, its default drawing, its type, and user name from the table, and its counts of lines, arcs, areas, texts, pads, bodies, and vias (a via counts on every copper layer of its span; bodies are zero: models belong to footprints on a side and have no layer field; a wildcard such as `*.Cu` counts on each layer it names; dimensions, images, tables, and barcodes are not counted). See the [layer list tests][layerlist]. |
| Layer purposes and pairs in the board model | Approximated | Every layer of the table is in `Board.layers` with the counts `layers` gives. The `purpose` comes from the standard layer name, not from the file: `F.CrtYd`/`B.CrtYd` courtyard, `F.Fab`/`B.Fab` assembly, `F.Adhes`/`B.Adhes` glue points; `Dwgs.User`, `Cmts.User`, `Eco1.User`, `Eco2.User` and `Margin` are `Other` in words; `User.N` layers have none, whatever their user name. These three front layers are paired with their back layers. The [layer list tests][layerlist] check them on `k10-one-resistor`. |
| Layer mapping by purpose (`--layer "purpose:AssemblyTop=..."`) | Approximated | A `purpose:` entry maps every layer with that purpose (and side) as above, so only the courtyard, fabrication, and adhesive layers; a name entry wins over it. A `User.N` layer used as an assembly drawing is mapped by name. The [layer list tests][layerlist] check on `k10-one-resistor` that `purpose:AssemblyTop` draws exactly what `F.Fab` does. |
| Keepouts | Read exactly | A conversion reads each rule area: its outline, copper layers, settings, and name. A package leaves it out with a note. |
| Fabrication/courtyard graphics | Noted and left out | These do not become physical copper or bodies. Counted omission cases are in the [feature inventory][gaps]. |
| Paste drawings, and pads without copper | Approximated | A pad with no copper and no hole becomes openings in the paste and mask layers it names, of its own size. A number it has is not kept, and a note names the pad: KiCad 10 leaves the number out too when it saves the board. Paste drawings and texts are kept. A surface pad that names the paste of a side without its copper gets an area there with its margins; with its own outline and a margin, or with a pad stack, it is noted. A read for a package or a picture reads no paste unless a layer mapping names the layer. |
| Footprint marks, net ties, locks, and groups | Read exactly in a conversion | A conversion to KiCad or to a neutral document keeps `exclude_from_bom`, `exclude_from_pos_files`, `board_only`, `allow_missing_courtyard`, `allow_soldermask_bridges`, net-tie groups, locks, and groups, and keeps the copper and solder mask shapes that a footprint draws with their part (not with a layer mapping, and not text that becomes letter outlines; a note names those). Locks of pads, drawings, and texts inside footprints are kept too; the lock of a hidden field is counted in a note, and so are groups inside footprints. A read for a package counts all of them in notes. See the [mark tests](../../crates/kicad-pcb/tests/marks.rs). |

## Boards of KiCad 4 and 5

We read the header versions `4`, `20160815`, `20170123`, `20170920`, `20171114`, and `20171130`. Each old form below is rewritten into its newer form as KiCad 10.0.9 does when it opens and saves our hand-written boards ([k5 tests](../../crates/kicad-pcb/tests/kicad5.rs)). Another version converts nothing and says to open the board in KiCad 6 or newer and save it.

| Old form | What we do |
|---|---|
| `module`, layer names without quotes, renamed copper layers | Read. A renamed copper layer gets its standard name and keeps the old one as its user name. |
| `gr_arc` and `fp_arc` by center, first point, and angle | Read, for angles above 0 and below 360 degrees either way; others are dropped with a note. |
| `gr_poly` and `fp_poly`, and circles of width 0, without `fill` | Read as filled. |
| Drawings of width 0 | Read as below. KiCad 10.0.9, run on such a file, gives an old line and arc 0.1 mm too, and a `gr_poly` on `Edge.Cuts`, which it does not fill. |
| `filled_polygon` of a zone without `filled_areas_thickness` | Widened by half the zone's minimum width with round corners, into holes too. A piece we cannot widen is kept as saved, with a warning. |
| Zone `arc_segments` and `(mode segment)` with `fill_segments` | Dropped, as KiCad 10 drops them. The zone stays a zone. |
| Rule areas without `pads` and `footprints` | Both are allowed. |
| `~` overbars, `%R`, and `%V` in texts; `~` in net names | Written in today's markup. |
| A hidden `user` text of a footprint | The hidden field `Field4`, `Field5`, and so on, in the file's order. |
| `unlocked` in a text's `at`; pad `thermal_width`; `attr virtual` | Read as their newer forms. |
| 3D model `at` | An offset in inches. |
| A `via` without `drill` | It takes its net class's `via_drill` (a micro via the `uvia_drill`), or `Default`'s for a net in no class. KiCad 11.0.0-rc1 does so on a board of ours. |
| `dimension` | Drawn from its saved lines and text, with a note: KiCad 6 and newer compute it again. |
| `net_class` and the minimums in `setup` | Net classes keep their names and nets. A conversion also reads their values and the minimums when no `.kicad_pro` lies beside the board. |
| `host`, `page` | Skipped. |

Forms that our test boards do not show are not rewritten. KiCad's source code was not read.

## Drawings without a width

A line, arc, curve, circle, rectangle, or polygon whose width is 0 or not stated is read as KiCad
10.0.9 loads it, on every layer, on the board and in a footprint
(`k10-zero-strokes-everywhere`):

| The drawing says | Read as |
|---|---|
| No fill: a line, arc, or curve; another kind with `(fill no)` or `(fill none)` | Drawn 0.1 mm wide, not filled. |
| `(fill yes)` or `(fill solid)` | Filled, without a line round it. |
| Nothing of a fill: a circle, rectangle, or polygon | Filled, without a line round it. A polygon on `Edge.Cuts` is not filled and is drawn 0.1 mm wide. |
| Another word for a fill | In none of our boards. The width stays 0. |

The border of a text box and the lines of a table keep a width of 0. KiCad draws nothing you can see
for them, so they are omitted with a note. The lines of a dimension of width 0 are in none of our
boards and keep the 0.

## Component bodies

Not measured now: we compared the bodies we place with the bodies in KiCad 10.0.8's own STEP export, and withdrew that comparison and its table of center and extent differences, because the tool depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools.

What we do, from the reader and its [placement tests][placement]:

- **Placement.** We move each package model by the footprint's placement matrix: offset, rotation about X, Y, and Z, and a flip to the bottom side. Stock models resolve through `${KICAD10_3DMODEL_DIR}` or the installed library. Links with `${KICAD9_3DMODEL_DIR}`, `${KIPRJMOD}/models/box.step`, `models/box.step`, and a bare `box.step` all resolve to the same body.
- **Non-uniform model scale.** We apply it, in the model's own frame before the model rotation and offset, by rewriting the STEP geometry: points and directions scale per axis, tilted planes get a recomputed normal, aligned circles become ellipses, and aligned cylinders become linear extrusions of ellipses. We keep the original body and a Degraded note when the model has cones, spheres, tori, offset surfaces, parameter-space curves, assembly transforms, circles, or cylinders whose axes are tilted, or any entity we do not know.
- **WRL links.** We use the same-name STEP file beside a link to `R_0603_1608Metric.wrl`.
- **Percent-encoded names.** A link such as `my%20part.step` is looked for as it is written, as KiCad 10.0.9 does, and then as `my part.step`, which KiCad does not find. Each part of the path is decoded once; a broken `%`, a folder separator, a drive, a variable, or `..` stays as it is written, so no link leads out of its folder.
- **Do-not-populate parts.** We omit them unless a variant fits them.
- **Embedded models.** We read `kicad-embed://` links from the board's and the footprint's `embedded_files` lists, checked on a [board that KiCad 10.0.9 saved](../../crates/kicad-pcb/tests/boards/k10-embedded-models.README.txt); there the data is in the board's list. Data in a footprint's list, which KiCad moves to the board's list on saving, is checked against hand-made boards only. The checksum is not checked, so we can read a damaged model that KiCad refuses. We have no board that KiCad 9 saved with an embedded model.

The test boards' `box.step` model is generated by `fixtures/kicad/model_axes/mkbox.py`.

[layerlist]: ../../crates/kicad-pcb/tests/layer_list.rs
[layers]: ../kicad-layer-comparison.md
[edges]: ../tscircuit.md#exact-edge-openings-and-the-multiport-area-discrepancy
[drills]: ../../crates/kicad-pcb/tests/drills.rs
[gaps]: ../kicad-feature-gaps.md
[pads]: ../kicad-padstack-zone.md
[stack]: ../kicad-stackup.md
[fonts]: ../kicad-embedded-font-probes.md#counter-bridge-seam-follow-up
[vars]: ../../crates/kicad-pcb/tests/boards/k10-text-vars.README.txt
[placement]: ../../crates/kicad-pcb/tests/model_placements.rs
[models]: ../kicad-models.md
[links]: ../neutral-format/adapters.md#links-of-a-kicad-board
[variants]: ../../crates/kicad-pcb/tests/variants.rs

We count each via on every copper layer of its resolved span, including through,
blind, and buried vias. Micro vias follow the same span rule.

We preserve exact circular rims for stroked circles and round holes on copper,
silkscreen, and solder mask overlays. Both rims of a stroked circle use the file's
center and radius plus or minus half the stroke width. Clipped rims retain only
the surviving circular runs. Plated pad and via bores retain the documented
plating insets; their circular rims remain exact.

We subtract board cutouts from top, bottom, and inner copper overlays before
splitting finish, mask over copper, and silkscreen over copper. Circular cutouts
retain exact arcs: the exact-ring fixture covers a filled circle with a 2 mm
hole and a stroked circle with a 2.8 mm hole, both with a 3.5 mm outer rim.
Copper outside the outer board outline retains its existing behavior; we have no comparison
with a reference STEP export for that case.

## What a conversion to KiCad keeps

`convert --to kicad` keeps what a plain read leaves out:

- **Title block:** the date, revision, company, and numbered comments beside the title.
- **Pictures:** PNG and JPEG pictures stay on the board or inside their footprint, with their scale and
  lock. A neutral document stores each picture file once. Broken data and pictures beyond the size
  limits receive notes.
- **Tables:** rows, columns, merged cells, and styles. If a table's drawn lines or texts change, we
  write those drawings and report that the editable table is gone.
- **Assembly variants:** variant descriptions and custom part fields, and each part's exclusion from the
  bill of materials or position files. Fitted states and values are as before.
- **Locks and groups:** shown footprint texts, drawings, copper, and pads keep their locks, and a locked
  dimension stays a dimension. A group with a table lists the table once, without confusing its members
  with the group's own ID. KiCad's own save still drops pad locks, which we report.
- **Hidden fields:** hidden user texts of KiCad 5 footprints become numbered fields, also empty ones,
  as in a newer KiCad save.
- **Order:** objects follow the numeric order of their generated IDs, and cutouts follow their first
  drawing, so a second conversion keeps the order. Separate board outlines stay.

Model links are looked for as written first, then with percent escapes decoded; decoding cannot turn a
file name into a folder traversal. The conversion's acceptance report compares locks, line styles, pad
connections, zone settings, design rules, title blocks, variants, pictures, tables, and barcodes.

## Neutral-model coverage

We use the [coverage labels](coverage.md) for this compact inventory.
The descriptions above give the supported cases and limits.

| Neutral-model item | Coverage |
|---|---|
| Outline | read |
| Cutouts | read |
| Thickness | read |
| Stack | read |
| Track | read |
| TrackArc | read |
| Via | read |
| Pad | read |
| PolygonPad | read |
| Region | read |
| Pours | read |
| Holes | read |
| Slots | read |
| Mask | read |
| Paste | read |
| Silkscreen | read |
| Courtyards | noted |
| Components | read |
| Nets | read |
| Text | read |
| Dimensions | noted |

## Token audit

This lists every token at the top level of a board and directly inside a
`footprint` in our [CC0 test boards][boards], with names as the boards write
them. It does not cover the settings nested deeper, such as those inside a pad.
A [test][audit] fails when a board holds a token that has no row here.

- **Read:** we use what our boards store in it, apart from identifiers and
  editor bookkeeping.
- **Read in part:** we use some of it; the row says what we do not use.
- **Noted:** we leave it out and report it in the conversion notes.
- **Skipped:** we do not use it, and no note names the token.

Code paths are in [`reader.rs`](../../crates/kicad-pcb/src/reader.rs) unless the
row names another file. We found no kind of drawn item on these boards that we
could read and do not: `dimension` and `image` are left out on purpose, as are
drawings on layers we do not draw. Keep-out zones hold no copper; see below.

### Top level

| Token | Status | Reader code path and limits |
|---|---|---|
| `version` | Read | `lib.rs`: checks the header against the versions we read. |
| `generator` | Skipped | `read`: writer metadata. |
| `generator_version` | Skipped | `read`: writer metadata. |
| `general` | Read in part | `read_stack`: `thickness`. We do not use `legacy_teardrops`. |
| `paper` | Skipped | `read`: page size. |
| `title_block` | Read | `read` (title), `title_block_variables` (text variables), and `kept.rs`: a conversion to KiCad keeps the date, revision, company, and the comments 1 to 9, each up to 4,096 bytes. Another output has them only where a text names them, and a note counts them. |
| `layers` | Read | `read_layers`, `shown_layer_names`, and `layer_list.rs`. |
| `setup` | Read in part | `read_stack`, `stackup.rs`, `appearance.rs`, `read` (`pad_to_mask_clearance`), and `tenting_sides`. Stack-up fields we do not use are noted. A note names each board default that turns on filling, capping, plugging, or covering of vias, and the setting that allows solder mask bridges; we use neither. We skip plot settings and `zone_defaults` without a note. |
| `net` | Read | `read` and `Reader::net_name`: names by number. |
| `property` | Read | `read`: text variables, except when reading for STEP. |
| `variants` | Read | `board_variants`: variant names. A conversion to KiCad keeps the descriptions too; another output notes them. |
| `embedded_fonts` | Skipped | `read`: a yes/no setting; the fonts themselves are under `embedded_files`. |
| `embedded_files` | Read | `fonts.rs` and `embedded_models.rs`: fonts and 3D models. Other file types are noted. |
| `footprint`, `module` | Read | `Reader::footprint`; see [Inside a footprint](#inside-a-footprint). `module` is the name in KiCad 4 and 5. |
| `host` | Skipped | `kicad5::upgrade`: writer metadata of KiCad 4 and 5. |
| `page` | Skipped | `kicad5::upgrade`: page size in KiCad 4 and 5. |
| `net_class` | Read in part | `kicad5::upgrade`: names, nets, and values. Microvia sizes and descriptions are not read. |
| `target` | Read in part | `Reader::target`: a circle and two lines on silkscreen, paste, mask, and copper. One on `Edge.Cuts`, and every one in a read for STEP, is left out with a note. |
| `gr_line`, `gr_arc`, `gr_circle`, `gr_rect`, `gr_poly` | Read | `Reader::graphic_item`: outline, silkscreen, copper with its net, solder mask, and paste (in a read for a package or a picture, paste only when mapped). Drawings on other layers are noted unless mapped. |
| `gr_curve` | Read | `Reader::graphic_item`: the same layers, with the curve approximated by chords. |
| `gr_text` | Read | `Reader::text`: silkscreen, copper, solder mask, and paste (in a read for a package or a picture, paste only when mapped). Texts on other layers are noted. |
| `gr_text_box` | Read | `Reader::read_text_box`. Patterned borders are drawn solid with a note. A border of width 0 is omitted with a note. |
| `table` | Read | `Reader::table`: cell texts and border lines. Patterned lines are drawn solid with a note. Lines of width 0 are omitted with a note. A conversion to KiCad writes a table again (`kept.rs`), up to 1,000 tables and 20,000 cells of a board. A table with a word that we do not know, or on a copper or mask layer, stays lines and texts, with a note. |
| `barcode` | Read in part | `Reader::barcode` and `barcode.rs`: square QR codes, drawn as areas and a text. Other kinds are noted, and a conversion to KiCad keeps them as barcodes (`kept.rs`). |
| `dimension` | Read in part | `Reader::dimension`: its lines and text; a read for a package leaves it out, as KiCad 10 STEP export does. |
| `image` | Read in part | `kept.rs`: a conversion to KiCad keeps PNG and JPEG pictures, on the board and in footprints, with place, layer, scale, lock, and the file's bytes as they are. We check the size (8 MiB for one file, 24 MiB for all different ones, 10,000 pictures) and the file's first bytes, and never decode a picture. A BMP or GIF file, or broken base64, is left out with a note. Another output leaves every picture out with a note, as KiCad 10 STEP export does. |
| `group` | Read in part | `marks.rs`: name, lock, and members, kept by a conversion; another read counts it. The members are ordinary items and are read. |
| `segment` | Read | `Reader::segment`. One of width 0 is omitted with a note: KiCad plots no copper for it. |
| `arc` | Read | `Reader::track_arc`. The same for a width of 0. One whose three points are the same is a dot. |
| `via` | Read | `Reader::via` and `layer_list::via_span`. Its own `tenting`, `filling`, `capping`, `plugging`, and `covering` are read, the last two for each side. A conversion to KiCad keeps them all. Circuit JSON keeps only the tenting, and a note names each other setting that a via loses. |
| `zone` | Read in part | `Reader::zone`: saved `filled_polygon` copper and its net; `zones.rs`: the outline with its holes and the fill settings. We do not recalculate fills. A zone with a setting we do not carry stays fixed copper, with a note. A rule area is read as a keepout (`Reader::keepout`): one outline, copper layers, and the five settings; a package notes it instead. Zones with no saved fill are noted. |

### Inside a footprint

| Token | Status | Reader code path and limits |
|---|---|---|
| `at` | Read | `Reader::footprint`: position and rotation. |
| `layer` | Read | `Reader::footprint`: top or bottom side. |
| `uuid` | Skipped | `Reader::footprint`: identifier. |
| `tstamp` | Skipped | `Reader::footprint`: identifier in older files. |
| `attr` | Read | `Reader::footprint`: `dnp`. `marks.rs`: the other marks, kept by a conversion. A word we do not know is named in a note. |
| `property` | Read | `Reader::footprint`: reference, value, text variables, and shown texts; `Reader::data_fields`: the part's other fields. |
| `variant` | Read | `Reader::footprint_variants`: `dnp` and the `Value` field. A conversion to KiCad keeps `exclude_from_bom`, `exclude_from_pos_files`, and the other fields too; another output notes them. |
| `image` | Read in part | As at the top level. A barcode in a footprint, which none of our boards has, is never drawn: it is noted, and a conversion to KiCad keeps it. |
| `pad` | Read in part | `Reader::pad`, `padshape.rs`, and `audit_metadata`: copper, holes, mask openings, and which paste layers the pad names, with its paste margin ([paste tests](../../crates/kicad-pcb/tests/paste.rs)). Paste margin ratios are noted; clearance and zone connection settings are read. A pad with no copper layer and no hole is read as paste and mask openings, with a note (`Reader::bare_openings`). A plated pad has copper on every layer, whichever it names, as KiCad 10.0.9 plots and saves it. A pad on `F&B.Cu` keeps that name in a new KiCad board; one without a hole becomes a pad on each face, with a note ([pad layer tests](../../crates/kicad-pcb/tests/pad_layers.rs)). |
| `model` | Read | `Reader::model`: up to 64 shown models. Hidden models are noted. |
| `zone` | Read in part | `Reader::zone`, as at the top level; a kept zone becomes a zone of the board, with a note. When reading for STEP, footprint fills are noted and left out to match KiCad. |
| `clearance`, `zone_connect` | Read | `zones.rs`: the settings of the footprint's pads that state none of their own. |
| `fp_line`, `fp_rect`, `fp_circle`, `fp_poly` | Read | `Reader::graphic_item`, as for the `gr_` shapes. |
| `fp_text` | Read | `Reader::text`, as for `gr_text`. |
| `fp_text_box` | Read | `Reader::read_text_box`, as for `gr_text_box`. |
| `descr`, `tags`, `path` | Skipped | `Reader::footprint`: library words and the link to the schematic. |
| `locked` | Read in part | `marks.rs`: kept by a conversion on footprints, their items, and board items; elsewhere counted (`audit_metadata`). |
| `solder_mask_margin`, `solder_paste_margin`, `solder_paste_margin_ratio` | Read | `Reader::footprint`: the defaults of its pads. |
| `fp_arc` | Read | `Reader::graphic_item`, as for `gr_arc`. |
| `fp_curve` | Read | `Reader::graphic_item`, as for `gr_curve`. |
| `component_classes` | Read | `Reader::footprint_classes`: the classes of the part by name. A name we cannot read is noted. A footprint with classes is always read as a part. |
| `net_tie_pad_groups` | Read | `marks.rs`: kept by a conversion; another read counts it (`audit_metadata`). |
| `duplicate_pad_numbers_are_jumpers` | Noted | `audit_metadata`: electrical setting, unless it says `no`. |
| `embedded_fonts` | Skipped | `Reader::footprint`: a yes/no setting. |
| `embedded_files` | Read | `embedded_models.rs`: the footprint's list of its 3D models. Other files are noted. |
| `sheetfile` | Skipped | `Reader::footprint`: the schematic sheet's file name. |
| `dimension` | Read in part | `Reader::footprint`: a dimension of the board when converting, with a note; omitted, with a note, in a read for a package. |

[boards]: ../../crates/kicad-pcb/tests/boards
[audit]: ../../crates/kicad-pcb/tests/token_audit.rs
