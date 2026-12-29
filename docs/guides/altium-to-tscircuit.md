# From an Altium board to tscircuit

You start with a `.PcbDoc` file and end with a Circuit JSON file (`.circuit.json`), the board file
that tscircuit's tools use. You don't get tscircuit source code (`.tsx`), and you don't get a
schematic.

If you have never used a terminal, follow steps 1 to 3 of
[From an Altium board to KiCad](altium-to-kicad.md) first.

## Convert it

Update the pours in Altium and save the board first. The new file gets the copper as it was saved.

Windows:

```powershell
.\dutchman-electronics.exe convert board.PcbDoc --to tscircuit --out board.circuit.json --notes
```

Mac and Linux:

```sh
./dutchman-electronics convert board.PcbDoc --to tscircuit --out board.circuit.json --notes
```

If you have the project file (`.PrjPcb`), copy it into the same folder, and keep the board's own file
name. The texts on the board then get the project's parameters.

You may also get `board.board-data.json`, which says what the connectors and controls do
([board data](../board-data.md)).

Keep the folder `3dmodels`, when there is one, beside the `.circuit.json` file. A tscircuit tool must
run in that folder, or be told where it is, to find the models.

## What arrives

The outline, tracks, vias, pads, pours, and planes as copper, net names, parts with their values and
places, silkscreen, solder mask openings of pads, solder paste, and 3D models. A part that has only a
simple body in Altium, an outline with a height, gets a STEP file that we make.

## What the file can't hold

The report has a line for each kind of thing below that your board uses.

| In Altium | In the Circuit JSON file | How you notice |
|---|---|---|
| Pour settings | Only the saved copper, as fixed shapes | Copper doesn't adapt to changes |
| Net classes, component classes, and differential pairs | Nothing | The report counts and names them |
| Design rules | At most one preferred track width for the whole board | Nothing checks your clearances. The report counts the rules |
| More than eight inner copper layers | Copper on the layers below the eighth is left out | A note names the layers and the nets that lose copper |
| Layer names, and the sheets of the layer stack | Only top, bottom, and inner 1 to 8, with the total thickness | `layer details` and `sheets of the layer stack` in the report |
| Mechanical layers without a side | Nothing | The drawings are missing. The layer is in the report |
| Assembly variants of the project | The board without variants | `assembly variants` in the report |
| Fonts, pen width, bold, and italic | tscircuit's own font | Letters look different |
| Square plated holes | Nothing: the pad is left out | The pad is in the report. Look at each one |
| Filling, capping, plugging, and covering of single vias | At most that every via is plugged | A note names each setting that a via loses |

Arcs in tracks and outlines become short straight lines. They are at most 0.0001 mm from the arc,
and the report calls them `(approximated)`.

Some things are already lost when we read the Altium file, whatever you convert to: what a keepout
keeps out, most lines of dimensions, and the design rules that we cannot read. The table at the end
of [From an Altium board to KiCad](altium-to-kicad.md#what-to-do-about-the-notes-youll-see-most) lists
them.

## Check these three things

1. **The parts.** Compare the number of parts and a few places with your board in Altium.
2. **The pads named in the report.** A pad that is left out can't be soldered.
3. **The nets named in the report.** On a board with more than ten copper layers, a net can lose the
   copper that joined its pads.

`--strict` writes nothing when anything is lost. Almost every real board loses something on the way
to Circuit JSON, so leave that option out, and read the report instead:
[Reading the report](reading-the-report.md).
