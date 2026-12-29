# Check a converted board in KiCad

Ten checks for a board that you converted to KiCad 10. Do them before you change anything, and always
before you order the board. Keep the board open in the program it came from, to compare the two.

Each menu below is named as in the
[KiCad 10 manual](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html). The link in each check leads to
the place that describes it.

## 1. Size and layers

Open Inspect → Show Board Statistics. Compare the width, the height, and the numbers of parts, pads,
and vias with your original. Then open File → Board Setup and compare the number of copper layers and
the board thickness on the page Physical Stackup.

The number of parts can be a little higher, because pads and 3D bodies that belong to no part sit in
added stand-in parts.

Manual: [Board Statistics](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#board-statistics),
[Physical stackup](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#physical_stackup)

## 2. Outline and cutouts

In the Layers tab of the Appearance panel, hide all layers but `Edge.Cuts`. The outline must be closed,
and every cutout must be there. Look also for milling drawings that lie on another layer: they cut
nothing.

Manual: [Layer controls](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#layer_controls)

## 3. Holes

In the Board Statistics window, open the tab Drill Holes. It lists each kind of hole with its size,
its plating, and how many there are. Compare the list with your original. Look mainly for square holes,
which are left out, and for holes that are plated in one program and unplated in the other.

Manual: [Board Statistics](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#board-statistics)

## 4. Copper, one layer at a time

Click a copper layer in the Layers tab, and press Ctrl+H until the other layers are hidden. Compare the
pours and the tracks with your original. Do this for every copper layer.

Manual: [Layer controls](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#layer_controls)

## 5. Zones, before and after filling

First find out what you have. A KiCad zone has a clearance and a minimum width among its properties.
A pour from Gerber, IPC-2581, or ODB++, and some pours from Altium, are fixed copper shapes without them, and filling
doesn't change it.

If the board has zones, press B to fill them all. Compare the copper with what you saw in check 4, mainly at
narrow places. If something got worse, undo it.

Manual: [Working with zones](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#working-with-zones),
[Zone properties](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#zone-properties)

## 6. Limits and net classes

Open File → Board Setup. Compare the pages Constraints and Net Classes with the rules of your original,
and with the limits of your board maker. A limit can be a size that we measured on your board, not a
rule that somebody chose. The report says so when it is.

Do this before check 7. The next check is only as good as these numbers.

Manual: [Constraints](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#board-setup-constraints),
[Net classes](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#board-setup-net-classes)

## 7. The design rule check

Open Inspect → Design Rules Checker, and run it. Look at the unconnected items first, then at shorts and
clearances.

- **Unconnected items:** compare them with your original. A connection that is complete there and open
  here is a mistake of the conversion. Please [tell us](questions.md#19-what-should-i-send-when-something-is-wrong).
- **A short:** see whether the report names it under `In the source file itself:`. Then it was in your
  original.
- **Differences between a part and its library:** the parts come with the board, and not from a KiCad
  library, so these don't show a mistake.

Manual: [Design rules checking](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#design-rule-checking)

## 8. A few nets

Pick three nets that matter, such as ground, the main supply, and one fast signal. Open
View → Panels → Net Inspector, and double-click each net to highlight it. Compare its way over the
board with your original.

Manual: [Net inspector](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#net-inspector)

## 9. Texts, and pin 1

Show only the silkscreen layers. Read every text: is it there, does it fit, and does it stay off the
pads? A font that isn't on your computer looks different. Then check the pin 1 marks of the ICs and the
polarity marks of diodes and capacitors. Do the same for texts on copper, which can be left out.

Manual: [Text objects](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#text-objects)

## 10. The 3D view

Open View → 3D Viewer, or press Alt+3. Look at both sides. Is each part on the right side, turned the
right way, and at the right height? A part without a 3D model isn't a mistake in the copper: the file
had none, or the report says why it is missing.

If all models are missing, see whether the folder `3dmodels` is still beside the board.

Manual: [3D Viewer](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#threed-viewer)

## Before you order

Make the Gerber files from the new board, and compare them with Gerber files from the original, layer by
layer. Say yourself which vias have to be filled, capped, or plugged, when the report says that the new
file doesn't.
