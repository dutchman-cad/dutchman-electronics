# From Gerber files to KiCad

Gerber files are what a board maker gets: one picture for each layer, and lists of holes. From them
you get a board in KiCad that you can look at, measure, and compare. It isn't the original design.
When you have the design file itself, convert that instead.

If you have never used a terminal, follow steps 1 to 3 of
[From an Altium board to KiCad](altium-to-kicad.md) first.

## Which files belong in the folder

Put the files of **one** board into one folder, and nothing else. Or leave them in the ZIP file that
you would send to the board maker.

| File | Needed? | What it gives |
|---|---|---|
| Copper layers | Yes | All copper |
| Outline (its name may be profile or `Edge_Cuts`) | Yes | The board's shape |
| Drill files (`.drl`, `.TXT`) | Yes, all of them | Holes, slots, and vias |
| Solder mask and silkscreen | If you have them | Mask openings and printing |
| Solder paste | If you have it | Paste openings |
| Job file (`.gbrjob`) | If you have it | Thickness, layer stack, finish, and colors |
| Component layers (Gerber X3) | If you have them | Parts with their names, places, and values |
| Placement file (`.pos`, or `.csv`) | If you have it and no component layers | Parts with their names, places, and values |
| Test netlist (IPC-D-356) | If you have it and the Gerber files name no nets | Net names, and the pads of parts |

A `.csv` placement file must state its unit. We have tested both files only as KiCad 10 writes them.
Parts lists aren't read.

If you can export the files again from KiCad 10, choose File → Fabrication Outputs → Gerbers, and
turn these options on:

- Generate Gerber job file
- Use extended X2 format
- Include netlist attributes

Export the holes with the Generate Drill Files button in the same window, into the same folder. The
[KiCad manual](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#plotting_options) explains each
option.

## Convert the folder

In this example, the Gerber files are in a folder named `gerber` inside your `convert` folder.

Name one file of the folder in the command. The program finds the others. Take the job file if there
is one, or else any copper layer. Write the new board into another folder, so that the two sets of
files don't mix.

Windows:

```powershell
New-Item -ItemType Directory kicad
.\dutchman-electronics.exe convert gerber/board-job.gbrjob --to kicad --out kicad/board.kicad_pcb --notes
```

Mac and Linux:

```sh
mkdir kicad
./dutchman-electronics convert gerber/board-job.gbrjob --to kicad --out kicad/board.kicad_pcb --notes
```

A ZIP file works the same way:

```sh
./dutchman-electronics convert fab.zip --to kicad --out kicad/board.kicad_pcb --notes
```

If the ZIP file holds more than one board, the program lists what it found and asks you to choose. Add
`--entry` and the name of one file of your board, such as `--entry board-job.gbrjob`.

## With and without attributes

Newer Gerber files say in words what they are: which layer, which net, and which pad. These words are
called attributes (Gerber X2 and X3). Older files are only pictures.

| | With attributes | Without attributes |
|---|---|---|
| Which file is which layer | The file says it | We go by the file name, and a note lists each file that we named this way. **Check that list** |
| Net names | The real names, when the netlist attributes were on | From a test netlist, if there is one. Otherwise copper that touches is one net, named `Net-1`, `Net-2`, and so on |
| Pads of parts | With part name and pad number | Pads of no part, or filled shapes |
| Plated or unplated holes | The file says it | Read as unplated, unless the file or its name says otherwise (`-PTH` and `-NPTH`). A warning names the file |

We know the file names that KiCad and Altium give, and endings such as `.gtl`. When no file is known to
be the outline, we take a `.gko` file (the keep-out layer) for its name, else the only drawing whose lines run around all of the copper, and a note names it. Small gaps in an outline that the width of its line covers
(at most 0.2 mm) are closed, and a note says how many. If no copper layer can
be told from the names, nothing is converted, and the message asks you to rename the files:

| Layer | Ending |
|---|---|
| Top copper | `.gtl` |
| Inner copper, from the top | `.g1`, `.g2`, and so on |
| Bottom copper | `.gbl` |
| Top and bottom solder mask | `.gts` and `.gbs` |
| Top and bottom silkscreen | `.gto` and `.gbo` |
| Outline | `.gm1` |
| Outline, when no other file is it | `.gko` |

A wrong plating matters: an unplated hole doesn't join the copper of two layers, so a net can fall
apart. If a warning says that a file with plated holes was read as unplated, rename it so that its name
ends in `-PTH`, such as `board-PTH.drl`, and convert again.

## What can't come back

Some things aren't in Gerber files at all, so no program can read them from there:

- **Tracks.** A track is a filled shape now. You can't drag it or change its width.
- **Zones.** The copper is there as fixed shapes.
- **Texts.** They are drawn, but you can't edit them. Silkscreen strokes are lines and arcs that you
  can edit, but not as letters.
- **Design rules, net classes, and variants.**
- **3D models.**
- **The thickness,** when there is no job file.
- **Part names and pad numbers,** when no file carries them: no attributes, placement file, or test
  netlist.

One thing that is in the files also stays behind: a square plated hole is left out, with a note. The
files don't say whether vias are filled, capped, or plugged, so the new board doesn't
either.

## Check the result

1. Compare the size of the board and the number of copper layers with your order.
2. Look at each layer: is top on top, and are the inner layers in the right order?
3. If the nets have names such as `Net-1`, two nets that touch in the pictures are one net here. A
   short can't be found this way.

Then go through [the ten checks](check-a-converted-board.md).
