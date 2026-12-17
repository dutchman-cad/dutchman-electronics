# Gerber support

We read a board's fab outputs, from one folder or from a ZIP, tar, or gzip-compressed tar archive of them, as listed in
[our format table](../../README.md#formats): plain RS-274X and Gerber X2 layer files, the Gerber job file when
there is one, Excellon (XNC) drill files, and Gerber X3 component layers. See the
[label definitions](README.md). Everything the reader knows comes from Ucamco's published
specifications and from our own exports; the [sources page][sources] says which section gave
what. Our comparisons of the reader's output with the boards those exports were made from (KiCad 10.0.8 and Altium Designer 26.12.2) were withdrawn, because the tool that ran them depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read | Copper areas from draws, flashes, and regions, component pads, and matched drills keep one explicit .N name. Missing, N/C, or multiple names remain unspecified. |
| Copper, solder mask, and silkscreen | Approximated | We draw each layer's image (dark and clear objects, negative layers, blocks, and step and repeat). The [cross-check test][cross] compares every face with the board's own reader, with a test tolerance of 0.02 mm mean outline distance (0.04 mm for Altium's silkscreen). No measured bound now. |
| Layer format features | Read exactly | Units and coordinate formats, the standard apertures with holes, every macro primitive (the deprecated moiré by its extent only) with variables and arithmetic, straight and circular draws (multi-quadrant and the deprecated single-quadrant mode), regions with cut-in holes, dark and clear polarity, mirror, rotate, and scale of flashes; step and repeat, block apertures, and `.FileFunction` and `.FilePolarity` deciding the role. Copper keeps the net its `.N` attribute names, when it names exactly one. The [conformance tests][conformance] give each a small hand-written file and check its geometry against hand-worked numbers within 0.001 mm (0.01 mm² where curves are flattened to combine them). They check the cases listed, not every file. |
| Outline, holes, and slots | Read exactly | The profile gives the outline and cutouts; the drill files give round holes and slots (plated or not), with their layer spans. A square hole needs an X2 drill file's square flash. See the [set tests][sets]. |
| Stack-up, thickness, finish, and colors | Approximated | From the job file. Without a complete stack-up, copper layers are spread evenly through the board, and a note says so. The [job file tests][job] check the stack-up and colors we read. No test checks the even spacing or its note, and no measured difference from a fabricator's stack is established. |
| Parts from X3 component layers | Read exactly | Designator, footprint, value, side, place, and rotation of each `ComponentMain` flash. The [placement tests][placements] check them against the KiCad board within 0.001 mm, bottom-side rotations included. There are no 3D models: a part whose SMD pads make a known package gets a [standard body](../../README.md#standard-bodies), sized by its `.CHgt` height when the file gives one. A part with a through-hole pad, or a pad drawn other than as a plain SMD flash, keeps all its pads as plain copper and gets no standard body; a note names it. |
| Other component attributes (`.CMfr`, `.CMPN`, `.CMnt`, `.CLbN`, supplier, package, ...) | Noted and left out | One note per attribute name counts the parts carrying it (the first 64 names; one more note counts the rest). |
| Component outlines, pins, and embedded-component layers | Noted and left out | They are not placements; a note says so. |
| Plain pick-and-place files (`.pos`, `.csv`) | Not read | They have no published specification; the [sources page][sources] lists what we do read. |
| Paste, drill maps, and drawings | Noted and left out | Not part of the board model. The [set tests][sets] check the paste note; the [sources page][sources] lists the file names left out. |
| Layer list and layer mapping (`layers`, `--layer`) | Read exactly | We list file names, roles, sides, and role sources; `--layer FILE=ROLE` overrides an artwork role. For drill files, `plated-holes` and `unplated-holes` set plating for every hole, through the board unless the file specifies a span. A drill file with unknown plating whose name ends in KiCad's `-PTH` or `-NPTH` takes that plating (source `file name`, with a Warning); any other is read as unplated, with a Warning naming the file and the plated-holes mapping (source `default`). We list these as kind `drill`, drawn as `plated-holes` or `unplated-holes`; the [layer list tests][layerlist] and [set tests][sets] cover the listing and the file-name plating. Explicit `unplated-holes` also overrides plating; `none` or `mechanical` leaves the file out. The board model's layers are the copper, silkscreen, mask, and profile files the set draws; none has a purpose or a pair (no file role the reader keeps is a courtyard, assembly, or other mechanical purpose). |

[sources]: ../gerber-sources.md
[cross]: ../../crates/dutchman-electronics/tests/gerber_cross_check.rs
[sets]: ../../crates/gerber/tests/sets.rs
[conformance]: ../../crates/gerber/tests/conformance.rs
[placements]: ../../crates/dutchman-electronics/tests/gerber_cross_check.rs
[job]: ../../crates/gerber/src/job.rs
[layerlist]: ../../crates/dutchman-electronics/tests/layers_command.rs

Without attributes or a job-file role, we recognize the KiCad and Altium X2 names documented on the [sources page][sources]. One Degraded note names every fallback; unknown files are left out with a note. Without a stack we retain the even-spacing note. Altium `.GPn` files have no filename fallback and are left out with a note.

Altium copper without a FileFunction or job entry can use its physical-order
comment, before any file-name rule: Altium's own copper position is exact, while a
name such as `.G1` cannot say whether a plane sits above it. Layers list this as `layer comment`, and a note
names the files. Negative planes use the outline minus the clearance image.
See the [sources page][sources] for the limits.

Altium X2 mask, legend, paste, profile, and drill names retain their roles without
FileFunction attributes. Named masks default to negative unless polarity is
explicit. Paste is noted and left out. Gerber drill images supply only square-hole
shapes matched by plating to separate drill files; they do not supply holes alone.

Layer listings count linear draws as lines, circular draws as arcs, regions as areas,
and flashes as pads, whatever their polarity. Region edges belong to the area count,
not the line or arc counts. These are file operation counts, before block and
step-and-repeat expansion. Texts are always zero: Gerber has no text objects.
Drill rows count holes, including each slot as one hole, as pads; all other counts are zero.

We recognize ZIP, `.tar`, `.tar.gz` and `.tgz` archives by content, regardless of
extension. We select the one job file or one board's X2 layers; `--entry NAME`
selects a file when there are several candidates. We read everything in memory
and never extract files to disk. We bound archive size, file size, file count, and
path length; reject unsafe paths and damaged archives, and note skipped links,
special files, and unsupported metadata. We refuse concatenated gzip members and
pax size overrides.

We check shorts and isolated named copper areas in our CC0 fab sets, including alternate drill exports, in `crates/gerber/tests/sets.rs` (`cc0_sets_pin_copper_connectivity`).

## Command and attribute inventory of our CC0 sets

We audited every layer and drill file under
`crates/gerber/tests/boards`, including `kicad-oval-drills/route`.
The five sets are `altium-all-features`, `kicad-all-features`,
`kicad-all-features-plain`, `kicad-all-features-separate-drills`, and
`kicad-oval-drills`. Their unchanged README.txt files establish provenance and
dimensions. This is an inventory of those files, not of everything the format
allows; job-file JSON and synthetic conformance inputs are outside this table.

“Read” means the reader interprets the command; it does not promise exact
downstream polygon geometry. “Read in part” identifies the retained information
and any ignored information. “Noted as dropped” means an actual reader note
reports the exclusion. Bookkeeping that is ignored without a note is explicitly
identified below. Paths in the tables are relative to `crates/gerber/src/`;
method names belong to `Parser` in `layer.rs` unless otherwise stated.

### Layer commands and aperture templates

| Observed kind | Status | Reader code path and limits |
|---|---|---|
| `FS`: `LAX45Y45`, `LAX46Y46` | Read | `layer.rs: extended → fs → coordinate`; absolute coordinates with leading-zero omission. |
| `MO`: `MM` | Read | `layer.rs: extended → unit`; millimeters. |
| `AD` and aperture selections `D10` and above | Read | `layer.rs: extended → ad`, `word → current`. Aperture numbers are identifiers, not separate kinds. |
| `AM` | Read | `layer.rs: extended → aperture::parse_macro → Macro::instantiate`; parameters and arithmetic expressions are evaluated. |
| `LPD`, `LPC` | Read | `layer.rs: extended → push`; ordered dark and clear objects, combined by `assemble.rs: read`. |
| `TF`, `TA`, `TO`, `TD` | Read in part | `extended → tf / attribute / delete_attribute`; individual attributes are listed below. Both unnamed `TD` and `TD.AperFunction` occur. |
| `G01`, `G02`, `G03`, `G75` | Read | `word → operation → segment / draw`; straight, clockwise, and counterclockwise interpolation with multi-quadrant arcs. |
| `D01`, `D02`, `D03`, and modal coordinates | Read | `word → operation → draw / flash`; drawing, moving, and flashing. `X`, `Y`, `I`, and `J` supply coordinates and arc offsets. |
| `G36`, `G37` | Read | `word → start_region / end_region`; contours, including arcs and cut-in holes. |
| `G04` | Read in part | `word` reads Altium's `Layer_Physical_Order` and comment-form generation software and polarity. Other comments are ignored without a note. |
| `M02` | Read | `word` ends the layer. |
| Standard templates `C`, `R`, `O`, `P` | Read | `aperture.rs: standard → Aperture::areas`; circle, rectangle, obround, and regular polygon. |
| Macro templates `RoundRect`, `RotRect`, `Outline4P`, `CUSTOMSHAPE12`, `CUSTOMSHAPE13` | Read | `layer.rs: ad → Macro::instantiate`; KiCad all-features and oval-drills. |
| Macro templates `FreePoly0`, `FreePoly1`, `FreePoly2`, `HorizOval` | Read | Same macro path; Altium all-features. |
| Macro templates `OCTAGOND30`, `OCTAGOND35`, `OCTAGOND67`, `OCTAGOND71` | Read | Same macro path; Altium all-features. |
| Macro templates `OVALD41`, `OVALD81`, `OVALD82` | Read | Same macro path; Altium all-features. |
| Macro templates `ROTATEDRECTD25`, `ROTATEDRECTD27`, `ROTATEDRECTD56` | Read | Same macro path; Altium all-features. |
| Macro templates `ROUNDEDRECTD15`, `ROUNDEDRECTD34`, `ROUNDEDRECTD59`, `ROUNDEDRECTD70`, `THD44`, `THD48` | Read | Same macro path; Altium all-features. |
| Macro primitive `0` | Read | `aperture.rs: parse_macro`; comments are ignored without a note. |
| Macro primitives `1`, `4`, `7`, `20`, `21` | Read | `aperture.rs: primitive` handles circle, outline, thermal, vector line, and center line. Exposure and rotation are evaluated where defined. |

### Layer attributes and observed functions

| Observed kind | Status | Reader code path and limits |
|---|---|---|
| `TF.FileFunction`: Copper (Top, Inr, Bot; Signal or Plane), Soldermask (Top, Bot), Legend (Top, Bot), Profile (NP) | Read | `layer.rs: tf → assemble.rs: role / read / profile`; layer number, side, role, and negative-plane behavior. |
| `TF.FileFunction`: Component (L1 Top, L2 Bot, L4 Bot) | Read in part | `assemble.rs: role → component.rs: read`; placements retained, other objects noted below. |
| `TF.FileFunction`: Paste (Top, Bot) | Noted as dropped | `assemble.rs: role → Role::Unused → read`; paste is outside the board model. |
| `TF.FileFunction`: Plated,1,4,PTH,Drill; NonPlated,1,4,NPTH,Drill | Read in part | `assemble.rs: role → Squares::new / notes`; square flashes refine matching separate drill holes. Other drill-map artwork is excluded with the square-holes-only note. |
| `TF.FilePolarity`: Positive, Negative | Read | `tf → assemble.rs: read`; negative copper and mask image interpretation. |
| `TF.GenerationSoftware` | Read in part | `tf` recognizes Altium for export-specific behavior; other generator details are ignored without a note. |
| `TF.ProjectId` | Read | `tf → assemble.rs: read`; project identity distinguishes sets. |
| `TF.CreationDate`, `TF.SameCoordinates`, `TF.Part`, `TF.MD5` | Read in part | `tf` accepts but ignores these bookkeeping attributes without a note; MD5 is not validated. |
| `TA.AperFunction`: SMDPad,CuDef | Read | `attach_function → flash → component.rs: pads / pad`; eligible flashes become owned component pads. |
| `TA.AperFunction`: ComponentPad | Read in part | Same path; copper stays, but through-hole components are refused for standard-body inference with `component.rs: pad_notes`. |
| `TA.AperFunction`: ComponentMain | Read | `attach_function → flash → component.rs: read`; placement anchor. |
| `TA.AperFunction`: ComponentOutline,Footprint; ComponentPin | Noted as dropped | Geometry is decoded in `layer.rs`, but `component.rs: notes` reports that component-layer outlines and pins are excluded. |
| `TA.AperFunction`: Conductor, NonConductor, ViaPad, Profile | Read in part | `attribute → attach_function`; aperture geometry is read; these labels do not change its interpretation or survive as model metadata, without a separate note. |
| `TA.AperFunction`: ComponentDrill; ViaDrill,NotFilled; OtherDrill with a Pad Free description | Read in part | `attribute → attach_function`; drill-map geometry reaches `assemble.rs: Squares`. Descriptions and filling metadata are not retained; the square-holes-only note reports the map restriction. |
| `TO.N` | Read in part | `attribute → region_net → draw / flash / end_region`; exactly one nonempty name other than N/C is retained. Missing, N/C, and multiple names remain unspecified. |
| `TO.P` | Read in part | `pad_owner → component.rs: pads`; designator associates copper with a part. Pin identifiers are not retained. Component-layer pins are noted as excluded. |
| `TO.C` | Read in part | `component.rs: read` retains the placement designator. Copper ownership uses `.P`, not `.C`; redundant copper `.C` metadata is ignored without a note. |
| `TO.CFtp`, `TO.CVal`, `TO.CRot` | Read | `component.rs: read`; footprint, value, and rotation, including bottom-side conversion. |
| `TO.CLbN`, `TO.CMnt` | Noted as dropped | `component.rs: read → Tally::unread → notes`; library and mounting metadata have no model fields. |

The OtherDrill descriptions in this corpus name Pad Free-0 (at two positions),
DIR, M3, M4, OCT, RND, SQH, and TMB. They are attribute values, not additional
aperture templates.

### Excellon commands and comment attributes

| Observed kind | Status | Reader code path and limits |
|---|---|---|
| `M48`, `%` | Read | `drill.rs: read`; enter and leave the header. |
| `METRIC`, `METRIC,LZ`, `;FILE_FORMAT=4:4` | Read | `read → coords`; decimal or fixed-point millimeter coordinates and zero omission. |
| `FMAT,2`, `G90` | Read | `read` accepts the format marker and absolute mode. |
| `TnC…`, `TnF…S…C…`, `Tn` | Read in part | `read` declares diameter and selects a tool. Feed and spindle values are ignored without a note; they do not alter hole geometry. |
| `X…Y…`, X-only, Y-only | Read | `read → coords`; a hit with modal coordinates. |
| `G85`, `G05` | Read | `read → coords / finish_path`; drilled slot and return to drilling. |
| `G00`, `G01`, `M15`, `M16` | Read | `read → finish_path`; move, linear routing, tool down, and tool up. The observed routes are straight slots. |
| `M30` | Read | `read` flushes a route and ends the file. |
| `;TYPE=PLATED` | Read | `read → DrillFile::plating`; Altium plating declaration. |
| Comment `TF.FileFunction`: Plated (PTH, Blind, Buried), NonPlated (NPTH), MixedPlating | Read | `parse_attribute → read → DrillFile::plating / span`; plating and layer spans. |
| Comment `TA.AperFunction`: Plated,PTH,ComponentDrill; NonPlated,NPTH,ComponentDrill; Plated,PTH,ViaDrill; Plated,Buried,ViaDrill | Read | `parse_attribute → read`; per-tool plating and via classification. |
| Comment `TF.CreationDate`, `TF.GenerationSoftware`, and ordinary semicolon comments | Read in part | `parse_attribute / read` accepts but ignores bookkeeping without a note. |

All geometric command, template, and macro primitive kinds observed in these
sets already have decoding paths. We therefore stop at this table: no new reader
implementation is needed. This does not remove the deliberate model exclusions
listed above or establish support for unobserved commands. Existing coverage is
in the [set tests][sets] and [conformance tests][conformance]; this documentation
change adds no synthetic geometry or changes to the recorded board dimensions.
