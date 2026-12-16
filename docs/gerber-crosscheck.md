# Gerber crosscheck

We compared fabrication Gerbers that KiCad 10.0.8 exports for our 20 original CC0 fixtures with the same boards read by our KiCad reader. We use KiCad as an executable only and use no KiCad source code.

Not measured now: the comparison tool that produced the area, boundary-distance, and PASS/FAIL tables in this page was removed, because it depended on OpenCascade and Shapely, which this project no longer uses. We withdrew those tables and every number that came from them. Independent STEP checks will return later using SolidCraft's own tools.

What stays below is what the Gerber reader does and why. These rules are in the reader and are tested by its own regressions.

## Reader rules

### Drills and copper

We read `TF.FileFunction,MixedPlating` and take plating from each tool's `TA.AperFunction`: both component and via drills, including plated and unplated G85 slots. A tool without plating in a mixed file leaves its holes out with a note. The regression snippets are original hand-written CC0 text. We represent through drills as hole-only pads and keep partial-depth spans.

We cut laminate and legend ink at every physical drill and slot at its nominal size, and copper at the bore the fabricated board has: the nominal drill when unplated, and the plated bore when plated. We use the same rules as for a KiCad board. A plated pad's bore is its drill less the assumed 0.025 mm lining on every side (0.75 mm for a 0.8 mm drill; a slot loses the same on each side). A via's bore is a fixed reader value for a 0.4 mm drill. A round plated hole whose drill tool says `ViaDrill`, or that stops short of a face, reads as a via; a drill file that says neither gives it the pad's lining. Vias add no copper of their own: copper comes from the layer images. We keep nominal drill sizes in the board model, laminate, and plating tubes, and the existing note about the assumed lining, since a Gerber set gives no plating thickness.

We take mask openings and legend ink from their own images, without inventing mask openings or clipping ink at them. We retain a 0.0005 mm drawing chord tolerance and 0.0001 mm simplification tolerance for fabrication artwork.

### Inner copper

We name inner copper from X2 stack position: `Copper,L2,Inr` becomes `In1.Cu`, not the export filename.

### Mask

When we combine multiple mask coats we apply closing with a 0.0001 mm radius, so complementary coat edges that differ by a few hundred-thousandths of a millimeter do not leave narrow partition seams. A regression keeps a real 0.2 mm hole open. We clip copper and finish to the board outline, and we keep drill notches in the exterior outline; interior holes are not the clipping domain.

### Silkscreen: ink over holes

The Gerber already holds plotted ink, so we preserve it at mask openings instead of applying the default mask-clipping policy a second time. A fab drills after printing, so we cut the ink at every drill and slot, plated or not, including drills under tented mask. Whatever else the legend file draws stays, including any mask subtraction the exporter already made. We also keep the small pieces a drill leaves of a stroke, so they do not fall under the general 0.001 mm² sliver cutoff. We preserve the Gerber strokes rather than substituting the KiCad reader's fitted text outlines.

### Substrate and laminate

We filter non-solid coating sheets before selecting the reference substrate, and we keep strict non-solid rejection for other body comparisons. The regression writes a real STEP assembly with a solid and a planar coating, checks strict rejection, then selects the solid with coating filtering enabled.

We keep the drill at isolated vias in our substrate and do not fill holes to match a reference. Through vias in a KiCad package's laminate sheet can leave material under tenting, while the Gerber laminate has the physical drills; blind drills cut only the top laminate and buried drills cut neither outer face.

## Drawing budget

We counted the original `bezier-step` silk export's 6,993 straight draws in
Rust, using the original writer's stadium point-charge calculation. They
request **253,291 points** against a **200,000-point** budget, reproducing
**1,475 omitted areas** and 29 unused budget points exactly. The repeated round
ends spend points without adding visible geometry.

We union dense dark artwork before handing areas to the writer. We cap this
preprocessing at an estimated two million tessellation points; larger work
retains exact areas for the writer's existing budget and loss notes. We do not
raise the 200,000-point drawing budget. Regressions check redundant overlapping
strokes and the bounded fallback.

Emitted points are counted after final simplification; they are not the original stadium charges.
