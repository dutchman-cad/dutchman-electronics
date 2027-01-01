# Dutchman Electronics

Reads circuit boards into [SolidCraft](https://github.com/tangency-labs/solidcraft) designs, through [Dutchman](https://github.com/dutchman-cad/dutchman).

We record large-board conversion time and peak memory in [the performance measurements](docs/performance.md).

## Formats

| Format | Status |
|---|---|
| Altium (`.PcbDoc`) | Supported since 0.1.0 |
| Altium project (`.PrjPcb`) | Supported: reads the project's board and fills in the texts that refer to project parameters |
| tscircuit (`.circuit.json`, `.tsx`) | Supported: Circuit JSON directly, or a `.tsx` board through the tscircuit CLI ([tscircuit boards](#tscircuit-boards)) |
| KiCad (`.kicad_pcb`, KiCad 4 through 10) | Supported (reader in `crates/kicad-pcb`, scope: issue 75); more scope depends on the SolidCraft maintainers' answer on [tangency-labs/solidcraft#21320](https://github.com/tangency-labs/solidcraft/issues/21320) |
| KiCad schematic (`.kicad_sch`, KiCad 6 through 10) | The `schematic` command lists its parts and nets, with every sheet below it ([what we read](docs/support/kicad-schematic.md)). No board comes from it |
| Gerber X2 (`.gbrjob`, `.gbr`) | Supported from 0.2.0: reader in `crates/gerber` (issue 198). Reads a board's fab outputs from one folder or from a ZIP, tar, or gzip-compressed tar archive of them (issue 309): the Gerber X2 layers, the Gerber job file when there is one, and the Excellon (XNC) drill files; a square hole from the X2 drill file's square flash over the drill file's round tool. Gerber X3 component layers (`.FileFunction` `Component`, issue 316) place the parts: designator, footprint, value, side, place, and rotation from each `ComponentMain` flash, a part's height from `.CHgt` for its standard body, and its SMD pads (`.P` on its copper layer) so the package can recognize it; no 3D models. A plated through hole with flashed lands on both outer layers is one through-hole pad, and a via takes the ring its layers flash. A plain set, with no X2 attributes and no job file, is read too: each layer file's role comes from its name (KiCad's default names, Protel-style extensions such as `.gtl`, and the observed Altium X2 mask, legend, paste, profile, and drill names), with a note listing them. Drills of unknown plating take it from a KiCad `-PTH` / `-NPTH` file name, or else are read as unplated, with a warning; layer mappings override this. `convert` also keeps the solder paste (on pads where an opening is the pad's shape), the glue, every drawing, the outlines and pins of the component layers, and the parts' data fields (manufacturer, part number, mount type, and the like). Without net attributes, an IPC-D-356 test netlist beside the set gives the net names; without component layers, a placement file (`.pos`, or a `.csv` that states its unit) gives the parts. Sources and terms: [docs/gerber-sources.md](docs/gerber-sources.md). Altium copper without layer attributes uses its physical-order comment, including negative planes, with a note. A set where no copper file can be told is refused, with the file endings to rename to. Where the copper states no nets, copper that touches is one net (`Net-1` and on), and a flash under a solder mask opening is a pad. |
| IPC-2581 | In progress: measured revision B and C exports, in millimeters or inches: outline and cutouts; physical layer stack; copper tracks, pads, and saved fills; round drills and via spans ([support](docs/support/ipc2581.md)) |
| ODB++ (folder or ZIP of an uncompressed export) | We detect a job by `matrix/matrix` and `misc/info`, list its layers and read its outline, stack, copper, drills, parts, silkscreen, mask, and paste; `--layer` applies, and a conversion keeps its documentation drawings and package outlines ([support](docs/support/odbpp.md), [plan](docs/odbpp/plan.md)) |
| LibrePCB (project folder, `.lpp`, or `.lppz`, file versions 0.1, 1, and 2) | In progress: reads one board of a project: outline and cutouts, copper layers, parts, pads, traces, vias, unplated holes, silkscreen, mask, paste, texts, keepouts, and the outlines and settings of planes; the file holds no poured copper ([support](docs/support/librepcb.md), [plan](docs/librepcb/plan.md)) |
| Fusion Electronics / Eagle XML (`.brd`) | Eagle XML steps 1–9: board outline (also where a part draws a piece of the edge), cutouts, copper stack, signal tracks; placed parts and package copper; silkscreen; layer listing and explicit layer mapping; rule-derived and explicit solder mask openings; approximate stroke text and counted cloud-only 3D links (no model assets); plated drills, spanned vias, and unplated holes from Eagle 6–9 XML boards ([what we read](docs/support/eagle.md), [plan](docs/eagle/plan.md)) |
| GenCAD 1.4 (`.cad`) | Outline, cutouts, pads, holes, tracks, vias, parts with their values, and nets, from files that KiCad 10 exported. Files that other programs wrote may differ. The format, as KiCad exports it, has no copper pours, silkscreen, solder mask, or thickness ([support](docs/support/gencad.md), [what we measured](docs/gencad/format-notes.md)) |
| EasyEDA Standard (`.json`) | EasyEDA step 1: board outline and cutouts (lines and arcs on layer 10) ([sources](docs/easyeda/sources.md), [plan](docs/easyeda/plan.md)) |
| Fritzing (`.fzz`, `.fz`) | Board view: outline, traces, vias, holes, saved copper fills, areas that keep fills out, silkscreen text, silkscreen pictures, parts, and nets; pads only for parts whose drawing is in the file ([support](docs/support/fritzing.md), [sources](docs/fritzing/sources.md), [plan](docs/fritzing/plan.md)) |

KiCad headers `20211014` through `20260206` (KiCad 6–10) are supported, and the KiCad 4 and 5
headers `4`, `20160815`, `20170123`, `20170920`, `20171114`, and `20171130`. Other
versions convert nothing and return a note that names the version;
missing or repeated version headers return an error; see the [reader's compatibility
notes](crates/kicad-pcb/README.md).

It comes with Dutchman from 0.4.0 on, and is kept in its own repository. It is not part of cadmpeg: cadmpeg reads mechanical CAD, this reads electronics.

For what we read and the measured differences, see the [format support guide](docs/support/README.md).

## Install

Dutchman 0.4.0 and later include this module, so installing Dutchman is enough. To run a newer module on its own, use the Windows, macOS, or Linux installer from the releases page; [INSTALL.md](INSTALL.md) has the steps, and the plain archives for experts.

## The goal

Open an Altium board in SolidCraft and see what SolidCraft already shows for a KiCad board:

| Part of the board | How it arrives |
|---|---|
| The board | An exact solid, with its cutouts and drilled holes (a pad's slot or square hole with its own outline), in the color of its FR4 edge |
| Plated holes | The copper lining every via and every plated pad hole, as thin tubes (`Plating`) |
| Laminate | An opaque dark FR4 sheet on each face (overlay `laminate`, 0.005 mm thick), the color the mask shows over bare laminate; the board edge keeps its own FR4 color |
| Copper traces, pads, vias, pours | All copper of a face as one thin solid (overlay, 0.035 mm thick) in copper color, seen through the mask; the surface finish (gold, silver) covers it only where the mask is open |
| Solder mask | A conformal coat 0.010 mm thick in the board's mask color over the whole face and all its copper, see-through (it lies on the laminate's top where there is bare laminate, z = face + 0.005, and over copper (and a 0.010 skirt round it) from the laminate's top up to 0.010 above the copper's top (the coat drapes the copper's edge, so no bare copper wall shows), as two overlays of one color and opacity, `Solder mask top` and `Solder mask top over copper`, which never overlap; copper shows as relief even under an opaque mask; with no laminate overlay the coat over bare laminate lies on the face; opacity from the board file where it gives one, but at least 0.75, which is also the default), open at the pads (each opening is the pad grown by the mask expansion: the pad's own value for that side where the file gives one (KiCad's `solder_mask_margin` on the pad, else on its footprint, on both sides; for Altium one measured from the hole's edge is turned into one from the pad's edge, by the shorter side for a pad that is not round, with an Info note when the opening ends up smaller than the pad), else the board file's own value, for Altium its board-wide solder mask expansion rule, otherwise 0.1 mm, so a thin ring of bare laminate shows round it; a negative value shrinks the opening, never below the drill of a drilled pad (the reach of a slot or square hole along each side of the pad) and never below zero size, where a pad shrunk away has no opening; a negative value on a polygon pad (trapezoid, chamfered, or custom shape) is not applied and an Info note counts it; a pad side the file says is tented gets none, its copper stays under the mask with no finish; a via side the file says is not tented gets one too, its ring grown by the via's own mask expansion or the board's, with the drill open on that side; tented vias get none) and the drills |
| Silkscreen | Text and lines as outlines, in white (TrueType text with its real letter outlines, followed to a four-hundredth of its height; Altium stroke text in the Hershey font nearest the one it names: Sans Serif in Roman Simplex, Serif in Times Roman, and Default in Roman Simplex letters on Default's own grid, as Altium's Gerber export of our `all-features` board draws it: each character's ink starts at its cell and is at most two thirds of the height wide, and the next one follows one height on, five sixths after a narrow character; the spacing of Sans Serif and Serif is fitted to the line widths of our own `stroke-fonts` test board, per kind of character (capitals, lower case, and digits with punctuation, which Altium sets tighter than Hershey does), with each line's ink starting at the text's position, so a line's width and placement match Altium's to within about 1% at the heights we measured; Default's letter shapes are Hershey's, not Altium's; an Altium inverted text with a margin is drawn as its box with the letters cut out, the box reaching the margin past the letters), clipped away from the mask openings (pads and their ring of laminate) and open drills, as a fab does; it lies on the mask coat under it, 0.015 mm thick from face + 0.015 over bare laminate and from face + 0.045 over copper (two overlays: `Silkscreen top` and `Silkscreen top over copper`) |
| Components | Each one placed on the board with its 3D model (STEP, or a negotiated embedded format) |

We record Altium STEP export observations in
[the STEP body comparison](docs/altium-step-comparison.md). Altium's STEP has no
board layers; [its Gerber X2 export](docs/altium-gerber-layers.md) is our layer
reference.

It reads `.PcbDoc` files on Windows, macOS, and Linux. Altium itself is only needed to make test boards. Pull requests are tested on Linux; every change on `main` is also tested on Windows and macOS.

## How it plugs into Dutchman

Dutchman finds add-ons by name. Any program called `dutchman-<something>` that sits next to `dutchman` or on your PATH is found by Dutchman's launcher (`crates/dutchman-launcher` in the Dutchman repository). This module builds one such program, `dutchman-electronics`. If it is not installed, Dutchman says so and links here; nothing else changes.

```
board.PcbDoc --reader--> neutral board model --package writer--> parts package --Dutchman--> board.sc
```

The parts package (`dutchman.parts/1`) is what Dutchman reads back from `dutchman-electronics read <file> --out <dir> --json`: one file per distinct 3D model (STEP by default, including the board itself), a list of parts named by designator with their placement, copper, silkscreen, and solder mask as thin overlays, and the copper lining plated holes. The contract is in dutchman-cad/dutchman#1005; a summary is in issue #1.

The "neutral board model" is plain Rust types in `crates/board-model`: outline, layers, copper, text, component placements, and model references. It does not know Altium and it does not know SolidCraft. That is the one boundary to keep clean.

| Crate | What it is |
|---|---|
| `crates/board-model` | The neutral board model and the `InputFormat` trait |
| `crates/board-step` | Writes the board substrate (outline, cutouts, drilled holes, thickness) as an exact STEP solid, and the tubes of plated holes |
| `crates/board-text` | Turns text in an embedded TrueType font into the filled outlines of its letters, for the overlays and for text on copper in the neutral document |
| `crates/altium-pcbdoc` | Reads `.PcbDoc` into the board model. No Dutchman dependencies |
| `crates/kicad-pcb` | Reads KiCad `.kicad_pcb` into the board model. No Dutchman dependencies |
| `crates/kicad-sch` | Reads KiCad `.kicad_sch` schematics into parts and nets, with a small model of its own |
| `crates/kicad-sexpr` | The bounded parser of the text that KiCad files are written in, shared by both KiCad readers |
| `crates/gerber` | Reads a Gerber X2 set (layers, job file, Excellon drills, X3 component layers for the parts, and the test netlist and placement file beside them) into the board model. No Dutchman dependencies and no file access: the command gathers the folder or archive |
| `crates/dutchman-electronics` | The `dutchman-electronics` command; gathers the formats |
| `board-format/` | The neutral PCB design format (specification: [docs/neutral-format](docs/neutral-format/README.md)): model, validator, canonical JSON with a generated schema, and the `dutchman-board` command. It depends on none of the crates above |

Each further format is one new crate that fills the same model.

Reader notes describe design information that the neutral model cannot retain:
unsupported geometry, electrical grouping and rules, locked flags, and ignored
Circuit JSON elements. File identifiers and other bookkeeping do not create notes.
See the [reader loss audit](docs/reader-loss-audit.md).


When drilled holes surround an island of laminate, we keep that island as a
separate exact substrate solid. For a merged opening containing a slot or square,
we line the union's outer wall and each material island's wall once.
We move straight walls inward by 0.025 mm, keep convex straight corners mitered,
reduce each circular wall's radius by 0.025 mm, and join concave corners with
clockwise arcs of radius 0.025 mm. The tube runs over the opening's layer span.
We report a lining that cannot fit as dropped. At a point-only contact we keep separate boundary loops and line each opening
separately. We inset the later hole wall by 0.0001 mm (or one quarter of its width
for a smaller hole) to leave a finite web of substrate, and report the adjustment
as a Warning. This avoids intersecting loops on the substrate cap faces. When plated and unplated drills share an opening
at the same depth, we line its entire boundary once and issue a Warning; counts
still distinguish the original plated drills. Overlaps with different layer
spans remain reported as dropped. This policy is shared by every reader.

Round through drills crossing the board edge become exact circular notches.
We clip their pad copper to the board outline and line the notch wall with
0.025 mm of copper. The partial lining currently requires both bore circles
to cross the same straight edge. We report corner linings, tangent contacts,
shaped or partial-depth edge drills, and interacting openings when we cannot
represent them exactly. The CC0 `k10-castellated` board records the half-hole areas.

### Filled graphics, pad sides, and mask openings

We retain an open, connected graphic stroke as `Graphic::Path`, so outline
preparation can join its pieces before fitting circular edges.

We carry filled graphics as `Graphic::Area { layer, contour, holes, owner }`, in board
coordinates. We draw them on copper and silkscreen wherever we draw lines and text.
We also draw graphic lines and arcs on copper layers as copper under the mask.
Silkscreen areas keep their holes and are clipped by mask openings and open drills, then split
between the coat over copper and the coat over laminate, at the same heights as silk lines.
Other layer kinds remain reported as dropped until we draw those layers.

We keep a pad's existing shape and dimensions as its top shape. `CopperItem::Pad.bottom`
is an optional `(PadShape, size_x, size_y)` override using the same center and rotation.
`CopperItem::PolygonPad.bottom` is an optional list of closed contours in board coordinates,
just like its existing `shapes`. `None` means the same shape on both faces. The bottom
copper, surface finish, and mask opening use the bottom geometry; inner layers use the
existing top geometry unless the pad supplies an entry in its `inner` list. Each
entry pairs a layer index with closed contours in board coordinates. It changes
only the copper shape; the original pad retains its drill and plating. These overrides apply only to pads on both copper faces
(through pads on multi-layer or inner copper). For a single-face pad, we use its existing
geometry on its own face and ignore `bottom`, with one Info note counting those pads.
Side-specific tenting and expansion still apply.

`Board.mask_openings` holds `MaskOpening { side, contour, holes }` for hand-drawn openings,
independent of pads. We subtract their union from both conformal mask coats and from
silkscreen on that side. Copper inside these openings receives the surface finish. Holes
inside an opening leave islands of mask and ink; contours may wind either way.

`Color.opacity: Option<f64>` distinguishes an unknown opacity (`None`) from an explicit
value, including zero. Unknown mask opacity uses 0.75; known mask opacity retains the
0.75 floor. Unknown body opacity uses 1.0. We read silkscreen opacity but leave it unused;
package silkscreen is always opaque and carries no opacity field. Without laminate negotiation, mask opacity remains 1.0.
These are neutral model and drawing capabilities. The Altium reader fills them: regions and
fills on an overlay layer as silkscreen areas, a top-middle-bottom pad's bottom size and shape,
tracks, arcs (with round ends), fills, and solid regions on Top or Bottom Solder as mask openings, and a missing `…COLOROPACITY` as an
unknown opacity; the KiCad reader still fills the new fields with defaults.
The package schema remains `dutchman.parts/1`: areas and optional opacity use the existing
manifest fields, with no new overlay kinds.

The Dutchman side of add-ons is specified in dutchman-cad/dutchman#1005.

A board whose copper, mask, and print are too detailed for solid layers gets flat ones, on the side
with the largest layer when the other side fits. Drawn paths on copper and silkscreen have their own
allowance of 200,000 points, including the inner rims of rings; a path left out past it is counted in a
note that names its side.

KiCad overlays follow KiCad's STEP layer planes: mask and silk are flat sheets,
and pad copper stands 0.005 mm above tracks. KiCad's exported silk is cut at
pad and via drills, including tented vias; Altium keeps silk over tented vias. The `--mask` shape choice applies
to the default drawing policy; KiCad keeps its STEP sheets with either option.

For tscircuit OBJ, GLB/glTF and WRL parts, we approximate PNG/JPEG textures with
one averaged color per UV triangle and at most 64 shared texture colors per
model. External images follow the model download/cache/offline rules; bounded
image decoding failures keep the base color and receive a note. See
[tscircuit texture colors](docs/tscircuit.md#texture-colors) and [privacy](docs/privacy.md).

Embedded non-STEP models are passed through only when the loader requests
`--accept-model FORMAT` (repeatable). `info --json` advertises supported values
in `read_options.accept_model.values`: `sldprt`, `iges`, and `parasolid_text`.
Their model entries include `format`, with package suffixes `.sldprt`, `.iges`,
and `.x_t`, respectively. The unpacked bytes and placement are preserved; Dutchman
must convert the model. STEP entries keep their existing shape, with no `format`
field (absence means STEP). Without acceptance, non-STEP files keep the existing
Dropped note. Content signatures are required; a filename alone is insufficient.
See [recognition limits and test-board request](docs/model-formats.md).

## Convert a board to another program's file

New to this? The [guides](docs/guides/README.md) go step by step from your file to the opened board.

`convert` reads any board that `read` takes and writes it as a KiCad 10 board, a tscircuit
Circuit JSON file, or our own [neutral design document](docs/neutral-format/README.md). To open
an Altium board in KiCad:

```sh
dutchman-electronics convert board.PcbDoc --to kicad --out board.kicad_pcb --notes
```

`--to` takes `kicad`, `tscircuit`, or `neutral`. The board you convert is never changed.

Sometimes the board you give us already has a short: copper of two nets that touches, or copper
without a net that joins two nets. We keep it as it is, and after converting we name it under
`In the source file itself:`, with both nets, the layer, and a place, so that you can check it in
the program you designed the board in. We also name two pads of one part that have the same number
and different nets, which KiCad reports as a short. A net tie that you made on purpose is named
too. These are warnings: `--strict` does not refuse them, because nothing is lost. What is compared
and what is not is in [copper connectivity](docs/connectivity.md#shorts-that-the-source-has).

A KiCad board keeps its net classes, its smallest allowed track width, hole, and clearance, and its
text variables in a second file, the project file. When your board has any of these, we write
that file too, beside the board and with the same name. The command above then prints:

```text
wrote board.kicad_pcb
wrote board.kicad_pro
wrote board.kicad_pcb.notes.json
```

KiCad checks a board without such a file against limits of its own, and would report every smaller
track, via, and hole. If your board has some, the project file holds the smallest size we found, and
a note says so.

Keep the first two files together: when you open the board, KiCad finds its project by the name.
This also counts for the board you convert. With `board.kicad_pro` beside `board.kicad_pcb` (or
given with `--project`), the new board keeps its net classes, minimums, and check severities. Without that file we say
so in the notes, and KiCad checks the new board with other numbers than the designer's. A file
you name with `--project` that we cannot read stops the command instead. Custom rules
(`board.kicad_dru`) are not converted: the notes say when there are some, and you can copy that
file next to the new board, under the new board's name.
An Altium board's width and clearance rules for one net or net class go into the new board's
`board.kicad_dru`, so keep that file beside the board too.
The parameters of an Altium project become KiCad text variables. A board with nothing for the
project file gets the board file only. If something goes wrong, we write neither file. We write
no schematic.

The 3D models that the board holds come along as STEP files in a folder `3dmodels` beside the
board, so KiCad's 3D view shows the parts. A part that your board draws only as a flat outline
with a height, or as a ball, gets such a file too, made by us. 3D bodies that belong to no part, such as a case,
are there too, on an added stand-in part that is in no parts list; one that your board shows fully
see-through is hidden. Keep that folder with the board.
We replace a different file of the same name only with `--force`. Even then we never replace a file
that the conversion reads, a 3D model file that a KiCad or Circuit JSON board names, in whatever
way it writes the path, or a project or rules file beside `--out` when the board itself is not
there, and a conversion that fails leaves the old files as they were. A board-data or model file
that already holds exactly what we would write stays as it is, without `--force`.

A tscircuit Circuit JSON file gets the same folder, and links each file by a path from its own
folder, so keep them together. A tool has to be told that folder, or run in it, to load them.

In the KiCad board, the silkscreen, courtyard, and assembly drawing of a part are in its footprint,
so they move with it. Its designator is the footprint's own reference, where your board shows it.
Drawings and texts on the mechanical and drill layers of an Altium board come along too, and so do
those on its paste layers, which are openings of the solder paste stencil. So do those on the
fabrication, courtyard, comment, drawing, eco, margin, and user layers of a KiCad board, which
keep their layer and its name in a KiCad board, and so do those on the courtyard, assembly, and
documentation layers of an IPC-2581 board, with the outline of each part's package. The adhesive
layers do not come along yet.

**This is an early version, and part of a board can stay behind.** For example, a design rule
for only some of the nets does not come along yet. After each conversion we print how many
things did not carry over, by kind and with the first few names. Read that list before you use
the new file. A very long list of messages is cut short and says how many more there are;
`--notes` writes them all. Losses that read the same are one note with a count in that file.

| Option | What it does |
|---|---|
| `--notes` | Also writes every note to `FILE.notes.json`, here `board.kicad_pcb.notes.json` |
| `--strict` | Writes nothing if anything would be lost |
| `--layer NAME=ROLE`, `--layer-map FILE` | Gives a layer another role, as for `read`; the rest of the board stays as it is ([layer mapping](docs/layer-mapping.md#what-convert-keeps)) |
| `--force` | Replaces the output, its KiCad project file, its 3D model files, and its notes file (with `--notes`) if they already exist; without it we stop and name them |
| `--board NAME`, `--project FILE`, `--entry NAME` | Choose the board, the project, or the file inside a ZIP, as for `read` |

A file appears only once it is complete. The exit code is 0 when the board was converted, 1 when
it could not be, and 2 for a mistake in the command. `dutchman-electronics convert --help` prints
all of this. What each target carries is in [the reader adapter](docs/neutral-format/adapters.md).

## List the parts and nets of a schematic

```sh
dutchman-electronics schematic amplifier.kicad_sch
dutchman-electronics schematic amplifier.kicad_sch --json
```

We read the KiCad schematic with the sheets below it and list each part with its value and
footprint, each net with its pins (`/OUT: R3.1 U1.6 U1.7`), and a note for whatever was left out.
Nets have the names KiCad's own netlist gives them. With `--json` the reply also holds every
field. See [what we read](docs/support/kicad-schematic.md).

## Map artwork layers

We read drill files of unknown plating as unplated holes, with a Warning naming
the files. Use `--layer "NAME=plated-holes"` if they are plated, or
`--layer "NAME=none"` (also `mechanical`) to leave a drill file out.
The layer list shows these as `unplated-holes`, kind `drill`, source `default`.


We use the reader's layer guesses unless a read supplies overrides. To see which
layers a board has, what each is drawn as today, and what lies on it:

```sh
dutchman-electronics layers board.PcbDoc
dutchman-electronics layers board.kicad_pcb --json
```

Each line gives the layer's name exactly as `--layer` takes it, what `read` draws
it as with no mapping (`copper-N`, `copper-all` for Altium's Multi-Layer,
`silkscreen-top`, `mask-bottom`, `outline`, ... or `left-out`), its side, the
counts of lines, arcs, areas, texts, pads, bodies, and vias on it, and for Altium mechanical
layers their kind and pair (`courtyard, pair Bottom Courtyard`), for KiCad the
layer's type and user name, and for a layer with a purpose the source that maps
it by purpose (`purpose:CourtyardTop`, see below). Altium boards list their stack layers, Multi-Layer,
the mechanical layers that are switched on or typed, and any other layer that
holds something; KiCad boards list their whole layer table. A project
(`.PrjPcb`) lists its board, chosen with `--board NAME` as for `read`. Gerber
sets list each artwork file with counts of linear draws, circular draws, regions, and flashes (texts are zero), and its role source (`attribute`, `job file`, or `file name`), and each drill file that does not say whether its holes are plated, with kind `drill` and where its plating came from (`file name` or `default`); `--layer FILE=ROLE` overrides an artwork file, and `plated-holes` or `unplated-holes` maps a drill file. We list tscircuit layers used by board elements, including copper in stack order, silkscreen, mask openings, and outline. We map these names with `--layer` or `--layer-map`, after choosing a board with `--board`. For an ODB++ job, `layers` takes `--layer` and `--layer-map` too, and shows the roles after the mapping. Altium 3D bodies (extruded and STEP-model) count on the layer they are stored on. KiCad models belong to a footprint's side and have no layer, and Gerber sets hold no bodies, so their body counts are zero.

For Altium and KiCad layer counts, we count each via on every copper layer
of its resolved span, including inner planes and blind, buried, and micro vias.
For Altium, we also count it on Multi-Layer when that is its stored layer.
Gerber via counts are zero: copper flashes count as pads, and drill holes
are listed separately.


The board model holds the same layers. For Altium and KiCad, `read` puts every
layer `layers` lists into `Board.layers`, each with its `kind` and `side` and also
its `purpose`, its `pair` (the index of the other layer of its pair) and its
`counts` (the same counts `layers` prints). The purpose comes from Altium's
mechanical layer type (`Body3D`, `Courtyard`, `Assembly`, `ComponentOutline`,
`Designator`, `Value`, `ComponentCenter`, `Coating`, `Dimensions`, `GluePoints`,
`GoldPlating`, or `Other` with the type in words, such as `die`). For KiCad it
comes from the layer's standard name: `F.CrtYd` and `B.CrtYd` courtyard, `F.Fab`
and `B.Fab` assembly, `F.Adhes` and `B.Adhes` glue points, and `Dwgs.User`,
`Cmts.User`, `Eco1.User`, `Eco2.User` and `Margin` as `Other` ("drawings",
"comments", "eco 1", "eco 2", "margin"). Copper, silkscreen, mask, paste, and
outline layers and KiCad's `User.N` layers have no purpose. Pairs are Altium's
mechanical layer pairs and KiCad's front and back courtyard, fabrication, and
adhesive layers. A layer that is not drawn has kind `Other` and comes after the
drawn layers, so the layer index of every board item is the same as before. What
lies on such a layer stays out of the board, with a Dropped note per layer and
object type, until a mapping draws it. Gerber sets and tscircuit boards give their
layers no purpose, no pair, and no counts.

For default layer roles and three tested mapping examples, see [Layer mapping](docs/layer-mapping.md).

To draw artwork stored on Altium mechanical layers or KiCad user layers as silkscreen:

```sh
dutchman-electronics read board.PcbDoc --out parts --json --layer "Mechanical 10=silkscreen-top" --layer "Mechanical 11=silkscreen-bottom"
dutchman-electronics read board.kicad_pcb --out parts --json --layer "User.1=silkscreen-top"
dutchman-electronics read board.PcbDoc --out parts --layer-map board.layers
```

A UTF-8 `board.layers` file can sit next to the board:

```text
# Source names are case-sensitive, as named in the board.
Mechanical 10 = silkscreen-top
Mechanical 11 = silkscreen-bottom
Top Overlay = none
```

Teams number their mechanical layers differently, but a layer's purpose is the
same on every board. A source of the form `purpose:PURPOSE` maps every layer of
that purpose, and `purpose:PURPOSETop` or `purpose:PURPOSEBottom` only those on
that side:

```sh
dutchman-electronics read board.PcbDoc --out parts --json --layer "purpose:AssemblyTop=silkscreen-top" --layer "purpose:AssemblyBottom=silkscreen-bottom"
dutchman-electronics read board.kicad_pcb --out parts --json --layer "purpose:Courtyard=none"
```

The purposes are `Body3D`, `Courtyard`, `Assembly`, `ComponentOutline`,
`Designator`, `Value`, `ComponentCenter`, `Coating`, `Dimensions`, `GluePoints`,
and `GoldPlating`, as `Board.layers` and `layers --json` spell them; `layers`
prints each layer's full source in its last column. Case does not matter
(`purpose:courtyardtop`). A layer of purpose `Other` (Altium's die or wire
bonding types, KiCad's `Dwgs.User`) is mapped by its name. An entry that names a
layer by its name wins over every purpose entry, whatever their order; among
purpose entries, as among name entries, the last one wins. An unknown purpose is
an error that lists the valid ones; a purpose no layer of the board has only adds
a note, so one mapping file can serve boards whose layers differ. Each layer a
purpose entry maps gets its own note, ending in `(mapping, purpose:AssemblyTop)`.

We accept `silkscreen-top`, `silkscreen-bottom`, `mask-top`, `mask-bottom`,
`paste-top`, `paste-bottom`, `plated-holes`, `unplated-holes`, `mechanical` (left out), `none` or `left-out` (switched off), and
`copper-N` or `copper-NAME`. Copper numbers start at 1 at the top of the stack;
for example, `copper-1`, `copper-Top Layer`, or `copper-F.Cu`.
For drill files, `--layer "FILE=plated-holes"` or `--layer "FILE=unplated-holes"` sets plating for every hole. Holes go through the board unless the file specifies a span.

KiCad accepts canonical layer names and unique custom names from its layer table.
Several sources can feed one role. Options apply in order, including entries in
`--layer-map` files; the last entry for a source wins. `layers` and `convert` take the same options. Unknown sources or copper
targets are errors. Files are limited to 64 KiB and 1024 entries; blank lines and
lines starting with `#` are ignored. Mapping files are read only when requested.

We keep strokes, areas, and texts as their own geometry and use the destination
role's color and height. Mask artwork defines mask openings. Paste artwork gets
a gray `paste` overlay, 0.015 mm thick above copper and mask. Non-copper artwork
mapped to copper has no net, plating, or automatic mask opening. Every override
appears in the manifest notes, including a note about those copper restrictions.
Copper pads follow their layer's destination too, including the corresponding face
of a through pad. Moving pad copper to another copper face moves its mask opening
with it; moving it to a drawing role removes its automatic opening. Physical drills
and their original plating remain even when pad artwork is switched off. A drawn
pad on a non-copper layer gains no automatic opening when mapped to copper.
Inner copper still requires `--copper all`. Mapping supports Altium, KiCad, Gerber sets,
tscircuit, Eagle XML, IPC-2581, and ODB++.

The host supplies these same per-read command-line options. `info --json`
advertises `read_options.layer` (repeatable, `layer=role`) and
`read_options.layer_map` (a text file), alongside `accept_model`, and
`commands.layers` (its usage, reply schema, and the formats it lists). The interface
and manifest schema versions remain 1; reads without mappings keep their existing
output. Hosts requesting paste mappings must support the `paste` overlay kind.

Every read checks copper for [opens and shorts](docs/connectivity.md). The manifest
includes per-net island counts and shorted net groups; findings appear in notes.

## Module interface

Dutchman runs this program as `dutchman electronics ...` and reads one JSON object from stdout per call.
The geometry, stacking, and text details in the table describe the default
Altium drawing policy. KiCad uses the STEP sheets, raised pad caps, and measured
font rules described in [its reader overview](crates/kicad-pcb/README.md). The manifest schema is shared:

| Command | Reply |
|---|---|
| `dutchman-electronics info --json` | `dutchman.module-info/1`: `name`, `display_name`, `version`, `repository`, `interface` (1), `extensions`, `formats` (`id`, `name`, `extension`, `extensions`), `commands` (`layers`: `usage`, `schema`, and `formats`, the format ids it lists, `gerber_x2` for Gerber sets among them) and `read_options` |
| `dutchman-electronics read <file> --board NAME --out <dir> --json` | We select an Altium project board by name, or a tscircuit panel board by one-based index (default 1). Unknown choices return an error listing the available boards. |
| `dutchman-electronics layers <file> [--board NAME] [--layer NAME=ROLE]... [--layer-map FILE] --json` | `dutchman.module-layers/1`: `format` (the format id) and `layers`, one object per layer the file defines, in stack order where the file has one: `name` (exactly as `--layer` takes it), `drawn_as` (what `read` draws it as, with the mapping if one is given: `copper-N` numbered from the top as `copper-N` mappings count, `copper` for copper with no place in the stack, `copper-all`, `silkscreen-top`, `silkscreen-bottom`, `silkscreen`, `mask-top`, `mask-bottom`, `outline`, or `left-out`), `side` (`top`, `bottom`, or `null`), `kind` (an Altium mechanical layer's kind such as `courtyard` or `3D body`, `plane` for an Altium internal plane, a KiCad layer's type such as `signal` or `user`; else `null`), `pair` (the other layer of an Altium mechanical pair, or `null`), `user_name` (KiCad's user name for the layer, or `null`), `purpose` (the key a `purpose:` mapping takes, such as `Courtyard` or `Body3D`, or `null`) and `counts` (`lines`, `arcs`, `areas`, `texts`, `pads`, `bodies`, `vias`: what lies on it, counted without reading geometry; a pad on several layers counts on each; Altium bodies count on their stored layer, including extruded and STEP-model bodies; a via counts on every copper layer of its span and, for Altium, on Multi-Layer when stored there). Altium, KiCad, Gerber sets, tscircuit boards, and Altium projects. Tscircuit layers accept mappings; their body counts are zero because tscircuit models have no layer. Without `--json`, one aligned line per layer under a header |
| `dutchman-electronics detect <file> --json` | `dutchman.module-detect/1`: `detection` (`yes`, `maybe_by_name`, or `no`) and `format` (the format id, or `null`). An archive (ZIP, tar, or gzip-compressed tar) is read whole: `yes` and `gerber_x2` when it holds a Gerber set, else `no`; a `message` then says what it holds, or that `read` needs `--entry` because it holds more than one set |
| `dutchman-electronics read <file> --out <dir> --json [--models <dir>]... [--copper outer\|all] [--bodies file\|standard\|none] [--mask conformal\|flat] [--accept-overlay laminate]... [--accept-model FORMAT]... [--layer NAME=ROLE]... [--layer-map FILE] [--variant NAME] [--entry NAME] [--mask-color COLOR] [--silk-color COLOR] [--finish gold\|tin\|copper] [--model-map FILE.csv] [--module-map FILE.csv] [--heatsink-map FILE.csv] [--fail-on-boxes]` | `--entry NAME` is for a ZIP of Gerber fab outputs: the job file or layer file inside it to enter the set by (its path inside the archive, or a file name found once), needed only when the ZIP holds several job files or several boards' layer files. With `--bodies standard` by default (`--bodies file` keeps the board's own extruded bodies; `--bodies none` gives the parts no bodies at all, see [Standard bodies](#standard-bodies)), writes a placed-parts package into `<dir>` (the STEP files, then `manifest.json`) and prints the same manifest, `dutchman.parts/1`. `--mask conformal\|flat` chooses the solder mask geometry (default `conformal`, following copper relief). With `--mask flat`, each side has one mask overlay from the board face, 0.045 mm thick, covering laminate and copper, and one silkscreen overlay at z = T + 0.045 (mirrored on the bottom), 0.015 mm thick. Flat mode has no "... over copper" overlays; openings, drills, colors, opacity, and flat-sheet fallback lifts follow the same rules. `--accept-overlay <kind>` (repeatable; `laminate` is the only kind today, any other value is an error naming the accepted kinds) says the loader draws that overlay kind. Without `--accept-overlay laminate` there is no `laminate` overlay and every mask's `opacity` is 1.0, so an older loader gets copper hidden under an opaque mask, as in any CAD tool's viewport, and never an overlay kind it does not know; what follows about the laminate and a see-through mask (the larger of the file's opacity and 0.75) is the output with it. Manifest: `models` (`id`, `file`, optional `format`), `parts` (`name`, `model`, 3x4 `transform`, `color`, `metallic`, and `roughness` (the `Board` and `Plating` parts, and a component with a colored extruded body, which adds `opacity`), `group` (the folder a loader shows the part in: `Components top` or `Components bottom` by the component's side, or `Free bodies` for a 3D body that belongs to no component; none on `Board` and `Plating`, which stay at the top level; one level, no nesting; a loader that does not know the field ignores it), `notes`), `overlays` (copper, silkscreen, and solder mask as flat areas: `name`, `part`, `group` (always `Layers`), `kind` (`laminate`, `copper`, `silkscreen`, or `mask`; a loader that does not know `laminate` skips that overlay), `finish`, `side` (`top`, `bottom`, or `inner` for an inner copper layer, which `--copper all` adds), `z`, `thickness` (optional: each area is extruded from `z` away from the board, up for the top side and down for the bottom, into one solid per overlay; absent means a flat sheet), `color`, `metallic`, and `roughness` (each 0 to 1; everything is non-metallic so it reads right in a viewport with nothing to reflect), `opacity` (the mask only), `areas` of `outer` and `holes` rings, agreed on dutchman-cad/dutchman#1005), `notes` (`Info`, `Degraded`, `Dropped`). Today the package holds the board itself (`Board`, `board.step`: outline, cutouts, and drilled holes, exact; a pad's slot (two half circles and two lines) or square hole is cut with its own outline, and overlapping round, slot, or square holes of the same plating and layer span as one opening when their union has one simple outline; shared straight edges disappear. Point-only contacts and unions with islands remain unsupported and receive a Dropped note), each component as a part named by its designator, with its 3D model (a component with several 3D bodies gets one part for each, all in the component's group and each with its own color and opacity: the first is named by the designator, the others `<designator> body 2`, `<designator> body 3`, and so on, made unique; a body is an embedded or linked STEP model, an extruded prism, or an exact sphere, a closed solid of two hemispherical faces on one `SPHERICAL_SURFACE`, one file for each radius, placed by its center; a 3D body that belongs to no component, which the board model keeps in `Board.free_models` in board coordinates (x and y as seen from the top, z up from the top face of the board), is a part named `Free body 1`, `Free body 2`, ..., in the group `Free bodies`; one component gets at most 256 bodies and the package at most 10000 free bodies and 100000 bodies in all, and what is left out is named in a `Dropped` note): an embedded STEP model as the board holds it, a linked STEP model (one the board names but does not hold): for Altium, a file of that name with the board's checksum, searched in the board's folder, its `Models` folder or a `--models` folder, in that order; for KiCad, which keeps no checksum, a file matched by the rules in [Finding linked 3D models](#finding-linked-3d-models), with mesh links replaced by same-name STEP files and bare-name matches without folder agreement refused when more than 10 times the size of their part's pads in either direction (an Info note names each one used, saying when it was matched by name only, a Warning each one missing, with another checksum, only a mesh, or too large), or an extruded body written as an exact solid (an Altium cylinder body too, as an extruded circle, upright or tilted and turned about the center of its base; an Altium sphere body as an exact sphere; every body of an Altium part, its lowest first as the main body, and an Altium body of no part as a free body; `model-1.step`, ..., each distinct model once), the copper lining plated holes (`Plating`, `plating.step`: one closed solid per separate hole or merged opening in one file, each a tube from the drill radius in to 0.025 mm less, from the board's bottom to its top (for a slot or square hole a tube of its own outline moved in by 0.025 mm, arcs exact); every via and every pad whose drill is plated; none when no hole is plated; the thickness is assumed, which an Info note says), copper, silkscreen, and solder mask as overlays for each face (tracks, arcs, pours, vias, and pads united, drills cut out, within 0.02 mm (Altium boards within 0.005 mm of the true circle), then thinned: a point whose removal moves its outline by at most 0.005 mm is left out (only where the area stays valid and touches no other area of its overlay; an area with more than 1000 holes is not thinned), and areas under 0.001 mm2, slivers with no surface, are left out with an Info note (Altium silkscreen keeps such pieces where ink is split at the edge of the coat over copper, since they are part of a stroke); the laminate is the board outline, arcs included, less its cutouts and drills (opaque, no `opacity`); the copper is all copper of the face united (tracks, arcs, pours, vias, pads) less every pad drill; the finish (`Finish top`, `Finish bottom`; kind `copper`, `finish` `bare`) is the copper inside the mask openings, so a track running into a pad is finished as far as the opening reaches; the mask is the outline less its cutouts, the openings of the bare pads (each pad grown by the mask expansion on every side, corners kept square, and an Altium octagon pad opened as an octagon of the grown size, its corners cut by a quarter of the grown shorter side: the pad's own value for that side when the file gives one (for Altium one measured from the hole's edge is turned into one from the pad's edge, by the shorter side for a pad that is not round, with an Info note when the opening ends up smaller than the pad), else the board's own value when the file gives one (for Altium the board-wide `SolderMaskExpansion` rule; a rule for some objects only, which an Info note names, is not read), otherwise 0.1 mm; a via side the file says is not tented is opened the same way, its ring grown by the via's own mask expansion for that side where the file gives one, with its drill open on that side only, and a via side the file says is tented, or does not mention, gets none) and every drill, and not less the copper, which it covers; its `opacity` is the larger of the board file's mask opacity for that side (Altium's 3D-view setting, 0.6 on the blue-mask test board; the KiCad reader gives none) and 0.75, which is also the value when the file gives none: SolidCraft blends a see-through solid linearly with what lies behind it, so at 0.6 a copper pour shows 40 percent of its orange and a blue mask comes out lilac-gray, where at 0.75 the mask keeps its color and the copper still shows as lines and pours; copper shows through it and laminate shows darker; the silkscreen is cut from the mask openings and open drills; the stacking, with T the board thickness and the bottom side mirrored below z = 0: laminate at `z` = T, `thickness` 0.005; copper at `z` = T, `thickness` 0.035; finish at `z` = T + 0.035, `thickness` 0.004; mask at `z` = T, `thickness` 0.045 (0.010 above the copper, which stands inside it, seen through it); silkscreen at `z` = T + 0.045, `thickness` 0.015 (real ink, on top of the mask); when the solids of a board would pass 250000 faces (Dutchman's own limit) the largest overlays are written flat, without `thickness`, and every other overlay of their side with them (a flat sheet would hide inside a solid one), and a Degraded note names each; each flat sheet is lifted off the face so it does not share its plane: laminate 0.001 mm, copper 0.003, finish 0.005, mask 0.007, silkscreen 0.01; a via side that is tented, or that the file does not mention (an Info note counts those: "N via(s) drawn tented; the file doesn't say"), is drawn as a solid copper disc under the mask whose drill leaves the silkscreen whole on that side; a blind or buried via is drawn only on the faces and inner layers its span reaches, with no ring or opening on a face it does not reach; the board and plating keep the hole, and a through-hole pad's drill cuts every overlay; a slot or square hole by its own outline, the slot's half circles within 0.02 mm), a `color` on every overlay and on the `Board` and `Plating` parts as lowercase `#rrggbb`: the board file's own where it gives one (the solder mask and silkscreen color of each side; the bare pads of each side by the surface finish process, ENIG, ENEPIG, and immersion gold gold `#d6bd78` with `roughness` 0.45, HASL, lead-free HASL, immersion tin, and immersion silver silver `#c9ccd1` with 0.4; OSP and bare copper copper `#b87333` with 0.5, and an unknown process gold with an Info note naming it; the `Plating` takes the top finish), otherwise module defaults (mask `#1f5f3a`, laminate `#2a2f1c`, copper `#b87333`; bare pads and plating `#d6bd78`, silkscreen `#f2f2f2`, board edge `#c8b27a`); a component part carries a `color`, an `opacity` (0 to 1), `metallic` 0 and `roughness` 0.6 only when its extruded body is colored in the file, and none for an embedded STEP model, which brings its own, text: a TrueType text whose font file the board embeds is drawn with the real letter outlines as filled areas (letters scaled so the font's ascender less descender is the text height, glyphs on their advances, the left edge of the ink at the text's position and the baseline at its y, mirrored and turned about the position; holes stay holes; curves within 0.02 mm; bold and italic come from the matching embedded file; no note), any other text, and a TrueType text whose font is not embedded or cannot be read, as pen strokes in the Hershey Roman Simplex font (a Degraded note names the font), all under one point budget that a note reports when it runs out, and notes for what is not in it (linked models not found; inner copper layers, which lie inside the board and are left out unless `--copper all` is given: then each inner copper layer is an overlay of its own named `Copper` and the layer's name, side `inner`, with its tracks, arcs, pours, and texts and every via and drilled pad through it, every drill cut out (copper on a layer whose place in the stack is not known is drawn on no layer, with a Dropped note that names the layer, and a via that ends on one has no inner ring) (an Altium internal plane instead holds its split-plane regions, each less a clearance around every via and through-hole pad of another net in the shape of its hole grown by the plane clearance (a round hole a larger circle, a slot a wider and longer slot, a square a larger square with sharp corners, at the hole's turn), and a thermal relief around each of its own net: air from the hole plus twice the relief expansion out by twice the air gap, crossed by four spokes of the conductor width at 45 degrees (round about a slot or square hole too, which no measured board shows; an Info note names such pads), and less every board cutout grown by the plane's pull-back from the board edge (its `PULLBACKDISTANCE` in the stack, else Altium's default 0.508); from the plane rules: the board-wide ones, and a connect rule for one free pad by its name (`IsPad And (Name = 'Free-D')`: Direct, solid to the drill; NoConnect, a hole-shaped clearance as for another net), the best priority winning; a rule of any other scope is not read and a note names it; vias and pads get no pad of their own there), at its place in the stack (its `z` the layer's lower face, `thickness` its copper; from the file's stack-up, or for a KiCad board without one spread evenly through the thickness, which a note says), extruded upward, copper `#b87333` with no mask). `--variant NAME` chooses an assembly variant: we omit its not-fitted parts and every text they own, and apply its changed comments. Without it we convert the base design, omitting KiCad do-not-populate parts. The same holds for Circuit JSON parts with `do_not_place`. Notes name the parts left out, variant entries naming parts the board does not have, and drawn texts that keep the base value. The manifest always lists `variants` and names an applied `variant`; an unknown name is an error listing the choices. |

The [JSON Schema for `dutchman.parts/1`](schemas/dutchman.parts-1.schema.json)
uses draft 2020-12 and describes successful package manifests, including optional
fields. It rejects unknown fields; loaders may ignore the optional `group` and arc
annotations described here. Schema validation checks structure and types; model
references, ring validity, and arc indices still need geometric or semantic checks.

`info --json` also advertises supported read choices in top-level `read_options`: `{"bodies":{"values":["standard","file","none"],"default":"standard"},"copper":{"values":["outer","all"],"default":"outer"},"mask":{"values":["conformal","flat"],"default":"conformal"},"accept_overlay":{"values":["laminate"]}}`. Loaders can use these choices to offer supported options.

`--mask-color`, `--silk-color`, and `--finish` set the look of the board, whatever its file says, in both `read` and `convert`. A color is `green`, `black`, `matte-black`, `blue`, `red`, `purple`, `white`, `yellow`, or numbers such as `"#101010"` (keep the quotes: many shells take a bare `#` as a comment). The finish of the bare pads is `gold`, `tin`, or `copper`. Both sides of the board get the same look, and an Info note says that it was given by the user. A KiCad file keeps the colors in its layer stack, so a board without one loses them on the way there, and a note says so. For example: `dutchman-electronics convert board.brd --to kicad --out board.kicad_pcb --mask-color black --finish tin`.

`read --part-text all|names|none` chooses which part layers of an Eagle / Fusion Electronics
board we print. The default is `names`: names on layers 25/26 stay, and values on 27/28
leave. `all` keeps both, as before; `none` leaves both out. This applies to package
placeholders, smashed attributes, free texts, and lines on those layers, on both sides.
On sides using the ordinary drawing layers, 21/22 stay as they are, including any `>NAME` or `>VALUE` text there. A single Info
note counts omitted name texts, value texts, and drawings, explains that the file does not
say which layers were printed, and names the option. There is no omission note when
nothing leaves. This is our printing choice; the part values, model-map matching, and
bodies stay unchanged. `convert` keeps every part text and value because a design file
should retain them; it does not accept `--part-text`. On another format, an explicitly
given `--part-text` changes nothing and receives an Info note: those formats state what
is printed. See [the measured export choices](docs/eagle/format-notes.md#which-part-texts-are-printed).

`read --silk-from auto|drawing|made|both` chooses Eagle silkscreen artwork. With `auto`
(the default), we consider layers named `_tsilk` and `_bsilk`, ignoring case and
using any layer number. We replace a side's ordinary layers only when the extra
lines and areas draw at least half its placed parts again, within
0.5 mm of each part's normal drawing box. With no such parts, the extra layer needs at
least as many readable drawings as that side's place and name layers together.
Otherwise, as with a layer of connector labels or a logo, we print both, and leave out
the ordinary name layer when the extra one writes half the names itself. This is our choice by name and coverage,
not proof of the printed export. `drawing` keeps the ordinary layers; `made`
prints only the extra layers, even when partial, with an Info note if absent; `both`
prints the two together.
Each side decides separately. One Info note per side names the layers and counts,
the coverage, and the option. An explicit `--layer` mapping involving that side
wins. `--part-text` has no effect on a side using only the extra layer; the note says
so when given. `convert` keeps editable drawing layers and the extra artwork,
and names the extra layer in a note; it does not accept `--silk-from`. Stored
values, bodies, and model matching stay unchanged. See
[our coverage policy and limits](docs/eagle/format-notes.md#finished-silkscreen-layers).

#### Your own table of heat sinks

`--heatsink-map FILE.csv` names the chips that take a heat sink, in both `read` and `convert`, for KiCad, Eagle, Fusion Electronics, Altium, IPC-2581, ODB++, LibrePCB, and tscircuit boards. The board data then says where each sink can sit: its center, direction, and size, and for copper also the net, the solder mask, and the nets beside it. The first line names the columns, in any order:

```csv
board,reference,footprint,value,kind
,U3,,,copper
,,*SOIC*,AMP*,chip
```

The first four columns choose parts as in the table below. `kind` is `chip` for a sink on the chip's lid, or `copper` for one on the board's other face, where vias bring the chip's heat. See [docs/board-data.md](docs/board-data.md#surfaces).

#### Your own table of 3D models

`--model-map FILE.csv` gives parts the STEP files, body colors, and LED light colors that you choose, for every board format, in both `read` and `convert`. The first line names the columns, in any order:

```csv
board,reference,footprint,value,model,dx,dy,dz,rx,ry,rz
,,1X04*,,headers/1x4.step,0,0,0,0,0,90
old-board.brd,X1,,,usb-b.step,1.5,0,0,,,
,,LOGO*,,none,,,,,,
```

- `board` (the board file's name or the chosen board's name within an Altium or LibrePCB project), `reference`, `footprint`, and `value` say which parts a line is for. An empty cell matches every part, `*` stands for any text, and case does not count. A line needs at least one of the last three. A footprint may be written with its library, as in `Connector:Plug_1x04`; we compare the name after the colon, since we don't read which library a part came from.
  We match the board chosen by `--board NAME`, or the only board when the project has one. Altium board names omit `.PcbDoc`; LibrePCB board names are the names shown in the project. File names keep matching as before, including `board.lp`. KiCad outlines have no separate board names in our reader, so this does not apply to individual outlines in a KiCad file. One table may serve many boards: a note lists the rows that no part used, and another the rows that name another board, so a misspelled board name shows.
- `model` is a STEP file, looked up from the table's own folder, or `none` for a part that has no body, such as a logo. An empty model cell with neither `color` nor `light` still means no body, as before. An empty model cell with either keeps the existing or standard body. The header may omit `model` when it has `color` or `light`.
- Optional `color` is `#RRGGBB`, with exactly six hexadecimal digits. For a standard body, we color only its main body piece; leads, metal extras, and printing keep their colors. For a STEP model from the table or board file, we change its color only if the file has one distinct RGB color or none. A file with several colors, or a color scheme we cannot safely read, keeps its colors and receives a warning with the table line number. Different parts sharing a STEP file may have different colors. An invalid color stops the command with its line number. `none` still removes the body even when a color is present; the unused color receives a warning.
- Optional `light` states what a single-channel LED shines in: `red`, `orange`, `amber`, `yellow`, `green`, `blue`, `purple`, `pink`, or `white`, in any case. It is independent of `color`, which colors the unlit body. We write it to board data with `from.color` set to `"parts table"`, ahead of a color found in the files; an Info note names both colors when they differ. A part that is not an LED, an LED with several channels, or an addressable LED keeps its channel data and receives a Warning naming the part and the table line. Any other word is an error with its line. `none` still removes the body. The first nonempty `light` in the winning row and its consecutive rows for the same part wins. A path that writes no board data receives an Info note that `light` only matters there.
- We turn the model about its X, then Y, then Z axis by `rx`, `ry`, and `rz` (degrees, counter-clockwise), and then move it by `dx`, `dy`, and `dz` (mm). All of them are in the part's own frame, with Z pointing away from the board, and may be left empty for 0. The numbers of a `model` entry in a KiCad footprint mean the same with the signs of the three turns changed.
- The first line that matches a part wins, also over a model that the board file names. To give one part several models, such as the two sockets under a module, write a line for each, right after one another, with the same `board`, `reference`, `footprint`, and `value`. A file that is missing or is no STEP file stops the command. A mesh name such as `.wrl` or `.stl` is refused with its line, also when a STEP file of the same name lies beside it. A note counts the lines that no part of the board used and gives the first line numbers. We name other columns in a note and do not use them, so you can keep a license or a source there. A line that starts with `#` is a comment; put a cell that starts with `#`, such as `"#6-32 nut"`, in quotes. A table from somebody else can name any path, also one on a network share.

For example, this keeps the body's model and makes its plastic black on the chosen LibrePCB board:

```csv
board,reference,color
main,J1,#000000
```

A row may also name both a STEP file and a color. Consecutive rows for the same part color their respective models. A color-only row changes the main body. Tables with no color values keep their previous model behavior and STEP bytes.

For example, we can state an unknown LED's light while keeping its body:

```csv
board,reference,light
controller.kicad_pcb,D3,amber
```

Tables without `light` keep their previous output, including board data.

#### Sockets and plugs

`--module-map FILE.csv` adds the sockets and plugs of a board to its [board data file](docs/board-data.md#sockets-plugs-and-thickness), in both `read` and `convert`, so that a program can put one board into another. Your table says which parts are sockets or plugs, and a small JSON file names the places of their contacts:

```csv
board,reference,footprint,kind,interface,group,anchor,side
printer.*,J1,,socket,driver.json,X,J1.1=EN,
printer.*,J2,,socket,driver.json,X,,
driver.*,J1,,plug,driver.json,,1=EN,
```

This works for every format whose parts and pads we read, so not for EasyEDA and Gerber files. We find the position of each pad by its place alone. When the pads fit in more than one way, or do not fit, we write no socket, and a note says why. Without the option the output stays the same.

`read --fail-on-boxes` writes nothing and fails while any part has no real 3D body: only a plain box over its footprint, or nothing. With `--json`, the reply then lists these parts in `without_model`, each with its `designator`, `footprint`, `value`, and `body` (`box` or `none`).

Overlay areas may also carry `outer_arcs` and `holes_arcs`. We keep `outer` and
`holes` as point rings. A loader that reads the extra keys can draw their circular
edges exactly. Each entry is `{"from": i, "to": j, "center": [cx, cy],
"radius": r, "ccw": true}`. We count vertices from zero, forward through the ring,
wrapping at its end. Equal indices mean one full circle; otherwise the entry
replaces the edges from `from` through `to` with one circular arc. `ccw` says
whether it turns counterclockwise. Centers and radii use millimeters in the same
frame as the rings, including their Y direction.

We carry exact source arcs directly for surviving circle and pad contours.
Contours changed by Boolean operations use the retained source circles as
recognition candidates. We omit both keys when an area has no arcs. Otherwise `holes_arcs` has
one list per hole, including empty lists for holes without arcs. Runs have at
least three vertices (two edges), and no edge belongs to two runs. Endpoints are
within 0.000001 mm of the true source circle; interior vertices are within
0.02 mm. We move an endpoint at most 0.02 mm when snapping is needed, and check
that the resulting ring stays valid. If a snap would make a ring cross itself,
we omit the annotation and keep the area. We bound circle matching and retain
polygon geometry when an annotation cannot be recovered. Rings without arc
annotations remain byte-identical; annotated rings may have their two run
endpoints snapped onto the true circle within the bound above.

A part's `transform` is 3 rows of 4 numbers, row by row: the first three columns are the rotation, the last column the translation in mm, so a model point `p` lands at `R p + t`. A top-side component's model sits on the board's top face (z = thickness), turned by the component's rotation; a bottom-side one is turned over by half a turn about its own X axis onto the bottom face (z = 0). The frame is written out in `board_model::Placement`.

A sphere's center uses the same ModelRef offset and rotation as an extruded outline: the center turns about the part origin (X, then Y, then Z), then moves by the offset, before the component's placement puts it on the board.

A failure is `{"schema": ..., "ok": false, "error": "..."}` with a non-zero exit code.

## Standard bodies

A part with no usable 3D model would be a flat box, or missing. `read --bodies file|standard` gives such a part a realistic body, drawn as exact solids (boxes and prisms, never a mesh) from public package standards, with no vendor CAD file:

- `--bodies file` keeps the board's own models, including its extruded bodies, and a part with no model at all (no embedded model, no linked model found, no extruded body) gets a standard body when its package is recognized. A part gets a standard body only when it has no usable model at all: a part with any body of its own (a sphere, a second prism, an embedded model) never does.
- `--bodies standard` (the default) also replaces the main (lowest) body of a recognized package whose bodies are all extruded, keeping its extra bodies with their colors and placements. An embedded or linked STEP model is always kept. The typical bodies of diodes, capacitors, transistors, connectors, switches, and the like, which we pick from the footprint's name and pads together, stand in where a part would get a plain box, and otherwise yield to the file, whose block is often the only source of a part's height:
  - The file's body stays when it is more than one plain block: several pieces, a model file, or an outline that is no rectangle along the part's axes.
  - One plain block gives way only to a body that agrees with it: length and width each within 25% or 0.5 mm, whichever is more, and the middles of the two no more than 0.5 mm apart along x and along y. A block that starts more than 0.5 mm above the board stays. A body that can take a height gets the block's height; one of several pieces, which cannot, must be within 10% or 0.2 mm of it, whichever is more.
  - When the file's block cannot be built (its outline crosses itself, for example), the body of the package stands in.

  A note on each such part says what was replaced, and that the size follows the pads. The older standard bodies (chips, gull-wing packages, and the like) replace the main extruded body of a part that they recognize and keep its extra bodies. Their height follows the file's one plain rectangular block when it overlaps the part, is upright along the part's axes, and starts on the part's side from 0 to 0.5 mm above the board. We use the block's top above the board, including that small standoff once, on either face. A height above four times the package's standard height is refused as implausible; this is a conservative guard, not a package tolerance. We keep the previous body and add a `Degraded` note when the file gives several blocks, a tilted block, a block away from the part, or a block on the other side. We do the same when the package cannot take the stated height. Chip LEDs keep their separate rule, including the top of a lens on a base. Linked and embedded 3D models still win.
- `--bodies none`, for every format, gives the parts no bodies at all: no embedded or linked STEP model, no extruded body, no standard or generic body, and no free bodies. Each part is treated as one whose 3D models are all hidden: it is not in the manifest's `parts`, `model_sources` counts zero and `missing_models` is empty, and there are no missing-model notes. Linked models are not looked for in any folder or KiCad install, and nothing is downloaded. `board.step`, the plating and the overlays are as with the other choices. One Info note counts the components (and free bodies) that got no body.
- We lift an extra body onto the standard body's top only when both it and the replaced body are upright (a turn about Z is allowed), its base was on the old top within 0.001 mm, its outline overlaps both bodies in X/Y (using our sampled outlines), and the new top is higher than its base. We change only its height offset, on either board side. Otherwise we keep its placement; we warn if it may overlap the standard body or a tilt prevents us from establishing attachment. We never lower an extra body when the standard body is shorter.
- A part whose file gives its height (a Gerber X3 component layer's `.CHgt`, the board model's `Placement.height`) gets a body that high: every body solid reaching the body's top ends at that height, so the outline, the underside, and the leads stay; an upright lead or termination taller than that height is cut to it. The body part's notes say so (`Info`: "height 0.800 mm, the part's height as the file gives it (.CHgt in a Gerber set), in place of the standard 0.450 mm"); a height not above the body's underside, or below the top of a gull-wing lead, is not used, with a `Degraded` note on the part. An explicit part height takes precedence over an extruded block. A block-derived height names the file's own body in its `Info` note. Without either source the standard numbers stay. Heat sink surfaces and LED light positions use the selected body. Socket seating heights continue to use the file's own body; moving pieces that cannot be resized keep their geometry and motion. Extra markings follow the attachment rule above.
- A family's short words count only as words of the footprint's name, so a patch antenna is no fuse.
- A package is recognized from the part's pads first (their number, pitch, size, and the distance between rows, in the part's own frame, so a turned or bottom-side part works), and the footprint name only breaks a tie or refuses a lookalike (a SOD-123 diode has chip pads). With `--bodies standard`, we give an unrecognized part with no usable model a plain footprint box. We bound its pads plus its courtyard, or its silkscreen and assembly outline when it has no courtyard, in the part’s own frame. We assume 1 mm height for surface-mount parts and 3 mm when any pad has a hole; the part note records that assumption. The box follows the part’s rotation and board side. We omit this fallback with `--bodies file` and `--bodies none`.
- Each generated body carries an `Info` note on both parts naming the package, and the package has one `Info` note per package listing the parts.
- A part in the manifest has one color, so a body is two parts in the same group: the part named by the designator (the molded body, ceramic or plastic) and `<designator> leads` (tin gray terminations and leads, gold pins). Equal bodies share their model files.
- With `--bodies standard`, some parts get no body and no box. Parts named as bare copper or print (a test point, a fiducial, a mounting hole, a logo, a net tie, a solder jumper) are named in an Info note, and `--fail-on-boxes` does not count them. A footprint with two or more pads counts as named so only when its name starts with such a word, so a connector with `MountingHoles` further on in its name keeps its body or box. A part with one pad or none that is not named so gets the note "no body drawn: its footprint has one pad or none and its name does not tell what it is", is listed in `without_model` with `body` `none`, and `--fail-on-boxes` counts it. On a tscircuit board, and on a board whose pads name no part, every part without a body of its own gets a box as before.

| Package | Recognized from | Standard and nominal numbers |
|---|---|---|
| Chip resistor, capacitor, inductor, LED 0201, 0402, 0603, 0805, 1206 | two pads in line, their center distance | EIA/IEC 60115-8 sizes 0.6 x 0.3, 1.0 x 0.5, 1.6 x 0.8, 2.0 x 1.25, 3.2 x 1.6 mm, terminations 0.12 to 0.5 mm; thickness is the usual datasheet value (not fixed by the standard); the designator or name says resistor (black), capacitor (tan), inductor, or LED (a word of the name starts with "led", or with "chipled" and its like; "filled" or "OLED" is none) |
| SOT-23-3, -5, -6 | two rows, 0.95 mm pitch, 3, 5, or 6 pads | JEDEC TO-236 (body 2.92 x 1.30 mm) and MO-178 (2.90 x 1.60 mm), gull-wing leads |
| SOIC-8, -14, -16 | two rows, 1.27 mm pitch | JEDEC MS-012 (3.90 mm body, 6.00 mm over the leads) |
| TSSOP-8 to -28 | two rows, 0.65 mm pitch | JEDEC MO-153 (4.40 mm body, 6.40 mm over the leads) |
| TQFP and LQFP 32, 44, 48, 64, 100 | four sides; pitch and pin count | JEDEC MS-026 (7, 10, and 14 mm bodies, 9, 12, and 16 mm over the leads) |
| QFN and DFN | four sides or two rows of short pads, with an optional exposed pad | JEDEC MO-220 and MO-229 (terminals 0.4 mm long, body size from the ring of pads) |
| JST XH / PH through-hole headers, 2–16 pins; vertical or side entry (KiCad) | `JST_XH_BnB-XH-A` / `SnB-XH-A`, `JST_PH_BnB-PH-K` / `SnB-PH-K`, with matching count and 2.50 / 2.00 mm pads within 0.02 mm | [Public JST dimensions and approximate details](docs/kicad-jst-bodies.md); natural white shrouds and tin pins, 3.4 mm solder tails |
| 2.54 mm pin headers with 1 or 2 rows | through-hole pads on a 2.54 mm grid in a connector part | black plastic strip, 0.64 mm square gold pins (the common 0.100 inch header; no standard fixes it) |
| 1.27 mm surface-mount pin headers with 2 rows, 2 to 50 positions | flat pads 1.27 mm apart along each row, the rows 3.0 to 4.6 mm apart, in a part whose name says header | typical black strip 2.6 mm wide with 0.4 mm square gold pins on flat tails |
| Resistor arrays of 4 x 0603 with concave ends | 8 flat pads in 2 rows of 4 at 0.8 mm, the rows 1.4 to 2.0 mm apart, in a part whose name says concave array | typical 3.2 x 1.6 x 0.55 mm chip with 8 metal ends |
| USB Type B receptacle, right angle, through-hole | 4 signal pins in a 2.5 x 2.0 mm rectangle and 2 shell pins (drill 1.8 to 2.8 mm) 12.04 mm apart, 3.71 mm from the signal pins' center | nominal 12.0 x 16.0 x 10.9 mm box |
| Screw terminals with 2 or 3 positions at 3.5, 3.81, 5.0, or 5.08 mm | a line of alike round pads at that pitch with large drills (3.5 class: drill 1.15 to 1.6 mm, pad 2.0 to 2.8 mm; 5 class: drill 1.25 to 1.8 mm, pad 2.3 to 3.6 mm) | nominal box, 7.0 mm deep and 8.5 mm high (3.5 class) or 8.1 and 10.0 mm (5 class) |
| Right-angle 6 x 6 mm tactile switch | 2 signal pins 4.5 mm apart and 2 bracket pins 7.0 mm apart, 2.5 mm to one side | nominal 6.0 x 3.5 x 7.0 mm housing; no actuator |
| 2.54 mm locking wire-to-board header (1x2 or 1x3) | drill 1.15 to 1.45 mm, pads 1.5 to 2.1 mm along the line and at least 1.15 times that across it | nominal 5.8 mm deep, 3.2 mm high base and pins to 11.5 mm; no lock wall |
| SMD power inductor, 4 to 7 mm square | two alike large pads on an `L` or inductor-named part | nominal square box, 2.0, 3.0, or 4.5 mm high by size |

The tall parts in the last five rows are envelopes with nominal typical dimensions, not one maker's part. A designator or name that says the part is something else (a capacitor, a relay, a trimmer) refuses them.

We also draw these typical bodies when the name and pads agree. We use the component value for a screw terminal, microSD socket, or D2PAK when the footprint alone leaves the package unknown.

| Package | What we check | Typical body |
|---|---|---|
| XT30 power connector | Two drilled pads 5.0 mm apart | Yellow keyed housing with gold contacts, upright or horizontal |
| Screw terminal with a generic footprint | A screw terminal value such as `Screw_Terminal_01x05` and a matching straight row of evenly spaced holes | Green block with screw heads and wire openings |
| Push-type microSD socket | Eight surface contacts in a row and room for the shell | Open metal shell with a plastic insert, 1.6 mm high |
| D2PAK (TO-263) | Three leads at 2.54 mm pitch opposite a large surface pad | Molded case with bent leads and a metal tab |
| Wide DIP-4 optocoupler | Two pairs of holes at 2.54 mm pitch with 10.16 mm between rows | Dark case with a pin 1 dot and bent leads |
| JST SH side-entry header | Surface contacts at 1.0 mm pitch and two hold-downs | Light plastic housing opening toward the hold-downs |
| 12 mm coin-cell holder | Two outer surface pads with an optional center pad | Empty round recess with a retaining spring |
| Through-hole power relay | A pair of pins across one end and separate contact pins | Plastic case with a raised lid and a dark base |
| Vertical rotary encoder | Three signal holes in a row, optional opposite push pair, two wide case tabs, and an encoder name | Typical 12 mm metal-topped case, threaded bush suggested by bands, and a separate slotted 6 mm shaft |
| Slide switch | Three contacts in one row or two aligned rows, through-hole or surface-mount, and a slide-switch name | Plastic base, open metal shell, and a separate plastic lever |
| DIP switch, 2 to 12 ways | Two aligned rows at 2.54 or 1.27 mm pitch and a DIP-switch name | Red case with white sliders and index marks; each lever is separate, and the unknown ON side is reported |
| Toggle switch | Three drilled contacts in one row or two aligned rows and a toggle-switch name | Plastic case, metal shell, threaded bush, and a separate metal lever |

We give the typical dimensions in `crates/dutchman-electronics/src/standard/families/`.
Moving standard pieces have stable names such as `SW1 cap`, `SW2 shaft`, or
`SW3 lever 3`, with [motion in the manifest](docs/manifest.md#moving-standard-pieces).
Existing push buttons get a separate moving cap; Altium keeps its historical
key or housing output for package byte compatibility.

The numbers are in the doc comments in `crates/dutchman-electronics/src/standard.rs`, `standard/jst.rs`, and `standard/tall.rs`.

## Roadmap

Each step is its own small pull request. Each ends with something you can run and see.

1. **List the streams.** Open the `.PcbDoc` container and print what is inside. Done as a stub: `cargo run -- streams board.PcbDoc`.
2. **Board outline.** Read the board shape and thickness into `Board::outline`.
3. **Copper.** Tracks, arcs, pads, vias, pours into `Board::copper`.
4. **Silkscreen.** Text and lines on the overlay layers into `Board::texts`.
5. **Components.** Designator, footprint, position, rotation, side, and the 3D model reference, into `Board::components`.
6. **Parts package.** Write `dutchman.parts/1`: the board as a STEP solid, each component's model (extracted from the `.PcbDoc` when embedded), and the manifest. `read` and `info --json` commands.
7. **Sync live link.** Dutchman Sync (dutchman-cad/dutchman#931) watches the `.PcbDoc` and re-converts it when you save in Altium, so SolidCraft follows your board.

## Try it

```sh
cargo build
cargo test
cargo run -- streams path/to/board.PcbDoc
cargo run -- read path/to/project.PrjPcb --out out --board main --param BoardRevision=C --variant Lite
```

A text such as `.PCBNumber` refers to a project parameter, and `.Designator`, `.Comment` and `.Layer_Name` to the
component or layer the text belongs to; they are shown with their value, as Altium shows them, also in quotes
(`Rev '.BoardRevision'`), where a text may hold several. Reading a `.PrjPcb`
reads its board and uses the project's parameters; `--board` picks the board when a project holds several, by its
name or, when two share a name, by the link the project lists (`a\Main.PcbDoc`). Only boards inside the project's
folder are read, also when a symbolic link would lead elsewhere. A `.PcbDoc` on its own can take a project's
parameters with `--project file.PrjPcb`; without it we look in the board's own folder (not below it, at most 64
`.PrjPcb` files, each up to the size limit) for projects that link the board: exactly one gives its parameters (an Info
note names it), several give none (a warning names them and suggests `--project`), none changes nothing. A text whose
parameter is not found stays as written, as Altium shows it. `--param NAME=VALUE` gives one by hand, winning over the project's. A
parameter value may be up to 64 KiB long.

A KiCad text such as `Rev ${REVISION}` uses a text variable and is shown with its value, as KiCad shows it: the title
block (`${TITLE}`, `${REVISION}`, `${COMPANY}`, `${ISSUE_DATE}`, `${COMMENT1}`...), the board's own properties, the
text's layer (`${LAYER}`), the footprint's fields in its own texts (`${REFERENCE}`, `${VALUE}`, `${MPN}`), another
footprint's (`${J1:VALUE}`), `${FILENAME}` and `${PROJECTNAME}` (from the board's file name only), and the project's
text variables. Those come from the `.kicad_pro` of the board's own name in its folder, or from `--project
file.kicad_pro`; `--param NAME=VALUE` wins over both (KiCad's names are case-sensitive). Variables inside variables
are filled in up to 8 deep; a name nothing defines stays as typed, with a warning (the table in
`crates/kicad-pcb/tests/boards/k10-text-vars.README.txt` shows each case).

New here? Read [CONTRIBUTING.md](CONTRIBUTING.md). Working with an AI? Point it at [AGENTS.md](AGENTS.md) first.

## License

Apache-2.0, the same as Dutchman. See [LICENSE](LICENSE). The one dependency so far, `cfb`, is MIT.

KiCad default text uses Vladimir Uryvaev's CC0 newstroke glyph data. Its sizing
and placement follow measurements from our own KiCad 10.0.8 boards; see [text metrics](docs/kicad-text-metrics.md).
Named TrueType faces that are not embedded are looked up by family and style
in the computer's native font folders. We use those files locally and never
include them in an exported package. Missing faces fall back to stroke text.
`convert` also uses them to break the lines of a framed text whose font the board
does not embed, with a note that names the font.
For reproducible runs and testing, set
`DUTCHMAN_ELECTRONICS_SYSTEM_FONTS=none` to disable that lookup.

### Finding linked 3D models

We look for KiCad component models in this order, stopping at the first usable STEP file:

1. The link as written, absolute or relative to the board's folder. We expand
   `${VAR}` and `$(VAR)` using process environment variables first, then the
   selected KiCad version's user variables, then its stock library meanings.
   `${KIPRJMOD}` always means the project root: the nearest folder containing a
   `.kicad_pro` with the board's stem, checked in the board's folder and up to
   two parents above it. Without one, the board's folder is the project root.
2. Project models. Put your models in `3dmodels` at the project root, with
   `*.3dshapes` folders inside, as in KiCad's library. We also read `packages3d`
   at the project root and `Models` beside the board, followed by `*.3dshapes`
   folders directly in the project root, then the board folder itself
   (non-recursive), in that order. Folder names match
   without case sensitivity. We drop the link's variable or absolute prefix,
   try its longest trailing path first, then shorter suffixes down to the
   bare name. Finally we search up to eight folders deep (at most 100000
   entries per root, 800000 overall, without following symlinked directories).
   Each root is walked once per read and cached; notes report cut-short walks
   and skipped symlinked folders. Duplicate names prefer
   matching trailing folders, then the shortest path, then sorted path order;
   a note reports how many files were considered. Mesh links prefer STEP.
3. KiCad stock libraries installed on this computer, using the same suffix
   and bounded recursive name matching. Direct hits through variables from
   `kicad_common.json` are still `file` sources. We prefer the version that saved the board, then newer
   versions before older ones. We check native Windows, macOS, and Linux layouts
   and the system and per-user Flatpak library locations.
4. Folders given with `--models`, in their given order, with the same suffix and bounded recursive name matching.

At every step, `.wrl`, `.wrz` and `.stl` links use a same-name `.step` or `.stp` file;
we prefer STEP and never use the mesh. Candidates must begin with
`ISO-10303-21` after an optional UTF-8 BOM and whitespace. An Info note names
each rejected file, and lookup continues. File-size limits still apply. The 10-times
pad-size check applies only to bare-name matches without folder agreement.
Exact paths, installed KiCad libraries, and trailing matches of at least two
path parts (folder and filename) are trusted. We then use the standard body when applicable
(`--bodies standard`), the board's own body, or leave the component out. Altium
links retain their checksum requirement.

Each component body part has `model_source`: `embedded`, `file`, `project`,
`kicad`, `user`, `standard`, or `board`. Every manifest has `model_sources`,
counted once per component, with all seven keys plus `missing`, including zeros.
`missing_models` lists components with unresolved or unreadable bodies as `designator`,
`footprint`, `link`, and `fallback` (`standard`, `board`, or null). We list at
most 1000 entries; `partial: true` means only some bodies are missing. We report the remaining count in a note. KiCad manifests also
have `kicad_install_found`; when an installed library supplies a model,
`kicad_version_used` identifies the first library version used. We report
`unknown` when the stock folder's version cannot be identified from its installation.
Only step-3 stock hits use `kicad` and `kicad_version_used`; direct hits use `file`.
Free bodies have no `model_source` and are excluded from component counts.

For testing and reproducible runs, set `DUTCHMAN_ELECTRONICS_KICAD=none` to
skip installed KiCad libraries and `kicad_common.json`; process environment
expansion remains enabled. Our command fixture tests use this setting;
programmatic package builds take explicit `SystemPaths` through `Selection`.

See [KiCad model lookup](docs/kicad-models.md) for the lookup rules and manifest fields.

### tscircuit boards

Read a `.circuit.json` directly, or link a `.tsx` entry file with the `tscircuit`
feature enabled (included in the default build). Source compilation uses
`tsci export <entry> -f circuit-json` with a 300-second limit. Install the CLI on
PATH or set `DUTCHMAN_TSCI` to its executable. You can also run `tsci build <entry>`
yourself and link the resulting `.circuit.json`.

Each linked `.tsx` board uses one mode, selected with
`--tscircuit-mode follow-build|build` (or `Selection.tscircuit_mode` and
`Open.tscircuit_mode` in Rust):

- `follow-build` reads `<project root>/dist/<entry path without its extension and
  trailing .circuit or .board>/circuit.json`. It never runs tsci. If the file is
  missing, the error names the expected path and asks you to run `tsci build`.
- `build` runs `tsci export <entry> -f circuit-json` into a temporary file. It
  writes nothing to dist, even if a previous build output exists.
- Without an option, an existing dist file selects `follow-build`; otherwise the
  reader uses `build`. File timestamps do not affect the choice.

The project root is the nearest ancestor with `package.json`, or the entry's
folder if none. In follow-build mode, the manifest's `source_inputs` lists only
that saved Circuit JSON, with role `circuit-json` and its SHA-256 fingerprint.
Build mode lists the entry, transitive local imports, local package sources,
package manifests, TypeScript configuration, and lockfiles. Paths use `/` and
are project-relative; outside imports use `../` and `outside_project: true`.
A linked `.circuit.json` lists only itself. Local resolution is bounded to 10,000
inputs and 64 import/configuration levels; unresolved local imports, computed
import expressions, and exceeded limits are errors. Registry package source is
represented by its package manifest and lockfile, without walking node_modules.

`circuit_json_source` is an object: `{"mode": "follow-build", "path":
"dist/entry/circuit.json"}`, `{"mode": "build"}`, or `{"mode": "circuit-json",
"path": "board.circuit.json"}`. The path uses `/` and is project-relative;
`build` has no path. Opening and packaging use the same mode without exporting
twice. `tsci dev` is not used. See [linking a tscircuit board](docs/tscircuit.md)
for command and Rust examples.

Circuit JSON uses the shared model search, missing-model report, standard bodies,
colors, stack positions, and stroke-text drawing path. A model linked by an `https`
URL (OBJ, STEP, GLB/glTF, STL, or WRL) is downloaded once into the Dutchman cache folder (`--no-downloads` or
`DUTCHMAN_NO_DOWNLOADS=1` turns that off; the cache is still read), see
[privacy](docs/privacy.md). We convert meshes to faceted STEP, preserving diffuse colors;
open pieces remain shells with a Degraded note. glTF external binary buffers use the
same download rules as OBJ material libraries; textures are never fetched. We read VRML97 WRL meshes with diffuse colors,
using the STEP placement frame; unsupported features receive notes. A part with no model, or none that could be had, gets the
generic body tscircuit draws for its footprint string, as exact STEP solids, and a
board takes the look of tscircuit's own 3D view; see
[linking a tscircuit board](docs/tscircuit.md) and
[THIRD-PARTY-tscircuit.md](THIRD-PARTY-tscircuit.md). Notes identify assumed
dimensions and appearance defaults. Silkscreen text uses the stroke glyphs of
tscircuit's own alphabet, placed as its 3D view places them. The public PcbBoard type gives no copper-weight field or units, so a `copper_weight` extension is reported rather than interpreted.

For tscircuit panels, we read the first board by default. Use
`read panel.circuit.json --out out --board 2` to read the second board.
Choices are one-based indices in file order because exported boards may have
no unique names. We keep the chosen board's panel position and omit the
panel substrate and unassigned PCB/CAD geometry with notes. Unknown indices
return an error listing the choices. `layers panel.circuit.json --board 2`
lists the layers of the same board.

Via protection: we read per-via filling, capping, plugging, and covering from
KiCad boards and our ODB++ exports. Filled barrels become solid cylinders in the
Plating part, limited to their drilled spans. We retain caps, plugs, and covers as
metadata and report that their geometry is not modeled. Our IPC-2581 exports state
filling, capping, and plugging, but do not tell covering from tenting. Gerber
exports do not supply protection in our reference board.

We assume 0.025 mm plating for open barrels. KiCad 10 uses a fixed 0.020 mm
plating thickness that it never saves; we keep our 0.025 mm assumption.

We list every package field, its type, its units, and its meaning in the
[manifest field reference](docs/manifest.md).
