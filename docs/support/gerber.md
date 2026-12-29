# Gerber support

We read a board's fab outputs, from one folder or from a ZIP, tar, or gzip-compressed tar archive of them, as listed in
[our format table](../../README.md#formats): plain RS-274X and Gerber X2 layer files, the Gerber job file when
there is one, Excellon (XNC) drill files, and Gerber X3 component layers, with the test netlist
and the placement file beside them. See the
[label definitions](README.md). Everything the reader knows comes from Ucamco's published
specifications and from our own exports; the [sources page][sources] says which section gave
what. Our comparisons of the reader's output with the boards those exports were made from (KiCad 10.0.8 and Altium Designer 26.12.2) were withdrawn, because the tool that ran them depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read exactly | Copper areas from draws, flashes, and regions, component pads, and matched drills keep one explicit .N name. Missing, N/C, or multiple names remain unspecified. |
| Nets of a set with no .N at all and no test netlist | Approximated | Copper that touches, joined through plated holes, is one net (`Net-1` and on) when it has a pad, via, or hole; other copper has no net. A short in the artwork makes one net of two. Very large boards pass a limit, and a note says the nets were omitted. |
| Pads | Approximated | A flash with `.P` and an `SMDPad` or `BGAPad` function is its part's pad, with the pad number. A flash without `.P` under a solder mask opening, with no hole in it, is a pad of no part. A plated through hole with a flashed land at its center on both outer layers is one through-hole pad, with the shape of each face, its net, and with `.P` its part and number. A hole of a `ViaDrill` tool, a `ViaPad` flash, or a plain round land the mask does not open is a via; it takes the diameter of its lands when every copper layer it spans flashes the same circle. Drawn lands, lands set off from their hole, and lands on planes stay plain copper. Without component layers, the parts come from `.P`, at the middle of their pads at rotation 0. |
| Copper, solder mask, and silkscreen | Approximated | We draw each layer's image (dark and clear objects, negative layers, blocks, and step and repeat). In `convert`, the draws of a silkscreen are lines and arcs, as on the drawing layers below. The [cross-check test][cross] compares every face with the board's own reader, with a test tolerance of 0.02 mm mean outline distance (0.04 mm for Altium's silkscreen). No measured bound now. |
| Layer format features | Read exactly | Units and coordinate formats, the standard apertures with holes, every macro primitive (the deprecated moiré by its extent only) with variables and arithmetic, straight and circular draws (multi-quadrant and the deprecated single-quadrant mode), regions with cut-in holes, dark and clear polarity, mirror, rotate, and scale of flashes; step and repeat, block apertures, and `.FileFunction` and `.FilePolarity` deciding the role. Copper keeps the net its `.N` attribute names, when it names exactly one. The [conformance tests][conformance] give each a small hand-written file and check its geometry against hand-worked numbers within 0.001 mm (0.01 mm² where curves are flattened to combine them). They check the cases listed, not every file. |
| Outline, holes, and slots | Read exactly | The profile gives the outline and cutouts; the drill files give round holes and slots (plated or not), with their layer spans. A square hole needs an X2 drill file's square flash. See the [set tests][sets]. |
| Stack-up, thickness, finish, and colors | Approximated | From the job file. Without a complete stack-up, copper layers are spread evenly through the board, and a note says so. The [job file tests][job] check the stack-up and colors we read. No test checks the even spacing or its note, and no measured difference from a fabricator's stack is established. |
| Parts from X3 component layers | Read exactly | Designator, footprint, value, side, place, and rotation of each `ComponentMain` flash. The [placement tests][placements] check them against the KiCad board within 0.001 mm, bottom-side rotations included. There are no 3D models: a part whose SMD pads make a known package gets a [standard body](../../README.md#standard-bodies), sized by its `.CHgt` height when the file gives one. A part with a pad drawn other than as a plain flash, or a through-hole pad whose lands are not found, gets no pads of its own and no standard body; a note names it. |
| Part data fields (`.CMfr`, `.CMPN`, `.CMnt`, `.CPgN`, `.CPgD`, `.CLbN`, `.CLbD`, `.CSup`) | Read exactly | In `convert`, fields of the part named Manufacturer, Manufacturer part number, Mount type, Package name, Package description, Library name, Library description, and Supplier (one for each supplier, written `supplier: part name`). The [design tests][design] check them. A package (`read`) leaves them out, with one note per attribute name counting the parts carrying it. |
| Other component attributes | Noted and left out | One note per attribute name counts the parts carrying it (the first 64 names; one more note counts the rest). |
| Component outlines and pins | Read exactly | In `convert`, each outline of a component layer is a line of the width the file gives, on a layer of its side: the type `Courtyard` is a courtyard, and `Body`, `Lead2Lead`, and `Footprint` have layers of their own. Each pin is its mark, with its number and function beside it in letters of 0.3 mm (the size is ours). Both belong to their part. A `Body` that belongs to a part is on the assembly drawing of its side when the set has one. A pin makes no pad: only the copper file says which copper is a part's pad. The [drawing tests][drawings] check them against the board. A package (`read`) leaves them out, with a note. |
| Embedded-component layers | Noted and left out | A component layer of an inner copper layer places parts inside the board, which the board model cannot hold. A component layer has no do-not-populate flag, so every part is read as fitted, and a note says so. |
| Placement file beside the set (`.pos`, `.csv`) | Read exactly | Designator, value, package, place, turn, and side of each line, within the file's rounding. The [placement file tests][posfiles] check KiCad's text and CSV forms, in mm and inches, against the KiCad board, bottom parts included. The unit must be stated: KiCad's text form states it, and its CSV form does not, so a CSV is left out until it gets a first line `## Unit = mm` or `## Unit = inches`; a note says so. Component layers win: beside them the file only adds what they lack, and a note names each part it disagrees on. A file whose parts do not fit the board is left out. The file does not say which parts are not to be placed. See the [sources page][sources]. |
| Test netlist beside the set (IPC-D-356) | Read exactly | The net names of a set whose Gerber files state none, and the part and pin of its pads. [How it is read](../gerber/ipc-d-356.md) gives the limits: KiCad writes short names in capitals and cuts designators to 6 characters. The [netlist tests][netlist] check the nets and pads against the KiCad board. |
| Solder paste | Read exactly | In `convert`, every flash, macro, region, and draw of a `Paste` layer, on its side. An opening with a surface pad's own shape says that the pad has paste, and is not drawn a second time; every other opening is a filled area, and the other pads of a side with a paste file get none. The overlapping pieces of one macro flash are merged into one area (a very detailed macro stays in pieces). A package (`read`) does not draw paste, and its note names the files. The [design tests][design] check openings and pads. |
| Glue, assembly drawings, drill maps, and every other drawing | Read exactly | In `convert`, each file is a layer with its side, when the file states one, and its purpose; [the table below](#file-functions) has them all. A straight or circular draw with a round aperture is a line or an arc of that width, and draws that go on where the last one ended are one path. Flashes, regions, draws with another aperture, dots, draws that a clear object can cut, and negative layers are filled areas; a note counts the draws among them. A drawing whose `.C` names a part of the board belongs to that part; a note names the parts that are not there. The silkscreen is read the same way. We keep at most 500,000 lines and areas of the paste and drawing layers, and a note counts the rest. A package (`read`) leaves them all out, with a note. The [drawing tests][drawings] compare every line of our own set with the line of its KiCad board, within 0.001 mm, and [another test][wholeset] does so after a trip to KiCad. |
| Courtyard layers | Approximated | The Layer Format names no courtyard file function, and KiCad writes its courtyard layers as `Other,User`, the same as its user layers. So `convert` keeps such a file as a drawing with the file's name. The courtyards in component layers say what they are, and are read as courtyards. |
| Layer list and layer mapping (`layers`, `--layer`) | Read exactly | We list file names, roles, sides, and role sources; `--layer FILE=ROLE` overrides an artwork role. For drill files, `plated-holes` and `unplated-holes` set plating for every hole, through the board unless the file specifies a span. A drill file with unknown plating whose name ends in KiCad's `-PTH` or `-NPTH` takes that plating (source `file name`, with a Warning); any other is read as unplated, with a Warning naming the file and the plated-holes mapping (source `default`). We list these as kind `drill`, drawn as `plated-holes` or `unplated-holes`; the [layer list tests][layerlist] and [set tests][sets] cover the listing and the file-name plating. Explicit `unplated-holes` also overrides plating; `none` or `mechanical` leaves the file out. The board model's layers are the copper, silkscreen, mask, and profile files the set draws; none has a purpose or a pair (no file role the reader keeps is a courtyard, assembly, or other mechanical purpose). |

[sources]: ../gerber-sources.md
[cross]: ../../crates/dutchman-electronics/tests/gerber_cross_check.rs
[sets]: ../../crates/gerber/tests/sets.rs
[conformance]: ../../crates/gerber/tests/conformance.rs
[placements]: ../../crates/dutchman-electronics/tests/gerber_cross_check.rs
[job]: ../../crates/gerber/src/job.rs
[layerlist]: ../../crates/dutchman-electronics/tests/layers_command.rs
[design]: ../../crates/gerber/tests/design.rs
[drawings]: ../../crates/gerber/tests/drawings.rs
[wholeset]: ../../crates/dutchman-electronics/tests/gerber_whole_set.rs
[posfiles]: ../../crates/gerber/tests/placement.rs
[netlist]: ../../crates/gerber/tests/netlist.rs

Without attributes or a job-file role, we recognize the KiCad and Altium X2 names documented on the [sources page][sources]. One Degraded note names every fallback; unknown files are left out with a note, and a set where no copper file can be told is refused with the endings to rename to. Eagle's CAM file names are not recognized. Without a stack we retain the even-spacing note. Altium `.GPn` files have no filename fallback and are left out with a note.

Altium copper without a FileFunction or job entry can use its physical-order
comment, before any file-name rule: Altium's own copper position is exact, while a
name such as `.G1` cannot say whether a plane sits above it. Layers list this as `layer comment`, and a note
names the files. Negative planes use the outline minus the clearance image.
See the [sources page][sources] for the limits.

Altium X2 mask, legend, paste, profile, and drill names retain their roles without
FileFunction attributes. Named masks default to negative unless polarity is
explicit. A package notes paste and leaves it out; `convert` keeps it. Gerber drill images supply only square-hole
shapes matched by plating to separate drill files; they do not supply holes alone.

Layer listings count linear draws as lines, circular draws as arcs, regions as areas,
and flashes as pads, whatever their polarity. Region edges belong to the area count,
not the line or arc counts. These are file operation counts, before block and
step-and-repeat expansion. Texts are always zero: Gerber has no text objects.
Drill rows count holes, including each slot as one hole, as pads; all other counts are zero.

We recognize ZIP, `.tar`, `.tar.gz` and `.tgz` archives by content, regardless of
extension. We select the one job file or one board's layer files; `--entry NAME`
selects a file when there are several candidates. We read everything in memory
and never extract files to disk. We bound archive size, file size, file count, and
path length; reject unsafe paths and damaged archives, and note skipped links,
special files, and unsupported metadata. We refuse concatenated gzip members and
pax size overrides.

We inspected every FileFunction and AperFunction in the k10-via-fill set,
including job entries and drill comments. We find Copper, Soldermask, ViaPad,
and ViaDrill roles, but no filling, capping, plugging, or covering declarations.
We preserve unknown protection values and emit one note for vias. Mask openings
describe tenting separately; we do not infer barrel filling from them.

We check shorts and isolated named copper areas in our CC0 fab sets, including alternate drill exports, in `crates/gerber/tests/sets.rs` (`cc0_sets_pin_copper_connectivity`).

## Files sharing a role

We list every artwork file even when two files claim the same copper, mask,
silkscreen, or outline role. `layers` accepts the folder itself or a job or
artwork file in it; listing needs no assembled board. Text marks each affected
row, such as `shares top copper`. JSON adds `shared_role` to those rows and a
`hint` sentence to the reply. We keep the role sources and counts, and choose
no file automatically. Files without a conflict retain the usual output.

Choose which file keeps each shared role with `--layer FILE=ROLE` or
`--layer-map FILE`, and give the other file a different role or `none`.
`read` and `convert` still refuse an unresolved shared role. The error names
both files and points to `layers`. A resolving mapping works with all three commands;
see [the mapping example](../layer-mapping.md#gerber-files-sharing-a-role).
The [shared-role tests](../../crates/dutchman-electronics/tests/layers_gerber_conflicts.rs)
cover text, JSON, refusals, and both mapping options with hand-written CC0 texts.

## File functions

Every value that a layer file's `.FileFunction` can have (Layer Format 5.6.3), and what becomes of
the file. "Kept" is what `convert` does; a package (`read`) shows only the finished board, and a
note names each file it leaves out. A function that must state a side and does not is left out.

| File function | What happens | Where it goes |
|---|---|---|
| `Copper`, `Soldermask`, `Legend`, `Profile` | Kept, also in a package | Copper, mask openings, silkscreen, and outline |
| `Component` | Kept, also in a package | The parts; in `convert` also their outlines and pins |
| `Plated`, `NonPlated` | Read in part, with a note | Only the square holes; the drill files give the holes |
| `Paste` | Kept | Paste of its side |
| `Glue` | Kept | A layer for glue on its side; KiCad's `F.Adhes` or `B.Adhes` |
| `AssemblyDrawing` | Kept | An assembly drawing of its side; KiCad's `F.Fab` or `B.Fab` |
| `Carbonmask`, `Goldmask`, `Heatsinkmask`, `Peelablemask`, `Silvermask`, `Tinmask` | Kept as a drawing | A layer of its side with that purpose |
| `Depthrout`, `Vcut`, `Viafill` | Kept as a drawing, with a warning | A layer with that purpose. The board itself has no such cut and no such filling |
| `FabricationDrawing`, `Drillmap`, `Vcutmap`, `ArrayDrawing` | Kept as a drawing | A layer without a side, with that purpose |
| `Other`, `OtherDrawing` | Kept as a drawing | A layer without a side. Its purpose is the file's own word, such as "user" or "comment" |
| `Pads` | Left out, with a note | It repeats the pads of the copper files |
| Any other value | Left out, with a note | |

In KiCad, a drawing without a layer of its own there is on a user layer with the file's name.
A known drawing never supplies a missing board outline, even when its lines enclose all copper. In
Circuit JSON, lines and arcs are kept on every layer that has a side: glue, assembly drawings, masks,
and courtyards of parts. Circuit JSON puts each drawing on the top or the bottom, so a file that states
no side is left out: drill maps, fabrication drawings, and `Other` and `OtherDrawing` files, which are
KiCad's user, comment, margin, and courtyard layers. Filled shapes other than rectangles have a place
only on an assembly drawing or a courtyard. A note gives each layer that is left out, how many drawings
it has, and why.

## A set without a named outline

A `.gko` file (the keep-out layer, which many programs use for the outline) is taken as the outline
by its name when no attribute, job file entry, other file name, or layer mapping gives one, and there
is one such file without a role. A warning says so and names the `--layer` option that changes it.
A `.gko` file that gives no closed path is not taken.

When no file name tells which file is the outline, we find it by its shape and name it in a warning.
Only its outer edge is taken from such a file; the warning counts the closed paths inside it that were
not read as cutouts. When a file that could be the outline cannot be read, none is chosen.

## Gaps in an outline

Two ends of an outline that the drawn line itself covers are joined by a straight line: ends no farther
apart than the round pen is wide, at most 0.2 mm, and with no other end that near. A line that
runs past the corner by that little is cut back to it instead. A warning gives the
number of gaps and the largest one. Other paths that do not close are left out, with a warning.

## Test netlist and placement file

- The test netlist (IPC-D-356) gives the names of connected copper and, where the artwork states no
  parts, the pads of those parts. Gerber net attributes win. A file that does not fit the board is left
  out, with a note; notes also describe names that the export shortened or changed.
- A placement file is a pick-and-place text file, or a CSV that states its unit. It gives parts their
  names, values, packages, positions, turns, and sides. Component layers win when both name a part.
  Parts that share a designator are paired by position. A file whose origin cannot be matched is left
  out, with a note.
- Pin marks of component layers do not assign copper pads to a part. Courtyards belong to their parts.
  Routing and via filling instructions stay drawings, with a warning that they do not change the board
  solid.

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
| Text | not in the format |
| Dimensions | not in the format |

## Command and attribute inventory of our CC0 sets

We audited every layer and drill file under
`crates/gerber/tests/boards`, including `kicad-oval-drills/route`, and
`crates/gerber/tests/fab-set/full`.
The six sets are `altium-all-features`, `kicad-all-features`,
`kicad-all-features-plain`, `kicad-all-features-separate-drills`,
`kicad-oval-drills`, and `k10-via-fill`. Their unchanged README.txt files establish provenance and
dimensions. This is an inventory of those files, not of everything the format
allows; job-file JSON and synthetic conformance inputs are outside this table.

“Read” means the reader interprets the command; it does not promise exact
downstream polygon geometry. “Read in part” identifies the retained information
and any ignored information. “Noted as dropped” means an actual reader note
reports the exclusion. Bookkeeping that is ignored without a note is explicitly
identified below. Paths in the tables are relative to `crates/gerber/src/`;
method names belong to `Parser` in `layer.rs` unless otherwise stated.

### Layer commands and aperture templates

| Observed kind | Status | Reader code path and limits | Audit identifiers |
|---|---|---|---|
| `FS`: `LAX45Y45`, `LAX46Y46` | Read | `layer.rs: extended → fs → coordinate`; absolute coordinates with leading-zero omission. | `command:FS`, `command:FS:LAX45Y45`, `command:FS:LAX46Y46` |
| `MO`: `MM` | Read | `layer.rs: extended → unit`; millimeters. | `command:MO`, `command:MO:MM` |
| `AD` and aperture selections `D10` and above | Read | `layer.rs: extended → ad`, `word → current`. Aperture numbers are identifiers, not separate kinds. | `command:AD`, `command:Dn` |
| `AM` | Read | `layer.rs: extended → aperture::parse_macro → Macro::instantiate`; parameters and arithmetic expressions are evaluated. | `command:AM` |
| `LPD`, `LPC` | Read | `layer.rs: extended → push`; ordered dark and clear objects, combined by `assemble.rs: read`. | `command:LPD`, `command:LPC` |
| `TF`, `TA`, `TO`, `TD` | Read in part | `extended → tf / attribute / delete_attribute`; individual attributes are listed below. Both unnamed `TD` and `TD.AperFunction` occur. | `command:TF`, `command:TA`, `command:TO`, `command:TD`, `command:TD.AperFunction` |
| `G01`, `G02`, `G03`, `G75` | Read | `word → operation → segment / draw`; straight, clockwise, and counterclockwise interpolation with multi-quadrant arcs. | `command:G01`, `command:G02`, `command:G03`, `command:G75` |
| `D01`, `D02`, `D03`, and modal coordinates | Read | `word → operation → draw / flash`; drawing, moving, and flashing. `X`, `Y`, `I`, and `J` supply coordinates and arc offsets. | `command:D01`, `command:D02`, `command:D03`, `command:coordinates`, `command:X`, `command:Y`, `command:I`, `command:J` |
| `G36`, `G37` | Read | `word → start_region / end_region`; contours, including arcs and cut-in holes. | `command:G36`, `command:G37` |
| `G04` | Read in part | `word` reads Altium's `Layer_Physical_Order` and comment-form generation software and polarity. Other comments are ignored without a note. | `command:G04` |
| `M02` | Read | `word` ends the layer. | `command:M02` |
| Standard templates `C`, `R`, `O`, `P` | Read | `aperture.rs: standard → Aperture::areas`; circle, rectangle, obround, and regular polygon. | `template:C`, `template:R`, `template:O`, `template:P` |
| Macro templates `RoundRect`, `RotRect`, `Outline4P`, `CUSTOMSHAPE12`, `CUSTOMSHAPE13` | Read | `layer.rs: ad → Macro::instantiate`; KiCad all-features and oval-drills. | `template:RoundRect`, `template:RotRect`, `template:Outline4P`, `template:CUSTOMSHAPE12`, `template:CUSTOMSHAPE13` |
| Macro templates `FreePoly0`, `FreePoly1`, `FreePoly2`, `HorizOval` | Read | Same macro path; Altium all-features. | `template:FreePoly0`, `template:FreePoly1`, `template:FreePoly2`, `template:HorizOval` |
| Macro templates `OCTAGOND30`, `OCTAGOND35`, `OCTAGOND67`, `OCTAGOND71` | Read | Same macro path; Altium all-features. | `template:OCTAGOND30`, `template:OCTAGOND35`, `template:OCTAGOND67`, `template:OCTAGOND71` |
| Macro templates `OVALD41`, `OVALD81`, `OVALD82` | Read | Same macro path; Altium all-features. | `template:OVALD41`, `template:OVALD81`, `template:OVALD82` |
| Macro templates `ROTATEDRECTD25`, `ROTATEDRECTD27`, `ROTATEDRECTD56` | Read | Same macro path; Altium all-features. | `template:ROTATEDRECTD25`, `template:ROTATEDRECTD27`, `template:ROTATEDRECTD56` |
| Macro templates `ROUNDEDRECTD15`, `ROUNDEDRECTD34`, `ROUNDEDRECTD59`, `ROUNDEDRECTD70`, `THD44`, `THD48` | Read | Same macro path; Altium all-features. | `template:ROUNDEDRECTD15`, `template:ROUNDEDRECTD34`, `template:ROUNDEDRECTD59`, `template:ROUNDEDRECTD70`, `template:THD44`, `template:THD48` |
| Macro primitive `0` | Read | `aperture.rs: parse_macro`; comments are ignored without a note. | `primitive:0` |
| Macro primitives `1`, `4`, `7`, `20`, `21` | Read | `aperture.rs: primitive` handles circle, outline, thermal, vector line, and center line. Exposure and rotation are evaluated where defined. | `primitive:1`, `primitive:4`, `primitive:7`, `primitive:20`, `primitive:21` |

### Layer attributes and observed functions

| Observed kind | Status | Reader code path and limits | Audit identifiers |
|---|---|---|---|
| `TF.FileFunction`: Copper (Top, Inr, Bot; Signal or Plane), Soldermask (Top, Bot), Legend (Top, Bot), Profile (NP) | Read | `layer.rs: tf → assemble.rs: role / read / profile`; layer number, side, role, and negative-plane behavior. | `attribute:TF.FileFunction:Copper`, `attribute:TF.FileFunction:Soldermask`, `attribute:TF.FileFunction:Legend`, `attribute:TF.FileFunction:Profile` |
| `TF.FileFunction`: Component (L1 Top, L2 Bot, L4 Bot) | Read in part | `assemble.rs: role → component.rs: read`; placements retained, other objects noted below. | `attribute:TF.FileFunction:Component` |
| `TF.FileFunction`: Paste (Top, Bot) | Read in part | `design.rs: meaning → add`, for `convert`; a package leaves it out with a note (`assemble.rs: role → Role::Unused`). | `attribute:TF.FileFunction:Paste` |
| `TF.FileFunction`: Plated,1,4,PTH,Drill; NonPlated,1,4,NPTH,Drill | Read in part | `assemble.rs: role → Squares::new / notes`; square flashes refine matching separate drill holes. Other drill-map artwork is excluded with the square-holes-only note. | `attribute:TF.FileFunction:Plated`, `attribute:TF.FileFunction:NonPlated` |
| `TF.FileFunction`: AssemblyDrawing | Read in part | `design.rs: meaning → add`, for `convert`; a package leaves it out with a note. |
| `TF.FileFunction`: Drillmap, Glue, Other, OtherDrawing | Read in part | `design.rs: meaning → add`, for `convert`; a package leaves them out with a note (`assemble.rs: role → Role::Unused`). | `attribute:TF.FileFunction:AssemblyDrawing`, `attribute:TF.FileFunction:Drillmap`, `attribute:TF.FileFunction:Glue`, `attribute:TF.FileFunction:Other`, `attribute:TF.FileFunction:OtherDrawing` |
| `TF.FilePolarity`: Positive, Negative | Read | `tf → assemble.rs: read`; negative copper and mask image interpretation. | `attribute:TF.FilePolarity:Positive`, `attribute:TF.FilePolarity:Negative` |
| `TF.GenerationSoftware` | Read in part | `tf` recognizes Altium for export-specific behavior; other generator details are ignored without a note. | `attribute:TF.GenerationSoftware` |
| `TF.ProjectId` | Read | `tf → assemble.rs: read`; project identity distinguishes sets. | `attribute:TF.ProjectId` |
| `TF.CreationDate`, `TF.SameCoordinates`, `TF.Part`, `TF.MD5` | Read in part | `tf` accepts but ignores these bookkeeping attributes without a note; MD5 is not validated. | `attribute:TF.CreationDate`, `attribute:TF.SameCoordinates`, `attribute:TF.Part`, `attribute:TF.MD5` |
| `TA.AperFunction`: SMDPad,CuDef | Read | `attach_function → flash → component.rs: pads / pad`; eligible flashes become owned component pads. | `attribute:TA.AperFunction:SMDPad` |
| `TA.AperFunction`: ComponentPad | Read in part | `lands.rs` makes it a through-hole pad with its drilled hole; without one, its part gets no standard body (`component.rs: pad_notes`). | `attribute:TA.AperFunction:ComponentPad` |
| `TA.AperFunction`: ComponentMain | Read | `attach_function → flash → component.rs: read`; placement anchor. | `attribute:TA.AperFunction:ComponentMain` |
| `TA.AperFunction`: ComponentOutline,Footprint or Courtyard; ComponentPin | Read in part | `design.rs: add_components`, for `convert`; a package leaves them out (`component.rs: notes`). | `attribute:TA.AperFunction:ComponentOutline`, `attribute:TA.AperFunction:ComponentPin` |
| `TA.AperFunction`: Conductor, NonConductor, ViaPad, Profile | Read in part | `attribute → attach_function`; aperture geometry is read; these labels do not change its interpretation or survive as model metadata, and are counted by name in one information note per file. | `attribute:TA.AperFunction:Conductor`, `attribute:TA.AperFunction:NonConductor`, `attribute:TA.AperFunction:ViaPad`, `attribute:TA.AperFunction:Profile` |
| `TA.AperFunction`: ComponentDrill; ViaDrill,NotFilled; OtherDrill with a Pad Free description | Read in part | `attribute → attach_function`; drill-map geometry reaches `assemble.rs: Squares`. Descriptions and filling metadata are not retained; the square-holes-only note reports the map restriction. | `attribute:TA.AperFunction:ComponentDrill`, `attribute:TA.AperFunction:ViaDrill`, `attribute:TA.AperFunction:OtherDrill` |
| `TO.N` | Read in part | `attribute → region_net → draw / flash / end_region`; exactly one nonempty name other than N/C is retained. Missing, N/C, and multiple names remain unspecified. | `attribute:TO.N` |
| `TO.P` | Read in part | `pad_owner → component.rs: pads`; the designator associates copper with a part, and the second field is the pad number. On a component layer it names a pin (`design.rs: add_components`). | `attribute:TO.P` |
| `TO.C` | Read in part | `component.rs: read` retains the placement designator. On a drawing layer it names the part that a drawing belongs to (`layer.rs: part → design.rs: add`), for `convert`. Copper ownership uses `.P`, not `.C`; redundant copper `.C` metadata is ignored without a note. | `attribute:TO.C` |
| `TO.CFtp`, `TO.CVal`, `TO.CRot` | Read | `component.rs: read`; footprint, value, and rotation, including bottom-side conversion. | `attribute:TO.CFtp`, `attribute:TO.CVal`, `attribute:TO.CRot` |
| `TO.CLbN`, `TO.CMnt` | Read in part | `component.rs: read`: part data fields for `convert`; a package leaves them out (`Tally::unread → notes`). | `attribute:TO.CLbN`, `attribute:TO.CMnt` |

The OtherDrill descriptions in this corpus name Pad Free-0 (at two positions),
DIR, M3, M4, OCT, RND, SQH, and TMB. They are attribute values, not additional
aperture templates.

### Excellon commands and comment attributes

| Observed kind | Status | Reader code path and limits | Audit identifiers |
|---|---|---|---|
| `M48`, `%` | Read | `drill.rs: read`; enter and leave the header. | `drill:M48`, `drill:%` |
| `METRIC`, `METRIC,LZ`, `;FILE_FORMAT=4:4` | Read | `read → coords`; decimal or fixed-point millimeter coordinates and zero omission. | `drill:METRIC`, `drill:METRIC,LZ`, `drill:;FILE_FORMAT=4:4` |
| `FMAT,2`, `G90` | Read | `read` accepts the format marker and absolute mode. | `drill:FMAT,2`, `drill:G90` |
| `TnC…`, `TnF…S…C…`, `Tn` | Read in part | `read` declares diameter and selects a tool. Feed and spindle values are ignored without a note; they do not alter hole geometry. | `drill:TnC`, `drill:TnFSC`, `drill:Tn` |
| `X…Y…`, X-only, Y-only, paired slot endpoints | Read | `read → coords`; a hit with modal coordinates. | `drill:XY`, `drill:X`, `drill:Y`, `drill:XYXY` |
| `G85`, `G05` | Read | `read → coords / finish_path`; drilled slot and return to drilling. | `drill:G85`, `drill:G05` |
| `G00`, `G01`, `M15`, `M16` | Read | `read → finish_path`; move, linear routing, tool down, and tool up. The observed routes are straight slots. | `drill:G00`, `drill:G01`, `drill:M15`, `drill:M16` |
| `M30` | Read | `read` flushes a route and ends the file. | `drill:M30` |
| `;TYPE=PLATED` | Read | `read → DrillFile::plating`; Altium plating declaration. | `drill:;TYPE=PLATED` |
| Comment `TF.FileFunction`: Plated (PTH, Blind, Buried), NonPlated (NPTH), MixedPlating | Read | `parse_attribute → read → DrillFile::plating / span`; plating and layer spans. | `drill:TF.FileFunction:Plated`, `drill:TF.FileFunction:NonPlated`, `drill:TF.FileFunction:MixedPlating` |
| Comment `TA.AperFunction`: Plated,PTH,ComponentDrill; NonPlated,NPTH,ComponentDrill; Plated,PTH,ViaDrill; Plated,Buried,ViaDrill | Read | `parse_attribute → read`; per-tool plating and via classification. | `drill:TA.AperFunction:Plated,PTH,ComponentDrill`, `drill:TA.AperFunction:NonPlated,NPTH,ComponentDrill`, `drill:TA.AperFunction:Plated,PTH,ViaDrill`, `drill:TA.AperFunction:Plated,Buried,ViaDrill` |
| Comment `TF.CreationDate`, `TF.GenerationSoftware`, and ordinary semicolon comments | Read in part | `parse_attribute / read` accepts but ignores bookkeeping without a note. | `drill:TF.CreationDate`, `drill:TF.GenerationSoftware`, `drill:comment` |

All geometric command, template, and macro primitive kinds observed in these
sets already have decoding paths. We therefore stop at this table: no new reader
implementation is needed. This does not remove the deliberate model exclusions
listed above or establish support for unobserved commands. Existing coverage is
in the [set tests][sets] and [conformance tests][conformance]; this inventory
check adds no synthetic geometry or changes to the recorded board dimensions.

The audit identifiers are checked against every CC0 set by
`crates/gerber/tests/token_audit.rs`. Aperture numbers, coordinate values,
attribute payloads other than function and polarity categories, and macro
parameters are values rather than kinds. Drill tool parameters retain their
letter sequence; layer function categories retain their first field.

## Attributes the board model has no place for

Of the X2 attributes in our CC0 sets, we read `TF.FileFunction`, `TF.FilePolarity`,
`TF.ProjectId`, `TF.GenerationSoftware` (to recognize one exporter), `TO.N`, `TO.P`,
the `TO.C` family on component layers (the data fields only for `convert`), and the aperture functions `SMDPad`, `BGAPad`,
and `ComponentMain`; `convert` also keeps `ComponentOutline` and `ComponentPin`. Component-layer outlines, pins, library names, and mounting
types are reported by the component notes of a package read. The bookkeeping file attributes
`TF.CreationDate`, `TF.SameCoordinates`, `TF.Part`, and `TF.MD5` carry no design
data and get no note, as the [loss audit](../reader-loss-audit.md) requires. Every
other file, aperture, or object attribute (for example the aperture functions
`Conductor`, `NonConductor`, `ViaPad`, and `ComponentPad`) is counted by name in one
information note per file.
