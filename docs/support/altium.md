# Altium support

We read `.PcbDoc` boards and `.PrjPcb` projects. Project selection and text
parameters follow the [main README](../../README.md#try-it).
See the [label definitions](README.md).

We have Altium Designer 26.12.2 STEP exports of 20 original CC0 boards (see the [export settings][comparison]). Our comparisons with the vendor's own exports were withdrawn, because the tool that ran them depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools. The exports contain **no copper, mask, silk, or plating**, so they could never speak to those layers. We keep each via drill and the one square pad hole that the export omits in our package.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read exactly | Tracks, arcs, pads, polygon pads, and vias keep already resolved net names. Unknown indices remain unspecified and receive a note. When every piece of copper names its net or is on no net, the board [says so](../neutral-format/adapters.md#copper-on-no-net). See the [net regressions](../../crates/altium-pcbdoc/tests/copper.rs). |
| Board outline, arcs, thickness, and cutouts | Read exactly | We retain saved lines and arcs. [Outline tests][outline] check the known dimensions within 0.001 mm. No measured bound now: the [STEP comparison][comparison] was withdrawn. |
| Drilled holes, slots, and square pad holes | Read exactly | We retain each hole's shape, rotation, and plating flag. [Hole tests][holes] check the known values within 0.001 mm. We keep the square pad hole on `all-features` even though Altium's export omits it; we do not erase an input hole to match that export. |
| Tracks, arcs, pads, fills, and copper regions | Read exactly | We read the saved geometry checked in the [copper tests][copper]. This describes the neutral board values, not exact overlay rendering. The Altium STEP exports hold no copper. |
| Copper overlay curves | Approximated | Overlay rings use sampled geometry, with circular annotations when recovered. The [package description](../../README.md#module-interface) gives the matching and snapping limits, including 0.02 mm endpoint snapping. These are algorithm limits, not a measured worst difference against Altium layers. No such maximum is documented. |
| Polygon pours | Read exactly | We read the saved pour geometry covered by [copper tests][copper]. Copper regions, fills, and polygon pours retain their net names ([format evidence](../altium-region-nets.md)). We retain solid pours as regions with holes, hatched pours as saved tracks, and the None fill mode as saved outline tracks ([pour-mode tests][pourmodes]). Those hatched and outline tracks carry their pour's net; an arc of a pour gets a note, and its net stays unknown. In a neutral or KiCad conversion, a neutral conversion keeps a solid pour with edges that are lines or arcs as a zone with the saved copper as its fill ([designed pours](../neutral-format/adapters.md#designed-pours)), and KiCad gets that zone when the clearance, the pad connection, and the neck width of the pour are known, and else the copper as shapes. We do not establish a new fill or electrical-rule solution from those tests. Shelved polygons have no dedicated fixture, so their saved-state behavior is not verified. |
| Internal planes and thermal reliefs | Approximated | We build clearances, reliefs, and cutout pull-back from the supported rules. [Plane tests][planes] check fixture dimensions within 0.001 mm; a measured worst rendered difference is not documented. The [package description](../../README.md#module-interface) lists supported scopes and notes for other scopes. |
| Vias, spans, and tenting | Read exactly | We read the saved dimensions and tenting flags in the [via tests][vias]. Keep the distinction between these input values and plating appearance. |
| Plated hole lining | Approximated | We draw thin copper tubes as described in the [package contract](../../README.md#module-interface). No measured worst difference from Altium lining is established. |
| Solder mask | Approximated | We read expansion rules and pad overrides, then draw conformal or flat mask. [Expansion tests][mask] check saved numbers within 0.001 mm; [pad-mask tests][padmask] cover overrides. A measured worst layer difference is unavailable because Altium's reference exports omit mask. |
| Silkscreen lines and arcs | Read exactly | We retain coordinates, widths, side, and component ownership in the [silkscreen tests][silk], within their 0.001 mm test tolerance. This does not measure rendered ink equality. |
| Text and fonts | Approximated | We retain text, size, position, rotation, mirroring, and font selection in [text tests][texts]. Embedded TrueType and stroke rendering use the [documented font path](../../README.md#license). Altium keeps unhinted TrueType outlines, unlike the later KiCad path; see [font scope](../kicad-step-outline.md#truetype-glyph-outlines). No measured bound now: the comparison of our silkscreen ink with Altium's own Gerber was withdrawn. The [ink tests][ink] still cover the three text-frames boards (stroke and TrueType, left, center, and right, top, center, and bottom frames, 0.15 and 0.25 mm pens). |
| Project parameters and special strings | Read exactly | We substitute the documented project, component, and layer values; unresolved names stay as written. See [project tests][project] and [parameter rules](../../README.md#try-it). |
| Components and 3D models | Read exactly | We retain placements and the tested embedded or linked models; see [model tests][models] and [turned-body tests][turned]. In a KiCad or Circuit JSON conversion, a body that is only an outline with a height, or a ball, becomes a [STEP file that we make](../neutral-format/adapters.md#part-bodies-without-a-model-file); [body tests](../../crates/board-neutral/tests/bodies.rs) check its box against the test boards' numbers within 0.001 mm. No measured bound now: the placed-solid comparison against Altium's export was withdrawn. The library a footprint came from (`SOURCEFOOTPRINTLIBRARY`) is left out with a note: on our boards the value is blank. To read it we need a board with footprints from two libraries whose names its README.txt states, with only the folders taken out of the field. |
| Standard replacement bodies | Approximated | By default we may replace a recognized extruded package with a nominal standard body. We do not have a measured worst difference from your actual part. Choose `--bodies file` for the board's usable bodies; see [standard bodies](../../README.md#standard-bodies) and the [command tests][cli]. |
| Assembly variants | Read exactly | We read not-fitted entries and changed comments in [variant tests][variants]. `--variant` selects one; unknown names are errors. See [selection behavior](../../README.md#module-interface). |
| Layer mapping and stack | Read exactly | We retain the tested layer names, kinds, sides, and stack information in [outline tests][outline] and [plane tests][planes]. This is scoped to those fixtures, not every mechanical-layer purpose. |
| Sheets of the layer stack | Read exactly | We list solder mask, copper, and dielectric from the top face down, with name, thickness, material, and dielectric constant, and for a dielectric its loss tangent and whether it is a core or a prepreg, when the file says so. When one sheet has no thickness we list none, with a note. They go into the [neutral document](../neutral-format/adapters.md#the-sheets-of-the-stack) and are not in the JSON of `read`. [Stack tests][strata] check the README numbers within 0.001 mm. An older file without the newer stack records lists its copper layers as a chain, with their thicknesses and the dielectrics under them. We read the same from it, with one dielectric between two copper layers; unit tests compare both forms on a four-layer board. |
| Layer list (`layers`) | Read exactly | `dutchman-electronics layers` lists the stack layers, Multi-Layer, the mechanical layers that are switched on or typed, and any other layer something lies on, with each one's name for `--layer`, its default drawing, its mechanical kind and pair, and its counts of lines, arcs, areas, texts, pads, bodies, and vias (extruded and STEP-model bodies count on their stored layer; a via counts on every copper layer of its span, and on Multi-Layer when stored there). The [layer list tests][layerlist] check the counts and kinds against the fixtures' README numbers and that every listed name maps. |
| Layer purposes and pairs in the board model | Read exactly | Every listed layer is also in `Board.layers`, with its counts, its `purpose` from the mechanical layer type (3D body, courtyard, assembly, component outline, and designator are on the test boards; the other types Altium offers map by name, and a type with no purpose of its own, such as die or wire bonding, becomes `Other` in words) and its `pair`. Layers that are not drawn come after the drawn ones, so no board item changes its layer. The [layer list tests][layerlist] check purposes, pairs, and counts on `mech-layer-kinds`, `mechanical-layers` and `mechanical-pair-resistor`. |
| Layer mapping by purpose (`--layer "purpose:CourtyardTop=..."`) | Read exactly | A `purpose:` entry maps every mechanical layer whose type has that purpose (and side), whatever its number; a name entry wins over it. It follows the purposes above, so it is as exact as they are. The [layer list tests][layerlist] draw `mech-layer-kinds`' courtyards by purpose, with and without a side, and with a name entry that wins. |
| Flex and rigid-flex boards | Approximated | We read the board as one flat rigid board with nothing folded. Its thickness comes from one layer stack: that of the region locked in 3D, else the first stack, counting only that stack's own layers (`rigid-flex` reads 1.6 mm, `flex` 0.19 mm). A Degraded note names each region with its stack, thickness, and bend lines (angle, radius). The [flex tests][flex] check both boards. The file does not say whether a bend is shown folded. |
| Mechanical-layer and drill-layer drawing objects | Read by `convert`; else noted and left out | `convert` reads the tracks, arcs, fills, regions, and texts on Mechanical 1 to 16, Drill Guide, and Drill Drawing, each with its layer's purpose and side, and with the part it belongs to. A pad without a hole on one of these layers or on an overlay layer becomes a drawing of its shape, with a note that its number, net, and mask and paste settings are omitted; one with a hole is left out with a note. A region is read without its part: none of our test boards has a region that belongs to one. A plain read shows the finished board, so there we count and name the omitted objects on the tested mechanical layers. The [mechanical tests][mechanical] also document the paired component-outline cases we do retain. |
| Drawings on Top Paste and Bottom Paste | Read by `convert`; else noted and left out | `convert` reads tracks, arcs, fills, regions of KIND 0, and texts there as openings of the solder paste stencil, on their side of the board. A pad that lies on a paste layer is left out with a note: none of our test boards shows whether Altium changes its size by the paste expansion. The [paste drawing tests](../../crates/board-neutral/tests/altium_paste_drawings.rs) check the neutral document and the KiCad file within 0.001 mm. |
| Keepout objects | Read in part | A read that keeps a design gives fills, regions, tracks, and arcs as keepout areas, not copper; a stroke without an exact outline is left out with a note. What they keep out is not read, so the converted file has no keepout from them, with a note for each. Other reads leave them out. [Keepout tests][holes] and [area tests][areas] verify both the Keep-Out layer and object flags. |
| Track width, clearance, and hole size rules | Read exactly | We keep every rule with its name, kind, scopes, priority, and fields as written, and read these three kinds' values for all objects ([rule tests][rules], within 0.001 mm). A width that differs by layer, and a clearance that differs by kind of object, stays as written with a note. No README states a smallest hole; [design rules](../altium-design-rules.md) says why we read it. |
| Distance between holes, ring around a hole, and distance from copper to the edge, for every object | Read | They become minimums in the KiCad project file |
| Other design rules and narrower scopes | Noted and left out | They stay as written in the neutral document, with a note that names the kinds. Via and silkscreen rules are among them. No test board records the size of a via rule, the width or gap of a differential pair rule, or a scope by net or class; [design rules](../altium-design-rules.md) names the boards we need. |
| Net classes | Read exactly | We read the names and nets of the designer's net classes. They go into the neutral document and the KiCad project file, and are not in the JSON of `read`. The three `pour-clearances` boards have one; [our tests][netclasses] build the records for the other cases. A class has no width or clearance: those are in rules with a scope by class, and we read the ones that [the rules page](../altium-design-rules.md#rules-for-one-net-or-net-class) names. A note counts the others. We also read the designer's classes of parts. Classes of pads and other things get a counted note. |
| Differential pairs | Read exactly | We read the name and the two nets of each. A pair without a name or two nets of the board gets a counted note. No test board has one, so our tests build the records. |
| Dimensions | Read in part | Where mechanical layers are drawn, we draw the number of each dimension that we can check against its measured points. We omit lines, arrows, and the link to the points, with a note. See [dimensions](../dimensions.md#altium). |

[comparison]: ../altium-step-comparison.md
[cli]: ../../crates/dutchman-electronics/tests/cli.rs
[outline]: ../../crates/altium-pcbdoc/tests/outline_and_thickness.rs
[netclasses]: ../../crates/altium-pcbdoc/tests/net_classes.rs
[strata]: ../../crates/altium-pcbdoc/tests/strata.rs
[layerlist]: ../../crates/altium-pcbdoc/tests/layer_list.rs
[holes]: ../../crates/altium-pcbdoc/tests/gap_features.rs
[areas]: ../../crates/altium-pcbdoc/tests/keepout_areas.rs
[copper]: ../../crates/altium-pcbdoc/tests/copper.rs
[pourmodes]: ../../crates/altium-pcbdoc/tests/polygon_pours.rs
[planes]: ../../crates/altium-pcbdoc/tests/planes.rs
[vias]: ../../crates/altium-pcbdoc/tests/vias.rs
[mask]: ../../crates/altium-pcbdoc/tests/mask_expansion.rs
[padmask]: ../../crates/altium-pcbdoc/tests/pad_masks.rs
[silk]: ../../crates/altium-pcbdoc/tests/silkscreen.rs
[texts]: ../../crates/altium-pcbdoc/tests/texts.rs
[ink]: ../../crates/dutchman-electronics/src/overlay/frame_tests.rs
[project]: ../../crates/altium-pcbdoc/tests/project.rs
[models]: ../../crates/altium-pcbdoc/tests/models.rs
[turned]: ../../crates/altium-pcbdoc/tests/turned_and_flipped.rs
[variants]: ../../crates/altium-pcbdoc/tests/variants.rs
[mechanical]: ../../crates/altium-pcbdoc/tests/mechanical.rs
[flex]: ../../crates/altium-pcbdoc/tests/flex_boards.rs
[rules]: ../../crates/altium-pcbdoc/tests/design_rules.rs
[reader]: ../../crates/altium-pcbdoc/src/lib.rs

We count each via on every copper layer of its resolved span, including through,
blind, and buried vias. We also count a via on Multi-Layer when stored there.

## Pads and mask openings

- **A pad with a size below zero** keeps its hole and has no copper, and a warning names it.
- **A pad beside its hole:** copper that is not centered on its hole is read at its own place, shifted along
  x, y, or both and turned with the pad, on the top and on the bottom. A pad without a hole is read at the
  place of its copper. Notes count both. When a file states a shift that differs between layers, the pad
  stays centered and a warning names it.
- **Pads on Top Solder or Bottom Solder** are openings in that mask. A polygon pad with a negative mask
  expansion, such as a rounded pad beside its hole, has its opening shrunk, or none when nothing is
  left, if its outline is convex.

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
| Paste | noted |
| Silkscreen | read |
| Courtyards | noted |
| Components | read |
| Nets | read |
| Text | read |
| Dimensions | noted |

## Record-kind and field-loss audit

We scope this inventory to the original CC0 boards under
`crates/altium-pcbdoc/tests/boards`, their README numbers, and the reader's
code and notes. Names are stream names used by the reader; hexadecimal kinds
are only those its code identifies. We do not infer layouts from stream names.
“Read in part” includes omitted fields and conditional loss paths; it does not
mean every fixture triggers every note. Code paths below are in
[the reader source](../../crates/altium-pcbdoc/src/lib.rs) and its sibling modules.

| Record kind or stream family | Status | Reader code path | Retained content and dropped or noted fields |
|---|---|---|---|
| Board6 | Read in part | board::read, appearance::read, copper::CopperLayers | Outline, stack with its sheets, layer roles, and appearance. Missing stacks, sheets without a thickness, unusable arcs, and unreadable appearance receive notes; flex uses one stack. |
| Tracks6 (0x04) | Read in part | copper::tracks, Skipped::into_notes | Coordinates, width, net (its own or its polygon's), and ownership. Broken polygon references are noted. Keepouts, unsupported plane objects, and, in a plain read, unmapped mechanical, drill, and paste artwork are noted; plane boundary lines are redundant with split-plane regions. |
| Arcs6 (0x01) | Read in part | copper::arcs, Skipped::into_notes | Center, radius, angles, width, and net. The net of an arc that names a polygon is not read, with a note. The same layer/keepout limits as tracks apply; unusable angles are dropped. |
| Pads6 (0x02) | Read in part | copper::pads, OwnMasks::into_note | Pad number, shape, dimensions, rotation, net, ownership, holes, plating, tenting, and mask overrides. The middle size and shape of a Top-Middle-Bottom pad are its copper on the mid layers, and so are those of a full-stack pad whose 29 mid layers all have them; a middle that is not read uses the top geometry with a note. Unsupported bottom shapes use the top shape. Unknown shapes use rectangles, and unreadable slots use round holes, with warnings. The paste of a pad without a hole and with copper on one face is read for the neutral conversion, and is not drawn; other paste settings are only noted. For `convert`, a pad without a hole on an overlay, mechanical, or drill layer is a drawing. A pad without a hole on a solder mask layer is an opening of its own size in that mask; an expansion or a shift that it states is not applied, with a note. |
| Vias6 (0x03) | Read in part | copper::vias | Position, diameter, drill, span, net, and tenting. Unresolved nets and unsupported spans or layer-dependent sizes receive notes. |
| Fills6 (0x06) | Read in part | copper::fills, Skipped::into_notes | Rotated rectangles on copper, overlay, and solder layers, and for `convert` on paste, mechanical, and drill layers. Unsupported layers, keepouts, invalid angles, and artwork net loss receive notes. |
| Regions6 (0x0b) | Read in part | board::regions, copper::regions, cutouts::read | Board cutouts, pour cutouts (KIND 1, as [keepouts of poured copper](../altium-region-nets.md#pour-cutouts)), custom-pad contours, and KIND 0 copper, overlay areas, and mask openings, with holes and recovered arcs. Other KIND/layer combinations and keepouts are dropped with notes; paste stencil areas are read for `convert`, and noted as omitted in a plain read. Broken net/polygon references are noted. A region whose outline cannot be read is omitted with a note that gives its layer, its net, its place in the stream, and the reason. A whole record with fewer than 3 corners covers no area; such regions are counted in an Info note as omitted. |
| Polygons6 | Read in part | planes::read, copper::regions | Saved poured copper comes from regions; plane polygons produce clearances and reliefs, and a split inside another one is cut out of it with the split lines around it. A package does not hold the pour settings, with an Info note; a conversion keeps [what we read of them](../altium-region-nets.md#what-becomes-of-each-pour-setting). Unsupported plane rules, connections, and outlines receive notes. |
| Components6 | Read in part | components::read | Designator, footprint, side, position, rotation, and comment. Unreadable placements are dropped; missing designator text leaves a blank designator with a note. |
| ComponentBodies6 (0x0c) | Read in part | models::attach, models::unpack | Extrusions, cylinders (including tilted cylinders), spheres, and model references. Unknown model types, unreadable bodies, missing assets, unsupported formats, and unsupported placement/color cases receive notes. |
| ShapeBasedRegions6; ShapeBasedComponentBodies6 | Read in part | shape_based::compare, board::read, models::attach | Recover circular edges from copies of regions and bodies. A mismatching copy receives a warning and only the plain stream is read. |
| Texts6 (0x05); WideStrings6 | Read in part | texts::read, components::wide_strings | Text, frames, size, position, rotation, mirror, and fonts. Unsupported layers and unreadable texts are dropped. Unsupported inverted boxes become plain letters with warnings; unknown stroke fonts use Default with a note. An unknown record type stops the stream with a note. |
| EmbeddedFonts6 | Read in part | fonts::read, fonts::split | Used embedded fonts. One font that cannot be read does not take the others with it: a note gives its place in the stream and the reason. Fonts after one whose lengths run past the data are omitted, too. Missing, unusable, or unembedded fonts and count mismatches receive notes; unused embedded fonts are not handed over. |
| Models; ModelsNoEmbed | Read in part | models::attach, models::unpack | Model metadata, linked names, and numbered embedded asset streams. Missing or unusable assets and unaccepted non-STEP content receive notes. |
| Nets6 | Read in part | Altium::read_mapped, components::text_records | NAME resolves copper net indices. Other net properties are not retained; no per-field loss note is emitted here. |
| Rules6 | Read in part | rules::read, mask::expansion, planes::rules | Every rule's name, kind, scopes, priority, and fields as written; values of track width, clearance, hole size, hole-to-hole, annular ring, and board outline clearance rules; board-wide mask and paste expansion and supported plane rules. Narrower mask scopes and unsupported plane scopes receive notes. The neutral conversion notes every rule without a neutral form; reading a board adds no general note. See [design rules](../altium-design-rules.md). |
| Classes6 | Read in part | classes::read | The designer's net classes with their nets, and component classes with their parts. Classes of other things, records in a form we do not know, and unknown nets or parts get counted Dropped notes. Altium's own classes, such as `All Nets`, get none: they hold nothing the designer chose. See [net and component classes](../altium-design-rules.md#net-and-component-classes). |
| DifferentialPairs6 | Name and two nets | pairs::read | A record without them gets a Dropped note with the count. Our fixtures have none: see [the rules page](../altium-design-rules.md). |
| BoardRegions | Read in part | flex::read, flex::note | Regions, stacks, and bend descriptions are reported as degraded: the board remains flat and uses one stack. |
| Dimensions6 | Read in part | dimensions::read | The shown number, taken from WideStrings6, for the forms in [dimensions](../dimensions.md#altium). A Dropped note counts the dimensions, names their layers, and says how many numbers are drawn and omitted. Our fixtures have only empty Data streams. |

We also find the following container families. None has an object decoder in
`Altium::read_mapped`; `list_streams` lists them, but reading a board emits no
family-specific loss note. “Unread, unnoted” records this gap explicitly rather
than claiming these streams are noted as dropped. We have not decoded their
fields or established that they contain additional geometry.

| Stream family | Status | Reader code path | Dropped fields or scope |
|---|---|---|---|
| Advanced Placer Options6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Connections6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| ConstraintManager | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Coordinates6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| CustomShapes | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Design Rule Checker Options6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| DrillManager | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| EmbeddedBoards6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Embeddeds6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| ExtendedPrimitiveInformation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| FileHeader | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| FileHeaderSix | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| FileVersionInfo | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| FromTos6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| LayerKindMapping | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| LettersGeometry | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PadViaCacheLibraryLinksSection | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PadViaLibrary | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PadViaLibraryCache | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PadViaLibraryLinks | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Pin Swap Options6 | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PinPairsSection | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PrimitiveGuids | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| PrimitiveParameters | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| SignalClasses | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| SmartUnions | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| TMaxWidthArcViolation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| TMaxWidthTrackViolation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| TMinWidthStubTrackViolation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| TRoutingViaStyleViolation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| TSilkToSilkClearanceViolation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Texts | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| Textures | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| UnionNames | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| UniqueIDPrimitiveInformation | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |
| WaivedViolations | Unread, unnoted | list_streams only | Contents are not interpreted; no field layout established in this audit. |

Headers and empty Data streams do not establish a populated record kind. Except
for the embedded-font count check, headers are container bookkeeping rather than
object inputs. Numbered streams under Models are assets handled by models::unpack.

Every geometric record kind populated on these boards has a reader path, including
extruded, cylinder, and sphere bodies (`body-two-extruded`, `body-cylinder`, and
`body-sphere`). Dimensions have no populated fixture. We therefore stop at this
table: we add no geometric decoder. This does not remove the partial-field,
keepout, paste, mechanical-layer, or flex limitations above. Existing geometry
tests linked above retain their 0.001 mm checks.
