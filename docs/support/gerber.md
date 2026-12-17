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

## Attributes the board model has no place for

Of the X2 attributes in our CC0 sets, we read `TF.FileFunction`, `TF.FilePolarity`,
`TF.ProjectId`, `TF.GenerationSoftware` (to recognize one exporter), `TO.N`, `TO.P`,
the `TO.C` family on component layers, and the aperture functions `SMDPad`, `BGAPad`,
and `ComponentMain`. Component-layer outlines, pins, library names, and mounting
types are reported by the component notes. Every other file, aperture, or object
attribute (for example `TF.CreationDate`, `TF.SameCoordinates`, `TF.Part`, `TF.MD5`,
and the aperture functions `Conductor`, `NonConductor`, `ViaPad`, and
`ComponentPad`) is counted by name in one information note per file.
