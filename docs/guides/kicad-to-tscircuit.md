# From a KiCad board to tscircuit

You start with a `.kicad_pcb` file and end with a Circuit JSON file (`.circuit.json`), the board file
that tscircuit's tools use. You get a finished board to look at or to work with as data. You don't
get tscircuit source code (`.tsx`), and you don't get a schematic.

If you have never used a terminal, follow steps 1 to 3 of
[From an Altium board to KiCad](altium-to-kicad.md) first.

## Before you convert

1. Open the board in KiCad.
2. Choose Edit → Fill All Zones, or press B. The file gets the saved copper of each zone. A zone
   that isn't filled is left out.
3. Save the board.
4. Keep the project file (`.kicad_pro`) and the folder with your 3D models beside the board.

## Convert it

Windows:

```powershell
.\dutchman-electronics.exe convert board.kicad_pcb --to tscircuit --out board.circuit.json --notes
```

Mac and Linux:

```sh
./dutchman-electronics convert board.kicad_pcb --to tscircuit --out board.circuit.json --notes
```

You get:

| File | What it holds |
|---|---|
| `board.circuit.json` | The board |
| `board.circuit.json.notes.json` | Every note, in full |
| `board.board-data.json` | What the connectors and controls do ([board data](../board-data.md)), when the board has any |
| `3dmodels` | The 3D models as STEP files, when the board has any that we can read |

Keep the folder `3dmodels` beside the `.circuit.json` file, which links the models by a path from its
own folder. A tscircuit tool must run in that folder, or be told where it is. A viewer in a web
browser doesn't find them.

## What arrives

The outline, tracks, vias, pads, zone copper, net names, parts with their values and places,
silkscreen, solder mask openings of pads, solder paste, and STEP models.

## What the file can't hold

The report has a line for each kind of thing below that your board uses.

| In KiCad | In the Circuit JSON file | How you notice |
|---|---|---|
| Zone outlines and zone settings | Only the saved copper, as fixed shapes | Zones are in the report as `(simplified)`. Copper doesn't adapt to changes |
| Net classes, board minimums, and design rules | At most one track width for the whole board | Nothing checks your clearances. The report counts them |
| Custom rules (`.kicad_dru`) | Nothing | A note names the file |
| More than eight inner copper layers | Copper on the layers below the eighth is left out | A note names the layers and the nets that lose copper |
| Layer names, and the sheets of the stackup | Only top, bottom, and inner 1 to 8, with the total thickness | `layer details` and `sheets of the layer stack` in the report |
| Drawings on layers without a side, such as `Dwgs.User` | Nothing | The drawing is missing. Its layer is in the report |
| Design variants | The board without variants | `assembly variants` in the report |
| Fields of a part, besides its value, footprint, and manufacturer part number | Nothing | The report counts them |
| Fonts, pen width, bold, and italic | tscircuit's own font | Letters look different |
| Filling, capping, plugging, and covering of single vias | At most that every via is plugged | A note names each setting that a via loses |
| A keepout that doesn't keep out both vias and pours, or that keeps out only parts or only pads | Nothing | `keepouts` in the report |
| The library in front of a footprint's name | Nothing | `component footprint` in the report |
| Square plated holes | Nothing: the pad is left out | The pad is in the report. Look at each one |
| Locks | Nothing | The report counts them |

Arcs in tracks and outlines become short straight lines. They are at most 0.0001 mm from the arc,
and the report calls them `(approximated)`.

## Missing 3D models

We take models that are embedded in the board, and STEP files that the board links by their place, such
as `${KIPRJMOD}/models/part.step`. We don't take models from KiCad's own library, and we don't search
your folders. Those parts have no 3D model in the result, and a note names them.

To bring a library model along:

1. Copy its STEP file into a folder beside your board, such as `models`.
2. In KiCad, open the part's properties, and point its 3D model at that copy.
3. Save the board, and convert again.

## Don't use --strict here

With `--strict`, nothing is written when anything is lost. Circuit JSON has no place for so many
things that almost every real board is refused. Read the report instead:
[Reading the report](reading-the-report.md).
