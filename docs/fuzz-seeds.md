# Which board reaches which record

`fuzz/seed.sh` gives each fuzz target our own CC0 boards as starting points. A fuzzer changes what
is in a file, and it seldom invents a new kind of record, so each kind that `convert` reads needs a
seed that holds it. This table names the smallest one, or the one with the most of that kind.

`convert` reads more than a package does. The targets run that read (`read_with_mechanical`,
`read_for_design`, `read_set_for_design`, `read_design`) after the plain one. Eagle, IPC-2581, and
ODB++ have one read for both.

| Format | Record | Target | Seed |
|---|---|---|---|
| Altium | design rules, classes, copper of every kind | `altium_pcbdoc`, `altium_records` | `plane-polygon-connect`, `small-board` |
| Altium | drawings on the mechanical layers | `altium_pcbdoc`, `altium_records` | `mechanical-layers`, `mech-layer-kinds` |
| Altium | embedded 3D models | `altium_pcbdoc`, `altium_records` | `two-step-models`, `shared-step-model` |
| Altium | linked 3D models | `altium_pcbdoc`, `altium_records` | `linked-model/one-linked-step-resistor` |
| Altium | texts that name parameters | `altium_pcbdoc`, `altium_records` | `special-strings`, `param-project/param-board` |
| Altium | embedded fonts | `altium_pcbdoc` | `one-dejavu-italic-text` (over the cap) |
| Altium | differential pairs, dimensions | `altium_records` | made by `seed_readers.py`: no board of ours holds one |
| KiCad | dimensions | `kicad_pcb` | `k10-dims-tables`, `k10-dimension-arrows` |
| KiCad | tables, barcodes, groups, images | `kicad_pcb` | `k10-dims-tables` |
| KiCad | part fields, marks, and parts that are not placed | `kicad_pcb` | `k10-marks`, `k10-dnp` |
| KiCad | component classes | `kicad_pcb` | `component-classes` |
| KiCad | net classes, minimums, and pair widths of a project | `kicad_pcb` | `k10-project-rules.kicad_pro` |
| KiCad | net classes in a KiCad 5 board | `kicad_pcb` | `k5-board` |
| KiCad | embedded and linked 3D models | `kicad_pcb` | `k10-embedded-models`, `k10-model-links` |
| KiCad | zones with arcs, zone settings, keepouts, teardrops | `kicad_pcb` | `k10-zone-arcs`, `k10-zone-settings`, `k10-zone-layers` |
| KiCad | drawings on every layer, text boxes | `kicad_pcb` | `fab-layers`, `k10-text-box` |
| KiCad | text variables | `kicad_pcb` | `k10-text-vars` |
| KiCad | embedded fonts | `kicad_pcb` | `embedded-font-probe` (over the cap) |
| Eagle | attributes of parts, classes, design rules, variants | `eagle_brd` | `f12-design-rules`, `f11-schematic` |
| Eagle | pours, blind vias, and buried vias | `eagle_brd` | `f06-polygon`, `f09-blind-buried` |
| Gerber | part data fields, paste, fabrication drawings, and assembly drawings | `gerber_set`, `design_archive` | `design-set` |
| Gerber | whole sets with a job file, drills, slots, and nets | `design_archive` | `kicad-all-features`, `altium-all-features`, `kicad-oval-drills` |
| Gerber | step and repeat | `gerber_set` | `step-and-repeat`, made by `seed_readers.py`: no board of ours holds one |
| ODB++ | parts, drills, slots, drawings on every layer | `odbpp` | `k10-fab-cases` |
| ODB++ | via protection, blind vias, and buried vias | `odbpp` | `k10-via-fill`, `k10-via-tenting-spans` |
| IPC-2581 | part fields, slots, paste, drawings | `ipc2581` | `k10-fab-cases` |
| IPC-2581 | via protection, cutouts | `ipc2581` | `k10-via-fill`, `k10-outline-shapes` |
| IPC-2581 | an approved vendor list, curved steps of outlines and lines | `ipc2581` | `vendor-list`, `curved-steps`, made by `seed_readers.py`: no board of ours holds one |
| Circuit JSON | courtyards, fabrication notes, paste, cutouts, pours | `tscircuit_json` | `feature-sweep` |
| Circuit JSON | part numbers and linked 3D models | `tscircuit_json` | `components` |
| Circuit JSON | a panel of boards | `tscircuit_json` | `panel` |
| Circuit JSON | keepouts, notes, copper text | `tscircuit_json` | made by `seed_readers.py`: no board of ours holds one |

When a reader learns a new kind of record, add a seed that holds it and a row here.

## Two targets that reach deeper

- `altium_records` takes the streams of a `.PcbDoc` and builds the container around them. A change in
  a whole file mostly breaks its container, and then no record is read. Each stream is one byte for
  its path (its place in `STREAMS`), a little-endian u32 length, and the bytes.
- `design_archive` gives a whole Gerber set in a ZIP, a tar, or a gzip-compressed tar to the function
  that `convert` calls, so the archive readers and their limits run too.

The cap of 200,000 bytes keeps a run fast. Two boards over it are the only ones of ours with an
embedded font; `put_large` in `fuzz/seed.sh` lets them be three times as large.
