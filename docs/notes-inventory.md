# Reader note inventory

We inventory the reader messages and dynamic message fragments in `origin/main` (`4326e06df0f4f894d8a08da5c0bd04598c5fbfa2`). Rows for the Eagle, Gerber, and ODB++ messages that our CC0 boards emit were added afterward, with current source locations, and so were two IPC-2581 messages about holes without a pad. So were two Altium messages that count what is past a limit. So were the messages of the LibrePCB reader. Counts, record names, reasons, and other placeholders are filled from the input. Source locations refer to that baseline, except for the added rows; helper arguments are listed alongside direct messages so counted notes remain visible. Wording in this inventory records the baseline before normalization.

We group omissions by their meaning, rather than their severity. Informational messages that describe retained data have their own group. A fragment may be combined with a count, a prefix, or a reason at its emission site.

## Zone spoke angles in KiCad output

The KiCad writer's `target.feature_dropped` note at a zone's `thermal/spoke_angle` says that
it "loses the angle of the spokes to its pads." We keep this note when a round pad of the zone's
net inside its outline cannot keep that angle. We omit it when every such pad keeps the angle,
or there is no such pad. Conflicting or unknown angles on overlapping relief zones, unmeasured
pad turns, and a pad's own settings can prevent an assignment. The source is
`board-format/crates/dutchman-board-format-kicad/src/copper_areas.rs`, with the pad checks in
`src/pad_shapes/spokes.rs` of the same crate.

## Dropped geometry

| Source | Message or dynamic fragment |
|---|---|
| `crates/ipc2581/src/copper.rs` | {count} dictionary shapes with a cutout omitted |
| `crates/ipc2581/src/copper.rs` | {count} drawn features with a place or turn that cannot be read omitted |
| `crates/ipc2581/src/copper.rs` | {count} drawn features with a place or turn that cannot be read (copper is missing, which can open a net) omitted |
| `crates/ipc2581/src/copper.rs` | {count} drawn features past the limit of 500000 points, lines, and shapes on  drawing layers omitted |
| `crates/ipc2581/src/copper.rs` | {count} line patterns ({other}) of lines drawn solid omitted |
| `crates/ipc2581/src/lib.rs` | {count} package assembly drawings (only those on the file's own layers are read) omitted |
| `crates/ipc2581/src/outlines.rs` | {count} package outlines that cannot be read omitted |
| `crates/ipc2581/src/outlines.rs` | {count} package outlines of parts past the drawing limit omitted |
| `crates/dutchman-electronics/src/package.rs` | via covers are not modeled |
| `crates/ipc2581/src/copper.rs` | {count} dictionary shapes with cut corners that cannot be used omitted |
| `crates/ipc2581/src/lib.rs` | {count} pads that cover or tent a via (the file does not say which) omitted |
| `crates/ipc2581/src/lib.rs` | {count} via protection features omitted |
| `crates/ipc2581/src/copper.rs` | {count} slot cavity Xform settings other than rotation omitted |
| `crates/ipc2581/src/revision.rs` | {count} slot cavities that cannot be read because the file does not say where they are (a slot is missing, which can open a net) omitted |
| `crates/ipc2581/src/copper.rs` | {count} repeated slot cavities (the first is kept) omitted |
| `crates/ipc2581/src/copper.rs` | {count} slot cavities at the center of another one (the first is kept; a slot is  missing, which can open a net) omitted |
| `crates/ipc2581/src/copper.rs` | {count} pad Xform settings other than rotation and mirror omitted |
| `crates/ipc2581/src/copper.rs` | {count} mirrors and other unread Xform settings of drawn features omitted |
| `crates/ipc2581/src/copper.rs` | {count} strokes around filled pad shapes (each such pad, opening, or paste area  is smaller by half the line width) omitted |
| `crates/ipc2581/src/copper.rs` | {count} line descriptions written inside filled outlines (no stroke is drawn  from them) omitted |
| `crates/ipc2581/src/copper.rs` | {count} hollow outlines without a width we can draw omitted |
| `crates/ipc2581/src/copper.rs` | {count} nets of drawn outlines and polylines on copper omitted |
| `crates/ipc2581/src/copper.rs` | {unsaid} via tenting side(s) omitted: a drawn area or line on the solder mask may  lie over the via |
| `crates/ipc2581/src/parts.rs` | {count} components with an unsupported Xform mirror, rotation, or other setting omitted |
| `crates/odbpp/src/mask.rs` | {NOTE} {unsaid} via tenting side(s) omitted: a drawn area or line on the solder  mask may lie over the via |
| `crates/odbpp/src/parts.rs` | ODB++: {n} pin links to a side without a components file are omitted |
| `crates/kicad-pcb/src/reader.rs` | net number(s) that the board does not list: the nets of that copper were omitted |
| `crates/kicad-pcb/src/reader.rs` | footprint shape(s) on copper or the solder mask are shapes of the board now: their tie to the part is omitted, so moving the part does not move them |
| `crates/board-neutral/src/classes.rs` | A component class without a name is omitted, so its {} part(s) are in no such class in the new file. Give the class a name there if you need it. |
| `crates/altium-pcbdoc/src/copper.rs` | {} keepout {what} left out: not a closed area that we can give exactly |
| `crates/altium-pcbdoc/src/copper.rs` | {count} {what} on {layer} have a width of zero and are omitted: a line  of no width states no opening of the solder mask. One is at ({x}, {y}) mm. |
| `crates/kicad-pcb/src/reader.rs` | drawing item(s) of zero width on the {side} solder mask omitted |
| `crates/kicad-pcb/src/reader.rs` | track(s) and track arc(s) of zero width omitted: KiCad plots no copper for them |
| `crates/kicad-pcb/src/reader.rs` | table border segment(s) of zero width omitted: KiCad plots nothing you can see for them |
| `crates/kicad-pcb/src/reader.rs` | text box border(s) of zero width omitted: KiCad plots nothing for them |
| `crates/kicad-pcb/src/reader.rs` | track arc(s) with all three points on one line were read as straight tracks |
| `crates/board-model/src/connectivity.rs` | {flat} track(s) and track arc(s) of zero width are no copper; the connectivity check omitted them |
| `crates/board-model/src/connectivity.rs` | {lost} track(s) and track arc(s) have a negative width or a number that cannot be read; the connectivity check omitted them, so an open or a short may be missed |
| `crates/board-model/src/connectivity/layered.rs` | {aside} track(s) and track arc(s) lie wholly inside a drilled hole, where the drill leaves no copper; the connectivity check did not count them as islands |
| `crates/board-neutral/src/models/links.rs` | A link to the 3D model file {name:?} is omitted: the board has a different  link that ends in the same name, and without its folder, which can name a  person or a computer, the two would be one. Add the right model here. |
| `crates/board-neutral/src/widths.rs` | A drawing on the layer {name}{near} has a width of zero, so it is omitted from  the new file. Draw it there by hand if the board needs it. |
| `crates/board-neutral/src/widths.rs` | A drawing on the layer {name}{near} has a width that is not a number, so it is  omitted from the new file. Draw it there by hand if the board needs it. |
| `crates/board-neutral/src/widths.rs` | A track on the copper layer {name}{near} has a width of zero, so it is omitted  from the new file. If two points should be joined there, draw the track by hand. |
| `crates/kicad-pcb/src/reader.rs` | keep-out zone(s) without one readable outline left out |
| `crates/kicad-pcb/src/reader.rs` | keep-out zone layer(s) that are not copper layers of the board left out |
| `crates/kicad-pcb/src/reader.rs` | keep-out zone placement setting(s) (only what is kept out is read) |
| `crates/kicad-pcb/src/reader.rs` | keep-out zone setting(s) that are neither allowed nor not_allowed; read  as not stated |
| `crates/kicad-pcb/src/reader.rs` | keep-out zone(s) with another setting that is not kept |
| `crates/altium-pcbdoc/src/board.rs:478` | /Regions6/Data: unknown record type {kind:#04x} at byte {at}; the rest of the  stream was not read |
| `crates/altium-pcbdoc/src/copper.rs` | /Regions6/Data: {count} region(s) could not be read and are omitted: region {n} ({layer}, {net}, byte {at}) {why} |
| `crates/altium-pcbdoc/src/fonts.rs` | /EmbeddedFonts6/Data: {count} embedded font(s) could not be read and are omitted: font {n} at byte {at}: {why} |
| `crates/altium-pcbdoc/src/fonts.rs` | {n} text(s) use the TrueType font {face}, which is not among the embedded  fonts that could be read, so it is omitted; their position, height, and  rotation are read |
| `crates/altium-pcbdoc/src/fonts.rs` | and {more} more TrueType font(s) omitted, because not among the embedded fonts that could be read |
| `crates/altium-pcbdoc/src/components.rs:267` | /Texts6/Data: unknown record type {kind:#04x} at byte {at}; designators after  it were not read |
| `crates/altium-pcbdoc/src/copper.rs:722` | {count} {what} on plane layer {layer} are not drawn: on a plane they  mark where copper is left out (the pull-back from the board edge, split  lines), which its split-plane regions already show |
| `crates/altium-pcbdoc/src/copper.rs:893` | /Pads6/Data: unknown record type {kind:#04x} at byte {at}; the rest of the  stream was not read |
| `crates/altium-pcbdoc/src/copper.rs:1081` | a pad at ({:.3}, {:.3}) has shape code {other:?}, not read yet; read as a  rectangle |
| `crates/altium-pcbdoc/src/copper.rs:1148` | {unread_slots} pad(s) have a slot hole whose length could not be read; each is  read as a round hole of the slot's width |
| `crates/altium-pcbdoc/src/copper.rs:1658` | {count} region(s) on {layer} left out: the paste mask (the stencil) is not drawn |
| `crates/altium-pcbdoc/src/flex.rs:126` | /BoardRegions/Data has more than {MAX_BOARD_REGIONS} records; the rest  were not read |
| `crates/altium-pcbdoc/src/flex.rs:146` | /BoardRegions/Data: {unreadable} board region record(s) could not be read |
| `crates/altium-pcbdoc/src/lib.rs:409` | polygon pour settings (/Polygons6/Data) are not read; the copper each  pour holds is read as regions |
| `crates/altium-pcbdoc/src/pours.rs` | {} pour outline(s) and their settings omitted: a layer mapping moves the saved  copper, which is kept as drawn |
| `crates/altium-pcbdoc/src/pours.rs` | {count} {} pour(s): the outline and settings are omitted; the saved copper is kept  as drawn |
| `crates/altium-pcbdoc/src/pours.rs` | {wide} solid pour(s): the minimum width is omitted, because the pour keeps narrow  necks or its neck width is not readable, so filling them again follows the rules  of the program that does it |
| `crates/altium-pcbdoc/src/pours.rs` | {unsaid} solid pour(s): island removal is omitted, because its settings are not  readable, so filling them again follows the rules of the program that does it |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because the board has no Clearance rule that is on |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because the Clearance rules do not say which of them comes first |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because the Clearance rule "{name}" asks for less than the one for every object |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because the Clearance rule "{name}" may be for them, and we cannot read what it is for |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because the Clearance rule "{name}" has values that we cannot read |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because a region on its layer that may be a pour cutout is not readable, and filling the pour again would cover it |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the clearance is omitted, because no Clearance rule is for them |
| `crates/altium-pcbdoc/src/pours.rs` | {count} solid pour(s): the thermal relief is omitted, because no PolygonConnect  rule for every object that we can read comes before all other PolygonConnect  rules |
| `crates/altium-pcbdoc/src/lib.rs:472` | {what} ({} bytes in {path}) are not read yet |
| `crates/altium-pcbdoc/src/mask.rs:52` | {narrower} solder mask expansion rule(s) for some objects only are not read;  the board-wide rule is used for every pad |
| `crates/altium-pcbdoc/src/models.rs:253` | bodies of components that were not read |
| `crates/altium-pcbdoc/src/models.rs:675` | model type {} not read yet |
| `crates/altium-pcbdoc/src/models.rs:902` | /ComponentBodies6/Data: unknown record type {kind:#04x} at byte {at}; the  rest of the stream was not read |
| `crates/altium-pcbdoc/src/planes.rs:221` | {} plane rule(s) for some objects only are not read ({}); the board-wide rule  is used for the vias and pads they name |
| `crates/altium-pcbdoc/src/planes.rs:462` | {unreadable} split-plane region(s) have an outline that is not read |
| `crates/altium-pcbdoc/src/texts.rs:133` | /Texts6/Data: unknown record type {kind:#04x} at byte {at}; the texts after  it were not read |
| `crates/altium-pcbdoc/src/texts.rs:248` | {n} text(s) on {layer} not read yet |
| `crates/altium-pcbdoc/src/texts.rs:254` | {unreadable} text(s) could not be read |
| `crates/altium-pcbdoc/src/planes.rs` | {count} split-plane region(s) on a plane with unknown LAYER={name} left out |
| `crates/kicad-pcb/src/fonts.rs:67` | embedded file(s) that are neither fonts nor 3D models were not read |
| `crates/kicad-pcb/src/reader.rs:778` | arc(s) on a mask layer whose stroke is wider than their diameter (not read) |
| `crates/kicad-pcb/src/reader.rs:985` | barcode(s) on an unsupported layer |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) omitted: the board's barcodes take more work than we allow |
| `crates/kicad-pcb/src/reader.rs:1382` | text box border(s) on an unsupported layer |
| `crates/kicad-pcb/src/reader.rs:1470` | track(s) with unreadable numbers |
| `crates/kicad-pcb/src/reader.rs:1505` | track arc(s) with unreadable numbers |
| `crates/kicad-pcb/src/reader.rs:1551` | via(s) with unreadable numbers |
| `crates/kicad-pcb/src/reader.rs:1646` | hole(s) of a zone fill inside none of its copper pieces were left out |
| `crates/kicad-pcb/src/reader.rs:1921` | hidden 3D model(s) were left out, as KiCad hides them |
| `crates/kicad-pcb/src/reader.rs:2280` | pad(s) with unreadable numbers |
| `crates/kicad-pcb/src/reader.rs:3064` | chain(s) of Edge.Cuts lines that do not close were left out of the outline |
| `crates/kicad-pcb/src/reader.rs` | further board(s) with an outline of their own on Edge.Cuts were read beside the biggest one |
| `crates/kicad-pcb/src/reader.rs:3073` | closed Edge.Cuts shape(s) outside the outline were left out |
| `crates/gerber/src/component.rs:171` | placed {} part(s) from the component layers {}, with no 3D models (a part whose  pads make a package the package writer knows gets its standard body); the layers'  outlines, pins, and other objects are not part of the board model and were not read |
| `crates/gerber/src/component.rs:182` | {} ComponentMain flash(es) without a .C (reference designator) were left out: {} |
| `crates/gerber/src/component.rs:248` | {name} on {count} part(s) was not read: the board model has no place for it |
| `crates/gerber/src/drill.rs:480` | {} rout path(s) that are not one straight line were left out |
| `crates/gerber/src/drill.rs:486` | {} hole(s) before any tool was selected were left out |
| `crates/gerber/src/layer.rs:1341` | {n} draw(s) or arc(s) with an aperture that cannot draw them were left out |
| `crates/gerber/src/layer.rs:1376` | {n} ComponentMain flash(es) were left out: inside a block or step and repeat,  or past the {MAX_COMPONENTS} a file may give |
| `crates/tscircuit-json/src/mapping.rs:147` | A copper pour's net was omitted when its layer was mapped away from copper. |
| `crates/eagle-brd/src/silk.rs` | {n} rectangle on {layer} omitted: its rectangle turn is unreadable or uses an unmeasured mirror flag |
| `crates/eagle-brd/src/copper.rs:365` | {unreadable} signal wires with no readable shape (a zero-length arc or a full-turn sweep) |
| `crates/eagle-brd/src/copper.rs:509` | vias omitted: invalid dimensions, unavailable annulus rules, or reversed/out-of-stack extent |
| `crates/eagle-brd/src/copper.rs:611` | {owner}: missing saved package {}/{}; pads omitted |
| `crates/eagle-brd/src/copper.rs:705` | {owner}: unsupported pad shape {other} |
| `crates/eagle-brd/src/copper.rs:857` | {count} invalid {place} holes omitted |
| `crates/eagle-brd/src/layers.rs:186` | number={id}; active={}; visible={}; omitted shapes receive counted notes |
| `crates/eagle-brd/src/lib.rs:521` | {} Dimension circles without an outline left out |
| `crates/eagle-brd/src/lib.rs:534` | {n} {name} elements not read (unsupported graphics, holes, text, or other design data) |
| `crates/eagle-brd/src/lib.rs:788` | {} open or unreadable outline pieces |
| `crates/eagle-brd/src/lib.rs:423` | Part of the board edge is drawn in the package of {}; we took {} Dimension line(s) from there |
| `crates/eagle-brd/src/lib.rs:607` | {outside} Dimension circles not inside the board outline left out |
| `crates/eagle-brd/src/pour.rs` | Polygon fills: {} outline line(s) state a width that is not from 0 to 10 mm; we count it as 0, so pours can come too near the board's edge there |
| `crates/eagle-brd/src/pour.rs` | Polygon fills: the outline's lines have different widths. Each keeps pours away by half its own width, which we measured only with one width on a board. A zone has one edge distance, that of the widest line, so filling it again in KiCad leaves more room at the narrower lines |
| `crates/eagle-brd/src/pour.rs:590` | Polygon net {net} on unavailable layer {id} omitted |
| `crates/eagle-brd/src/pour/cutout.rs` | Polygon cutout on layer {id} omitted: {reason}: a pour may cover the area that it should leave free |
| `crates/eagle-brd/src/pour/cutout.rs` | Polygon cutouts on layer {id} omitted: {reason}: a pour may cover the areas that they should leave free |
| `crates/eagle-brd/src/pour/cutout.rs` | {n} polygon cutout(s) have a line width other than 0.2032 mm: we assume that copper stops half of that width outside the outline, as it does at 0.2032 mm |
| `crates/eagle-brd/src/pour.rs:621` | Polygon net {net}: unsupported pour style omitted |
| `crates/eagle-brd/src/pour.rs:762` | Polygon net {net}: {} unconnected islands omitted{why, when the polygon has no `orphans`} |
| `crates/eagle-brd/src/pour.rs:788` | Polygon net {net} on layer {id} omitted: {reason} |
| `crates/eagle-brd/src/copper.rs` | {} hatched copper polygon(s) of no signal drawn solid: their hatch was omitted. The design asks for a grid of copper lines there, and the new board has copper in its gaps too. We do not know at what angle the lines run or where the grid starts. Compare these places with the original: {}{more} |
| `crates/eagle-brd/src/copper.rs` | {count} pad(s) saved with a first mark: the mark was omitted |
| `crates/eagle-brd/src/pour.rs` | {count} pad(s) with a thermal setting of their own: the setting was omitted |
| `crates/eagle-brd/src/copper.rs` | {count} text(s) with a saved line distance: the distance was omitted |
| `crates/eagle-brd/src/copper.rs` | {} signal(s) omitted, because no copper that we read is on them: {}{more} |
| `crates/eagle-brd/src/silk.rs` | {n} {tag} on {place} omitted: {reason} |
| `crates/eagle-brd/src/silk.rs` | {n} drawings on {layer} omitted: it is a keepout layer. What it keeps out is not written in any source we have, so nothing is checked there.{poured, on layers 41 and 42: A copper pour may cover these areas: compare them with the original board.} |
| `crates/eagle-brd/src/silk.rs` | {n} drawings on {layer} omitted: they may cut the board, and we cut nothing there. Compare the slots and cutouts of the new board with the original. |
| `crates/eagle-brd/src/copper.rs` | {unframed} solder paste opening(s) are drawn at the size of their pads, and the paste of those pads is unknown: a cream frame rule that is missing or invalid is omitted |
| `crates/board-model/src/board_mapping.rs` | {lost} pad(s) that the layer mapping changes: their solder paste was omitted |
| `crates/board-model/src/board_mapping.rs` | {dropped} mapped artwork objects omitted by layer role |
| `crates/board-model/src/board_mapping.rs` | {unknown} via tenting side(s) omitted: the layer mapping changes the solder mask |
| `crates/board-model/src/board_mapping.rs` | {omitted} mapped text(s) omitted by layer role |
| `crates/board-model/src/board_mapping.rs` | layer mapping: {names} are one copper layer now, and copper of the nets {nets} touches there, at X {x} mm and Y {y} mm (Y up), which shorts them. Give one of these layers another role, or `none` |
| `crates/board-model/src/design_mapping.rs` | layer mapping: {name} is the board edge and keeps its role in the new file |
| `crates/board-model/src/board_mapping.rs` | {zone} on {} was omitted: no layer of it is copper after the layer mapping |
| `crates/board-model/src/board_mapping.rs` | {zone} was omitted on {}, which the layer mapping takes from the copper; it stays on {} |
| `crates/board-model/src/board_mapping.rs` | {more} more zone(s) were omitted on layers that are copper no more after the layer mapping |
| `crates/board-model/src/board_mapping.rs` | {changed} keepout area(s) were omitted on layers that are copper no more after the layer mapping |
| `crates/kicad-pcb/src/reader.rs` | {count} pad opening(s) that the layer mapping moves were drawn at the size of the pad: the margin of a pad with its own outline was omitted |
| `crates/board-model/src/board_mapping.rs` | {unsaid} via tenting side(s) omitted: a drawn area or line on the solder mask may lie over the via |
| `crates/board-model/src/board_mapping.rs` | the nets of {nets} track(s) and filled area(s) were omitted: their layer is no longer copper (mapping) |
| `crates/eagle-brd/src/lib.rs` | Core or prepreg of each dielectric is omitted: the layerSetup design rule {setup} does not say a build that can be made |
| `crates/eagle-brd/src/dimensions.rs` | 1 dimension annotation on layer {layer}: reference points {points} mm; type {dtype}; omitted: {why} |
| `crates/eagle-brd/src/dimensions.rs` | {more} dimension(s) have settings that our sources do not explain, which are omitted: {names} |
| `crates/eagle-brd/src/dimensions.rs` | dimension(s) omitted: the board has more than we keep |
| `crates/ipc2581/src/copper.rs:489` | unsupported {} shape ({}) |
| `crates/odbpp/src/copper.rs:758` | ODB++: {unplaced} copper record(s) are on layers that have no place in the  stack, and are not read |
| `crates/odbpp/src/copper.rs:776` | ODB++: {n} copper record(s) are not read: {why}{shown} |
| `crates/odbpp/src/drills.rs:349` | ODB++: {loose} via pad(s) on copper layers match no via drill hit and are not read |
| `crates/odbpp/src/lib.rs:365` | ODB++: {unused} record(s) of {OUTLINE_LAYER} are not part of the outline  (open, unmatched, or not understood) |
| `crates/odbpp/src/mask.rs:374` | {NOTE} {unplaced} solder mask layer(s) have no file or lie between copper  layers (or the job has one copper layer) and are not read |
| `crates/odbpp/src/paste.rs:100` | ODB++: {unplaced} solder paste layer(s) have no file or lie between copper  layers (or the job has one copper layer) and are not read |
| `crates/odbpp/src/silk.rs:265` | ODB++: {} silkscreen stroke(s) spell text ({}); they are kept as strokes, and  the text's font, height, and anchor are not read |
| `crates/odbpp/src/stack.rs` | ODB++: {other} stack attribute(s) (dielectric constant, loss tangent, material,  copper weight, or others) are omitted |
| `crates/kicad-pcb/src/reader.rs:2853` | {count} pad(s) with a solder paste margin ratio: their paste size was omitted |
| `crates/kicad-pcb/src/reader.rs:2893` | {count} pad(s) with solder paste on the side without their copper: that paste was omitted |
| `crates/altium-pcbdoc/src/mask.rs:120` | {drilled} pad(s) with a hole have a solder paste expansion of their own; their  paste was omitted, as whether they get any (pin in paste) is unknown |
| `crates/kicad-pcb/src/reader.rs:3631` | {count} pad(s) that the layer mapping changes: their solder paste was omitted |
| `crates/altium-pcbdoc/src/copper.rs` | {opening_expansions} pad(s) on a solder mask layer have a mask expansion of  their own, which is omitted: each opening has the pad's own size |
| `crates/altium-pcbdoc/src/copper.rs` | {opening_shifts} pad(s) on a solder mask layer state a shift that we cannot  read for certain; it is omitted, so each opening is centered and may be out of  place |
| `crates/altium-pcbdoc/src/copper.rs` | {count} pad(s) on {layer}, which is not a copper layer, are read as drawings;  the pad number, net, and mask and paste settings of each are omitted |
| `crates/altium-pcbdoc/src/lib.rs` | {lost} pad(s) that the layer mapping changes: their solder paste was  omitted |
| `crates/kicad-pcb/src/reader.rs` | {count} pad(s) that the layer mapping changes: their zone connection settings were omitted |
| `crates/kicad-pcb/src/reader.rs:2883` | {count} pad(s) on a layer without a side: their solder paste was omitted |
| `crates/dutchman-electronics/src/package.rs` | {count} component(s) have no body drawn: each footprint has one pad or none and its  name does not tell what it is: {parts} |
| `crates/dutchman-electronics/src/package.rs` | {count} component(s) are named as bare copper or print, such as a test point, a solder  jumper, or a logo, and have no 3D body: {parts} |
| `crates/librepcb/src/library.rs` | {n} pad function(s), such as a test pad or a fiducial: omitted; the pads are kept |
| `crates/librepcb/src/library.rs` | {n} drawing(s) marked as a place to click on in the editor: the mark is omitted |
| `crates/librepcb/src/library.rs` | {n} library item(s) with facts about themselves (description, keywords, author, parts to order): omitted |
| `crates/librepcb/src/library.rs` | {n} copper clearance(s) of a package: omitted |
| `crates/librepcb/src/circuit.rs` | {n} bus(es): omitted; their nets are kept |
| `crates/librepcb/src/circuit.rs` | {n} more assembly variant(s): omitted; every part is kept |
| `crates/librepcb/src/circuit.rs` | {n} rule(s) of a net class: omitted |
| `crates/librepcb/src/circuit.rs` | {n} order part(s) of a component (part number and manufacturer): omitted |
| `crates/librepcb/src/lib.rs` | {n} fact(s) about the project (author and date): omitted |
| `crates/librepcb/src/texts.rs` | {n} letter spacing(s) of texts: omitted |
| `crates/librepcb/src/board.rs` | {n} setting(s) of the editor (grid, font, preferred footprints, width of new traces): omitted |
| `crates/librepcb/src/board.rs` | {n} group(s) of export settings: omitted |
| `crates/librepcb/src/board.rs` | {n} group(s) of limits of the design check: omitted |
| `crates/librepcb/src/board.rs` | {n} accepted warning(s) of the design check: omitted |
| `crates/librepcb/src/board.rs` | {n} part(s) that the circuit does not have: omitted |
| `crates/librepcb/src/board.rs` | {n} part(s) with a setting for glue: the setting is omitted |
| `crates/librepcb/src/board.rs` | {n} part(s) with a 3D model in the project: the model is omitted |
| `crates/librepcb/src/board.rs` | {n} part(s) whose device, package, or footprint is not in the project's library: their pads and drawings are omitted |
| `crates/librepcb/src/board.rs` | {n} bent slot(s) of pads: the hole is omitted, and the pad is kept |
| `crates/librepcb/src/board.rs` | {n} pad(s) whose outline holds no area: omitted |
| `crates/librepcb/src/board.rs` | {n} pad(s) with a paste setting in millimeters, which no file explains: omitted |
| `crates/librepcb/src/board.rs` | {n} bent slot(s) without plating: omitted |
| `crates/librepcb/src/board.rs` | {n} drawing(s) on a layer we cannot place: omitted |
| `crates/librepcb/src/board.rs` | {n} hidden grab area(s) of the editor: omitted |
| `crates/librepcb/src/board.rs` | {n} plated cutout(s): cut out, and the plating of the edge is omitted |
| `crates/librepcb/src/board.rs` | {n} filled drawing(s) that hold no area: omitted |
| `crates/librepcb/src/board.rs` | {n} drawing(s) with lines of no width and no filling: omitted |
| `crates/librepcb/src/board.rs` | {n} text(s) on the mask, on an outline, or on a layer we cannot place: omitted |
| `crates/librepcb/src/board.rs` | {n} trace(s) on a layer the board does not have: omitted |
| `crates/librepcb/src/board.rs` | {n} trace(s) with an end we cannot find, such as a pad of a part that is not in the library: omitted |
| `crates/librepcb/src/board.rs` | {n} trace(s) without a length: omitted |
| `crates/librepcb/src/board.rs` | {n} plane(s) without an area or on a layer the board does not have: omitted |
| `crates/librepcb/src/board.rs` | {n} keepout zone(s) that hold no area: omitted |
| `crates/librepcb/src/board.rs` | {n} layer(s) of a keepout zone that the board does not have: omitted |
| `crates/librepcb/src/board.rs` | {n} keepout zone(s) that keep mask openings out: that setting is omitted |
| `crates/librepcb/src/board.rs` | {n} keepout zone(s) on no copper layer of the board: omitted |
| `crates/librepcb/src/board.rs` | {n} outline(s) that hold no area: omitted |
| `crates/librepcb/src/board.rs` | {n} cutout(s) of a board without an outline: omitted |
| `crates/librepcb/src/board.rs` | {n} outline(s) beside the board's largest one: omitted |
| `crates/librepcb/src/board.rs` | {n} cutout(s) that hold no area: omitted |
| `crates/librepcb/src/board.rs` | {n} lock(s) of drawings, zones, and pads against moving: omitted |
| `crates/librepcb/src/board.rs` | {n} plane(s): the file never holds their copper, and no copper is made up, so it is omitted |
| `crates/dutchman-electronics/src/librepcb_project.rs` | LibrePCB: {n} drawing(s) on solder paste are omitted |
| `crates/fritzing/src/notes.rs` | Fritzing: omitted {count} {things}: {why} |
| `crates/fritzing/src/notes.rs` | Fritzing: omitted {} more things |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted the outline of {count} more board(s): we read one board of a sketch, so the largest one is used, and what lies on the others stays in its place beside it |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted the ring around {count} hole(s): no sketch shows whether it is copper |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted the pads of {count} part(s): they come from Fritzing's parts library, and the file does not hold their drawings |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted {count} copper shape(s) in the drawings of parts that belong to no pin |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted the silkscreen drawing of {count} part(s) on the bottom: no sketch shows where it is printed then |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted {count} silkscreen shape(s) in the drawings of parts, on a layer that the part file does not name |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted {count} shape(s) in the drawings of parts, on no layer that we know |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted the end of {count} data field(s) of parts, or all of it: we keep 100 fields of a part, with 200 letters each |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted the printed name of {count} part(s): no sketch shows where it stands |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count} pad(s) have copper on the bottom only, because the board has one copper layer: the copper on the top is omitted, and the holes are not plated |
| `crates/gerber/src/layer.rs` | a {region or clearing region}{of net} around {place} mm with {count} edges was omitted: its outline crosses itself too many times, or has too many edges in one place |
| `crates/gerber/src/layer.rs` | {count} more region(s) whose outline crosses itself too many times were omitted |
| `crates/gerber/src/assemble.rs` | {name}: {count} region(s) of the profile that cross themselves into equal parts were omitted: they are no edge of a board |
| `crates/board-neutral/src/repair.rs` | {count} sliver(s) of {area} mm2 in all, no wider than 0.01 mm on average, still crossed themselves after the contour was taken apart and were left out. (region.self_intersecting at {path}) |
| `crates/board-neutral/src/repair.rs` | A piece of this shape still crosses itself{place} after it was taken apart, {what is lost}: about {area} mm2. (region.self_intersecting at {path}) |
| `crates/board-neutral/src/repair.rs` | This outline crosses itself{place}. It was taken apart into {count} contour(s) that enclose the same area{what was left out}. {count} sliver(s) of {area} mm2 in all, no wider than 0.01 mm on average, that it goes around twice count once. (region.self_intersecting at {path}) |
| `crates/board-neutral/src/repair.rs` | This {object} was left out{reason}. It crosses itself{place}, and the source does not say which part is filled. Its contour measures about {area} mm2.{besides} |
| `crates/board-neutral/src/repair.rs` | This hole crosses itself{place}, and we cannot tell which part of it is open. It was left out, so {what that does}. Its contour measures about {area} mm2. (region.self_intersecting at {path}) |

## Assumed values

| Source | Message or dynamic fragment |
|---|---|
| `crates/eagle-brd/src/silk.rs` | {twice} solder mask opening(s) whose outline goes around some area twice: we open that area too, with straight edges in place of arcs. No test board shows what Eagle does there: check the mask |
| `crates/dutchman-electronics/src/package.rs` | {count} component(s) have a 3D body in the file that could not be built; each got a  standard {package} body (recognized from its pads): {names} |
| `crates/dutchman-electronics/src/package/block_height.rs` | the height of the file's own body of this part was not used ({why}); the body keeps the standard {height} mm |
| `crates/dutchman-electronics/src/package/over_block.rs` | the file's body of this part could not be built ({why}), so a body of its package stands  in: the size follows the pads, and the height is {the file's or its own} |
| `crates/gencad/src/layers.rs` | board(s) with no stack-up: the default stack-up was assumed; inner copper layers are placed evenly through the thickness |
| `crates/gencad/src/tracks.rs` | via(s) whose padstack does not say where they end: they are read as through vias |
| `crates/gencad/src/parts.rs` | part(s) with the name of another one: the file gives nets by the names of parts, so a pad may have the net of the other part's pad |
| `crates/gencad/src/parts.rs` | part(s) with the value of their device: KiCad gives parts with one footprint one device, so it may be the value of another part |
| `crates/kicad-pcb/src/reader.rs` | custom pad curve(s) drawn as chords, with copper at most 0.002 mm outside the curve's |
| `crates/kicad-pcb/src/reader.rs` | curve(s) past the 4,000,000 straight pieces we draw for one board (omitted) |
| `crates/kicad-pcb/src/reader.rs` | custom pad curve(s) past the 500,000 straight pieces we draw in the pads of one board (omitted) |
| `crates/kicad-pcb/src/reader.rs` | zone(s) on no copper layer of the board were omitted |
| `crates/kicad-pcb/src/reader.rs` | zone(s) whose saved fill we could not read |
| `crates/kicad-pcb/src/marks.rs` | net-tie pad group(s) past the 256 of a footprint, or pad(s) of a group past its 1024, omitted |
| `crates/board-neutral/src/widths.rs` | {count} drawing(s) on silkscreen or documentation layers have a width of zero in  the original. The new file draws them 0.1 mm wide, so you can still see them.  Nothing on copper, solder mask, paste, or the board outline changed. |
| `crates/altium-pcbdoc/src/copper.rs:1110` | {middle_own} pad(s) have a middle size or shape of their own; inner layers are  drawn with the top size and shape |
| `crates/altium-pcbdoc/src/copper.rs:1119` | {bottom_unread} pad(s) have a bottom shape of their own that is not read yet;  the bottom is drawn with the top size and shape |
| `crates/altium-pcbdoc/src/mask.rs:62` | the solder mask expansion is negative ({value:.4} mm); the mask is opened  at the pad's edge instead |
| `crates/altium-pcbdoc/src/planes.rs:212` | no board-wide {} rule: Altium's default values are used for the planes |
| `crates/altium-pcbdoc/src/planes.rs:258` | plane connect style {style:?} is not read yet; vias and pads of a plane's net  are drawn with a thermal relief |
| `crates/altium-pcbdoc/src/planes.rs:268` | thermal reliefs with {} spokes are not read yet; drawn with 4 |
| `crates/altium-pcbdoc/src/planes.rs:752` | {} split-plane region(s) that lie inside another one have no split line around  them; the outer region keeps the plane clearance from them |
| `crates/altium-pcbdoc/src/planes.rs:478` | {default_pull_back} split-plane region(s) on a plane whose pull-back the stack  does not give; Altium's default of 0.508 is used around cutouts |
| `crates/altium-pcbdoc/src/texts.rs:270` | {unknown_fonts} stroke text(s) name a stroke font other than Default, Sans Serif,  or Serif; drawn in Default |
| `crates/kicad-pcb/src/appearance.rs:81` | Unknown {kind} color \"{value}\"; we use the default color |
| `crates/kicad-pcb/src/reader.rs:443` | Bezier curve(s) approximated by measured STEP curvature chords (singular curves use a 0.001 mm control-hull bound) |
| `crates/kicad-pcb/src/reader.rs:1394` | text box border(s) drawn solid instead of patterned |
| `crates/kicad-pcb/src/reader.rs:2713` | board(s) whose stack-up has no dielectric thickness: the board thickness was used instead |
| `crates/kicad-pcb/src/reader.rs:2792` | board(s) with no stack-up: the default stack-up was assumed; inner copper layers are placed evenly through the thickness |
| `crates/tscircuit-json/src/lib.rs:635` | Circuit JSON stack: copper depths spread evenly through the board; unspecified copper weight uses 0.035 mm copper |
| `crates/tscircuit-json/src/lib.rs` | Circuit JSON board material: {material}; substrate uses the default FR4 appearance, and the name is not kept: a file without a material means fr4 |
| `crates/tscircuit-json/src/lib.rs` | Circuit JSON board material: {material}; substrate uses the default FR4 appearance, and the material is not kept: we hold a material only on a sheet of the stack, and this file lists no sheets |
| `crates/tscircuit-json/src/lib.rs:1112` | {ovals} oval element(s) approximated by pill contours; elliptical walls and copper differ from tscircuit's view |
| `crates/tscircuit-json/src/lib.rs:1122` | {open_vias} Circuit JSON via(s) drawn with exposed drills on a face that neither the via nor the board tents, as tscircuit's view draws them |
| `crates/tscircuit-json/src/lib.rs` | trace route via(s) that join an inner layer: read as through, since a route does not say how deep the hole goes |
| `crates/tscircuit-json/src/lib.rs` | trace segment(s) without a width that can be read: drawn 0.15 mm wide |
| `crates/tscircuit-json/src/lib.rs` | silkscreen element(s) that name neither the top nor the bottom layer: drawn on the top |
| `crates/tscircuit-json/src/lib.rs` | silkscreen element(s) of a pcb_component without a named source component: drawn without an owner |
| `crates/tscircuit-json/src/lib.rs` | silkscreen field(s) is_filled, has_stroke, or is_stroke_dashed that are not true or false: read as absent |
| `crates/tscircuit-json/src/lib.rs` | silkscreen element(s) with a rotation that is not a usable angle: drawn upright |
| `crates/tscircuit-json/src/lib.rs` | silkscreen rectangle(s) with a corner_radius above half the short side: capped there |
| `crates/tscircuit-json/src/lib.rs` | silkscreen rectangle(s) with a corner_radius below zero or not a length: drawn with square corners |
| `crates/tscircuit-json/src/lib.rs` | silkscreen element(s) with neither a fill nor a stroke: nothing is drawn |
| `crates/tscircuit-json/src/lib.rs` | filled silkscreen element(s) with a stroke: we center it on the edge of the fill, and the definitions do not say where it lies |
| `crates/tscircuit-json/src/lib.rs` | dashed silkscreen stroke(s): drawn solid |
| `crates/tscircuit-json/src/lib.rs` | silkscreen element(s) without a stroke_width and with no default we know of: drawn 0.1 mm wide |
| `crates/tscircuit-json/src/lib.rs` | silkscreen element(s) whose pcb_component_id names no pcb_component: drawn without an owner |
| `crates/tscircuit-json/src/lib.rs` | silkscreen text(s) that name a font other than tscircuit2024: drawn in tscircuit2024 |
| `crates/tscircuit-json/src/lib.rs` | silkscreen text(s) with an is_knockout that is not true or false: drawn as plain ink |
| `crates/tscircuit-json/src/lib.rs` | silkscreen text(s) with a font_size that is not a length: drawn 0.2 mm high |
| `crates/tscircuit-json/src/lib.rs` | silkscreen text(s) with an anchor_alignment that is not one of the nine anchors: drawn centered on the anchor |
| `crates/tscircuit-json/src/lib.rs` | silkscreen text(s) with an is_mirrored that is not true or false: mirrored on the bottom only |
| `crates/tscircuit-json/src/lib.rs` | board(s) without num_layers that name an inner layer: read with 4 copper layers |
| `crates/tscircuit-json/src/lib.rs` | board(s) without num_layers: read with 2 copper layers, not the definitions' default of 4 |
| `crates/tscircuit-json/src/lib.rs` | element(s) with a rotation that is not a usable angle: read as not turned |
| `crates/tscircuit-json/src/lib.rs` | plated hole(s) whose layers leave out an outer layer: drawn on every copper layer |
| `crates/tscircuit-json/src/lib.rs` | tapered trace segment(s): drawn at their start width |
| `crates/tscircuit-json/src/lib.rs` | {count} copper pour(s) are fixed copper: Circuit JSON gives no fill settings |
| `crates/tscircuit-json/src/lib.rs` | keepout(s) whose pcb_component_id names no part with a name: read without a part |
| `crates/tscircuit-json/src/layered.rs` | {merged} plated hole(s) with more copper on some layers: each is read as one pad with the surface pads over it |
| `crates/tscircuit-json/src/layered.rs` | Surface copper over the hole of {names} stays a separate pad: one pad cannot hold its solder mask or paste |
| `crates/tscircuit-json/src/design.rs` | {count} courtyard outline(s) read, drawn with a 0.1 mm line |
| `crates/tscircuit-json/src/design.rs` | oval solder paste opening(s): approximated by pill contours |
| `crates/tscircuit-json/src/design.rs` | text(s) on copper or in notes with an unusable field: drawn with the default |
| `crates/tscircuit-json/src/design.rs` | dashed note drawing(s): drawn solid |
| `crates/eagle-brd/src/copper.rs:876` | {assumed} pads without diameter approximated as 1.5 times drill; the board has no readable annulus rules for pads |
| `crates/eagle-brd/src/copper.rs` | {ruled} pad diameters taken from the outer annulus rules (missing or smaller saved diameter) |
| `crates/eagle-brd/src/copper.rs` | {uneven_rings} pad(s) have the ring of the top annulus rule on both sides; the bottom rule differs or is missing, and is not used |
| `crates/eagle-brd/src/lib.rs:673` | Board thickness assumed to be 1.6 mm; copper depths are evenly spaced |
| `crates/eagle-brd/src/silk.rs` | {n} drawings of bottom parts stay on {layer}: whether a mirrored part moves them to a layer of the other side is not known |
| `crates/ipc2581/src/lib.rs:702` | no stack-up: default stack-up assumed; inner copper placed evenly |
| `crates/ipc2581/src/lib.rs:726` | stack-up adds up to {total:.3} mm; using the sum instead of overallThickness |
| `crates/odbpp/src/stack.rs:229` | ODB++: no stack-up ({why}): a default 1.6 mm stack-up is assumed; inner copper  is placed evenly |
| `crates/eagle-brd/src/copper.rs:492` | via diameters taken from annulus rules (no saved diameter, or a buried via); microvia rules not evaluated |
| `crates/eagle-brd/src/copper.rs:494` | via diameters taken from outer annulus rules (missing or smaller saved diameter); inner/microvia rules not evaluated |
| `crates/eagle-brd/src/copper.rs:500` | vias drawn with their outer ring on inner layers too; the design rules set another size there |
| `crates/eagle-brd/src/copper.rs:505` | vias saved with a ring smaller than their hole, drawn without a ring |
| `crates/gerber/src/assemble.rs:411` | role from file name, no X2 attribute: {} |
| `crates/gerber/src/assemble.rs` | we read {name} as the board outline: no file says that it is the outline, and the lines of this one alone run around all of the copper |
| `crates/gerber/src/assemble.rs` | ; {inside} closed path(s) inside it were not read as cutouts |
| `crates/gerber/src/assemble.rs` | {name} was not taken for the board outline, although its lines run around all of the copper: we could not read {files}, which could be the outline too |
| `crates/gerber/src/assemble.rs:1248` | no job file: the board is taken as {DEFAULT_THICKNESS} mm thick |
| `crates/gerber/src/assemble.rs` | {name} states no polarity (.FilePolarity): it was read as positive, so what it draws is solder mask and the rest of the board is open |
| `crates/gerber/src/lib.rs` | {name} states no polarity (.FilePolarity): what it draws was read as the openings of the solder mask |
| `crates/gerber/src/assemble.rs` | the folder also holds another board's files, and nothing says which board these drill files are for, so their holes were read into this one: {} |
| `crates/gerber/src/assemble.rs:1561` | the set has no drill file in Gerber form: the holes are as the drill files give them, so a square hole is read as a round one |
| `crates/tscircuit-json/src/via_span.rs:8` | {count} drill layer pairs of vias that name no span on this board (the vias are read as through) |
| `crates/dutchman-electronics/src/overlay/area_budget.rs` | {count} drawn area(s) left out, the smallest first: the drawing budget of {budget} points is used up ({layers}) |
| `crates/dutchman-electronics/src/overlay/area_budget.rs` | {count} drawn area(s) left out, the smallest first: their edges cross or crowd too much to draw more than {budget} points ({layers}) |
| `crates/dutchman-electronics/src/overlay/fit.rs` | Circuit JSON does not say which point of a text its anchor is. We place these texts so that their letters stand where the original has them when a program puts the outer edges of the drawn letters on the anchor. A program that reads the anchor in another way can draw them up to {far:.3} mm from there. |
| `crates/dutchman-electronics/src/overlay/fit.rs` | The letters of Circuit JSON are wider than the original's. To hold the length of these texts, we made their letters lower than on the original board, by up to {short:.3} mm. |
| `crates/dutchman-electronics/src/overlay/fit.rs` | We do not have the widths of all the letters of this text, so its letters in Circuit JSON are as high as on the original board and it can be longer than there |
| `crates/dutchman-electronics/src/overlay/fit.rs` | We do not have the letter shapes of this text's font, so we kept the size we wrote before. Its letters in Circuit JSON can be lower than on the original board |
| `crates/dutchman-electronics/src/model_map.rs` | {count} row(s) of the user's model map were used for no part of this board, at line(s) {lines} |
| `crates/dutchman-electronics/src/model_map.rs` | {count} row(s) of the user's model map name another board, at line(s) {lines} |
| `crates/librepcb/src/rules.rs` | {n} rule(s) for pads on outer layers that no file explains: each pad keeps its own shape |
| `crates/librepcb/src/texts.rs` | {n} field(s) of texts and values that we cannot fill in: kept as written |
| `crates/librepcb/src/texts.rs` | {n} text(s) too long with their fields: kept as written |
| `crates/librepcb/src/texts.rs` | {n} text(s) that turn themselves upright, at a turn that no file proves: assumed |
| `crates/librepcb/src/texts.rs` | {n} text(s) of several lines: the distance between the lines is assumed |
| `crates/librepcb/src/board.rs` | {n} board thickness not in the file: 1.6 mm assumed |
| `crates/librepcb/src/board.rs` | {n} object(s) on a net that the circuit does not have: read without a net |
| `crates/librepcb/src/board.rs` | {n} pad(s) with a shape of their own on inner layers, which the file does not give: the outer shape is used there |
| `crates/librepcb/src/board.rs` | {n} pad(s) of version 0.1, which says nothing of a pad's paste: paste by the board's rule is assumed |
| `crates/librepcb/src/board.rs` | {n} outline(s) that do not end where they start: closed with a straight line |
| `crates/librepcb/src/board.rs` | {n} drawing(s) of a documentation layer with lines of no width: drawn 0.05 mm wide |
| `crates/librepcb/src/board.rs` | {n} square or octagonal via(s): read as round |
| `crates/librepcb/src/board.rs` | {n} keepout zone(s): what each setting keeps out is taken from its name |
| `crates/librepcb/src/board.rs` | {n} board without an outline: its shape is not known |
| `crates/librepcb/src/board.rs` | {n} outline(s) inside the board's outline: read as cutouts |
| `crates/fritzing/src/sketch.rs` | Fritzing: the sketch states no board thickness, no solder mask, and no solder paste: 1.6 mm and 0.035 mm of copper are assumed |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count shapes} inside the outline {is or are} read as cut out of the board: no sketch that we have seen shows how such a shape is meant |
| `crates/fritzing/src/sketch.rs` | Fritzing: curves in the outline and in drawings are made of short straight lines |
| `crates/fritzing/src/sketch.rs` | Fritzing: the font of the texts is not in the file: they are drawn in our own letters, with capitals 0.7 times as high as the font size |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count pads} on other sides in the drawing than in the part file: only the sides that both name are read |
| `crates/kicad-sch/src/design.rs` | {guessed} symbols do not say what they are called on their sheet; we took their first or their written reference |
| `crates/kicad-sch/src/parts.rs` | {unnumbered} references have no number yet; the symbols that share one are listed as one part, and KiCad names their nets differently |
| `crates/kicad-sch/src/nets.rs` | {count} nets have two equally strong global names on different sheets; KiCad may show the other one |
| `crates/kicad-sch/src/nets.rs` | {count} nets have the name of another net and got a number behind it; KiCad may number them the other way around |
| `crates/kicad-sch/src/file.rs` | the schematic has bytes that are not UTF-8 text; they were replaced |

## Unsupported records

| Source | Message or dynamic fragment |
|---|---|
| `crates/eagle-brd/src/rules.rs` | Net class width, drill, and clearance values omitted for {} |
| `crates/altium-pcbdoc/src/components.rs` | {libraries} component(s) name the library their footprint came from: omitted, since we have no test board that shows what the field holds |
| `crates/altium-pcbdoc/src/appearance.rs:280` | {unreadable} solder mask or silkscreen color(s) in 3DCONFIGURATION could not be  read; left out |
| `crates/altium-pcbdoc/src/components.rs:118` | {label} was not read: {why} |
| `crates/altium-pcbdoc/src/copper.rs:730` | {count} {what} on plane layer {layer} not read yet |
| `crates/altium-pcbdoc/src/copper.rs:737` | {count} {what} on {layer} not read yet |
| `crates/altium-pcbdoc/src/copper.rs:744` | {} {what} left out: an angle in them is not a number of degrees |
| `crates/altium-pcbdoc/src/copper.rs:782` | {on_layer} {what} on {KEEPOUT_LAYER} left out: a keepout is a rule for placing  and routing, not part of the board |
| `crates/altium-pcbdoc/src/copper.rs:1640` | {count} {what} not read yet |
| `crates/altium-pcbdoc/src/copper.rs:1764` | {stream}: unknown record type {kind:#04x} at byte {at}; the rest of the  stream was not read |
| `crates/altium-pcbdoc/src/models.rs:281` | {free_bottom} 3D bod(ies) that belong to no component and are projected onto the  bottom not read yet |
| `crates/altium-pcbdoc/src/models.rs:335` | {} component 3D bod(ies) not read: {why}; of {} |
| `crates/altium-pcbdoc/src/project.rs:230` | variant \"{}\" has a variation of {designator} of kind {}, not read |
| `crates/kicad-pcb/src/reader.rs:93` | locked flag(s) (editor state is not retained) |
| `crates/eagle-brd/src/copper.rs` | {locks} locked flag(s) (editor state is not retained) |
| `crates/kicad-pcb/src/reader.rs:100` | net-tie pad group(s) (electrical grouping is not retained) |
| `crates/kicad-pcb/src/reader.rs:119` | {} field(s) (source metadata is not retained) |
| `crates/kicad-pcb/src/reader.rs:129` | {} footprint setting(s) (source metadata is not retained) |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) of an unsupported kind |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) without a position |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) with unreadable position |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) with unreadable rotation |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) with unreadable size |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) with empty or oversized text |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) with unreadable error correction |
| `crates/kicad-pcb/src/barcode.rs` | barcode(s) with unreadable caption size |
| `crates/kicad-pcb/src/barcode.rs` | non-square QR barcode(s) |
| `crates/kicad-pcb/src/reader.rs:469` | drawing item(s) of kind \"{kind}\" (not read) |
| `crates/kicad-pcb/src/reader.rs:480` | drawing item(s) with unreadable numbers |
| `crates/kicad-pcb/src/reader.rs:1101` | table(s) with unreadable cell bounds |
| `crates/kicad-pcb/src/reader.rs:1175` | table border segment(s) with unreadable widths |
| `crates/kicad-pcb/src/reader.rs:1632` | zone fill piece(s) with unreadable points |
| `crates/kicad-pcb/src/reader.rs:1763` | footprint zone(s) omitted to match KiCad STEP export |
| `crates/kicad-pcb/src/reader.rs:1791` | footprint item(s) of kind \"{other}\" (not read) |
| `crates/kicad-pcb/src/reader.rs:1864` | footprint variant entr(ies) without a name (not read) |
| `crates/kicad-pcb/src/reader.rs:1883` | footprint variant do-not-populate setting(s) that are neither yes  nor no (not read) |
| `crates/kicad-pcb/src/reader.rs:1895` | footprint variant field(s) {} (not read; only the Value is) |
| `crates/kicad-pcb/src/reader.rs:1903` | footprint variant setting(s) {other} (not read) |
| `crates/kicad-pcb/src/reader.rs:2739` | stack-up thickness value(s) unreadable; omitted |
| `crates/kicad-pcb/src/reader.rs:2860` | board variant(s) without a name (not read) |
| `crates/kicad-pcb/src/reader.rs:3025` | board item(s) of kind \"{head}\" were left out; KiCad 10 STEP export leaves them out too |
| `crates/kicad-pcb/src/reader.rs:3045` | board item(s) of kind \"{other}\" (not read) |
| `crates/kicad-pcb/src/stackup.rs:61` | stack-up field(s) with thickness lock or metadata dropped |
| `crates/kicad-pcb/src/reader.rs:121` | zone setting(s) (how KiCad made the fill; the saved fill is read) |
| `crates/kicad-pcb/src/reader.rs:135` | board default(s) that turn on via protection (only each via's own settings are read) |
| `crates/gerber/src/aperture.rs:387` | macro word {word} is not understood |
| `crates/gerber/src/drill.rs:474` | {} line(s) not defined by XNC were skipped |
| `crates/gerber/src/layer.rs:519` | a negative image polarity (IPNEG) is not read yet |
| `crates/gerber/src/layer.rs:525` | axis select AS{rest} is not read yet |
| `crates/gerber/src/layer.rs:530` | image rotation IR{rest} is not read yet |
| `crates/gerber/src/layer.rs:540` | {code}{rest} is not read yet |
| `crates/gerber/src/layer.rs:561` | format FS{rest} is not understood |
| `crates/gerber/src/layer.rs:1335` | {n} command(s) the Layer Format does not define were skipped |
| `crates/gerber/src/layer.rs:1360` | {n} attribute command(s) were skipped: a name empty or longer than  {MAX_ATTRIBUTE_NAME} bytes, a value longer than {MAX_ATTRIBUTE_VALUE} bytes or  of more than {MAX_ATTRIBUTE_FIELDS} fields (the attribute no longer applies),  or more than {MAX_ATTRIBUTES} attributes at once |
| `crates/tscircuit-json/src/lib.rs:306` | We omitted pcb_panel records (no panel substrate), {excluded} elements of other boards, and {unowned} unassigned PCB/CAD elements; shared source metadata is retained. |
| `crates/tscircuit-json/src/lib.rs:538` | {} more board(s) in this file (a panel?) were not read; only the first |
| `crates/tscircuit-json/src/lib.rs:902` | {k} elements (not read yet) |
| `crates/tscircuit-json/src/lib.rs:1145` | {count} {kind} element(s) with a missing or unusable field were not read |
| `crates/tscircuit-json/src/loss.rs:17` | {kind} element(s) (source or schematic data is not retained in the board model) |
| `crates/tscircuit-json/src/loss.rs:44` | {kind} field(s) {key} (not retained in the board model) |
| `crates/tscircuit-json/src/loss.rs` | {kind} field(s) metadata.kicad_footprint (only its name is retained in the board model) |
| `crates/eagle-brd/src/copper.rs:563` | invalid elements omitted |
| `crates/eagle-brd/src/copper.rs:640` | package {tag}s omitted {why} |
| `crates/eagle-brd/src/lib.rs:614` | {panels} separate panel contours ({pieces} pieces) left out; we keep the largest contour |
| `crates/eagle-brd/src/silk.rs:23` | omitted layer role |
| `crates/ipc2581/src/copper.rs:597` | {count} {kind} not read |
| `crates/ipc2581/src/lib.rs:803` | {count} {kind} not read |
| `crates/odbpp/src/copper.rs:145` | a symbol that is not understood |
| `crates/odbpp/src/copper.rs:150` | a record that is not understood |
| `crates/odbpp/src/copper.rs:643` | ODB++: net names are not read: {e} |
| `crates/odbpp/src/drills.rs:300` | ODB++: {dropped} drill record(s) on {} are not understood and are omitted; a missing plated hole or via can open a net |
| `crates/odbpp/src/lib.rs:202` | counted, not read |
| `crates/odbpp/src/lib.rs:241` | its side is unknown, so its openings are counted, not read |
| `crates/odbpp/src/lib.rs:416` | ODB++: {unknown} key(s) or block(s) of the job information and matrix are not understood |
| `crates/odbpp/src/lib.rs:497` | ODB++: {features} {what} feature(s) on {layers} layer(s) are not read yet |
| `crates/board-model/src/board_mapping.rs` | {omitted} drawing(s) on layers left out were omitted (mapping) |
| `crates/board-model/src/board_mapping.rs` | the nets of {nets} track(s) and filled area(s) were omitted: their layer is no longer copper (mapping) |
| `crates/odbpp/src/copper.rs` | ODB++: {} pad(s) of parts with a hole inside their copper are copper areas; their pad number and part are omitted |
| `crates/odbpp/src/documents.rs` | ODB++: the drawings on {layer} cannot be read and are omitted: {e} |
| `crates/odbpp/src/documents.rs` | ODB++: the {count} drawing(s) on {layer} are omitted: the documentation layers hold more than {MAX_DRAWN} drawings and points |
| `crates/odbpp/src/documents.rs` | ODB++: {strokes} stroke(s) on documentation layers spell text ({texts}); they are kept as strokes, and the text's font, height, and anchor are omitted |
| `crates/odbpp/src/documents.rs` | ODB++: {n} record(s) on documentation layers are omitted: {why} |
| `crates/odbpp/src/packages.rs` | ODB++: the outlines of the packages are omitted: {e} |
| `crates/odbpp/src/packages.rs` | ODB++: {without} part(s) have no package outline that we read; it is omitted |
| `crates/odbpp/src/packages.rs` | ODB++: the package outlines of {over} part(s) are omitted: the outlines hold more than {MAX_DRAWN} points |
| `crates/odbpp/src/parts.rs` | ODB++: {bare} pin(s) of parts have no copper pad; their names and places are omitted |
| `crates/odbpp/src/mask.rs` | ODB++: {opened} via tenting mark(s) omitted: the solder mask has an opening at the via |
| `crates/odbpp/src/netlist.rs` | ODB++: the cadnet netlist cannot be read and is omitted |
| `crates/odbpp/src/netlist.rs` | ODB++: {count} record(s) of the cadnet netlist cannot be read and are omitted |
| `crates/odbpp/src/netlist.rs` | ODB++: {count} point(s) of the cadnet netlist lie at no pad or via and are omitted |
| `crates/odbpp/src/netlist.rs` | ODB++: {count} point(s) of the cadnet netlist name another net than the layout; the net of the  layout is kept and the other one is omitted |
| `crates/odbpp/src/mask.rs:382` | {NOTE} {n} solder mask record(s) are not read: {why} |
| `crates/odbpp/src/outline.rs:169` | profile: the record \`{}\` is not understood |
| `crates/odbpp/src/parts.rs:186` | ODB++: {n} {what} are not read |
| `crates/odbpp/src/paste.rs:93` | ODB++: {n} solder paste record(s) are not read: {why} |
| `crates/odbpp/src/silk.rs:286` | ODB++: {n} silkscreen record(s) are not read: {why}{shown} |
| `crates/gerber/src/assemble.rs:475` | the job file's {} design rule entr(ies) (DesignRules: spacing and minimum line width) are not kept |
| `crates/gerber/src/assemble.rs:485` | the job file marks the board {}; this is not kept |
| `crates/gerber/src/assemble.rs:494` | the job file's stack-up gives {} for its materials; not kept |
| `crates/gerber/src/assemble.rs` | the job file gives the board's vias protection of IPC-4761 type {}, without saying which vias; this is not kept |
| `crates/gerber/src/layer.rs:1495` | attributes with no place in the board model were not used: {} |
| `crates/gerber/src/assemble.rs` | the copper layers have no .N net attributes: {count} net(s), named Net-1 and on, were made from copper that touches, joined through plated holes |
| `crates/gerber/src/assemble.rs` | {bare_pads} flash(es) under a solder mask opening, with no .P attribute and no hole, became pads of no part |
| `crates/gerber/src/assemble.rs` | no component layer: {} part(s) were made from the .P attributes of the copper layers, each at the middle of its pads at rotation 0, with no footprint name or value |
| `crates/kicad-pcb/src/reader.rs:1988` | footprint(s) marked out of the bill of materials, the position files, or the schematic (the marks are not retained) |
| `crates/kicad-pcb/src/reader.rs` | footprint(s) marked to pass a design check without a courtyard or with bridged mask openings (the marks are not retained) |
| `crates/librepcb/src/notes.rs` | {n} unknown record(s) {record} in {parent}: omitted |
| `crates/librepcb/src/notes.rs` | {n} more unknown record(s): omitted |
| `crates/librepcb/src/board.rs` | {n} locked flag(s) (editor state is not retained) |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count} trace(s) have more data than we know, perhaps a curve, which is omitted: drawn straight |
| `crates/fritzing/src/sketch.rs` | Fritzing: omitted {count} connection(s): the other end is not in the sketch |
| `crates/kicad-sch/src/lib.rs` | {} text variables are not known and stay as they are written |
| `crates/kicad-sch/src/nets.rs` | {count} sheet pins have no hierarchical label of their name on the sheet below; nothing is connected through them |

## Changed details of objects that are kept

The adapter and the writers say these at the detail, not at the object: the object is in the new file.

| Source | Message or dynamic fragment |
|---|---|
| `crates/board-neutral/src/lib.rs` | This copper text was part of a footprint. Its letters are copper of the board now, so moving the part does not move them. |
| `crates/board-neutral/src/drawings.rs` | The original places this text by the line its letters stand on. The new file places it by its bottom edge instead, so it can sit a little higher or lower. |
| `crates/board-neutral/src/drawings.rs` | The TrueType font of this text has no name, so the new file does not name it, and a program draws the letters in another font. |
| `crates/board-neutral/src/drawings.rs` | The new file names the font {name:?} but does not include it. Install that font, or the letters can look different. |
| `crates/board-neutral/src/drawings.rs` | This text can start a little farther along its line than on the original board: the new file does not take off the empty space beside its first letter. |
| `crates/board-neutral/src/drawings.rs` | The new file does not state the size of the box behind these cut-out letters, so it can be different. Compare it with the original board. |
| `crates/board-neutral/src/drawings.rs` | This text is on copper in KiCad's own stroke font. A program that does not have that font draws other letters, and they may touch other copper. |
| `board-format/crates/dutchman-board-format-kicad/src/lib.rs` | This footprint has a colon in its name. The new file holds the whole name, but KiCad reads what is before the colon as the name of a library, so only the rest is the name of the footprint there. Rename it there if you need the whole name |
| `board-format/crates/dutchman-board-format-kicad/src/pad_shapes.rs` | We do not know whether the solder mask opens over the {front or back} of this pad, so it stays covered there. Check it before you make the board |

## Limits reached

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/overlay/path_budget.rs` | {count} drawn path(s) were partly or wholly omitted on {side}: the path drawing budget of {limit} points is used up |
| `crates/dutchman-electronics/src/overlay/path_budget.rs` | {count} drawn path(s) were partly or wholly omitted on {side}: the path drawing limit of 4096 segments is reached |
| `crates/altium-pcbdoc/src/components.rs:189` | and {} more component(s) were not read |
| `crates/altium-pcbdoc/src/project.rs:276` | variant \"{}\" has {more} more change(s) that were not read |
| `crates/altium-pcbdoc/src/fonts.rs:197` | the embedded font {face} could not be unpacked ({}; {budget} of the  {limit} bytes allowed for all fonts were left for it); {n} text(s) use  it, and their position, height, and rotation are read |
| `crates/kicad-pcb/src/embedded_models.rs:46` | embedded file(s) past the first {MAX_FILES} of a list were not read |
| `crates/kicad-pcb/src/fonts.rs:56` | embedded file(s) past the first {MAX_FILES} were not read |
| `crates/kicad-pcb/src/reader.rs:2919` | number(s) beyond 100 m for a position or 10 m for a size were treated as unreadable, and the items holding them dropped |
| `crates/kicad-pcb/src/reader.rs:3082` | Edge.Cuts piece(s) beyond the limit were not joined |
| `crates/gerber/src/component.rs:255` | {} more attribute(s) on parts, with names past the first {MAX_UNREAD_NAMES}  named above, were not read: the board model has no place for them |
| `crates/tscircuit-json/src/lib.rs:811` | silkscreen texts past the stroke budget |
| `crates/eagle-brd/src/mask.rs:16` | 1 stop-frame rule assumption: equal saved minimum and maximum decide the expansion; the multiplier's reference dimension is unmeasured |
| `crates/eagle-brd/src/mask.rs:25` | 1 missing or invalid via-stop limit; via tenting unknown |
| `crates/eagle-brd/src/copper.rs` | {assumed_openings} drilled pad(s) or open via(s) get less than the largest stop frame: we assume that mvStopFrame multiplies the diameter of their ring, as it does the smaller side of a surface pad |
| `crates/eagle-brd/src/copper.rs` | {bare_holes} hole(s) without a pad get the largest stop frame as their mask opening: no measurement shows what Eagle does there |
| `crates/kicad-sch/src/lib.rs` | {} text variables name each other without end or make a text too long; they stay as they are written |
| `crates/dutchman-electronics/src/model_map_color.rs` | model map line {line}: {part}'s body color was not changed: {reason} (several STEP colors, an unreadable color scheme, no usable body, or the color copy size limit) |
| `board-format/crates/dutchman-board-core/src/listed.rs` | This note lists only the first {MAX_LISTED} of them |

## Retained information

| Source | Message or fragment |
|---|---|
| `crates/board-model/src/layer_mapping.rs` | {name} drawn as {description} ({why}) |

Printed Eagle part layers are a choice of ours, rather than an export setting saved in the file.
The selection note appears once when something leaves; hidden or empty texts do not count.

| Source | Note |
|---|---|
| `crates/eagle-brd/src/part_text.rs` | We left out {names} name texts, {values} value texts, and {drawings} drawings on part-text layers 25–28. The Eagle file does not say which of these layers are printed; this is our choice. Use --part-text {choices} to change it (read defaults to names). The parts' stored values are unchanged. |
| `crates/dutchman-electronics/src/part_text.rs` | We ignored --part-text for {format}: this format states what is printed. The option only chooses printed part layers in Eagle / Fusion Electronics boards. |

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/package/over_block.rs` | the file's plain block of {size} was replaced by a body of its package: the size follows  the pads, and {the height is the block's or the height stays} |
| `crates/dutchman-electronics/src/package/over_block.rs` | height {top} mm, as the file's own body of this part gives it, in place of the typical {height} mm |
| `crates/dutchman-electronics/src/package/block_height.rs` | height {height} mm, as the file's own body of this part gives it, in place of the standard {height} mm; any standoff up to 0.500 mm is included |
| `crates/board-neutral/src/repair.rs` | {The board outline or A cutout of the board outline} crossed itself{near} in steps  shorter than 0.01 mm. We took {count} such step(s) out of it, and no part of it moved by  more than 0.01 mm. |
| `crates/gencad/src/lib.rs` | file(s) with names that are not UTF-8 text: each byte we cannot read shows as {} |
| `crates/gencad/src/parts.rs` | pad(s) drawn as polygons may differ from the board: KiCad 10 exports trapezoids upside down, and turns pads with cut corners twice |
| `crates/ipc2581/src/copper.rs` | {sharp_corners} pad(s) with cut corners have their other corners drawn sharp; the file does not say whether those are rounded |
| `crates/odbpp/src/copper.rs` | ODB++: {part_cut} pad(s) with cut corners have their other corners drawn sharp; the file does not say whether those are rounded |
| `crates/eagle-brd/src/silk.rs` | {n} texts have an empty value in the file, such as the value of a part that has none. They are not written, and nothing is missing. |
| `crates/eagle-brd/src/pour.rs` | Polygon fill pen behavior is unmeasured for saved Eagle version {version}; we assume a round pen of the polygon's own width, as in measured versions |
| `crates/eagle-brd/src/pour.rs` | Polygon net {net} on layer {id}: its outline crosses itself near {place} mm, so every area it goes around is filled. How EAGLE fills such an outline is not known to us: check the copper there |
| `crates/gerber/src/layer.rs` | {count} region contour(s) cross themselves, the first at {place} mm, which the Layer Format does not allow (4.10.3); every area they go around was taken as inside |
| `crates/gerber/src/layer.rs` | {count} outline(s) of macro apertures (primitive 4) cross themselves, the first in aperture D{number}, which the Layer Format does not allow (4.5.1.6); every area they go around was taken as inside |
| `crates/gerber/src/assemble.rs` | {name}: the board's edge follows the contour as it is drawn, so check the outline where it crosses itself |
| `crates/eagle-brd/src/pour.rs` | Polygon net {net} on layer {id}: {area} mm2 omitted where the {width} mm fill pen does not fit |
| `crates/eagle-brd/src/pour.rs` | The copper zone(s) of net {net} on {layer} use the polygon fill pen width, {width} mm, as minimum width; computed copper excludes places where that pen does not fit; KiCad leaves out copper narrower than that when it fills them again |
| `crates/board-model/src/source_shorts.rs` | Nets {a} and {b} touch on {layer} at ({x}, {y}) mm{and at {n} more places} in  the source file itself; kept as it is. Please check this place before making the board |
| `crates/board-model/src/source_shorts.rs` | Copper without a net joins nets {a} and {b} on {layer} at ({x}, {y}) mm{and at {n}  more places} in the source file itself; kept as it is. Please check this place before making the board |
| `crates/board-model/src/source_shorts.rs` | The source file joins nets {a} and {b} within one part on {layer} at ({x}, {y}) mm{and at {n} more places}, as net ties, solder jumpers, and antennas do by design; kept as it is |
| `crates/board-model/src/source_shorts.rs` | {rest} more pair(s) of nets touch or are joined in the source file itself and are  not named here |
| `crates/board-model/src/source_shorts.rs` | Part {designator} has {count} pads numbered {number} on different nets ({nets}) in  the source file; KiCad reports them as a short |
| `crates/board-model/src/source_shorts.rs` | {rest} more pad number(s) are on different nets within one part in the source file  and are not named here |
| `crates/board-model/src/board_mapping.rs` | the layer mapping joins copper layers; whether that shorts two nets was not checked completely: the board has more  copper than this check compares, or copper with a shape it cannot compare |
| `crates/board-model/src/source_shorts.rs` | Shorts in the source file itself were not checked completely: the board has more  copper than this check compares, or copper with a shape it cannot compare |
| `crates/eagle-brd/src/copper.rs` | {holed} pad(s) with a hole: whether they get solder paste is not read, and no paste opening is drawn for them |
| `crates/altium-pcbdoc/src/copper.rs` | {} {what} that are keepouts read as keepout areas, not copper; Altium's  settings for what they keep out are not read |
| `crates/altium-pcbdoc/src/appearance.rs:58` | the layer stack (V9_STACKCUSTOMDATA) could not be unpacked; no surface  finish was read |
| `crates/altium-pcbdoc/src/board.rs:188` | {unknown} edge(s) of {what} have an unknown KIND (not 0 or 1); read as straight  lines |
| `crates/altium-pcbdoc/src/board.rs:333` | {what}: {unmatched} arc(s) do not end at their vertices; read as straight lines |
| `crates/altium-pcbdoc/src/board.rs:414` | no V9 layer stack in /Board6/Data; the board thickness is unknown |
| `crates/altium-pcbdoc/src/board.rs:561` | {bad_holes} copper region(s) have holes that could not be read; they are read  without holes |
| `crates/altium-pcbdoc/src/board.rs:665` | the board's origin is at ({x:.3}, {y:.3}) mm; Altium shows positions from  there, here they are kept as stored (nothing on the board moves) |
| `crates/altium-pcbdoc/src/components.rs:125` | {unnamed} component(s) have no designator text; left blank |
| `crates/altium-pcbdoc/src/copper.rs:753` | {} {what} belong to a net; the board model keeps no net for them |
| `crates/altium-pcbdoc/src/copper.rs:762` | {} {what} name a net that /Nets6/Data does not have; read without a net |
| `crates/altium-pcbdoc/src/copper.rs:791` | {count} {what} on {layer} are keepouts (Altium's Keepout box), not copper; left  out |
| `crates/altium-pcbdoc/src/copper.rs:1138` | {} pad(s) have a slot hole stored shorter than it is wide, read as the same slot  turned 90 degrees: at {at} |
| `crates/altium-pcbdoc/src/copper.rs:1260` | {} pad(s) measure their solder mask expansion from the hole's edge, which  leaves the opening smaller than the pad; read as the matching negative  expansion from the pad's edge |
| `crates/altium-pcbdoc/src/copper.rs:1271` | {} pad(s) have a paste mask expansion of their own; the paste mask is not  drawn |
| `crates/altium-pcbdoc/src/copper.rs` | {} pad(s) have copper that is not centered on their hole; it is read at its  own place |
| `crates/altium-pcbdoc/src/copper.rs` | {} pad(s) without a hole have copper that is not centered on their position;  they are read at the place of their copper |
| `crates/altium-pcbdoc/src/copper.rs:1281` | {} pad(s) have their paste turned off; the paste mask is not drawn |
| `crates/altium-pcbdoc/src/mask.rs:124` | {} pad(s) follow a solder paste rule that is not the board-wide one; whether  they get paste is unknown |
| `crates/altium-pcbdoc/src/copper.rs:1439` | {spans} blind or buried via(s) read with the copper layers they join |
| `crates/altium-pcbdoc/src/copper.rs:1447` | {partial} via(s) name a layer that is not a copper layer of the stack; read as  running through the whole board |
| `crates/altium-pcbdoc/src/copper.rs:1634` | {poured} copper region(s) are the copper of a polygon pour |
| `crates/altium-pcbdoc/src/cutouts.rs` | {count} polygon pour cutout(s) read as areas that poured copper keeps out of |
| `crates/altium-pcbdoc/src/copper.rs:1647` | {unresolved_nets} region(s) have a net or polygon reference that could not be  resolved; read without a net |
| `crates/altium-pcbdoc/src/flex.rs:282` | {head}{}; regions: {} |
| `crates/altium-pcbdoc/src/flex.rs:283` | , with no bend folded |
| `crates/altium-pcbdoc/src/fonts.rs:217` | and {more} more TrueType font(s) that the board does not embed |
| `crates/altium-pcbdoc/src/fonts.rs:224` | {unused} embedded font(s) that no text uses were not handed over |
| `crates/altium-pcbdoc/src/lib.rs:213` | the file's allocation table marked {repaired} sector(s) past its end as in  use; they were treated as free (the file was written by a program other  than Altium?) |
| `crates/altium-pcbdoc/src/lib.rs:243` | {copy} does not repeat {plain}; only {plain} was read |
| `crates/altium-pcbdoc/src/models.rs:290` | {no_color} extruded 3D bod(ies) have a color or opacity that could not be read;  left without a color |
| `crates/altium-pcbdoc/src/models.rs:309` | no component |
| `crates/altium-pcbdoc/src/models.rs:323` | {o} ({n}) |
| `crates/altium-pcbdoc/src/models.rs:330` | {} more |
| `crates/altium-pcbdoc/src/models.rs:351` | /Models/{n} |
| `crates/altium-pcbdoc/src/models.rs:352` | NAME |
| `crates/altium-pcbdoc/src/models.rs:371` | CHECKSUM |
| `crates/altium-pcbdoc/src/models.rs:453` | 3D model {} ({}) could not be unpacked: {why}; {} left without a model |
| `crates/altium-pcbdoc/src/planes.rs:347` | the {shape} at ({:.3}, {:.3}) |
| `crates/altium-pcbdoc/src/planes.rs:373` | a split-plane region names a net that /Nets6/Data does not have; read without a net |
| `crates/altium-pcbdoc/src/planes.rs:445` | {} pad(s) with a slot or square hole join a plane of their own net by a round  thermal relief about the slot's length or the square's diagonal: {named} |
| `crates/altium-pcbdoc/src/planes.rs:455` | {count} split-plane region(s) on {layer} left out |
| `crates/altium-pcbdoc/src/planes.rs:734` | {} split-plane region(s) that lie inside another one are cut out of it |
| `crates/altium-pcbdoc/src/planes.rs:743` | {} split line(s) that lie on the copper of a split-plane region are cut out of it |
| `crates/altium-pcbdoc/src/planes.rs:469` | board cutouts cut out of split-plane regions {cut} time(s), each grown by its  plane's pull-back from the board edge |
| `crates/altium-pcbdoc/src/planes.rs:487` | {} split-plane region(s) read as plane copper, with clearances and thermal  reliefs from the plane rules |
| `crates/altium-pcbdoc/src/planes.rs` | the plane clearance rule gives a negative value, {clearance:.3} mm; it is used  as written, so the gaps in the planes are smaller than the holes |
| `crates/altium-pcbdoc/src/planes.rs:736` | {} internal plane(s) name no net in the file: {}. Their split-plane regions are  read without a net, and vias and pads are cleared from them, not joined; to  join them, set each plane's net in Altium and save the board |
| `crates/altium-pcbdoc/src/project.rs:193` | variant \"{}\" sets the parameter {parameter} of {designator} to  {new_value}; only a part's Comment is read |
| `crates/altium-pcbdoc/src/project.rs:220` | variant \"{}\" fits the alternate part {alternate} for  {designator}; alternate part not applied |
| `crates/altium-pcbdoc/src/special_strings.rs:109` | {replaced} text(s) refer to a project parameter or to .Designator, .Comment or  .Layer_Name and show its value, as Altium does |
| `crates/altium-pcbdoc/src/special_strings.rs:118` | {free_component_strings} text(s) read .Designator or .Comment but belong to no  component; they are drawn as written, as Altium does |
| `crates/altium-pcbdoc/src/special_strings.rs:146` | and {more} more name(s) after a \".\" that were drawn as written, too |
| `crates/altium-pcbdoc/src/texts.rs:261` | the inverted text {what} is drawn as plain letters: the box of an inverted  text with a border offset (or an unusable margin) is not drawn yet |
| `crates/kicad-pcb/src/appearance.rs:110` | Unknown copper finish \"{name}\"; we draw the pads and plating gold |
| `crates/kicad-pcb/src/embedded_models.rs:54` | the embedded 3D model {name} has no data |
| `crates/kicad-pcb/src/embedded_models.rs:70` | the embedded 3D model {name} could not be unpacked ({why}) |
| `crates/kicad-pcb/src/fonts.rs:75` | the embedded font {name} has no data |
| `crates/kicad-pcb/src/fonts.rs:84` | the embedded font {name} was not used ({why}) |
| `crates/kicad-pcb/src/fonts.rs:91` | the embedded font {name} could not be unpacked ({why}); texts in it keep the stroke font |
| `crates/kicad-pcb/src/reader.rs:69` | the stack-up adds up to |
| `crates/kicad-pcb/src/reader.rs:73` | {n} {what}{} |
| `crates/kicad-pcb/src/reader.rs:77` | : {} |
| `crates/kicad-pcb/src/reader.rs:395` | arc(s) with all three points on one line were read as lines |
| `crates/kicad-pcb/src/reader.rs` | text(s) with an unreadable size were drawn 1 mm high |
| `crates/kicad-pcb/src/reader.rs:475` | drawing item(s) without a layer |
| `crates/kicad-pcb/src/reader.rs:498` | drawing item(s) on a layer the board does not list |
| `crates/kicad-pcb/src/reader.rs:545` | drawing item(s) on layer {layer_name} (a mask layer of no side) |
| `crates/kicad-pcb/src/reader.rs:551` | drawing item(s) on layer {layer_name} (only silkscreen, copper, and the outline are read) |
| `crates/kicad-pcb/src/reader.rs:837` | hidden text(s) were not drawn |
| `crates/kicad-pcb/src/reader.rs` | KiCad 5 net class(es) (the board keeps their names and nets; only a conversion reads their widths, clearances, and via sizes) |
| `crates/kicad-pcb/src/reader.rs` | KiCad 5 dimension(s) drawn from their saved lines and text; KiCad 6 and newer compute a dimension again and may draw or word it otherwise |
| `crates/kicad-pcb/src/reader.rs` | dimension(s) are drawn as lines, arrows, and text that do not follow the board when it changes |
| `crates/eagle-brd/src/dimensions.rs` | dimension(s) are drawn as lines, arrows, and text that do not follow the board when it changes |
| `crates/eagle-brd/src/dimensions.rs` | dimension(s) have arrows, extension lines, letters, and a number of decimals that we chose; the number is computed from the saved points |
| `crates/eagle-brd/src/dimensions.rs` | dimension(s) state no line width: their lines are as wide as the strokes of their text |
| `crates/eagle-brd/src/dimensions.rs` | dimension(s) state no text ratio: the strokes are 8 percent of the text size, which we have not verified |
| `crates/eagle-brd/src/dimensions.rs` | dimension(s) state no unit: the number is in millimeters |
| `crates/kicad-pcb/src/reader.rs` | dimension(s) of footprints are now of the board: moving a footprint does not move them |
| `crates/kicad-pcb/src/reader.rs` | dimension(s) on copper, mask, or other layers are now fixed shapes that do not follow the board when it changes |
| `crates/kicad-pcb/src/reader.rs:842` | empty text(s) were not drawn |
| `crates/kicad-pcb/src/reader.rs:851` | text(s) on a layer the board does not list |
| `crates/kicad-pcb/src/reader.rs` | text(s) without a layer |
| `crates/kicad-pcb/src/reader.rs:867` | text(s) on layer {layer_name} (only silkscreen and copper texts are read) |
| `crates/kicad-pcb/src/reader.rs:971` | barcode(s) without a layer |
| `crates/kicad-pcb/src/reader.rs:976` | barcode(s) on an unknown layer |
| `crates/kicad-pcb/src/reader.rs:1087` | table(s) without a layer of the board (omitted) |
| `crates/kicad-pcb/src/reader.rs:1091` | table(s) without cells |
| `crates/kicad-pcb/src/reader.rs:1135` | table stroke(s) with a non-solid style were drawn solid |
| `crates/kicad-pcb/src/reader.rs` | table(s) with a setting that we do not know, or on a layer without drawings, are now single lines and texts: their columns, rows, and merged cells are omitted |
| `crates/kicad-pcb/src/reader.rs` | board variant description(s) (omitted) |
| `crates/kicad-pcb/src/reader.rs` | footprint variant entr(ies) that set the same thing twice for {} (the first is kept, the others omitted) |
| `crates/kicad-pcb/src/kept.rs` | picture(s) without a readable place, layer, or scale, or with a setting that we do not know, omitted |
| `crates/kicad-pcb/src/kept.rs` | picture(s) larger than 8 MiB, or past the 24 MiB or the 10,000 pictures of a board, omitted |
| `crates/kicad-pcb/src/kept.rs` | picture(s) whose base64 data is broken omitted |
| `crates/kicad-pcb/src/kept.rs` | picture(s) that are no PNG and no JPEG file omitted |
| `crates/kicad-pcb/src/reader.rs:1200` | table cell(s) without readable text |
| `crates/kicad-pcb/src/reader.rs:1263` | text(s) set in the font \"{face}\" in a style the board does not embed were drawn in the {face_name} face |
| `crates/kicad-pcb/src/reader.rs:1269` | text(s) set in the font \"{face}\" use a synthetic oblique of the embedded upright face |
| `crates/kicad-pcb/src/reader.rs:1293` | text box(es) with invalid corners, margins, or stroke |
| `crates/kicad-pcb/src/reader.rs:1362` | text box fill token(s) not accepted by KiCad |
| `crates/kicad-pcb/src/reader.rs:1476` | track(s) on a layer the board does not list |
| `crates/kicad-pcb/src/reader.rs:1511` | track arc(s) on a layer the board does not list |
| `crates/kicad-pcb/src/reader.rs:1560` | blind or micro via(s) whose layers are not two different copper layers of  the board were read as through vias |
| `crates/kicad-pcb/src/reader.rs:1569` | legacy via tenting overrides drawn covered, matching KiCad 10 STEP |
| `crates/kicad-pcb/src/reader.rs:1597` | keep-out zone(s) (they hold no copper) |
| `crates/kicad-pcb/src/reader.rs:1609` | zone fill(s) without a layer |
| `crates/kicad-pcb/src/reader.rs:1615` | zone fill(s) on a layer the board does not list |
| `crates/kicad-pcb/src/reader.rs:1622` | zone fill(s) on layer {layer_name} (only copper, mask, and silkscreen zones are read) |
| `crates/kicad-pcb/src/reader.rs:1639` | zone fill(s) kept as the one contour KiCad wrote, because the fill {why} (their holes are not cut out) |
| `crates/kicad-pcb/src/reader.rs:1677` | footprint(s) without a readable position |
| `crates/kicad-pcb/src/reader.rs:1818` | 3D model file(s) named by the board, not stored in it: first {file} |
| `crates/kicad-pcb/src/reader.rs:1830` | 3D model reference(s) past the 64 read for each footprint |
| `crates/kicad-pcb/src/reader.rs:1896` | without a name |
| `crates/kicad-pcb/src/reader.rs:1930` | 3D model opacity value(s) outside 0..=1 were clamped |
| `crates/kicad-pcb/src/reader.rs:1938` | 3D model opacity value(s) that are not finite numbers were ignored |
| `crates/kicad-pcb/src/reader.rs:1962` | non-uniform 3D model scale(s) require STEP geometry rewriting |
| `crates/kicad-pcb/src/reader.rs:1972` | the embedded 3D model {wanted} is not in the board's embedded files |
| `crates/kicad-pcb/src/reader.rs:2051` | custom pad primitive(s) past the 256 read for each pad |
| `crates/kicad-pcb/src/reader.rs:2202` | trapezoid pad(s) whose deltas leave no shape were read as rectangles |
| `crates/kicad-pcb/src/reader.rs:2212` | custom pad(s) with no readable shape were read as rectangles of their anchor size |
| `crates/kicad-pcb/src/reader.rs:2222` | pad(s) of an unknown shape were read as rectangles |
| `crates/kicad-pcb/src/reader.rs:2258` | pad stack layer(s) with invalid size use the front shape |
| `crates/kicad-pcb/src/reader.rs:2286` | pad(s) whose size is not a positive number |
| `crates/kicad-pcb/src/reader.rs:2326` | oval drill(s) longer along the pad's y axis than its x axis were read as slots turned 90 degrees in the pad |
| `crates/kicad-pcb/src/reader.rs:2392` | pad(s) whose copper is set off from the hole (a drill offset) were drawn as outlines where the copper lies; the hole stays at the pad's position |
| `crates/kicad-pcb/src/reader.rs:2485` | pad(s) with no copper layer and no hole |
| `crates/kicad-pcb/src/reader.rs:2770` | the stack-up adds up to {total:.3} mm but the board says {g:.3} mm; using {total:.3} mm as KiCad does |
| `crates/kicad-pcb/src/reader.rs:2808` | F.Cu |
| `crates/kicad-pcb/src/reader.rs:2809` | B.Cu |
| `crates/kicad-pcb/src/reader.rs:2819` | copper layer(s) absent from the stack-up; position unknown |
| `crates/kicad-pcb/src/reader.rs:2856` | board variant(s) listed twice (read once) |
| `crates/kicad-pcb/src/reader.rs:2869` | footprint variant entr(ies) for {}, a variant the board does not list (not  read) |
| `crates/kicad-pcb/src/reader.rs:3057` | board(s) with no closed outline on Edge.Cuts |
| `crates/kicad-pcb/src/reader.rs:5388` | board outline(s) on Edge.Cuts with ends that do not meet: we closed gaps of up to {gap} mm, because nothing on that layer closes without that |
| `crates/kicad-pcb/src/reader.rs` | board outline(s) on Edge.Cuts with ends that do not meet: we closed gaps of up to {gap} mm, because the outline does not close without that. The widest gap is near X {x}, Y {y} in KiCad. Check the outline in KiCad |
| `crates/kicad-pcb/src/outline_repair.rs` | Edge.Cuts gap repair reached its limit of 20000000 pad, contour, and edge checks; we kept the ordinary outline and omitted the open pieces |
| `crates/kicad-pcb/src/reader.rs:3092` | embedded font(s) ({}) that no text uses were not handed over |
| `crates/kicad-pcb/src/stackup.rs:30` | stack-up field(s) not used by the geometry model |
| `crates/kicad-pcb/src/stackup.rs:34` | stack-up field(s) with invalid numeric value; not used: {detail} |
| `crates/kicad-pcb/src/stackup.rs:52` | stack-up field(s) with unused appearance data |
| `crates/kicad-pcb/src/stackup.rs:53` | {name}: read {} |
| `crates/kicad-pcb/src/stackup.rs:62` | {name}: {} |
| `crates/kicad-pcb/src/stackup.rs:83` | fabrication: read {} |
| `crates/kicad-pcb/src/stackup.rs:92` | stack-up layer(s) without a name; fields retained in notes |
| `crates/kicad-pcb/src/text_vars.rs:263` | {} text(s) use KiCad text variables and show their values, as KiCad does |
| `crates/kicad-pcb/src/text_vars.rs:273` | CURRENT_DATE |
| `crates/kicad-pcb/src/text_vars.rs:275` | {n} text(s) use the text variable ${{{name}}}, which KiCad fills in with the  date it draws the board on; drawn as written, since a conversion should not  stamp a date onto a board |
| `crates/kicad-pcb/src/text_vars.rs:281` | {n} text(s) use the text variable ${{{name}}}, which neither the board nor  its project defines; drawn as written |
| `crates/kicad-pcb/src/text_vars.rs:289` | and {more} more text variable name(s) that nothing defines were drawn as written, too |
| `crates/kicad-pcb/src/text_vars.rs:294` | {n} text(s) use the text variable ${{{name}}}, whose value leads back to itself;  drawn as written |
| `crates/kicad-pcb/src/text_vars.rs:300` | {} text(s) hold text variables nested more than {MAX_DEPTH} deep; drawn as written |
| `crates/kicad-pcb/src/text_vars.rs` | {} text(s) hold text variables that take too many steps to fill in; drawn as  written |
| `crates/kicad-pcb/src/text_vars.rs:306` | {} text(s) would grow past {MAX_LEN} bytes with their text variables filled in;  drawn as written |
| `crates/gerber/src/component.rs:201` | designator(s) given to more than one part, all placed; their pads cannot be told  apart, so they get no standard body: {} |
| `crates/gerber/src/component.rs:211` | part(s) without a .CRot, placed at 0 degrees: {} |
| `crates/gerber/src/component.rs:220` | part(s) whose .CRot is not a decimal, placed at 0 degrees: {} |
| `crates/gerber/src/component.rs:229` | part(s) whose .CHgt is not a height above 0 and up to {MAX_HEIGHT} mm, read  without a height: {} |
| `crates/gerber/src/component.rs:239` | {} part(s) have their height from .CHgt, used as the height of a part's  standard body, when it gets one |
| `crates/gerber/src/component.rs:283` | part(s) whose pads on their copper layer cannot all be taken whole (a pad drawn  as a region or a draw, a pad with a hole in its shape, a pad a later clear  object touches, a through-hole pad without flashed lands at its drilled hole on  both outer layers): their surface pads stay plain copper and their through-hole  pads belong to no part, so they get no standard body: {} |
| `crates/gerber/src/component.rs:295` | more than {MAX_PAD_CHECKS} pad-against-clear-object checks on copper layer  file(s) {}: none of their pads became a part's own pad, so their parts get no  standard body |
| `crates/gerber/src/drill.rs:391` | a tool comes before the unit |
| `crates/gerber/src/layer.rs:1042` | arcs come before any G75; they were read as multi-quadrant arcs |
| `crates/gerber/src/layer.rs:1315` | the file ends inside a region; the region was read as it was |
| `crates/gerber/src/layer.rs:1321` | the file ends inside a step and repeat; it was closed |
| `crates/gerber/src/layer.rs:1330` | the file has no end (M02); it was read up to where it stops |
| `crates/gerber/src/layer.rs:1347` | {n} arc(s) end more than {MAX_ARC_RADIUS_GAP} mm off the circle through their  start, so they have no defined shape; they were drawn as straight lines |
| `crates/gerber/src/layer.rs:1354` | {n} region contour(s) did not end where they started; they were closed with a straight line |
| `crates/gerber/src/layer.rs:1369` | {n} attribute field(s) have an escape that is not \\u with 4 or \\U with 8 hex  digits of a character; they were read as written |
| `crates/gerber/src/lib.rs:347` | layer mapping: no layer on this board matches {name} |
| `crates/gerber/src/lib.rs:445` | {name} drawn as {role} (mapping) |
| `crates/tscircuit-json/src/layer_list.rs:55` | outline |
| `crates/tscircuit-json/src/layer_list.rs:109` | silkscreen-{name} |
| `crates/tscircuit-json/src/lib.rs:298` | Circuit JSON panel boards: {choices}; read board {} ({}); use --board INDEX to choose another. Coordinates retain their panel positions. |
| `crates/tscircuit-json/src/lib.rs:300` | pcb_board_id |
| `crates/tscircuit-json/src/lib.rs:300` | no id |
| `crates/tscircuit-json/src/lib.rs:621` | copper_weight (no unit or field definition in the public Circuit JSON PcbBoard type) |
| `crates/tscircuit-json/src/lib.rs:636` | Circuit JSON unspecified or unrecognized appearance uses the look of tscircuit's own 3D view: solder mask #0f4f30 (opaque, #17613b over copper), pads #ffe066, bare board #c9a26e, silkscreen #ffffff, board edge #386f50; silkscreen text in tscircuit's own stroke alphabet |
| `crates/tscircuit-json/src/lib.rs:804` | knockout silkscreen texts (drawn as plain ink) |
| `crates/tscircuit-json/src/lib.rs:807` | text characters tscircuit's alphabet has no glyph for (left blank) |
| `crates/tscircuit-json/src/lib.rs:838` | pcb_silkscreen_graphic elements (their shape is not documented) |
| `crates/tscircuit-json/src/lib.rs:844` | pcb_component elements without a named source component |
| `crates/tscircuit-json/src/lib.rs:876` | solder paste openings (not part of the board model) |
| `crates/tscircuit-json/src/lib.rs:882` | courtyards (not part of the board model) |
| `crates/tscircuit-json/src/lib.rs:884` | fabrication notes (not part of the board model) |
| `crates/tscircuit-json/src/lib.rs:896` | tscircuit reported: {message} |
| `crates/tscircuit-json/src/lib.rs:899` | more errors tscircuit reported |
| `crates/tscircuit-json/src/lib.rs:906` | {kind} elements (not part of the board model) |
| `crates/tscircuit-json/src/lib.rs:1095` | {reused_vias} trace-route via reference(s) reuse an explicit pcb_via and its drill dimensions |
| `crates/tscircuit-json/src/lib.rs:1130` | {modelled} component(s) have no 3D model in the Circuit JSON (tscircuit  builds them only when it exports); placed without models |
| `crates/tscircuit-json/src/lib.rs:1138` | {count} {what} |
| `crates/tscircuit-json/src/loss.rs:55` | {n} {what} |
| `crates/tscircuit-json/src/nets.rs:55` | copper item(s) whose net link could not be resolved to one named source net: the net is omitted |
| `crates/eagle-brd/src/copper.rs:231` | content |
| `crates/eagle-brd/src/copper.rs:282` | {count} {message} |
| `crates/eagle-brd/src/copper.rs:373` | {count} signal wires on unstacked/noncopper layer {id} |
| `crates/eagle-brd/src/copper.rs:583` | element {field} attributes not interpreted |
| `crates/eagle-brd/src/copper.rs:756` | {owner}: SMD on unstacked layer {id} |
| `crates/eagle-brd/src/copper.rs:838` | {cream} pad cream switches retained only as a count; paste is not mask |
| `crates/eagle-brd/src/copper.rs:842` | {count} {what} |
| `crates/eagle-brd/src/copper.rs:849` | {repeats} repeated designators; every element retained |
| `crates/eagle-brd/src/copper.rs:866` | {} pads are listed in more than one signal; read without a net |
| `crates/eagle-brd/src/lib.rs:339` | name |
| `crates/eagle-brd/src/lib.rs:372` | value |
| `crates/eagle-brd/src/lib.rs:501` | Design rules not represented: {} |
| `crates/eagle-brd/src/lib.rs:513` | No readable Dimension outline wires |
| `crates/eagle-brd/src/lib.rs:530` | {duplicates} repeated Dimension wires read once |
| `crates/eagle-brd/src/lib.rs:647` | Copper layers follow the layerSetup design rule {setup}, not the layers marked active |
| `crates/eagle-brd/src/mask.rs` | 1 unavailable or invalid stop-frame rule: missing, negative, oversized, or with a minimum above the maximum; no expansion invented |
| `crates/eagle-brd/src/pour.rs:552` | Polygon fills could not be clipped: no board outline |
| `crates/eagle-brd/src/pour.rs:575` | Polygon clearance conservatively uses the largest saved copper rule for every obstacle |
| `crates/eagle-brd/src/pour.rs:615` | Polygon net {net}: hatch rendered solid; grid orientation and origin are not established by the test boards, so spacing is not drawn |
| `crates/eagle-brd/src/pour/pen.rs` | Polygon net {net} on copper layer index {layer}: kept {area} mm2 of earlier fill near ({x}, {y}) mm to preserve a connection through a neck narrower than the fill pen; our clearances may be larger than the export's; check this neck before making the board |
| `crates/eagle-brd/src/pour/pen.rs` | Polygon net {net}: safe fill pen connections could not be checked; kept the earlier fill for this net; check its necks before making the board |
| `crates/eagle-brd/src/pour/thermal.rs` | Polygon fills: thermal reliefs were not drawn for {n} pad(s)\|via(s), which are joined solidly: {why} |
| `crates/eagle-brd/src/pour/thermal.rs` | Polygon fills: thermal reliefs leave {n} pad(s) with no spoke to their pour (first: {names}): other copper, a cutout, or the board's edge blocks all four, so check how these pads connect |
| `crates/eagle-brd/src/pour/thermal.rs` | {n} pad(s) under polygons that need different spoke widths take the narrower one in the zones; the saved fill has each polygon's own |
| `crates/eagle-brd/src/pour.rs` | {count} polygon pour(s) are computed by us and written as fixed copper, not as zones, because {why}: a target program cannot fill them again |
| `crates/eagle-brd/src/pour.rs` | {behind} copper zone(s) overlap the area of a zone of another net that goes first. Where that one has no copper, we leave them empty too, as the program does. KiCad puts copper there when it fills the zones again |
| `crates/eagle-brd/src/pour.rs` | Polygon nets {a} and {b} on layer {id}: these two areas overlap in the source file. We left a gap of at least {distance} mm between them near ({x}, {y}) mm{ and at {n} more place(s)}, which takes {area} mm2 of copper out of the two; please check this place before making the board |
| `crates/eagle-brd/src/pour.rs` | Polygon net {net}: the gap cuts off {n} part(s) of the net that this copper joined before, one at ({x}, {y}) mm; connect them before making the board |
| `crates/eagle-brd/src/pour.rs` | Polygon net {net}: whether the gap cuts a part of the net off was not checked; check its connections before making the board |
| `crates/eagle-brd/src/pour.rs` | Polygon nets {a} and {b} on layer {id}: their copper comes closer than the {distance} mm clearance that the source file states. Both polygons have one rank, so neither gives way, {and their outlines overlap \| though their outlines do not overlap} in the source file; check them |
| `crates/eagle-brd/src/pour.rs` | {unchecked} pair(s) of polygons of one rank and different nets were not compared: whether their copper comes too close is unknown |
| `crates/eagle-brd/src/roundness.rs` | 1 unavailable or invalid roundness rule: srRoundness, srMinRoundness, or srMaxRoundness; surface pads without a roundness of their own have sharp corners |
| `crates/eagle-brd/src/copper.rs` | {by_minimum} surface pad(s) take their corner radius from srMinRoundness: we assume that it works as srMaxRoundness does, which is measured |
| `crates/eagle-brd/src/copper.rs` | {own_below} surface pad(s) have a roundness of their own below the board's: we keep the pad's own, and have not measured which one Eagle takes |
| `crates/eagle-brd/src/copper.rs` | {smallest_cream} surface pad(s) have the smallest cream frame of the rules as the edge of their paste opening: we assume that mlMinCreamFrame limits it from below, as mlMaxCreamFrame does from above |
| `crates/eagle-brd/src/silk.rs:260` | {tag} on layer {} |
| `crates/eagle-brd/src/silk.rs:261` | layer |
| `crates/eagle-brd/src/silk.rs:261` | invalid |
| `crates/eagle-brd/src/silk.rs:307` | content |
| `crates/eagle-brd/src/silk.rs:405` | We draw name/value layers 25–28 as silkscreen of their side; the board does not record the fabricator's CAM selection. |
| `crates/eagle-brd/src/silk.rs:402` | We substitute Roman Simplex stroke text; glyph widths, anchors, and automatic orientation are approximate; absent ratio uses an unverified 8 percent stroke. Spin keeps the saved rotation. |
| `crates/eagle-brd/src/silk.rs` | We substitute Roman Simplex stroke text; glyph widths and anchors are approximate; oblique automatic orientation is unverified; saved size includes the stroke; absent ratio uses an approximate 8 percent stroke. Spin keeps the saved rotation. |
| `crates/ipc2581/src/copper.rs:133` | negative polarity (Layer) |
| `crates/ipc2581/src/copper.rs:141` | fromLayer |
| `crates/ipc2581/src/copper.rs:141` | toLayer |
| `crates/ipc2581/src/copper.rs:248` | text records retained as strokes; font and anchor unavailable |
| `crates/ipc2581/src/copper.rs:262` | negative polarity (Set) |
| `crates/ipc2581/src/copper.rs:305` | line ends ({}) |
| `crates/ipc2581/src/copper.rs:305` | lineEnd |
| `crates/ipc2581/src/copper.rs:348` | diameter |
| `crates/ipc2581/src/copper.rs:349` | platingStatus |
| `crates/ipc2581/src/copper.rs:374` | line(s) of zero width on the layer {name} (they draw nothing) |
| `crates/ipc2581/src/copper.rs:490` | mask opening |
| `crates/ipc2581/src/copper.rs:592` | {unowned} copper pads without a PinRef belong to no part; their ownership is omitted |
| `crates/ipc2581/src/copper.rs:667` | {unknown} via tenting sides unavailable without a solder-mask layer |
| `crates/ipc2581/src/layers.rs:49` | layerFunction |
| `crates/ipc2581/src/layers.rs:53` | layerOrGroupRef |
| `crates/ipc2581/src/layers.rs:54` | sequence |
| `crates/ipc2581/src/lib.rs:289` | name |
| `crates/ipc2581/src/lib.rs:290` | layerFunction |
| `crates/ipc2581/src/lib.rs:417` | net assignments outside copper sets and electrical grouping |
| `crates/ipc2581/src/lib.rs:438` | hole tolerances ({key}) |
| `crates/ipc2581/src/lib.rs:553` | copper features |
| `crates/ipc2581/src/lib.rs:553` | pads and padstacks |
| `crates/ipc2581/src/lib.rs:553` | drills and holes |
| `crates/ipc2581/src/lib.rs:555` | {category} ({name}) |
| `crates/ipc2581/src/lib.rs:798` | unrecognized elements ({names}) |
| `crates/ipc2581/src/parts.rs:35` | componentRef |
| `crates/ipc2581/src/parts.rs:42` | number |
| `crates/ipc2581/src/parts.rs:47` | name |
| `crates/ipc2581/src/parts.rs:200` | No 3D body available for package {kind} |
| `crates/ipc2581/src/parts.rs:220` | {count} {label} |
| `crates/odbpp/src/copper.rs:783` | ODB++: {unmarked} pad(s) are not marked surface-mount; any hole they have comes  with the drill layers |
| `crates/odbpp/src/copper.rs:796` | ODB++: {unowned} copper pads have no established component ownership |
| `crates/ipc2581/src/copper.rs:899` | {count} plated hole(s) match no copper pad; each is a round pad of the hole's size |
| `crates/ipc2581/src/copper.rs:903` | {count} via hole(s) match no via pad; the ring of each is the hole's size |
| `crates/odbpp/src/drills.rs:355` | ODB++: {bare_vias} via drill hit(s) match no round via pad; their ring diameter is the drill's, and tenting is unknown |
| `crates/odbpp/src/drills.rs:412` | ODB++: {bare_plated} plated drill hit(s) match no copper pad; each is a pad of the hole's size and shape |
| `crates/odbpp/src/lib.rs:341` | ODB++: the job has no {OUTLINE_LAYER} layer; the outline is the profile's  polygon, so any curved edge is made of straight segments |
| `crates/odbpp/src/lib.rs:350` | ODB++: {} outline contour(s) have no exact edges in {OUTLINE_LAYER};  the profile's polygon is used, so a curve there is made of straight  segments |
| `crates/odbpp/src/lib.rs:391` | ODB++: the job has {} steps; only the first is read |
| `crates/odbpp/src/lib.rs:405` | ODB++: {negative} layer(s) are not of positive polarity |
| `crates/odbpp/src/lib.rs:505` | ODB++: {unknown} layer(s) declare no feature count, so what they hold is not counted |
| `crates/odbpp/src/packages.rs` | ODB++: the package outlines of {drawn} part(s) are drawn with lines {LINE_WIDTH} mm wide; the job states no width |
| `crates/odbpp/src/netlist.rs` | ODB++: {} pad(s) and via(s) have their net from the cadnet netlist, since the  layout does not say it |
| `crates/odbpp/src/mask.rs:282` | {NOTE} {unknown} via tenting sides unavailable without a solder-mask layer |
| `crates/odbpp/src/parts.rs:200` | No 3D body available for package {package} |
| `crates/odbpp/src/silk.rs:293` | ODB++: {} silkscreen layer(s) lie between copper layers or the job has fewer  than two, so they have no side and are not placed on a face |
| `crates/odbpp/src/stack.rs:167` | ODB++: {outside} dielectric or mask layer(s) lie outside the outer copper layers  or are surplus, and are not part of the stack |
| `crates/gerber/src/assemble.rs:462` | {} net name(s) on the copper layers (.N attributes): one net per copper area or pad is kept from draws, flashes, and regions; missing, N/C, or multiple names are unspecified |
| `crates/gerber/src/assemble.rs:531` | read although the job file does not name them: {} |
| `crates/gerber/src/assemble.rs:904` | read the Gerber set: {} |
| `crates/odbpp/src/mask.rs:343` | {NOTE} {} solder mask opening(s) are read as drawn ({top} top, {bottom} bottom) |
| `crates/gerber/src/assemble.rs:908` | Via filling, capping, plugging, and covering are unavailable in the read Gerber layers and drills |
| `crates/ipc2581/src/lib.rs:822` | Via protection values absent from the export remain unknown |
| `crates/kicad-pcb/src/reader.rs` | {unfilled} zone(s) were saved without a fill, so they bring no copper; fill the zones in the program that opens the result |
| `crates/kicad-pcb/src/reader.rs` | {count} zone(s) of footprints are written as zones of the board; moving a footprint  does not move them |
| `crates/kicad-pcb/src/reader.rs` | {count} pad(s) with no copper and no hole were read as openings in the paste and mask layers they name |
| `crates/board-model/src/part_fields.rs` | {} part field(s) numbered: their part has the name already, with another value |
| `crates/kicad-pcb/src/embedded_models.rs` | embedded 3D model checksum(s) were not checked |
| `crates/kicad-pcb/src/embedded_models.rs` | embedded 3D model(s) with no checksum, which KiCad 10 reports as an error |
| `crates/librepcb/src/texts.rs` | {n} empty text(s): nothing to draw |
| `crates/librepcb/src/board.rs` | {n} copper layer(s) whose depth and thickness are not in the file: 0.035 mm thick and evenly spaced |
| `crates/librepcb/src/board.rs` | {n} further hole(s) of a pad: each is read as a pad of its own |
| `crates/librepcb/src/board.rs` | {n} plane(s) kept without copper: they have none until you fill them |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count nets} the label or voltage of another net without a connection to it: they stay apart, with a number behind the name |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count} net(s) have more than one label: the first in the alphabet is the name, and the others are omitted |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count connected library parts} that the file does not hold may join pins inside, which would make one net of two |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count wires} to the breadboard or schematic view: only the connections were read |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count parts} the same name as another one |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count parts} at least partly outside the board |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count pieces of copper} on the top, though the sketch says that the board has copper on the bottom only: read as drawn |
| `crates/fritzing/src/sketch.rs` | Fritzing: {count areas} copper fills out: no sketch shows whether traces, vias, or parts may be there |
| `crates/fritzing/src/sketch.rs` | Fritzing: the sketch does not say which net a copper fill is on, or a picture made of copper |
| `crates/dutchman-electronics/src/overlay.rs` | {name}: ink past the board edge or over a cutout is cut off, as on a finished board |
| `crates/kicad-sch/src/file.rs` | {derived} library symbols extend another one inside the file; they get its pins, which KiCad 10.0.9 leaves out of its netlist |
| `crates/kicad-sch/src/parts.rs` | {doubled} references are on more than one symbol of the same unit |
| `crates/dutchman-electronics/src/model_map_color.rs` | model map line {line}: {part}'s body color is {color} |
| `crates/dutchman-electronics/src/model_map_color.rs` | {part}: standard {package} body with a color from the model map; standard sizing and retained-body placement notes stay with the board |

## Model files beside a Circuit JSON file

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/download.rs` | {count} model file(s) linked by a relative path were loaded from the board file's folder |
| `crates/dutchman-electronics/src/download.rs` | the 3D model file {link} was not loaded ({why}); {count} model(s) are without it |
| `crates/dutchman-electronics/src/download.rs` | and {count} more linked 3D model file(s) were not loaded |

## Typical component bodies

We report assumptions and omitted details on the generated part.

| Source | Message |
|---|---|
| `crates/dutchman-electronics/src/standard/families/xt30.rs` | We use a typical XT30 housing and simplified contacts without spring slots. |
| `crates/dutchman-electronics/src/standard/families/xt30.rs` | We assume the opening faces the negative side of the pad row. |
| `crates/dutchman-electronics/src/standard/families/value.rs` | We use the screw terminal value and assume a typical wire entry side. |
| `crates/dutchman-electronics/src/standard/families/card.rs` | We show the typical microSD shell without the internal ejector. |
| `crates/dutchman-electronics/src/standard/families/opto.rs` | We use a typical wide DIP-4 case with simplified lead bends. |
| `crates/dutchman-electronics/src/standard/families/opto.rs` | We assume pin 1 is at the upper left of the case. |
| `crates/dutchman-electronics/src/standard/families/sh.rs` | We use a typical side-entry housing without latch details. |
| `crates/dutchman-electronics/src/standard/families/sh.rs` | We omit the pin 1 mark because the pad number is unknown. |
| `crates/dutchman-electronics/src/standard/families/cell.rs` | We show a typical empty holder with a simplified retaining spring. |
| `crates/dutchman-electronics/src/standard/families/relay.rs` | We use a typical plastic relay case and omit the internal mechanism. |

## Connector notes in board data

We group these messages by reason under `Board data` and name the affected references.

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/board_data/connectors.rs` | unnumbered connector pads are left out |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | long connector net names are left out |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | one connector pin has several positions |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | one connector pin has conflicting nets |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | connector pins beyond the size or count limit are left out |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | schematic connector pins without matching pads are left out |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | connector pin names disagree |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | a connector pin name is unknown |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | connectors beyond the count limit are left out |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | connectors sharing a reference have no pin assignments |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | connector pin heights are unknown |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | the connector footprint center is unknown |
| `crates/dutchman-electronics/src/board_data/connectors.rs` | the connector facing is unknown |

## Board data for controls

We group these messages by reason and list the affected references.

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/board_data/build/controls.rs` | controls after the first 10000 are left out |
| `crates/dutchman-electronics/src/board_data/build/controls.rs` | the control has conflicting names or no reference and is left out |
| `crates/dutchman-electronics/src/board_data/build/controls.rs` | the test point's net or position is unknown |
| `crates/dutchman-electronics/src/board_data/build/controls.rs` | some control pins or nets are missing or ambiguous |
| `crates/dutchman-electronics/src/board_data/build/controls.rs` | which pins close when pressed is unknown |
| `crates/dutchman-electronics/src/board_data/build/controls.rs` | the jumper's kind, positions, or drawn state is unknown |

## Encoders, switches, relays, and buzzers in board data

We group these messages by reason and list the affected references.

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | encoders, switches, relays, and buzzers after the first 10000 are left out |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | its names give different kinds of control, so it is left out |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | a control without a reference, or with a very long one, is left out |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | several parts have this reference, so its pads are not told apart |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | its pin names contradict each other |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | the control's center is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | the net of its A, its B, or its common pin is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | which pins its push button closes is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | its texts give different numbers of detents or pulses |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | its names give different kinds of switch |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | which pins the switch joins is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | which pins are the relay's coil is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | some or all of the relay's contacts are unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | its names give different kinds of buzzer |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | whether the buzzer is active or passive is not stated |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | the buzzer's plus or minus pin is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | what switches the buzzer on is unknown |
| `crates/dutchman-electronics/src/board_data/build/knobs/pads.rs` | unnumbered control pads are left out |
| `crates/dutchman-electronics/src/board_data/build/knobs/pads.rs` | control pins beyond the size or count limit are left out |
| `crates/dutchman-electronics/src/board_data/build/knobs/pads.rs` | long control net names are left out |
| `crates/dutchman-electronics/src/board_data/build/knobs/pads.rs` | pads of one number are on different nets |

## Sockets and plugs in board data

We write these only with `--module-map`. We group the messages about parts by reason and list the
affected references. A reason stands after "is written, since".

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/board_data/modules.rs` | sockets and plugs after the first 1000 are left out |
| `crates/dutchman-electronics/src/board_data/modules.rs` | pads without a number take no part in a socket or plug |
| `crates/dutchman-electronics/src/board_data/modules.rs` | long net names of socket and plug pins are left out |
| `crates/dutchman-electronics/src/board_data/modules.rs` | pads of one number at the same place count as one pad |
| `crates/dutchman-electronics/src/board_data/modules.rs` | such pads are on different nets, so none is given |
| `crates/dutchman-electronics/src/board_data/modules.rs` | several pads share a number, and each needs a position of its own |
| `crates/dutchman-electronics/src/board_data/modules.rs` | names of a socket's or plug's pins disagree |
| `crates/dutchman-electronics/src/board_data/modules.rs` | {count} position(s) of {interface} have no pad here ({names}) |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the heights of a socket's or plug's pins are unknown |
| `crates/dutchman-electronics/src/board_data/modules.rs` | we could not check the labels of the sockets |
| `crates/dutchman-electronics/src/board_data/modules.rs` | no {socket or plug} is written, since {reason} |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the anchor on line {line} of the module map names no pad here |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the anchor on line {line} of the module map names more than one pad here |
| `crates/dutchman-electronics/src/board_data/modules.rs` | {interface} has {count} positions, fewer than the pads here |
| `crates/dutchman-electronics/src/board_data/modules.rs` | matching the pads to the positions of {interface} takes too long |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the pads fit the positions of {interface} in more than one way, and the module map gives no anchor |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the pads fit the positions of {interface} in more than one way, and the anchor in the module map does not settle it |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the pads fit the positions of {interface}, but not with the anchor in the module map |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the pads do not all lie on positions of {interface}, seen from the side that the socket is seen from |
| `crates/dutchman-electronics/src/board_data/modules.rs` | a part without a reference has no pads that we can tell are its own |
| `crates/dutchman-electronics/src/board_data/modules.rs` | several parts have this reference, so its pads are not told apart |
| `crates/dutchman-electronics/src/board_data/modules.rs` | the parts of one group are on different sides |
| `crates/dutchman-electronics/src/board_data/modules.rs` | a part has no numbered pads |
| `crates/dutchman-electronics/src/board_data/modules.rs` | it has more than {limit} pads |
| `crates/dutchman-electronics/src/module_map.rs` | No row of the user's module map matches a part of this board |
| `crates/dutchman-electronics/src/module_map.rs` | {count} row(s) of the user's module map were used for no part of this board, at line(s) {lines} |
| `crates/dutchman-electronics/src/module_map.rs` | Columns of the user's module map that we do not use: {names} |
| `crates/dutchman-electronics/src/module_map.rs` | The user's module map is not used: files of this format do not give us the parts with their pads |

## Heat sink surfaces in board data

We write these only with `--heatsink-map`. We group those of the board data by reason and name the
affected references. A body that we cannot measure also gives the reasons listed under LED board
data.

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/heatsink_map.rs` | The user's heat sink map is not used: files of this format do not give us both the parts with their pads and the pours with their nets |
| `crates/dutchman-electronics/src/heatsink_map.rs` | No row of the user's heat sink map matches a part of this board |
| `crates/dutchman-electronics/src/heatsink_map.rs` | {count} row(s) of the user's heat sink map were used for no part of this board, at line(s) {lines} |
| `crates/dutchman-electronics/src/heatsink_map.rs` | Columns of the user's heat sink map that we do not use: {names} |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | the text printed for the chip is not known |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | heat sink surfaces after the first 1000 are left out |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | the height of its heat sink surface is not known, since the board's thickness is not known |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | the heat sink surface on the chip is not known, since {reason} |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | the part is not fitted |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | the copper for the chip's heat sink is not known, since {reason} |
| `crates/dutchman-electronics/src/board_data/build/surfaces.rs` | its pads are not told apart from another part's |
| `crates/dutchman-electronics/src/board_data/build/surfaces/lid.rs` | its body is not one simple box |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | its copper is too detailed for our limits |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | its copper could not be worked out |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | no pad of the chip has a via of its own net in it that goes through the board |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | a pour of its net has no fill in the file |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | its net has no copper behind it on the board's other face |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | no copper of its net covers the middle of its vias on the other face |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | the copper at the middle of its vias is not joined to them there |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | the copper at the middle of its vias has no room for a surface |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | copper shapes near the chip after the first 20000 are left out |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | the copper for the chip's heat sink has more edges than we follow, so its surface may be a little larger |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | the solder mask is open over a part of the heat sink surface only |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | the file does not say whether the solder mask covers the vias in the heat sink surface |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | nets beside the heat sink surface after the first 100 are left out |
| `crates/dutchman-electronics/src/board_data/build/surfaces/patch.rs` | a pour whose fill is not in the file may lie beside the heat sink surface, so the nets beside it are not known |

## LED board data

We use the same notes for all board formats. In `crates/dutchman-electronics/src/board_data/build.rs`
we group the affected references after each reason. We include the notes in the package
manifest and in the conversion report.

| Missing fact | Message or dynamic fragment |
|---|---|
| Color | its color is not stated |
| Color | its texts name different colors, so none is taken |
| Color | its pin names and its texts name different colors |
| Color | two colors are named on a part with two pads |
| Connections | which pads drive which of its colors is not proven |
| Connections | its pin names contradict each other |
| Connections | several parts have this reference, so its pads are not told apart |
| Switching | what lights it is not proven |
| Position | the place of its light is left out, since {reason} |
| LED count limit | {count} LEDs after the first {limit} are left out |
| Label | we could not check the LED labels ({error}) |


## Eagle finished silkscreen choices

| Source | Note kind |
|---|---|
| `crates/eagle-brd/src/made_silk.rs` | Info: We print the named extra layer instead of the normal layers, with omitted drawings counted separately on 21/25/27 or 22/26/28; extra drawings, readable drawings, and covered/total parts are counted. This is our choice by layer name and coverage, not an Eagle rule or proof of the exported print. Use --silk-from auto\|drawing\|made\|both. |
| `crates/eagle-brd/src/made_silk.rs` | Info: We print the named extra layer together with the normal layers; when it writes at least half of the part names itself, except for the name layer 25 or 26. |
| `crates/eagle-brd/src/made_silk.rs` | Info: We keep the editable normal layers; the named extra layer stays out of the print, by choice (drawing), because nothing on it can be read, or at the comparison cap. |
| `crates/eagle-brd/src/made_silk.rs` | Info: We use the explicit --layer mapping instead of our automatic choice for this side. |
| `crates/eagle-brd/src/made_silk.rs` | Info: We print no top/bottom silkscreen because there are no readable drawings on a layer named _tsilk/_bsilk; --silk-from changes our choice by name. |
| `crates/eagle-brd/src/made_silk.rs` | Added to the side's Info note: The coverage comparison cap was reached; auto keeps the normal layers. |
| `crates/eagle-brd/src/made_silk.rs` | Added to the side's Info note: --part-text was given and has no effect on this side. |
| `crates/eagle-brd/src/made_silk.rs` | Added to the side's Info note: We assume drawings of mirrored packages stay on the side the custom layer's name states; no pairing rule is established. |
| `crates/eagle-brd/src/silk.rs` | Dropped: {count} {tag} on layer {number} ({name}) omitted: we do not draw this layer. An unselected extra layer is diagnosed by selection before geometry; actual geometry failures on selected layers keep their specific reasons. |
| `crates/dutchman-electronics/src/part_text.rs` | Info: We ignored --silk-from for {format}: this choice by layer name applies only to Eagle / Fusion Electronics boards. |

## Moving standard controls

| Source | Reported assumption or omission |
|---|---|
| `crates/dutchman-electronics/src/standard/families/switches.rs` | We use rounded typical body dimensions and motion. We omit internal mechanisms and exact switch positions. Annular bands suggest the encoder bush thread; its helix and push action are omitted. The DIP ON direction and toggle stops remain unknown. |
| `crates/dutchman-electronics/src/standard/moving.rs` | We assume the right-angle cap faces away from the bracket pins; its side and travel are not established by the file. Altium keeps the historical actuator omission or key path for byte compatibility. |
## Partial copper contact checks

| Source | Message or dynamic fragment |
| `crates/board-model/src/connectivity/layered.rs` | Copper connectivity was not checked completely on layer {name} (index {layer}): {reason} |
| `crates/board-model/src/connectivity/layered.rs` | Copper connectivity findings withheld for {count} affected net(s): {names, up to ten, and the number of other nets} |

We keep findings for unaffected nets. An omitted group also withholds nearby nets in its
source-box group and any nets reached through plated holes or shorts. The total work limit
also withholds groups that have not been checked. Invalid geometry or an excessive source
item or layer count still gives `Copper connectivity was not checked: {reason}` and no
findings. These notes describe the contact check, without dropping source copper.

### Stated LED light colors

- Info: a parts-table `light` replaces a different file color; names the part, table line, and both colors.
- Info: consecutive rows state different light colors; names both colors and the first row we keep.
- Warning: a `light` cell names a part outside the LED list, an LED with several channels, or an addressable LED; names the part and table line, and leaves its channel data alone.
- Info: a matched `light` only matters for board data when the output does not write that file.
- Error: an invalid `light` word stops table reading and names its line.
## Displays, motors, and haptics in board data

These lists use the same grouped notes, pad collector, common fields, LED channel code,
and circuit walk as encoders and buzzers. The existing notes for pad limits, conflicting
pad nets, duplicate references, missing centers, unknown colors, and circuit walks apply.
The new notes are below; each reason names references together, up to the existing limit.

| Source | Note |
|---|---|
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | displays, motors, and haptics after the first 10000 are left out |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | a display or actuator without a bounded reference is left out |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | display or actuator kind is not proven |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | some display or actuator net roles are not proven |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | display bus claims contradict each other |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | what lights the display backlight is not proven |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | display window and active area are not stated by the board file |
| `crates/dutchman-electronics/src/board_data/build/devices.rs` | what switches the haptic on is unknown |
| `crates/dutchman-electronics/src/board_data/build/devices/names.rs` | display dimensions have no proven unit |
| `crates/dutchman-electronics/src/board_data/build/devices/names.rs` | display or actuator text beyond the size or count limit is left out |
| `crates/dutchman-electronics/src/board_data/build/devices/names.rs` | display or actuator claims contradict each other, so those fields are unknown |
| `crates/dutchman-electronics/src/board_data/build/devices/roles.rs` | display or actuator pin names contradict each other |
| `crates/dutchman-electronics/src/board_data/build/devices/roles.rs` | display or actuator role pins have different nets |
## Gerber whole sets: retained information

| `crates/gerber/src/netlist.rs` | the net names are those of the Gerber files (.N attributes); the test netlist {name} gave the names of {filled} more connected copper area(s) |
| `crates/gerber/src/assemble.rs` | the net names are those of the test netlist {name} (IPC-D-356): {} name(s) on {} connected copper area(s) |
| `crates/gerber/src/netlist.rs` | {name} measures from another origin than the Gerber files: its points were moved by ({}, {}) mm |
| `crates/gerber/src/netlist.rs` | {name} has no end record (999): it may be cut off |
| `crates/gerber/src/netlist.rs` | {} pad(s) or via(s) of the set have no test point in {name} |
| `crates/gerber/src/netlist.rs` | {capitals} net name(s) of {name} are in capitals, as KiCad writes every name of up to {SHORT_NAME} characters there: small letters of the board's own names are not known |
| `crates/gerber/src/assemble.rs` | {} part(s) were made from the test netlist {}, each at the middle of its pads at rotation 0, with no footprint name or value; one without a surface pad is put on top |
| `crates/gerber/src/assemble.rs` | {count} net(s) with no test point in {from} got made-up names, Net-1 and on |
| `crates/gerber/src/netlist.rs` | {replaced} net name(s) of {name} hold a question mark, which KiCad writes for a space or a character that is not ASCII |
| `crates/gerber/src/netlist.rs` | {cut} net name(s) of {name} have {LONGEST_NAME} characters, the most the file holds: the start of a longer one is missing |
| `crates/gerber/src/netlist.rs` | {} pad(s) are pads of {} part(s) because the test netlist {name} has their part and pin exactly there |
| `crates/gerber/src/netlist.rs` | {name} cuts a designator after {PART_WIDTH} characters and a pin name after {PIN_WIDTH} |
| `crates/gerber/src/assemble.rs` | {covered_pads} flash(es) without a solder mask opening became pads, because the test netlist has a pad exactly there |
| `crates/gerber/src/placement.rs` | placed {count} part(s) from the placement file {name}, with no 3D models; it does not say which parts are not to be placed, so every part is read as fitted |
| `crates/gerber/src/placement.rs` | {name} measures from the origin of the test netlist: its parts were moved by ({}, {}) mm |
| `crates/gerber/src/placement.rs` | {name} has the X of its bottom parts negated: they fit the board only when it is turned back |
| `crates/gerber/src/placement.rs` | the bottom parts of {name} would fit the board with their X negated as well; they were read as the file states them |
| `crates/gerber/src/placement.rs` | {name} has more than one line for a designator; each is a part of its own, and their pads cannot be told apart: {} |
| `crates/gerber/src/design.rs` | {own} outline(s) and {pins} pin(s) of the component layers are drawn on layers of their own; a pin's number and function stand beside it in letters of {PIN_TEXT} mm, and its copper is no pad of the part unless the copper file says so |
| `crates/gerber/src/design.rs` | component outline(s) that do not end where they start, kept as they are drawn: {} |
| `crates/gerber/src/design.rs` | {bodies} body outline(s) of parts in the component layers are drawn on the assembly drawing of their side |
| `crates/gerber/src/design.rs` | draws on the silkscreen and drawing layers that are kept as filled areas, not as lines: {} |
| `crates/gerber/src/design.rs` | {} draw(s) on the silkscreen and drawing layers with a round aperture of size zero leave no ink and were omitted |
| `crates/gerber/src/design.rs` | {long} part(s) have a name longer than {MAX_OWNER_NAME} bytes: the tie of drawings to them is omitted |
| `crates/gerber/src/design.rs` | {} drawing(s) of parts are combined with others by clear objects or a negative layer: what they draw is kept, and their tie to a part was omitted |
| `crates/gerber/src/design.rs` | {strays} drawing(s) name a part that the board does not have, or has more than once, so their tie to it was omitted: {} |

## Gerber whole sets: omissions and limits

| `crates/gerber/src/assemble.rs` | {name} was omitted: most of the drilled points of this test netlist are not holes of the set, also when its origin is moved |
| `crates/gerber/src/assemble.rs` | {name} was omitted: most points of this test netlist lie on no copper of the set, and it has no drilled point that could show another origin |
| `crates/gerber/src/assemble.rs` | omitted as copies of a test netlist that was read: {} |
| `crates/gerber/src/assemble.rs` | omitted: {} are different test netlists that fit the set, and nothing says which one holds; keep one of them |
| `crates/gerber/src/assemble.rs` | {name} is in the set twice; the second was omitted |
| `crates/gerber/src/netlist.rs` | {name}: {} line(s) that are not laid out as a test netlist's were omitted ({lines}) |
| `crates/gerber/src/netlist.rs` | {name}: {} record(s) of a kind that is not read were omitted ({lines}) |
| `crates/gerber/src/netlist.rs` | {name}: {} line(s) after the end of the netlist were omitted ({lines}) |
| `crates/gerber/src/netlist.rs` | {name}: {} test point(s) past the most a file may give were omitted ({lines}) |
| `crates/gerber/src/netlist.rs` | {name}: {} test point(s) that lie on no copper of the set were omitted ({lines}) |
| `crates/gerber/src/netlist.rs` | {name}: {} test point(s) name another net than the Gerber files state there; their names were omitted ({lines}) |
| `crates/gerber/src/netlist.rs` | {name} gives several net names to one connected copper area; the copper was not split, it takes the name with the most points, and the others were omitted: {} |
| `crates/gerber/src/netlist.rs` | more than {MAX_CHECKS} checks for the copper under the points of {name}: the net names of the points left were omitted |
| `crates/gerber/src/netlist.rs` | part(s) of {name} with a pin that is not at the middle of a pad of the set; which pads are theirs was omitted: {} |
| `crates/gerber/src/netlist.rs` | designator(s) of {name} with {PART_WIDTH} characters, where the file cuts them, and one pin in two places: they may be several parts, so which pads are theirs was omitted: {} |
| `crates/gerber/src/placement.rs` | {name} has another {place, turn, side, package, or value} than {the component layers or the placement file read before it} for {} part(s); its {field} was omitted: {} |
| `crates/gerber/src/placement.rs` | {name} was omitted: the set has no outline and no copper, so nothing shows whether its parts fit the board |
| `crates/gerber/src/placement.rs` | {name} was omitted: too many of its {} part(s) lie outside the board or off their own pads, so it measures from another origin than the Gerber files |
| `crates/gerber/src/placement.rs` | {name}: {} line(s) that do not give a part, its place, turn, and side were omitted ({lines}) |
| `crates/gerber/src/placement.rs` | {name}: {} part(s) without a designator were omitted ({lines}) |
| `crates/gerber/src/placement.rs` | {name}: {} part(s) past the most a file may give were omitted ({lines}) |
| `crates/gerber/src/placement.rs` | {name}: {} column(s) with names that are not read were omitted: {} |
| `crates/gerber/src/placement.rs` | placement pairing passed the limit of {MAX_PAIR_CHECKS} comparisons: repeated designators left were paired without comparing their places |
| `crates/gerber/src/component.rs` | placed {} part(s) from the component layers {}, with no 3D models; in a design read the layers' objects other than parts, outlines, and pins were omitted |
| `crates/gerber/src/design.rs` | {name} asks for {work}; it is kept as a drawing, and the board itself was read without it, so that was omitted there |
| `crates/gerber/src/design.rs` | outlines or pins of the component layers name no part, or none that is there once and on that side, so their tie to a part was omitted: {} |
| `crates/gerber/src/design.rs` | component outline(s) of a type the Layer Format does not define were omitted: {} |
| `crates/gerber/src/design.rs` | {over} outline(s) and pin(s) of the component layers past the first {MAX_DRAWN} were omitted |
| `crates/gerber/src/layer.rs` | {n} ComponentOutline draw(s) were omitted: clear, inside a block or step and repeat, or not drawn with a circle |
| `crates/gerber/src/layer.rs` | {n} ComponentPin flash(es) were omitted: without a .P, clear, or inside a block or step and repeat |

A netlist or placement file that cannot be parsed uses the existing `{name} was omitted: {reason}` note. Reasons include missing, conflicting, or unsupported units and missing required columns.

| `crates/gerber/src/design.rs` | {shortened} component pin label(s) were shortened to {MAX_PIN_TEXT} characters; the rest of their number and function was omitted |

## KiCad design preservation

| Source | Reported assumption or omission |
| `crates/kicad-pcb/src/marks.rs` | Info: locked flag(s) of hidden fields, or of other items that are not in the result, omitted. Shown footprint items keep their locks in a design conversion. |
| `crates/board-neutral/src/marks.rs` | `target.feature_dropped`: locked objects have no object of their own in the new file, so their locks are gone. |
| `crates/board-neutral/src/kept.rs` | `target.feature_dropped`: a picture is missing because its bytes exceed the resource or file budget, or its part or layer is missing. |
| `board-format/crates/dutchman-board-format-kicad/src/kept.rs` | `target.feature_dropped`: unreadable title block words, variant descriptions, marks, or fields are omitted. A missing variant part also receives this note. |
| `board-format/crates/dutchman-board-format-kicad/src/kept.rs` | `target.feature_dropped`: a changed or unreadable table stays as drawn lines and texts. A malformed or oversized record list receives the corresponding omission note. |
| `board-format/crates/dutchman-board-format-kicad/src/kept.rs` | `target.feature_dropped`: an unreadable picture or barcode, or one whose resource, layer, or part is missing, is omitted. |
| `board-format/crates/dutchman-board-format-kicad/src/kept.rs` | `target.feature_dropped`: a picture or barcode on a layer with no KiCad equivalent is missing from the new file. |
| `board-format/crates/dutchman-board-format-kicad/src/annotations.rs` | `target.feature_dropped`: a table cell's font is named but not embedded; its letters require that installed font. |
| `board-format/crates/dutchman-board-format-kicad/src/pad_shapes.rs` | `target.feature_dropped`: KiCad reads a pad's lock but drops it when saving the file. |
| `board-format/crates/dutchman-board-format-kicad/src/lib.rs` | `target.feature_dropped`: The original does not say which net this copper is on, so it has no net in the KiCad board. Set one there if it needs one. One counted note with the path of each pad, track, via, and copper area. |
| `crates/dutchman-electronics/src/convert.rs` | Info, `target.setting_derived`: The original does not say which net this pad is on, and the new file says the same (a KiCad board that becomes a KiCad board). |

The source's title block, variant, picture, table, and barcode notes remain for outputs without
these features. The KiCad writer answers a source note only when it preserves everything counted
by that note. Unknown extension versions retain the existing extension-loss note.

The KiCad writer refuses the operation with `budget.max_work_units`,
`budget.max_output_bytes`, or `budget.max_depth` before preserved records can
expand beyond the caller's budget. Picture data counts for every placement;
table cells, variant fields, group memberships, and final number formatting
also count as they grow. A budget refusal returns no partial board. The default
work budget allows a hundred million record values or over six gigabytes of
text scanning; the depth cap allows 64 nested record containers. These are
work safeguards, not limits on ordinary board sizes.

| Source | Reported assumption or omission |
|---|---|
| `crates/board-neutral/src/repair.rs` | `target.feature_dropped`: a drawing with a non-finite coordinate is omitted on its own, with its path and the validation reason; the remaining board is kept. |
| `crates/dutchman-electronics/src/board_data/build/knobs.rs` | its names give no kind of switch |

## Controls that a conversion to Circuit JSON does not keep

| Source | Message or dynamic fragment |
|---|---|
| `crates/dutchman-electronics/src/board_data/carried.rs` | Read back, the new file does not list these as a {kind}: {names}. The board data file beside it does. |
| `crates/dutchman-electronics/src/board_data/carried.rs` | Circuit JSON has no kind of part for an encoder, a relay, or a buzzer. Read back, the new file does not list these as a {kind}: {names}. The board data file beside it does. |
| `crates/dutchman-electronics/src/board_data/carried.rs` | The new file does not say all that the source says of how these work, such as which pins close: {names}. The board data file beside it does. |

## Circuit JSON plated pads with different layer shapes

| Source | Note |
|---|---|
| `board-format/crates/dutchman-board-format-tscircuit/src/plated.rs` | `target.feature_dropped`: a layer difference that Circuit JSON cannot hold. Pads that lose the same copper share one note, which names the pads, the differing layers, and the source and written shapes. Pads with one shape on all layers keep a note per layer. |
| `crates/tscircuit-json/src/layered.rs` | Ordinary reads and design reads combine a plated hole with its surface copper into one pad when the copper and openings allow it. Incompatible mask or paste still receives the existing separate-pad note. |
