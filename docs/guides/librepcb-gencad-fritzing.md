# LibrePCB, GenCAD, and Fritzing

You end with a KiCad 10 board. Each of these three leaves something out, so read its part below before
you use the result. If you have never used a terminal, follow steps 1 to 3 of
[From an Altium board to KiCad](altium-to-kicad.md) first.

Your file is only read. On Windows, type `.\dutchman-electronics.exe` where the commands say
`./dutchman-electronics`. `--to tscircuit --out board.circuit.json` writes a Circuit JSON file instead.

## LibrePCB

Name the project's folder, its `.lpp` file, or a `.lppz` archive. Here the folder is `my-project`:

```sh
./dutchman-electronics convert my-project --to kicad --out board.kicad_pcb --notes
```

If the project has several boards, the message lists them. Add `--board` and one name.

| Read | Not read |
|---|---|
| Outline, cutouts, and thickness | 3D models |
| Parts, pads, and nets | The schematic and the symbols |
| Traces and vias | The copper of planes: the file doesn't hold it |
| Silkscreen, mask openings, paste, courtyards, and documentation drawings | Design check limits and net class limits |
| Planes as zones that aren't filled, and keepout zones | |

After opening the board in KiCad, press B to fill the zones, then run the design rule check. More:
[LibrePCB support](../support/librepcb.md).

## GenCAD

GenCAD 1.4 is a `.cad` file that many layout programs can export. We have tested only files from
KiCad 10, so check a file from another program with more care.

```sh
./dutchman-electronics convert board.cad --to kicad --out board.kicad_pcb --notes
```

| Read | Not in the file, or not read |
|---|---|
| Outline and cutouts | Thickness: we take 1.6 mm and say so |
| Pads, tracks, and vias | Copper pours and copper drawings |
| Parts with names, footprints, values, and places | Silkscreen, solder mask, and paste |
| Nets of pads, tracks, and vias | 3D models and the texts of parts |

A file from KiCad 10 also has some errors that nobody can undo, such as a slot that is read as a round
hole. More: [GenCAD support](../support/gencad.md).

## Fritzing

Name the `.fzz` file, or a plain `.fz` file.

```sh
./dutchman-electronics convert sketch.fzz --to kicad --out board.kicad_pcb --notes
```

**Pads of parts from Fritzing's own library are missing**, because the file doesn't hold them. Such a
part keeps its name, place, and side, and a note counts them. Don't order a board before you have
looked at every part.

| Read | Not in the file, or not read |
|---|---|
| Outline, and cutouts of a shaped board | Thickness: we take 1.6 mm and say so |
| Traces, vias, holes, and saved copper fills | Solder mask and solder paste |
| Parts, and the pads of parts that the file carries | Pads of library parts |
| Nets from the stated connections | Printed names of parts |

If a sketch holds several boards, only the largest is read. More: [Fritzing support](../support/fritzing.md).

## Then

Read [the report](reading-the-report.md), and go through [the ten checks](check-a-converted-board.md).
