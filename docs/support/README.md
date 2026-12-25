# What we read from a board

We make a mechanical view of your board. Choose your file format:

- [IPC-2581](ipc2581.md): revision C exports in millimeters or inches: outline, cutouts, stack, copper, drills, placements, silkscreen, and mask.
- [ODB++](odbpp.md): a folder, ZIP, tar, or gzip-compressed tar export: outline, stack, copper, drills, placements, silkscreen, mask, and retained paste openings.
- [GenCAD](gencad.md): GenCAD 1.4 `.cad`, as KiCad 10 exports it: outline, cutouts, pads, holes, tracks, vias, parts, and nets.
- [KiCad](kicad.md): `.kicad_pcb`, KiCad 4 through 10 ([header versions](../../crates/kicad-pcb/README.md)).
- [KiCad schematics](kicad-schematic.md): `.kicad_sch`, KiCad 6 through 10: a list of the parts and nets. This is not a board, so no view comes from it.
- [Altium](altium.md): `.PcbDoc` and `.PrjPcb`.
- [tscircuit](tscircuit.md): `.circuit.json` and `.tsx`.
- [Gerber](gerber.md): a folder, ZIP, tar, or gzip-compressed tar archive of Gerber X2 and X3 fab outputs (`.gbrjob`, `.gbr`) with Excellon drill files.
- [LibrePCB](librepcb.md): a project folder, its `.lpp` file, one `board.lp`, or a `.lppz` archive, file versions 0.1, 1, and 2: outline, copper, drills, parts, silkscreen, mask, paste, texts, keepouts, and plane settings without the poured copper.
- [Eagle / Fusion Electronics](eagle.md): Eagle 6–9 XML `.brd`: outline; copper stack; copper; drills; vias; placed parts; silkscreen; layer listing and explicit layer mapping; rule-derived and explicit solder mask openings; approximate stroke text and counted cloud-only 3D links (no model assets).
- [Fritzing](fritzing.md): `.fzz` and `.fz` sketches: outline; copper; vias; holes; saved fills; silkscreen texts and pictures; parts; nets; pads of the parts that the file carries.
- [DipTrace](diptrace.md): `.dipxml`: outline; cutouts; stack; copper; vias; drills; saved pours; parts; nets; silkscreen; texts; solder mask.

We compare their neutral-model items in the [reader coverage table](coverage.md).

These are the formats listed in [our main README](../../README.md#formats).
We use four labels in the tables:

| Label | What we mean |
|---|---|
| Read exactly | We retain the saved values or geometry for the listed cases. This does not promise an identical rendering of every board. |
| Approximated | We draw an approximation, infer a value, or have a measured difference from the named reference. |
| Noted and left out | We leave this out and report it in the conversion notes. |
| Not read | We do not retain this information. A separate note is not established for every field. |

Our comparisons with vendor exports (KiCad, Altium, Gerber, Eagle, and tscircuit) were withdrawn, because the tool that ran them depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools. Rows that need them say "No measured bound now".

We link each claim to its evidence. A test tolerance is a limit checked by a
test, not a measured worst difference. “No measured worst difference” means we
have no published maximum for that feature. We do not turn a drawing tolerance
into a manufacturing accuracy claim. “No measured bound now” means a comparison was withdrawn, or never made.

For package options and conversion notes, see the
[package description](../../README.md#module-interface). We show outer copper by
default; `--copper all` also includes inner copper. We use standard replacement
bodies by default where applicable; `--bodies file` keeps the board's own usable
bodies, and `--bodies none` places no bodies at all. The [standard-body description](../../README.md#standard-bodies)
explains this choice. Check the notes and missing-model report before relying
on a component envelope.
