# DipTrace support

We read boards that DipTrace saved as XML (`.dipxml`). An older binary `.dip` board is not read directly: open it in DipTrace, choose File, then Save As, and pick the XML type.

We learned the format from the maker's published specification and from boards of our own ([sources](../diptrace/sources.md)). The [plan](../diptrace/plan.md) says where each fact comes from. Our boards were saved by DipTrace 5.3.5.1, in millimeters, inches, and mils. We compare places and sizes with the Gerber and drill files that DipTrace exported from the same boards, to 0.001 mm.

| Item | Label | What we do |
|---|---|---|
| Outline and cutouts | Read exactly | Lines and arcs |
| Copper layers and stack | Read exactly | Names, order, thicknesses, and dielectric constants. A file without a complete stack gets 1.6 mm, with a note |
| Traces | Read exactly | Lines and arcs with their width and layer |
| Vias | Read exactly | Also blind and buried ones. DipTrace leaves marks of vias that it does not drill; we leave those out as it does |
| Pads | Read exactly | Round, oval, rectangular, rounded, and D-shaped pads, polygons, copper beside the hole, slots, and both sides of the board. An ellipse is made of 48 straight sides |
| Mounting holes and fiducials | Read exactly | |
| Filled copper pours | Read exactly | The copper as DipTrace saved it, solid or crossed. A pour that was not filled when the board was saved keeps its boundary, with a note |
| Solder mask and paste | Read exactly | The board's rule, and pads with an opening or paste setting of their own. Settings that no board of ours shows give a note |
| Parts | Read exactly | Name, value, pattern, place, turn, side, and data fields. The name of a 3D model file is kept as a field |
| Nets and net classes | Read exactly | |
| Silkscreen drawings and texts | Approximated | Texts are drawn in our own letters, with DipTrace's height and pen |
| Names and values that DipTrace prints beside its parts | Approximated | In our own letters, at the places where DipTrace prints them |
| Copper of plane layers, and drawings on them | Noted and left out | The file does not hold the copper |
| Drawings on assembly, courtyard, and keepout layers | Noted and left out | |
| Dimensions, tables, pictures, and differential pairs | Noted and left out | |
| Jumper wires | Noted and left out | |
| 3D model files | Noted and left out | The file only names them. The height of a generated body is kept |

The [reader coverage table](coverage.md) repeats this list for all formats:

| Neutral-model item | Status |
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

A file is refused when it is damaged, is not a board, has unknown units, or has no outline. A single item with a bad number is left out and counted.
