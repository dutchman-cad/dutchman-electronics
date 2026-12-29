# IPC-2581 and ODB++

Both formats hold a whole board for the board maker, in one file or one job. They say more than Gerber
files: parts, pads, and nets keep their names. Use them when you don't have the design file.

We have tested them with boards that KiCad 10 exported. We haven't tested files from other programs,
so check those with more care.

## Export them from KiCad

Open the board in KiCad's PCB editor.

**IPC-2581**

1. Choose File → Fabrication Outputs → IPC-2581 File (.xml).
2. Leave Units as it is: we read millimeters and inches.
3. Set Version to C. We also read version B, but our exports omit slot locations in that version.
4. Turn Compress output off.
5. Export.

**ODB++**

1. Choose File → Fabrication Outputs → ODB++ Output File.
2. Leave Units as it is: we read millimeters and inches.
3. Choose none, ZIP, or TGZ as the compression format. With none, the result is a folder.
4. Export.

The KiCad manual shows both windows: [IPC-2581](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#ipc-2581-export)
and [ODB++](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#odb-export).

Version 0.5.0 refuses both formats in inches and IPC-2581 files of version B: update the
program, or export version C in millimeters.

## Convert them

If you have never used a terminal, follow steps 1 to 3 of
[From an Altium board to KiCad](altium-to-kicad.md) first.

An IPC-2581 file on Windows:

```powershell
.\dutchman-electronics.exe convert board.xml --to kicad --out board.kicad_pcb --notes
```

An IPC-2581 file on a Mac or Linux:

```sh
./dutchman-electronics convert board.xml --to kicad --out board.kicad_pcb --notes
```

For ODB++, name the ZIP file, the TGZ file, or the folder of the job instead of `board.xml`:

```sh
./dutchman-electronics convert board-odb.zip --to kicad --out board.kicad_pcb --notes
```

`--to tscircuit --out board.circuit.json` writes a Circuit JSON file instead.

## What is read

| Read | Not read |
|---|---|
| Outline, cutouts, and thickness | Texts that you can edit: letters are drawn as lines |
| Copper layers, their order, and their thickness | Zones: their copper is there as fixed shapes |
| Tracks and arcs with their nets | Design rules and net classes |
| Vias: through, blind, and buried | 3D models |
| Pads with their numbers, nets, and holes | For IPC-2581, materials of the layers between the copper |
| Parts with their names, places, and values | Order data of the parts list |
| Silkscreen, mask openings, and solder paste | |
| Courtyard, assembly, and other documentation drawings, and the outlines of packages | |

The report counts what was in the file and isn't in the new board. When a note says that a missing
piece can open a net, look at that net first.

Then go through [the ten checks](check-a-converted-board.md).
