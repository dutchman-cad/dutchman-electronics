# Reader coverage of the neutral model

We summarize the [neutral board model](../../crates/board-model/src/lib.rs)
below, using each reader's support page as the source. We count retained
geometry as read even when a reader stores it as a different copper kind:
Gerber draws become regions, for example. Pours are saved filled geometry,
not a promise to calculate a new fill.

- **read**: we retain supported values or geometry, including approximations,
  defaults, and partial support described on the linked page.
- **noted**: we do not retain this item as neutral-model information; the support
  page describes omissions or unread information. This label does not establish
  a separate conversion note for every field.
- **not in the format**: the input has no separate semantic item of this kind;
  artwork can still depict it.

We distinguish native text from drawn strokes. IPC-2581 and ODB++ retain text
strokes as silkscreen but not font and anchor semantics. Gerber artwork has no
native text, courtyard, or dimensional annotation semantics. Nets means names
on copper, not a connectivity solution. Courtyards means geometry, not just a
layer purpose. Dimensions means annotations, not the board outline.
The compact inventories on the linked pages are checked against this table.
The detailed support descriptions qualify every read cell; none promises full
format compliance or exact rendered output.

| Neutral-model item | [Altium](altium.md) | [KiCad](kicad.md) | [Gerber](gerber.md) | [tscircuit](tscircuit.md) | [Eagle](eagle.md) | [IPC-2581](ipc2581.md) | [ODB++](odbpp.md) | [LibrePCB](librepcb.md) | [GenCAD](gencad.md) | [Fritzing](fritzing.md) | [DipTrace](diptrace.md) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Outline | read | read | read | read | read | read | read | read | read | read | read |
| Cutouts | read | read | read | read | read | read | read | read | read | read | read |
| Thickness | read | read | read | read | read | read | read | read | not in the format | not in the format | read |
| Stack | read | read | read | read | read | read | read | read | not in the format | not in the format | read |
| Track | read | read | read | read | read | read | read | read | read | read | read |
| TrackArc | read | read | read | noted | read | read | read | read | read | noted | read |
| Via | read | read | read | read | read | read | read | read | read | read | read |
| Pad | read | read | read | read | read | read | read | read | read | read | read |
| PolygonPad | read | read | read | read | read | read | read | read | read | read | read |
| Region | read | read | read | read | read | read | read | read | noted | read | read |
| Pours | read | read | read | read | noted | read | read | noted | noted | read | read |
| Holes | read | read | read | read | read | read | read | read | read | read | read |
| Slots | read | read | read | read | noted | read | read | read | noted | noted | read |
| Mask | read | read | read | read | read | read | read | read | noted | not in the format | read |
| Paste | noted | read | read | noted | noted | noted | read | read | noted | not in the format | read |
| Silkscreen | read | read | read | read | read | read | read | read | noted | read | read |
| Courtyards | noted | noted | not in the format | noted | noted | noted | noted | read | noted | not in the format | noted |
| Components | read | read | read | read | read | read | read | read | read | read | read |
| Nets | read | read | read | read | read | read | read | read | read | read | read |
| Text | read | read | not in the format | read | read | noted | noted | read | noted | read | read |
| Dimensions | noted | noted | not in the format | noted | noted | noted | noted | not in the format | noted | not in the format | noted |
