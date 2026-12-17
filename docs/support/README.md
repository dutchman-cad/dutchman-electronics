# What we read from a board

We make a mechanical view of your board. Choose your file format:

- [IPC-2581](ipc2581.md): measured revision C outline, cutouts, stack, and initial copper/drills, in progress.
- [ODB++](odbpp.md): a folder or ZIP of an uncompressed export; detection and the layer listing only so far.
- [KiCad](kicad.md): `.kicad_pcb`, KiCad 6 through 10 ([header versions](../../crates/kicad-pcb/README.md)).
- [Altium](altium.md): `.PcbDoc` and `.PrjPcb`.
- [tscircuit](tscircuit.md): `.circuit.json` and `.tsx`.
- [Gerber](gerber.md): a folder, ZIP, tar, or gzip-compressed tar archive of Gerber X2 and X3 fab outputs (`.gbrjob`, `.gbr`) with Excellon drill files.
- [Eagle / Fusion Electronics](eagle.md): Eagle 6–9 XML `.brd`: outline; copper stack; copper; drills; vias; placed parts; silkscreen; layer listing and explicit layer mapping; rule-derived and explicit solder mask openings; approximate stroke text and counted cloud-only 3D links (no model assets).

These are the formats listed in [our main README](../../README.md#formats).
## File-kind inventory counts

We count the file-kind inventories merged into `main`, rather than the feature
summaries below. Each inventory row counts once, including a row that groups
several names; rows in different contexts count separately. These are kinds of
content, not numbers of objects or a percentage of the format specification.
We do not borrow counts from inventories that have not merged yet.

| Format table | Kinds on test boards | Read | Read in part | Noted as dropped | Skipped |
|---|---|---|---|---|---|
| [Altium](altium.md) | Inventory not on main yet | | | | |
| [KiCad](kicad.md) | Inventory not on main yet | | | | |
| [Gerber](gerber.md) | Inventory not on main yet | | | | |
| [tscircuit](tscircuit.md) | Inventory not on main yet | | | | |
| [Eagle / Fusion Electronics](eagle.md) | Inventory not on main yet | | | | |
| [IPC-2581](ipc2581.md) | Inventory not on main yet | | | | |
| [ODB++](odbpp.md) | Inventory not on main yet | | | | |

We update each pending row when its file-kind inventory merges. The
`support_index` test recounts inventory rows and checks these totals. It treats
“Noted” as “Noted as dropped.” Feature-summary labels are separate:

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

ODB++: Started. We recognize a job folder or ZIP and list its layers; no geometry is read yet.

IPC-2581: In progress. We read measured revision C millimeter exports: board profile, cutouts, and ordered physical layer thicknesses. Other elements receive counted loss notes.
