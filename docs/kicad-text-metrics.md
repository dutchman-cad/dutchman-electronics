# KiCad 10.0.8 stroke-font text metrics (observed)

We measured `kicad-cli pcb export step --include-silkscreen` output from our own CC0 test boards: the default font (no `(face ...)`), `gr_text` on F.SilkS/B.SilkS, size w = h = s, thickness th. Nothing from KiCad source. We reproduce these measurements with our own CC0 test boards.
Text frame used below: origin = the text's `(at)` anchor, x along the text, y up, text rotation undone. KiCad's STEP y is the board y negated, which gives exactly this frame. Lengths in mm. w = stroke width as drawn.

## Formulas (H and the other glyphs scale with s; thickness acts through w and, for left-justify, through th)

- **Stroke width** w = min(th, s/4). The stroke has round caps (polygon, 0.0005 mm deflection), so the ink extends w/2 past every stroke end. Measured/w_eff ratio 0.9840..1.0000 (polygon facets).
- **Cap height** (stroke center line, H bottom to H top) = 1.0016 * s (range 0.9995..1.0040; i.e. exactly s). Ink height of H = s + w.
- **H width**: the two stem center lines are 0.5715 * s apart (12/21 = 0.5714); ink width = 0.5714 s + w.
- **Advance** per character (H to H): 1.0476 * s (22/21 = 1.0476), independent of th: s=1 th=0.15: 1.0476, s=1 th=0.3: 1.0476, s=2 th=0.15: 1.0476, s=2 th=0.3: 1.0476.
- **Vertical position (default vertical justify = center)**: the H baseline (bottom stroke center) is at y = -0.4626*s + 0.0522*th and the cap top at baseline + s, so the anchor sits near the middle of the cap height but not exactly (max fit residual 0.0004 mm). The justify probes below refine this to -0.462619*s + 0.052*th, which is the middle of KiCad's text box (see "Vertical justification").
- **Horizontal, center justify**: the ink bbox is centerd on the anchor (checked for H, HH, HHHH, Hg, |: both ends symmetric to <= 0.002). First stem center of one H = -0.2856*s + 0.0029*th (th term is 0; residual 0.0019).
- **Horizontal, left justify**: first stem center = 0.2382*s + 0.6608*th from the anchor (5/21 s + ~0.66 th; residual 0.0019), so ink left edge = that - w/2. The text does not start at the anchor: it is pushed right by a thickness-dependent amount.
- **Rotation**: after undoing the rotation, every measured box/ink coordinate for rot 30 equals rot 0 (<= 0.0005). The anchor is the rotation center.
- **Italic (initial fit; refined below)**: the glyph is sheared, x += 0.1260 * y (stems measured at 20 % and 80 % of the height; value 0.1257, 0.1264), keeping w; the shear origin is near the baseline. Bold: no change at all when the thickness is given explicitly (identical to plain in every measured cell).
- **Descender (g)**: the g bottom stroke center is 0.3363 * s below the H baseline (range 0.3319..0.3430; about 7/21), and the g x-height stroke top is 0.6666 * s above it (about 14/21).
- **Mirrored on B.SilkS** (justify mirror): the glyph order is reversed along x (Hg reads g, H from the left in the top view) and outlines are mirrored; sizes are the same as on F.SilkS.

## Knockout (`(layer "F.SilkS" knockout)`)

- The text becomes ONE filled face: a rectangle (5 points, also when the text is rotated: it is a rotated rectangle) with the glyph shapes cut out as holes. Hole count = glyph count for H, HH, HHHH, |: True; hole area equals the plain ink area (ratio 1.000 within 0.2 %): True. So **the holes are the strokes themselves** (the stroked glyph outlines, same polygons as the plain text). For a letter with a counter (g), the hole is the glyph's outer outline, so the hole area is larger than the ink area (ratio [(1.0, 0.15, 2, 2, 1.196), (1.0, 0.3, 2, 2, 1.066), (2.0, 0.15, 2, 2, 1.543), (2.0, 0.3, 2, 2, 1.196), (1.0, 0.15, 2, 2, 1.196), (2.0, 0.15, 2, 2, 1.543), (1.0, 0.15, 2, 2, 1.189), (2.0, 0.15, 2, 2, 1.547), (1.0, 0.15, 2, 2, 1.193), (2.0, 0.15, 2, 2, 1.549)] for Hg, tuples of size, th, faces, holes, ratio) and the counter comes back as a separate small filled face.
- **Margin of the box beyond the ink bbox** (all four sides): horizontal m = max(s/9, w/2), residual 0.0029 mm; vertical sides are on average 0.002 to 0.004 mm smaller (residual 0.0043). I.e. s/9 for thin strokes (th <= s/6.. so w/2 < s/9), w/2 once the stroke is thick (s=2, th=0.5 gives 0.25). Equivalently, beyond the stroke center-line extents: m + w/2.
- The same margin on every side, independent of the text length, justify, and rotation (box dims for H s=1, th=0.15: 0.9436 x 1.3694, i.e. ink 0.7214 x 1.15 + 2*0.1111 / 0.1097).

## Raw measurements: H sweep (center justify, rot 0), sizes x thickness

| s | th | w measured | w = min(th,s/4) | ink x min | ink x max | ink y min | ink y max | baseline (y min + w/2) | knockout margin L/R | knockout margin B/T |
|---|---|---|---|---|---|---|---|---|---|---|
| 0.8 | 0.1 | 0.1000 | 0.1000 | -0.2786 | 0.2786 | -0.4149 | 0.4851 | -0.3649 | 0.0889 | 0.0851 |
| 0.8 | 0.15 | 0.1489 | 0.1500 | -0.3036 | 0.3036 | -0.4373 | 0.5127 | -0.3623 | 0.0889 | 0.0874 |
| 0.8 | 0.2 | 0.1969 | 0.2000 | -0.3267 | 0.3267 | -0.4597 | 0.5403 | -0.3597 | 0.1019 | 0.0981 |
| 0.8 | 0.3 | 0.1969 | 0.2000 | -0.3267 | 0.3267 | -0.4545 | 0.5455 | -0.3545 | 0.1019 | 0.0981 |
| 0.8 | 0.4 | 0.1969 | 0.2000 | -0.3267 | 0.3267 | -0.4493 | 0.5507 | -0.3493 | 0.1019 | 0.0981 |
| 0.8 | 0.5 | 0.1969 | 0.2000 | -0.3267 | 0.3267 | -0.4441 | 0.5559 | -0.3441 | 0.1019 | 0.0981 |
| 1 | 0.1 | 0.1000 | 0.1000 | -0.3357 | 0.3357 | -0.5074 | 0.5926 | -0.4574 | 0.1111 | 0.1073 |
| 1 | 0.15 | 0.1489 | 0.1500 | -0.3607 | 0.3607 | -0.5298 | 0.6202 | -0.4548 | 0.1111 | 0.1097 |
| 1 | 0.2 | 0.1969 | 0.2000 | -0.3838 | 0.3838 | -0.5522 | 0.6478 | -0.4522 | 0.1130 | 0.1092 |
| 1 | 0.3 | 0.2460 | 0.2500 | -0.4083 | 0.4083 | -0.5720 | 0.6780 | -0.4470 | 0.1274 | 0.1226 |
| 1 | 0.4 | 0.2460 | 0.2500 | -0.4083 | 0.4083 | -0.5668 | 0.6832 | -0.4418 | 0.1274 | 0.1226 |
| 1 | 0.5 | 0.2460 | 0.2500 | -0.4083 | 0.4083 | -0.5616 | 0.6884 | -0.4366 | 0.1274 | 0.1226 |
| 1.27 | 0.1 | 0.1000 | 0.1000 | -0.4129 | 0.4129 | -0.6323 | 0.7377 | -0.5823 | 0.1411 | 0.1373 |
| 1.27 | 0.15 | 0.1488 | 0.1500 | -0.4379 | 0.4379 | -0.6547 | 0.7653 | -0.5797 | 0.1411 | 0.1397 |
| 1.27 | 0.2 | 0.1968 | 0.2000 | -0.4609 | 0.4609 | -0.6771 | 0.7929 | -0.5771 | 0.1431 | 0.1392 |
| 1.27 | 0.3 | 0.2953 | 0.3000 | -0.5100 | 0.5100 | -0.7214 | 0.8481 | -0.5714 | 0.1529 | 0.1473 |
| 1.27 | 0.4 | 0.3129 | 0.3175 | -0.5216 | 0.5216 | -0.7255 | 0.8620 | -0.5668 | 0.1588 | 0.1557 |
| 1.27 | 0.5 | 0.3129 | 0.3175 | -0.5216 | 0.5216 | -0.7203 | 0.8672 | -0.5615 | 0.1588 | 0.1557 |
| 1.5 | 0.1 | 0.1000 | 0.1000 | -0.4786 | 0.4786 | -0.7387 | 0.8613 | -0.6887 | 0.1666 | 0.1628 |
| 1.5 | 0.15 | 0.1488 | 0.1500 | -0.5036 | 0.5036 | -0.7611 | 0.8889 | -0.6861 | 0.1666 | 0.1653 |
| 1.5 | 0.2 | 0.1969 | 0.2000 | -0.5267 | 0.5267 | -0.7835 | 0.9165 | -0.6835 | 0.1685 | 0.1648 |
| 1.5 | 0.3 | 0.2953 | 0.3000 | -0.5757 | 0.5757 | -0.8278 | 0.9717 | -0.6778 | 0.1695 | 0.1640 |
| 1.5 | 0.4 | 0.3750 | 0.3750 | -0.6161 | 0.6161 | -0.8606 | 1.0144 | -0.6731 | 0.1875 | 0.1839 |
| 1.5 | 0.5 | 0.3750 | 0.3750 | -0.6161 | 0.6161 | -0.8554 | 1.0196 | -0.6679 | 0.1875 | 0.1839 |
| 2 | 0.1 | 0.1000 | 0.1000 | -0.6214 | 0.6214 | -0.9700 | 1.1300 | -0.9200 | 0.2223 | 0.2185 |
| 2 | 0.15 | 0.1489 | 0.1500 | -0.6464 | 0.6464 | -0.9924 | 1.1576 | -0.9174 | 0.2223 | 0.2208 |
| 2 | 0.2 | 0.1969 | 0.2000 | -0.6695 | 0.6695 | -1.0148 | 1.1852 | -0.9148 | 0.2242 | 0.2203 |
| 2 | 0.3 | 0.2952 | 0.3000 | -0.7185 | 0.7185 | -1.0591 | 1.2403 | -0.9091 | 0.2251 | 0.2197 |
| 2 | 0.4 | 0.4000 | 0.4000 | -0.7714 | 0.7714 | -1.1040 | 1.2951 | -0.9040 | 0.2223 | 0.2188 |
| 2 | 0.5 | 0.5000 | 0.5000 | -0.8214 | 0.8214 | -1.1487 | 1.3503 | -0.8987 | 0.2500 | 0.2457 |
| 3 | 0.1 | 0.1000 | 0.1000 | -0.9071 | 0.9071 | -1.4327 | 1.6673 | -1.3827 | 0.3334 | 0.3295 |
| 3 | 0.15 | 0.1489 | 0.1500 | -0.9321 | 0.9321 | -1.4550 | 1.6949 | -1.3800 | 0.3334 | 0.3319 |
| 3 | 0.2 | 0.1969 | 0.2000 | -0.9552 | 0.9552 | -1.4775 | 1.7225 | -1.3775 | 0.3353 | 0.3314 |
| 3 | 0.3 | 0.2953 | 0.3000 | -1.0043 | 1.0043 | -1.5218 | 1.7777 | -1.3718 | 0.3362 | 0.3307 |
| 3 | 0.4 | 0.4000 | 0.4000 | -1.0571 | 1.0571 | -1.5666 | 1.8325 | -1.3666 | 0.3334 | 0.3299 |
| 3 | 0.5 | 0.5000 | 0.5000 | -1.1071 | 1.1071 | -1.6114 | 1.8876 | -1.3614 | 0.3334 | 0.3290 |

## Raw measurements: left-justified H (sweep)

| s | th | ink x min | ink x max | first stem center |
|---|---|---|---|---|
| 0.8 | 0.1 | 0.2063 | 0.7634 | 0.2563 |
| 0.8 | 0.15 | 0.2142 | 0.8213 | 0.2892 |
| 0.8 | 0.2 | 0.2240 | 0.8773 | 0.3240 |
| 0.8 | 0.3 | 0.2898 | 0.9431 | 0.3898 |
| 0.8 | 0.4 | 0.3556 | 1.0089 | 0.4556 |
| 0.8 | 0.5 | 0.4213 | 1.0746 | 0.5213 |
| 1 | 0.1 | 0.2539 | 0.9253 | 0.3039 |
| 1 | 0.15 | 0.2618 | 0.9832 | 0.3368 |
| 1 | 0.2 | 0.2716 | 1.0392 | 0.3716 |
| 1 | 0.3 | 0.3129 | 1.1295 | 0.4379 |
| 1 | 0.4 | 0.3787 | 1.1953 | 0.5037 |
| 1 | 0.5 | 0.4444 | 1.2611 | 0.5694 |
| 1.27 | 0.1 | 0.3182 | 1.1439 | 0.3682 |
| 1.27 | 0.15 | 0.3261 | 1.2018 | 0.4011 |
| 1.27 | 0.2 | 0.3359 | 1.2578 | 0.4359 |
| 1.27 | 0.3 | 0.3526 | 1.3726 | 0.5026 |
| 1.27 | 0.4 | 0.4068 | 1.4500 | 0.5655 |
| 1.27 | 0.5 | 0.4726 | 1.5158 | 0.6314 |
| 1.5 | 0.1 | 0.3729 | 1.3301 | 0.4229 |
| 1.5 | 0.15 | 0.3808 | 1.3880 | 0.4558 |
| 1.5 | 0.2 | 0.3906 | 1.4439 | 0.4906 |
| 1.5 | 0.3 | 0.4074 | 1.5588 | 0.5574 |
| 1.5 | 0.4 | 0.4328 | 1.6649 | 0.6203 |
| 1.5 | 0.5 | 0.4986 | 1.7307 | 0.6861 |
| 2 | 0.1 | 0.4920 | 1.7348 | 0.5420 |
| 2 | 0.15 | 0.4999 | 1.7927 | 0.5749 |
| 2 | 0.2 | 0.5097 | 1.8487 | 0.6097 |
| 2 | 0.3 | 0.5264 | 1.9635 | 0.6764 |
| 2 | 0.4 | 0.5393 | 2.0822 | 0.7393 |
| 2 | 0.5 | 0.5551 | 2.1980 | 0.8051 |
| 3 | 0.1 | 0.7301 | 2.5444 | 0.7801 |
| 3 | 0.15 | 0.7380 | 2.6023 | 0.8130 |
| 3 | 0.2 | 0.7478 | 2.6582 | 0.8478 |
| 3 | 0.3 | 0.7645 | 2.7731 | 0.9145 |
| 3 | 0.4 | 0.7774 | 2.8917 | 0.9774 |
| 3 | 0.5 | 0.7932 | 3.0075 | 1.0432 |

## Raw measurements: grid board (98 texts, per-glyph extents)

text frame; glyph x intervals are [xmin, xmax] of each glyph face; knockout box and margins from the knockout board.

| id | text | s | th | justify | rot | layer | style | ink bbox x0 y0 x1 y1 | glyph x intervals | knockout box x0 y0 x1 y1 | holes |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | `H` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.2618 -0.5298 0.9832 0.6202 | 0.2618..0.9832 | 0.1507 -0.6395 1.0943 0.7299 | 1 |
| 1 | `H` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.2618 -0.5298 0.9832 0.6202 | 0.2618..0.9832 | 0.1507 -0.6395 1.0943 0.7299 | 1 |
| 2 | `H` | 1 | 0.15 | center | 0 | F.SilkS | - | -0.3607 -0.5298 0.3607 0.6202 | -0.3607..0.3607 | -0.4718 -0.6395 0.4718 0.7299 | 1 |
| 3 | `H` | 1 | 0.15 | center | 30 | F.SilkS | - | -0.3607 -0.5298 0.3607 0.6202 | -0.3607..0.3607 | -0.4718 -0.6395 0.4718 0.7299 | 1 |
| 4 | `H` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.3129 -0.5720 1.1295 0.6780 | 0.3129..1.1295 | 0.1855 -0.6946 1.2569 0.8006 | 1 |
| 5 | `H` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.3129 -0.5720 1.1295 0.6780 | 0.3129..1.1295 | 0.1855 -0.6946 1.2569 0.8006 | 1 |
| 6 | `H` | 1 | 0.3 | center | 0 | F.SilkS | - | -0.4083 -0.5720 0.4083 0.6780 | -0.4083..0.4083 | -0.5357 -0.6946 0.5357 0.8006 | 1 |
| 7 | `H` | 1 | 0.3 | center | 30 | F.SilkS | - | -0.4083 -0.5720 0.4083 0.6780 | -0.4083..0.4083 | -0.5357 -0.6946 0.5357 0.8006 | 1 |
| 8 | `H` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.4999 -0.9924 1.7927 1.1576 | 0.4999..1.7927 | 0.2777 -1.2132 2.0150 1.3783 | 1 |
| 9 | `H` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.4999 -0.9924 1.7927 1.1576 | 0.4999..1.7927 | 0.2777 -1.2132 2.0150 1.3783 | 1 |
| 10 | `H` | 2 | 0.15 | center | 0 | F.SilkS | - | -0.6464 -0.9924 0.6464 1.1576 | -0.6464..0.6464 | -0.8687 -1.2132 0.8687 1.3783 | 1 |
| 11 | `H` | 2 | 0.15 | center | 30 | F.SilkS | - | -0.6464 -0.9924 0.6464 1.1576 | -0.6464..0.6464 | -0.8687 -1.2132 0.8687 1.3783 | 1 |
| 12 | `H` | 2 | 0.3 | left | 0 | F.SilkS | - | 0.5264 -1.0591 1.9635 1.2403 | 0.5264..1.9635 | 0.3013 -1.2790 2.1886 1.4597 | 1 |
| 13 | `H` | 2 | 0.3 | left | 30 | F.SilkS | - | 0.5264 -1.0591 1.9635 1.2399 | 0.5264..1.9635 | 0.3013 -1.2790 2.1886 1.4597 | 1 |
| 14 | `H` | 2 | 0.3 | center | 0 | F.SilkS | - | -0.7185 -1.0591 0.7185 1.2403 | -0.7185..0.7185 | -0.9437 -1.2790 0.9436 1.4597 | 1 |
| 15 | `H` | 2 | 0.3 | center | 30 | F.SilkS | - | -0.7185 -1.0591 0.7185 1.2399 | -0.7185..0.7185 | -0.9437 -1.2790 0.9437 1.4597 | 1 |
| 16 | `HH` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.2618 -0.5298 2.0308 0.6202 | 0.2618..0.9832; 1.3094..2.0308 | 0.1507 -0.6395 2.1419 0.7299 | 2 |
| 17 | `HH` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.2618 -0.5298 2.0308 0.6202 | 0.2618..0.9832; 1.3094..2.0308 | 0.1507 -0.6395 2.1419 0.7299 | 2 |
| 18 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | - | -0.8845 -0.5298 0.8845 0.6202 | -0.8845..-0.1631; 0.1631..0.8845 | -0.9956 -0.6395 0.9956 0.7299 | 2 |
| 19 | `HH` | 1 | 0.15 | center | 30 | F.SilkS | - | -0.8845 -0.5298 0.8845 0.6202 | -0.8845..-0.1631; 0.1631..0.8845 | -0.9956 -0.6395 0.9956 0.7299 | 2 |
| 20 | `HH` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.3129 -0.5720 2.1771 0.6780 | 0.3129..1.1295; 1.3605..2.1771 | 0.1855 -0.6946 2.3045 0.8006 | 2 |
| 21 | `HH` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.3129 -0.5720 2.1771 0.6780 | 0.3129..1.1295; 1.3605..2.1771 | 0.1855 -0.6946 2.3045 0.8006 | 2 |
| 22 | `HH` | 1 | 0.3 | center | 0 | F.SilkS | - | -0.9321 -0.5720 0.9321 0.6780 | -0.9321..-0.1155; 0.1155..0.9321 | -1.0595 -0.6946 1.0595 0.8006 | 2 |
| 23 | `HH` | 1 | 0.3 | center | 30 | F.SilkS | - | -0.9321 -0.5720 0.9321 0.6780 | -0.9321..-0.1155; 0.1155..0.9321 | -1.0595 -0.6946 1.0595 0.8006 | 2 |
| 24 | `HH` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.4999 -0.9924 3.8880 1.1576 | 0.4999..1.7927; 2.5951..3.8880 | 0.2777 -1.2132 4.1102 1.3783 | 2 |
| 25 | `HH` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.4999 -0.9924 3.8880 1.1576 | 0.4999..1.7927; 2.5951..3.8880 | 0.2777 -1.2132 4.1102 1.3783 | 2 |
| 26 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | - | -1.6940 -0.9924 1.6940 1.1576 | -1.6940..-0.4012; 0.4012..1.6940 | -1.9163 -1.2132 1.9163 1.3783 | 2 |
| 27 | `HH` | 2 | 0.15 | center | 30 | F.SilkS | - | -1.6940 -0.9924 1.6940 1.1576 | -1.6940..-0.4012; 0.4012..1.6940 | -1.9163 -1.2132 1.9163 1.3783 | 2 |
| 28 | `HH` | 2 | 0.3 | left | 0 | F.SilkS | - | 0.5264 -1.0591 4.0588 1.2403 | 0.5264..1.9635; 2.6217..4.0588 | 0.3013 -1.2790 4.2839 1.4597 | 2 |
| 29 | `HH` | 2 | 0.3 | left | 30 | F.SilkS | - | 0.5264 -1.0591 4.0588 1.2399 | 0.5264..1.9635; 2.6217..4.0588 | 0.3013 -1.2790 4.2839 1.4597 | 2 |
| 30 | `HH` | 2 | 0.3 | center | 0 | F.SilkS | - | -1.7662 -1.0591 1.7662 1.2403 | -1.7662..-0.3291; 0.3291..1.7662 | -1.9913 -1.2790 1.9913 1.4597 | 2 |
| 31 | `HH` | 2 | 0.3 | center | 30 | F.SilkS | - | -1.7662 -1.0591 1.7662 1.2399 | -1.7662..-0.3291; 0.3291..1.7662 | -1.9913 -1.2790 1.9913 1.4597 | 2 |
| 32 | `HHHH` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.2618 -0.5298 4.1261 0.6202 | 0.2618..0.9832; 1.3094..2.0308; 2.3570..3.0784; 3.4046..4.1261 | 0.1507 -0.6395 4.2372 0.7299 | 4 |
| 33 | `HHHH` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.2618 -0.5298 4.1261 0.6202 | 0.2618..0.9832; 1.3094..2.0308; 2.3570..3.0784; 3.4046..4.1261 | 0.1507 -0.6395 4.2372 0.7299 | 4 |
| 34 | `HHHH` | 1 | 0.15 | center | 0 | F.SilkS | - | -1.9321 -0.5298 1.9321 0.6202 | -1.9321..-1.2107; -0.8845..-0.1631; 0.1631..0.8845; 1.2107..1.9321 | -2.0433 -0.6395 2.0433 0.7299 | 4 |
| 35 | `HHHH` | 1 | 0.15 | center | 30 | F.SilkS | - | -1.9321 -0.5298 1.9321 0.6202 | -1.9321..-1.2107; -0.8845..-0.1631; 0.1631..0.8845; 1.2107..1.9321 | -2.0433 -0.6395 2.0433 0.7299 | 4 |
| 36 | `HHHH` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.3129 -0.5720 4.2723 0.6780 | 0.3129..1.1295; 1.3605..2.1771; 2.4081..3.2247; 3.4557..4.2723 | 0.1855 -0.6946 4.3997 0.8006 | 4 |
| 37 | `HHHH` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.3129 -0.5720 4.2723 0.6780 | 0.3129..1.1295; 1.3605..2.1771; 2.4081..3.2247; 3.4557..4.2723 | 0.1855 -0.6946 4.3997 0.8006 | 4 |
| 38 | `HHHH` | 1 | 0.3 | center | 0 | F.SilkS | - | -1.9797 -0.5720 1.9797 0.6780 | -1.9797..-1.1631; -0.9321..-0.1155; 0.1155..0.9321; 1.1631..1.9797 | -2.1071 -0.6946 2.1071 0.8006 | 4 |
| 39 | `HHHH` | 1 | 0.3 | center | 30 | F.SilkS | - | -1.9797 -0.5720 1.9797 0.6780 | -1.9797..-1.1631; -0.9321..-0.1155; 0.1155..0.9321; 1.1631..1.9797 | -2.1071 -0.6946 2.1071 0.8006 | 4 |
| 40 | `HHHH` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.4999 -0.9924 8.0784 1.1576 | 0.4999..1.7927; 2.5951..3.8880; 4.6903..5.9832; 6.7856..8.0784 | 0.2777 -1.2132 8.3007 1.3783 | 4 |
| 41 | `HHHH` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.4999 -0.9924 8.0784 1.1576 | 0.4999..1.7927; 2.5951..3.8880; 4.6904..5.9832; 6.7856..8.0784 | 0.2777 -1.2132 8.3007 1.3783 | 4 |
| 42 | `HHHH` | 2 | 0.15 | center | 0 | F.SilkS | - | -3.7893 -0.9924 3.7893 1.1576 | -3.7893..-2.4964; -1.6940..-0.4012; 0.4012..1.6940; 2.4964..3.7893 | -4.0115 -1.2132 4.0115 1.3783 | 4 |
| 43 | `HHHH` | 2 | 0.15 | center | 30 | F.SilkS | - | -3.7893 -0.9924 3.7893 1.1576 | -3.7893..-2.4964; -1.6940..-0.4012; 0.4012..1.6940; 2.4964..3.7893 | -4.0115 -1.2132 4.0115 1.3783 | 4 |
| 44 | `HHHH` | 2 | 0.3 | left | 0 | F.SilkS | - | 0.5264 -1.0591 8.2492 1.2403 | 0.5264..1.9635; 2.6217..4.0588; 4.7169..6.1540; 6.8122..8.2492 | 0.3013 -1.2790 8.4744 1.4597 | 4 |
| 45 | `HHHH` | 2 | 0.3 | left | 30 | F.SilkS | - | 0.5264 -1.0591 8.2492 1.2399 | 0.5264..1.9635; 2.6217..4.0588; 4.7169..6.1540; 6.8122..8.2492 | 0.3013 -1.2790 8.4744 1.4597 | 4 |
| 46 | `HHHH` | 2 | 0.3 | center | 0 | F.SilkS | - | -3.8614 -1.0591 3.8614 1.2403 | -3.8614..-2.4243; -1.7662..-0.3291; 0.3291..1.7662; 2.4243..3.8614 | -4.0865 -1.2790 4.0865 1.4597 | 4 |
| 47 | `HHHH` | 2 | 0.3 | center | 30 | F.SilkS | - | -3.8614 -1.0591 3.8614 1.2399 | -3.8614..-2.4243; -1.7662..-0.3291; 0.3291..1.7662; 2.4243..3.8614 | -4.0865 -1.2790 4.0865 1.4597 | 4 |
| 48 | `Hg` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.2618 -0.8617 1.8880 0.6202 | 0.2618..0.9832; 1.2632..1.8880 | 0.1507 -0.9743 1.9991 0.7299 | 2 |
| 49 | `Hg` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.2618 -0.8617 1.8880 0.6202 | 0.2618..0.9832; 1.2632..1.8880 | 0.1507 -0.9743 1.9991 0.7299 | 2 |
| 50 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | - | -0.8131 -0.8617 0.8131 0.6202 | -0.8131..-0.0917; 0.1883..0.8131 | -0.9242 -0.9743 0.9242 0.7299 | 2 |
| 51 | `Hg` | 1 | 0.15 | center | 30 | F.SilkS | - | -0.8131 -0.8617 0.8131 0.6202 | -0.8131..-0.0917; 0.1883..0.8131 | -0.9242 -0.9743 0.9242 0.7299 | 2 |
| 52 | `Hg` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.3129 -0.9054 2.0343 0.6780 | 0.3129..1.1295; 1.3105..2.0343 | 0.1855 -1.0304 2.1617 0.8006 | 2 |
| 53 | `Hg` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.3129 -0.9054 2.0343 0.6780 | 0.3129..1.1295; 1.3105..2.0343 | 0.1855 -1.0304 2.1617 0.8006 | 2 |
| 54 | `Hg` | 1 | 0.3 | center | 0 | F.SilkS | - | -0.8607 -0.9054 0.8607 0.6780 | -0.8607..-0.0441; 0.1369..0.8607 | -0.9881 -1.0304 0.9881 0.8006 | 2 |
| 55 | `Hg` | 1 | 0.3 | center | 30 | F.SilkS | - | -0.8607 -0.9054 0.8607 0.6780 | -0.8607..-0.0441; 0.1369..0.8607 | -0.9881 -1.0304 0.9881 0.8006 | 2 |
| 56 | `Hg` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.4999 -1.6577 3.6023 1.1576 | 0.4999..1.7927; 2.5013..3.6023 | 0.2777 -1.8813 3.8245 1.3783 | 2 |
| 57 | `Hg` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.4999 -1.6577 3.6023 1.1576 | 0.4999..1.7927; 2.5013..3.6023 | 0.2777 -1.8813 3.8245 1.3783 | 2 |
| 58 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | - | -1.5512 -1.6577 1.5512 1.1576 | -1.5512..-0.2583; 0.4503..1.5512 | -1.7734 -1.8813 1.7734 1.3783 | 2 |
| 59 | `Hg` | 2 | 0.15 | center | 30 | F.SilkS | - | -1.5512 -1.6577 1.5512 1.1576 | -1.5512..-0.2583; 0.4503..1.5512 | -1.7734 -1.8813 1.7734 1.3783 | 2 |
| 60 | `Hg` | 2 | 0.3 | left | 0 | F.SilkS | - | 0.5264 -1.7263 3.7731 1.2403 | 0.5264..1.9635; 2.5236..3.7731 | 0.3013 -1.9485 3.9982 1.4597 | 2 |
| 61 | `Hg` | 2 | 0.3 | left | 30 | F.SilkS | - | 0.5264 -1.7263 3.7731 1.2399 | 0.5264..1.9635; 2.5236..3.7731 | 0.3013 -1.9485 3.9982 1.4597 | 2 |
| 62 | `Hg` | 2 | 0.3 | center | 0 | F.SilkS | - | -1.6233 -1.7263 1.6233 1.2403 | -1.6233..-0.1862; 0.3738..1.6233 | -1.8484 -1.9485 1.8484 1.4597 | 2 |
| 63 | `Hg` | 2 | 0.3 | center | 30 | F.SilkS | - | -1.6233 -1.7263 1.6233 1.2399 | -1.6233..-0.1862; 0.3738..1.6233 | -1.8484 -1.9485 1.8484 1.4597 | 2 |
| 64 | `|` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.4999 -0.8631 0.6499 0.7153 | 0.4999..0.6499 | 0.3888 -0.9728 0.7610 0.8251 | 1 |
| 65 | `|` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.4999 -0.8631 0.6499 0.7154 | 0.4999..0.6499 | 0.3888 -0.9728 0.7610 0.8251 | 1 |
| 66 | `|` | 1 | 0.15 | center | 0 | F.SilkS | - | -0.0750 -0.8631 0.0750 0.7153 | -0.0750..0.0750 | -0.1861 -0.9728 0.1861 0.8251 | 1 |
| 67 | `|` | 1 | 0.15 | center | 30 | F.SilkS | - | -0.0750 -0.8631 0.0750 0.7154 | -0.0750..0.0750 | -0.1861 -0.9728 0.1861 0.8251 | 1 |
| 68 | `|` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.5510 -0.9054 0.7962 0.7730 | 0.5510..0.7962 | 0.4236 -1.0279 0.9236 0.8958 | 1 |
| 69 | `|` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.5510 -0.9054 0.7962 0.7732 | 0.5510..0.7962 | 0.4236 -1.0279 0.9236 0.8958 | 1 |
| 70 | `|` | 1 | 0.3 | center | 0 | F.SilkS | - | -0.1226 -0.9054 0.1226 0.7730 | -0.1226..0.1226 | -0.2500 -1.0279 0.2500 0.8958 | 1 |
| 71 | `|` | 1 | 0.3 | center | 30 | F.SilkS | - | -0.1226 -0.9054 0.1226 0.7732 | -0.1226..0.1226 | -0.2500 -1.0279 0.2500 0.8958 | 1 |
| 72 | `|` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.9761 -1.6591 1.1261 1.3479 | 0.9761..1.1261 | 0.7538 -1.8799 1.3483 1.5688 | 1 |
| 73 | `|` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.9761 -1.6591 1.1261 1.3480 | 0.9761..1.1261 | 0.7538 -1.8799 1.3483 1.5688 | 1 |
| 74 | `|` | 2 | 0.15 | center | 0 | F.SilkS | - | -0.0750 -1.6591 0.0750 1.3479 | -0.0750..0.0750 | -0.2972 -1.8799 0.2972 1.5688 | 1 |
| 75 | `|` | 2 | 0.15 | center | 30 | F.SilkS | - | -0.0750 -1.6591 0.0750 1.3480 | -0.0750..0.0750 | -0.2972 -1.8799 0.2972 1.5688 | 1 |
| 76 | `|` | 2 | 0.3 | left | 0 | F.SilkS | - | 1.0026 -1.7258 1.2969 1.4308 | 1.0026..1.2969 | 0.7775 -1.9456 1.5220 1.6502 | 1 |
| 77 | `|` | 2 | 0.3 | left | 30 | F.SilkS | - | 1.0026 -1.7258 1.2969 1.4303 | 1.0026..1.2969 | 0.7775 -1.9456 1.5220 1.6502 | 1 |
| 78 | `|` | 2 | 0.3 | center | 0 | F.SilkS | - | -0.1471 -1.7258 0.1471 1.4308 | -0.1471..0.1471 | -0.3722 -1.9456 0.3722 1.6502 | 1 |
| 79 | `|` | 2 | 0.3 | center | 30 | F.SilkS | - | -0.1471 -1.7258 0.1471 1.4303 | -0.1471..0.1471 | -0.3722 -1.9456 0.3722 1.6502 | 1 |
| 80 | `H` | 1 | 0.15 | center | 0 | F.SilkS | bold | -0.3607 -0.5298 0.3607 0.6202 | -0.3607..0.3607 | -0.4718 -0.6395 0.4718 0.7299 | 1 |
| 81 | `H` | 2 | 0.15 | center | 0 | F.SilkS | bold | -0.6464 -0.9924 0.6464 1.1576 | -0.6464..0.6464 | -0.8687 -1.2132 0.8687 1.3783 | 1 |
| 82 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | bold | -0.8845 -0.5298 0.8845 0.6202 | -0.8845..-0.1631; 0.1631..0.8845 | -0.9956 -0.6395 0.9956 0.7299 | 2 |
| 83 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | bold | -1.6940 -0.9924 1.6940 1.1576 | -1.6940..-0.4012; 0.4012..1.6940 | -1.9163 -1.2132 1.9163 1.3783 | 2 |
| 84 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | bold | -0.8131 -0.8617 0.8131 0.6202 | -0.8131..-0.0917; 0.1883..0.8131 | -0.9242 -0.9743 0.9242 0.7299 | 2 |
| 85 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | bold | -1.5512 -1.6577 1.5512 1.1576 | -1.5512..-0.2583; 0.4503..1.5512 | -1.7734 -1.8813 1.7734 1.3783 | 2 |
| 86 | `H` | 1 | 0.15 | center | 0 | F.SilkS | italic | -0.3663 -0.5294 0.4795 0.6202 | -0.3663..0.4795 | -0.4776 -0.6407 0.5907 0.7311 | 1 |
| 87 | `H` | 2 | 0.15 | center | 0 | F.SilkS | italic | -0.6579 -0.9920 0.8842 1.1576 | -0.6579..0.8842 | -0.8804 -1.2145 1.1066 1.3796 | 1 |
| 88 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | italic | -0.8901 -0.5294 1.0033 0.6202 | -0.8901..-0.0443; 0.1575..1.0033 | -1.0014 -0.6407 1.1145 0.7311 | 2 |
| 89 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | italic | -1.7056 -0.9920 1.9318 1.1576 | -1.7056..-0.1634; 0.3897..1.9318 | -1.9280 -1.2145 2.1542 1.3796 | 2 |
| 90 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | italic | -0.8187 -0.8617 0.8902 0.6202 | -0.8187..0.0271; 0.1929..0.8902 | -0.9300 -0.9743 1.0014 0.7311 | 2 |
| 91 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | italic | -1.5627 -1.6577 1.7057 1.1576 | -1.5627..-0.0205; 0.4607..1.7057 | -1.7851 -1.8813 1.9280 1.3796 | 2 |
| 92 | `H` | 1 | 0.15 | center | 0 | B.SilkS | back | -0.3607 -0.5298 0.3607 0.6202 | -0.3607..0.3607 | -0.4718 -0.6395 0.4718 0.7299 | 1 |
| 93 | `H` | 2 | 0.15 | center | 0 | B.SilkS | back | -0.6464 -0.9924 0.6464 1.1576 | -0.6464..0.6464 | -0.8687 -1.2132 0.8687 1.3783 | 1 |
| 94 | `HH` | 1 | 0.15 | center | 0 | B.SilkS | back | -0.8845 -0.5298 0.8845 0.6202 | -0.8845..-0.1631; 0.1631..0.8845 | -0.9956 -0.6395 0.9956 0.7299 | 2 |
| 95 | `HH` | 2 | 0.15 | center | 0 | B.SilkS | back | -1.6940 -0.9924 1.6940 1.1576 | -1.6940..-0.4012; 0.4012..1.6940 | -1.9163 -1.2132 1.9163 1.3783 | 2 |
| 96 | `Hg` | 1 | 0.15 | center | 0 | B.SilkS | back | -0.8117 -0.8724 0.8131 0.6202 | -0.8117..-0.1883; 0.0917..0.8131 | -0.9242 -0.9743 0.9242 0.7299 | 2 |
| 97 | `Hg` | 2 | 0.15 | center | 0 | B.SilkS | back | -1.5498 -1.6781 1.5512 1.1576 | -1.5498..-0.4503; 0.2583..1.5512 | -1.7734 -1.8813 1.7734 1.3783 | 2 |

## Boards used

We used our own CC0 test boards: `text-plain.kicad_pcb` and `text-knockout.kicad_pcb` (98 texts, 30 mm cells, id = cell index in `cells.json`: 80 F.SilkS texts H/HH/HHHH/Hg/| x s 1,2 x th 0.15,0.3 x left/center x rot 0,30; then bold, italic, and B.SilkS-mirrored H/HH/Hg at s 1,2), `sweep/text-plain.kicad_pcb` and `sweep/text-knockout.kicad_pcb` (H and Hg, s 0.8,1,1.27,1.5,2,3 x th 0.1..0.5; center and left), the STEP exports next to them, `metrics.json` (raw numbers). We use the board header from our fixture k10-silkscreen.

## Renderer application and scope

The renderer maps the library's 1050-unit H cap height to size; the H stems
are 600 units apart and its advance is 1100 units. Thus HH and HHHH advance
by exactly 22/21 size between successive H glyphs. Other glyphs retain their
library advances rather than forcing every character into an H-sized cell.
The H-only measurements used unsheared stroke bounds (round pen expansion is
symmetric). Italic shear is then applied about a pivot 1/21 size above each baseline.

The left offset preserves each glyph's library bearing, adding
`(0.2382 - 5/21)*size + 0.661*thickness`. This reproduces the measured H fit
(maximum residual 0.0019 mm); it is a fitted rule, not a claimed exact KiCad
formula. Right justification reflects the same advance-box rule; no right
sweep was supplied. Default vertical centering uses the baseline fit above,
with maximum residual 0.0004 mm. Explicit top and bottom justification follow
KiCad's text box ("Vertical justification" below); the multiline pitch keeps the
earlier Gerber-fitted rule.

Geometry tests enforce the specified formulas to 0.002 mm. The exported STEP
polygons themselves have faceting residuals: the margin fit differs by up to
0.0043 mm vertically and 0.0029 mm horizontally, as recorded above. We do not
claim all raw exported polygon bounds agree with ideal round strokes to
0.002 mm. Counters are represented as separate filled islands inside the outer
glyph holes when subtracting the united stroke ink from the rectangle.


## Follow-up: missing thickness, clamping, and italic placement

These observations use the same original CC0 grid and the additional
`text/nothick/text-nothick.kicad_pcb` board. No KiCad program source was used.

For an omitted thickness, the observed regular and bold pen widths are:

| Size | Regular measured | size/8 | Bold measured | size/5 |
|---|---|---|---|---|
| 0.8 | 0.100 | 0.100 | 0.157 | 0.160 |
| 1 | 0.125 | 0.125 | 0.197 | 0.200 |
| 1.27 | 0.156 | 0.15875 | 0.250 | 0.254 |
| 1.5 | 0.184 | 0.1875 | 0.295 | 0.300 |
| 2 | 0.246 | 0.250 | 0.400 | 0.400 |
| 3 | 0.375 | 0.375 | 0.596 | 0.600 |

These are polygon widths, with faceting as in the original sweep; the rule
for the nominal pen is size/8, or size/5 with bold. Explicit thickness takes
precedence over bold. Footprint properties use the same reader path and rule.
Omitted thickness is kept as zero in the neutral stroke width, requesting the
font default pen; placement still uses zero file thickness. Treating the
chosen default pen as the file thickness would add a false baseline shift
of 0.0522 times that pen (0.019575 mm for a regular size-3 text).

Clamping affects the drawn pen, while placement uses the original thickness.
For size 1, thickness 0.3, the left H stem is 0.4379 mm from the anchor.
The existing fitted rule predicts 0.4365 mm with file thickness, versus
0.4035 mm with the clamped 0.25 mm pen. The respective residuals are 0.0014
and 0.0344 mm. The reader now preserves the file thickness; the renderer
already keeps the pen clamp separate. The vertical baseline fit also uses
the file thickness.

For italic H, the observed left ink edge moves from -0.3607 to -0.3663 mm
at size 1, and from -0.6464 to -0.6579 mm at size 2. A shear about the
baseline cannot produce those negative bottom shifts. A shear of 0.125
about a pivot size/21 above the baseline gives bottom shifts -0.00595 and
-0.01190 mm. At cap height, the corresponding shifts are 0.11905 and
0.23810 mm. This agrees with the observed upper-right ink shifts 0.1188
and 0.2378 mm to within 0.0004 mm. We use that fitted shear and pivot;
this is an observation-based approximation, not an exact formula claim.


## Remaining export-geometry differences

The glyph data uses `+ G_SMALL` and `+ LINE_V` directly: neither glyph is
composed using named pins. The g vertices are on the 50-unit library grid,
with descender 350/1050 size and x-height 700/1050 size. The bar is one
1500-unit segment; at size 2 its nominal centerline length is 2.857143 mm.
Cell 78's STEP ink height is 3.156636 mm; subtracting its nominal 0.3 mm pen
gives 2.856636 mm, only 0.000507 mm shorter. Thus the bar's centerline
height agrees within 0.002 mm. Its polygon sides, however, are at
x=-0.147119 and +0.147117 mm instead of the nominal +/-0.15 mm. The
0.002882 mm narrowing on each long side explains the 0.002698 mm mean
boundary offset; the worst offset is 0.002951 mm. This is polygon geometry,
not board-coordinate rounding (the board coordinates have 0.000001 mm resolution).

For Hg, reflecting the reference front ink and comparing it to the reference
back ink gives these differences, before using our renderer at all:

| Size | Reference vs reflected reference mean | Worst | Front bottom y | Back bottom y |
|---|---|---|---|---|
| 1 | 0.000617 | 0.011200 | -0.861711 | -0.872388 |
| 2 | 0.001040 | 0.021067 | -1.657663 | -1.678078 |

The size-2 reflected-reference worst distance exceeds twice our 0.01 mm
limit. A common glyph shape with exact mirroring therefore cannot satisfy
both exported outlines at that limit. Changing the g variant or a constant
pin offset cannot resolve this discrepancy. We retain the CC0 glyph and
exact mirroring rather than add a different back-side descender. The data
establishes an export-geometry discrepancy; it does not establish which
internal export operation produces it. We do not claim a source-derived
explanation of that operation.

Two worst size-2 front-Hg reference vertices, in the text frame, are
(0.505436, -0.689327) and (1.514568, -1.316323) mm. Their distances to the
nominal CC0 g centerline are 0.084817 and 0.084967 mm, respectively, already
0.009817 and 0.009967 mm beyond the nominal 0.075 mm round pen radius.
This explains why an ideal round-stroke rendering can still miss those
exported vertices even with the correct glyph grid. The final package
polygon distances there are 0.013165 and 0.013111 mm, including our polygon
approximation and thinning. These differences are too large to attribute
to the board's 0.000001 mm coordinate rounding.

## Updated per-cell comparison

The final package overlays (including normal polygon thinning) were compared
with the original STEP exports. Pass means symmetric-difference area divided
by reference perimeter < 0.002 mm and Hausdorff distance < 0.01 mm, both strict.
The plain grid improves from 61/98 to 82/98 passing cells; the omitted-thickness
sweep improves from 12/36 to 32/36. These are observed results, not a claim
that every text passes.

| Cell | Text, size, condition | Previous mean / worst mm | Updated mean / worst mm |
|---|---|---|---|
| 4 | H, 1, left, thickness 0.3 | 0.025515 / 0.036413 | 0.001797 / 0.006101 |
| 86 | H, 1, italic | 0.005165 / 0.009190 | 0.000622 / 0.003269 |
| 87 | H, 2, italic | 0.010022 / 0.015530 | 0.000529 / 0.003285 |
| 88 | HH, 1, italic | 0.005165 / 0.009190 | 0.000622 / 0.003269 |
| 89 | HH, 2, italic | 0.010022 / 0.015530 | 0.000529 / 0.003285 |
| 90 | Hg, 1, italic | 0.005057 / 0.014260 | 0.001081 / 0.014226 |
| 91 | Hg, 2, italic | 0.009096 / 0.021116 | 0.000971 / 0.009689 |

Remaining plain-grid failures are Hg cells 56–59, 85, 90, 96–97 (worst
distance), and bar cells 68–71, 76–79 (mean distance). For the additional
omitted-thickness sweep, only bars fail: cells 16 (bold, size 1.27), 22
(bold, size 1.5), 24 (regular, size 2), and 34 (bold, size 3). Their mean /
worst distances in mm are 0.002237 / 0.002456, 0.002647 / 0.002902,
0.002266 / 0.002427, and 0.002232 / 0.002567, respectively. All H cells
in that sweep pass after preserving zero layout thickness.

We reproduce these measurements with our own CC0 test boards and our built
module, comparing reference and package polygons. No KiCad source was used.

The broader layer comparison found that asymmetric strings center on advance
width, not ink bounds; see [the layer measurements](kicad-layer-comparison.md).

## Vertical justification

Our CC0 probe board `text-justify-probe` (written by `fixtures/kicad/text_justify_probe.py`;
its README.txt lists every cell and KiCad's numbers) holds one centered "H" per cell, top,
bottom, or center justified, at sizes 1, 2, and 3 mm with pens 0.1, 0.15, 0.2, 0.25, 0.3, 0.4,
0.5 and 0.6 mm, and two-line texts. We read the top and bottom of each cell's ink from KiCad
10.0.8's STEP export. Every cell follows one box, in the text frame (Y up, s the size, th the
file thickness):

- A line's box is 1.17 s tall; a capital's top lies s/21 below the box top, so the baseline
  lies (0.17 - 1/21) s = 0.122381 s above the box bottom.
- Top justify hangs the box from the anchor, bottom justify stands it on the anchor, center
  justify centers it (baseline -0.462619 s); a text of several lines adds one line pitch per
  further line, as before.
- Every text then stands 0.052 th higher, whatever its justification. th is the thickness the
  file gives, also where KiCad draws a thinner pen: at 1 mm the pen stops at 0.25 mm, and the
  rise keeps growing by 0.0052 mm per 0.1 mm of thickness up to 0.6 mm.

The rule fits every cell to 0.0005 mm. Our earlier top and bottom constants (a capital 0.04 s
below the box top, the baseline 0.13 s above its bottom, no pen term) were fitted to KiCad 9's
Gerber of the text-justify board with 2 mm and 0.25 mm pens, where they agree; they put a
3 mm text with a 0.15 mm pen 0.015 mm too high, which was the text-justify board's whole
silkscreen difference. The Gerber of that board agrees with the box above too (the top of that
3 mm text: -0.1351 mm in the Gerber, -0.13506 mm by the rule), except where KiCad 9 raised a
1 mm text with a 0.3 mm file thickness by its drawn 0.25 mm pen (0.0026 mm).

## Footprint texts read upright

KiCad's STEP export draws a footprint's text (a shown field such as the Reference, or an
`fp_text`) readable: when its stored angle, taken modulo 360, lies in (90, 270], the text is drawn
turned a half turn about its position, so at an angle in (-90, 90], with its justification and
mirroring unchanged. A board text (`gr_text`) is always drawn at its stored angle. The reader
applies the half turn to footprint texts only, and not to one with `(unlocked yes)`: KiCad 10.0.9
draws that text at its stored angle. In a board we made, it gave the angle it draws as 180 and 200
degrees for two unlocked texts stored at these angles, and as 0 for a text stored at 180 without
the token.

We found this from our own CC0 probe boards, exported with KiCad 10.0.8 and compared text by text
with the reader's silkscreen: the text "L1" at 0, 45, 89, 90, 91, 135, 150, 180, 225, 269, 270, 271,
and 315 degrees, as board texts and footprint texts, top and bottom, mirrored and not, with left,
right, top, and bottom justification, in footprints turned and not, and in files saved with the
KiCad 9 and the KiCad 10 file versions. Every footprint text at 91 through 270 matched the reader's
text turned a half turn about its anchor; every other text matched as stored. The test board
`k10-text-upright` keeps the boundary cases (90, 91, 150, 270, and 271) and its README.txt lists
what KiCad draws.

Before this, every footprint Reference at 150 on a flipped footprint (k10-copper-shapes,
k10-oval-drills, k10-footprint-zone, and k10-mask-shapes) was drawn upside down, a third of a
millimeter from KiCad's outline.

## Text frames and wrapping

We derive these rules from our original CC0 `k10-text-box` board and controlled
probes made with KiCad 10.0.8. Its README records dimensions and STEP ink bounds;
`fixtures/kicad/build_k10_text_box.py` rebuilds it. We use KiCad only as a tool.

A box uses `start` and `end` at zero rotation, or four `pts` corners when rotated.
Footprint corners are local to the footprint. The first edge defines the text's
horizontal direction; the next dimension defines its height. Margins are stored
left, top, right, bottom. We anchor left/center/right text within that inset
rectangle; vertical justification selects its top/center/bottom. Border width
is centered on the original edges and does not reduce the inset width. The
renderer uses the same font and placement as ordinary text.

We wrap after expanding text variables, using the selected font's advances.
Spaces separate words. We append a word while its advance and the intervening
spaces fit within box width minus left and right margins; otherwise we start
a new line and discard the boundary spaces. A word wider than the available
width stays whole. Explicit newlines and empty lines survive; hyphens do not
split words in the measured probes. This is a greedy word rule, reusable for
future Altium text frames (#242); it does not establish Altium's font metrics
or its wrapping behavior. The font advance callback is shared by wrapping and
drawing, including embedded TrueType's existing hinted advance rounding.

At size 2 mm the stroke line pitch measured 3.21989 mm, and 4.82983 mm with
`line_spacing 1.5`; we use the existing 1.61-height pitch multiplied by that
spacing. Three wrapped lines center as a group, each independently justified.
The fixture covers left, center, and right justification and a footprint box.
Geometry and wrapping tests compare the result to explicit lines; full package
boundary comparison remains required before claiming agreement for all glyphs,
embedded fonts, mirrored boxes, and rotation angles.

KiCad 10.0.8 discarded the fill mode when saving our PCB_TEXTBOX probe. The
fixture therefore uses a separate filled rectangle for its filled background,
which the existing area reader draws. We have no native serialized text-box
fill measurement. Patterned borders receive a note and are drawn solid.

Cell 0's STEP border bounds are X [103.852882,120.147118] and
Y [-122.147118,-103.852882] mm. Its 0.3 mm border's nominal offset is
0.15 mm; the STEP polygon reaches 0.147118 mm, a 0.002882 mm faceting
difference per side, consistent with our existing stroke measurements. We
retain the nominal stroke geometry instead of changing every graphic's pen.

## Width apart from height

KiCad writes a text's size as `(size HEIGHT WIDTH)`. We measured what each number does on our board
`k10-text-width` (crates/kicad-pcb/tests/gerber), in KiCad 10.0.9's Gerber export:

| What | What we see |
|---|---|
| Letters and advances | Follow the width: `HIH` 2 x 1 mm is half as wide as 2 x 2, and as high |
| Left and right offset from the pen | Unchanged: the file's thickness / 1.52 |
| Italic slant | Follows the height: 2 x 1 and 2 x 2 lean the same, and 1 x 2 leans half as far |
| Widest pen | A quarter of the smaller number: 0.4 on 2 x 0.8 is drawn 0.2 |
| Pen when the file states none | An eighth of the width, a fifth for bold, under the same limit |
| Knockout margin | Follows the height, as for a square text |

For a TrueType text we ran the same export on a copy of `embedded-font` with the sizes changed: the
letters' outlines, their advances, and their bearings scale along the line by the width over the
height, and are otherwise those of the square text.

