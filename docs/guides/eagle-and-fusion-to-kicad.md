# From an Eagle or Fusion Electronics board to KiCad

You start with a `.brd` file and end with a KiCad 10 board. If you have never used a terminal,
follow steps 1 to 5 of [From an Altium board to KiCad](altium-to-kicad.md), and use your `.brd` file
and the command below.

## Save the board file

You need the board, not the schematic. Its file name ends in `.brd`.

- **Eagle 6 to 9:** use the `.brd` file as Eagle saved it.
- **Eagle before version 6:** those files have another form that we can't read. Open the board in
  Eagle 6 or later, and save it again.
- **Fusion Electronics:** export the board as an Eagle `.brd` file. The Fusion project file itself
  can't be converted.

The board comes from the `.brd` file. A schematic (`.sch`) of the same name beside it is read only for
the [board data](../board-data.md) file, to name the pins of parts. A rules file (`.dru`) isn't used:
the rules that we carry over are the ones saved inside the `.brd` file.

## Convert it

Windows:

```powershell
.\dutchman-electronics.exe convert board.brd --to kicad --out board.kicad_pcb --notes
```

Mac and Linux:

```sh
./dutchman-electronics convert board.brd --to kicad --out board.kicad_pcb --notes
```

Keep `board.kicad_pro`, `board.kicad_dru`, and the folder `3dmodels` with the board when they are
there. You may also get `board.board-data.json`, which says what the connectors and controls do. KiCad
doesn't need it.

## Fill the zones again

An Eagle file holds the outline of each polygon, not its copper. We work out the copper and save it
with the board. Most polygons become KiCad zones that you can fill again.

1. Before you change anything, look at the filled copper and compare it with your board in Eagle or
   Fusion.
2. In KiCad, choose Edit → Fill All Zones, or press B.
3. Run Inspect → Design Rules Checker, and look at the tab with the unconnected items.

The two fills can differ a little, because KiCad computes its own. These things are different from
Eagle in both:

| In your board | In the new board |
|---|---|
| Thermal connections | Solid copper up to the pad. That is harder to solder by hand. To get thermals, change the pad connection in the zone's properties and fill again |
| A hatched polygon | A solid area. It stays fixed copper, and filling again doesn't change it |
| A cutout polygon | Not applied. Copper can cover an area that should stay free. The note names the layer |
| Different clearances for different things | The polygon keeps the largest saved copper clearance from everything |

Some polygons can't be filled again and stay fixed copper. This happens when two polygons of
different nets and the same rank overlap or come too close, and when a new fill could lose a
connection. [The Altium guide](altium-to-kicad.md#7-check-the-pours-first)
says what fixed copper means.

## Narrow necks

A neck is a place where the copper of a zone gets narrow, such as between two rows of pads.

KiCad leaves out copper that is narrower than the zone's minimum width. If a large area hangs on one
narrow neck, that area can lose its connection, and KiCad can then remove it. To prevent this, we set
the zone's minimum width a little below the narrowest neck that joins wide copper. We never go below
the board's smallest copper width.

For each net and layer, the report says which minimum width the zone got. When it is less than in
your polygon, look at that place:

1. Find the narrow copper in the zone.
2. If it carries current, make it wider, or add a track or a via beside it.
3. If your board maker can't make copper that narrow, raise the minimum width in the zone's
   properties. Fill again, and run the design rule check.

## Set these rules again

The new board keeps the names of your net classes and the nets in them. It also keeps the distance
of copper from the board edge, and the copper clearance when it is the same for everything. When your
board has several clearances, KiCad checks the smallest one, and a note says so.

These don't come along. The report names them. Look up each one in your board's design rules in Eagle
or Fusion, and set it under File → Board Setup in KiCad:

| In your board | Where in Board Setup |
|---|---|
| `msWidth`, which we take for the smallest copper width | Constraints |
| `msDrill`, `mdDrill`, and `mdViaViaSameLayer`. We have no test board that confirms what they do, so we don't use them | Constraints, by what the rule says in Eagle or Fusion |
| Width, drill, and clearance of each net class | Net Classes |
| A larger clearance between two kinds of copper, such as pads and vias | Custom Rules |

Without them, the design rule check uses other numbers than your board does. The
[KiCad manual](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#configuring_design_rules) explains
each page.

## Also look at these

- **Keepout and restrict layers (39 to 43)** are left out. Draw rule areas in their place.
- **Milling (layer 46):** the drawings come along, but they cut nothing. If the board needs those
  cuts, draw them on `Edge.Cuts`.
- **3D models** that Fusion keeps in its cloud aren't in the `.brd` file, so they are missing.
- **Thickness:** when the file states none, we take 1.6 mm. The report says so.
- **Text in the fixed font** is left out. Type it again.

Then go through [the ten checks](check-a-converted-board.md).
