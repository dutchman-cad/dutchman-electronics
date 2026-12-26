# LibrePCB support

We learn the format only from openly licensed published projects (see
[sources](../librepcb/sources.md)). The [reader plan](../librepcb/plan.md) gives each record's
proof, and what no file proves.

## Which files

A LibrePCB project is a folder of small text files. Give any of these:

- the project's folder;
- its `.lpp` file, with the rest of the project beside it;
- the `board.lp` file of one board, in its place in the project (`boards/<name>/board.lp`);
- a `.lppz` archive, which holds the same files.

We read the file versions 0.1, 1, and 2. Any other version is refused with a message that names it.
`detect` names a project `librepcb`. When a project has more than one board, `--board NAME` chooses
one, by the name that LibrePCB shows, by its folder, or by its file. Without it, the message lists the
names. `--layer`, `--project`, and `--entry` do not apply to a LibrePCB project.

## What we read

- **Board:** the outline and the cutouts with exact arcs, the thickness, and the number of copper
  layers. Version 0.1 states no thickness, so we assume 1.6 mm. No version states how deep
  the copper layers lie, so we space them evenly, 0.035 mm thick.
- **Parts:** name, value, package, place, turn, side, and attributes.
- **Pads:** rectangles, rounded rectangles, circles, ovals, octagons, and outlines of their own; round
  holes and straight slots, also off the middle of the pad; the net; the mask and paste settings. A
  second hole in a pad is a pad of its own.
- **Copper:** traces, vias with the layers they join, and drawings and texts on copper.
- **Unplated holes:** round ones and straight slots.
- **Drawings:** silkscreen, mask openings, solder paste, courtyards, and documentation layers.
- **Texts:** in our own line font. The name, value, project, and version fields are filled in.
- **Planes:** the outline and the settings. The file does not hold the poured copper, so there is none
  until you fill the planes in your board editor. A conversion keeps them as unfilled zones.
- **Keepout zones:** what each setting keeps out is taken from its name.

## What we leave out

A note counts each kind:

- 3D models, and how they are placed;
- bent slots, the plating of a plated cutout, and paste settings in millimeters;
- the pad shape on inner layers when the board's rules shrink it: we keep the outer shape there;
- the limits and accepted warnings of the design check, net class limits, and export settings;
- buses, further assembly variants, part numbers to order, glue settings, and editor settings.

A record that we do not know is counted under its own name. We do not open the schematic, the
symbols, or the files of the project that hold only settings of the program.

A package does not draw solder paste, and a note counts the drawings on it. A conversion keeps it.

## How it is checked

The [reader's tests](../../crates/librepcb/tests/projects.rs) read three hand-written projects, one
for each file version, and compare every number that their READMEs give. The projects follow the form
of published ones; LibrePCB has not opened them. No measured bound now for real boards.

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
| Pours | noted |
| Holes | read |
| Slots | read |
| Mask | read |
| Paste | read |
| Silkscreen | read |
| Courtyards | read |
| Components | read |
| Nets | read |
| Text | read |
| Dimensions | not in the format |
