# Altium text-frame comparison

We compare the eight bottom-justified frames of our CC0 `text-frames.PcbDoc`
with Altium Designer 26.12.2's own `text-frames_Legend_Top.gbr` export.
The regression reads the export's 4.5 millimeter coordinates, regions, and
205 line draws with the 0.15 mm round aperture. It expands each drawn segment
by the aperture radius, then groups overlapping vertical intervals into ink
boxes, separately for each frame. Embedded TrueType outlines use their flattened
polygon edges; stroke text uses its centerlines expanded by half the pen width.
All 14 lines must be present, including the two intact overlong words.

The stroke export gives SAMPLE a 5.81484 mm ink width and TEXT 3.81548 mm.
Their difference divided by two gives a 0.99968 mm character advance at height
1 mm. Consecutive lines are 1.55961 mm apart. The centerline sits one pen width
above the stored frame bottom; ink extends half a pen width past it. Horizontal
justification puts the ink center at the frame center, or its edge half a pen
width inside the corresponding frame edge. We retain Hershey substitute shapes:
the 0.025 mm edge tolerance accommodates their residual width difference.

The TrueType export places each line's ink at the frame bottom plus its line
pitch, independently of the glyph's bottom bearing. Its line pitch is 1.2 times
the capital height (T in the embedded DejaVu Sans Mono font: 1493 units, hhea
span 2384). The font has no sCapHeight; we use that measured ratio as a fallback
when a font omits it. Horizontal justification follows each line's ink box,
including its bearings. Its edge tolerance is 0.002 mm for the residual between
flattened outlines and Altium's exported boundaries.

## Center, top, and scaled frames

We also compare every line of the fourteen texts in our CC0
`text-frames-2.PcbDoc` with `text-frames-2_Legend_Top.gbr` (315 line draws
and the embedded-font regions). Each text wraps into SAMPLE above TEXT.
We assign every Gerber primitive to exactly one of the frame boxes recorded
in the board README, then compare all four ink edges of each line. This checks
line breaks, horizontal alignment, pitch, and vertical placement independently
of the font's advance cells.

Default stroke pitch is **1.1996 × height + 2.4 × pen width**, in millimeters.
At pen width 0.15 mm the measured pitches are 1.55961 mm at height 1 and
2.15941 mm at height 1.5. Scaling the complete old pitch by 1.5 gave a
0.180486 mm worst edge error on the larger text; the fixed 0.36 mm term
accounts for that difference. Both boards use a 0.15 mm pen; the third board
(below) uses 0.25 mm and shows that the term follows the pen width, as 2.4 pens. Center justification centers the stroke ink vertically;
top justification puts the upper ink edge half a pen width below the frame top.
Bottom justification retains its half-pen ink inset. Horizontal ink alignment
retains the same half-pen side inset and per-line centering as the first board.
The substitute Hershey E leaves SAMPLE's free edge about 0.04744 mm short
at height 1 and 0.07115 mm short at height 1.5; centered lines split that
residual across both edges. We retain the first board's tolerances and scale
only the new larger text's allowed horizontal shape residual by its height.
Vertical edges and line pitch must agree within 0.001 mm.

For DejaVu Sans Mono, measured ink-bottom pitch is 1.05238–1.05239 mm at
height 1.4 and 1.57857 mm at height 2.1: the existing 1.2-cap-height rule
scales with text height. We first put each line's ink bottom at its line
position, then anchor the resulting complete ink box: its bottom at the
bottom anchor, its midpoint at the center anchor, or its top at the top anchor.
This includes SAMPLE's rounded-letter overshoot; using only the T cap height
would miss it. At height 1.4 the exported SAMPLE ink is 0.90937 mm tall and
TEXT is 0.87699 mm tall. Centered ink spans y 13.25710–15.21886, centered on
the frame's y 14.238; top-justified ink reaches y 10.48798 at the frame top.
The previous ascender-based placement missed by 0.038466 mm (center) and
0.206986 mm (top). The edge tolerance remains 0.002 mm, including at 2.1.

The worst per-text ink-edge differences across the second board are:

| Font / placement | Before (mm) | After (mm) |
|---|---:|---:|
| Default; center or top, height 1, left/right | 0.047438 | 0.047438 |
| Default; center or top, height 1, centered horizontally | 0.023722 | 0.023722 |
| Default, bottom left, height 1.5 | 0.180486 | 0.071154 |
| DejaVu, center, height 1.4 | 0.038466 | 0.001004 |
| DejaVu, top, height 1.4 | 0.206986 | 0.001004 |
| DejaVu, bottom left, height 2.1 | 0.001497 | 0.001497 |

These measurements cover Default stroke at heights 1 and 1.5, pen 0.15,
and DejaVu Sans Mono at heights 1.4 and 2.1, with left, center, right,
bottom, center, and top justification. The two stroke sizes determine the
height term; the third board below adds a 0.25 mm pen. Other fonts remain unmeasured. Ordinary
text without a frame keeps its existing layout.

## A wider pen

Our CC0 `text-frames-3.PcbDoc` is the second board's seven stroke texts with
a 0.25 mm pen instead of 0.15 mm (the TrueType texts deleted, nothing else
changed). We compare it with `text-frames-3_Legend_Top.gbr` (315 line draws
with a 0.25 mm round aperture, no regions) in the same way.

The measured ink-bottom pitch is 1.79961 mm at height 1 and 2.39941 mm at
height 1.5: 1.1996 × height + 0.6 mm, so the second term is 2.4 pen widths
(0.6 mm at 0.25), not a fixed 0.36 mm (that would give 1.5596 and 2.1594 mm).
Our pitch agrees within 0.00002 mm. Vertical edges agree within 0.0005 mm, the
half-pen ink insets at the frame's left, bottom, and top included.

For Default stroke frames, we lay out and justify in the larger of the stored
width and the widest unbreakable word's ink width plus one pen (two half-pen
insets). The word's ink already includes one pen, so its centerline width plus
two pens gives the required frame width. We measure nominal Default ink on its
existing grid, independently of the narrower substitute Hershey E.

At height 1, SAMPLE's exported ink is 5.91484 mm wide. With the two insets it
needs 6.16484 mm, exceeding the stored 6 mm. Our grid gives 6.164797 mm.
The frame extends only to the right: the stored left edge stays fixed for all
three horizontal justifications. The second and third boards record identical
left edges for left, center, and right text, while every height-1 right edge
moves by 0.16484 mm. The stored anchor remains the stored frame's justification
point; we add half the extension for centered lines and the full extension for
right-justified lines. We use the expanded width for wrapping as well.
The 9 mm frame at height 1.5 and the first two boards' ordinary frames fit.

| Text (height 1 unless noted) | Measured before (mm) | Measured after (mm) |
|---|---:|---:|
| Left; vertically center or top | 0.047438 | 0.047438 |
| Centered; vertically center or top | 0.106137 | 0.023738 |
| Right; vertically center or top | 0.164836 | 0.047401 |
| Left, bottom, height 1.5 | 0.071154 | 0.071154 |

Both columns are raw Gerber comparisons. The overall worst edge falls from
0.164836 to 0.071154 mm; among height-1 texts it falls to 0.047438 mm.
The regression no longer subtracts an expected shift: every edge meets the
second board's tolerances directly. The remaining 0.047 and 0.071 mm reflect
the substitute Hershey E, as on the second board.

We leave TrueType layout unchanged. In the first board, the overlong TrueType
word already has its wider width stored (9.981 mm); the other TrueType words
fit in their stored frames on both boards. These observations do not establish
runtime widening for TrueType or an anchor-dependent extension. The third
board has no TrueType text. Other stroke fonts remain unmeasured.

## In KiCad and Circuit JSON

Neither target wraps a text to an Altium frame. A KiCad text box wraps by KiCad's own letter
widths, so it breaks other lines, and Circuit JSON has no wrapping. `convert` therefore writes
the lines as the frame breaks them, with a note that an edited text does not wrap again. For a
TrueType font whose file the board does not embed, we break the lines with the font of that name
and style installed on the computer, if we find one (`DUTCHMAN_ELECTRONICS_SYSTEM_FONTS=none`
turns the search off), and a note names the font: an installed font can differ from the one the
board was designed with. Without one, the text keeps its own line breaks only, with a note. The
installed font's widths break and place the lines; the text's size stays the estimate that the
size note describes.

For KiCad we also move each text of an Altium board so that its letters lie where Altium draws
them. We measured this by plotting the silkscreen of converted copies of `all-features` and the
three frame boards with KiCad 10.0.9 (`kicad-cli pcb export gerbers`), with the new places set in
the written file by a script, and comparing the ink box of each text with the box of the same text
in Altium's Gerber files.

**Stroke fonts.** KiCad puts the baseline of a bottom-justified text `(0.17 - 1/21) h + 0.052 t`
above its position (height `h`, pen `t`), and starts a left-justified one `t / 1.52` plus the
first letter's side bearing after it ([text metrics](kicad-text-metrics.md)). Altium starts the
pen at the position, or one pen width inside a frame's edge. Before the move, plain texts of
`all-features` 0.8 mm high lay 0.10 mm above Altium's and 0.19 to 0.27 mm to the right. After
it, the left edge of every plain stroke text that is neither mirrored nor turned, and the bottom edge
of those whose letters stand on the baseline, agree within 0.001 mm; a mirrored text agrees at
its right edge, where it starts. The other edges differ, because the letters do: KiCad's are
wider or narrower than Altium's, by up to 0.73 mm on these texts.

**Line spacing.** KiCad 10.0.9 ignores `line_spacing` on a `gr_text` in its stroke font: a
two-line `H` plotted with no value and with 1.5 has its lines 1.61 mm apart both times, at
height 1. Altium's frames use `1.1996 h + 2.4 t`. The anchored line stays in place (the last
line of a bottom frame, the first of a top frame, the middle of a centered one), and the others
differ by up to 0.26 mm on two lines of these boards.

**TrueType.** For DejaVu Sans Mono, KiCad puts the baseline 0.17 sizes above the position of a
bottom-justified text, 1.0 sizes below that of a top-justified one (the first line), and 0.415
sizes below that of a centered one (the middle of the baselines). It does follow `line_spacing`
here; its own spacing is 1.68 sizes (two `H` lines at size 1, plotted 2.52 mm apart with a
value of 1.5 and 1.68 mm with none). KiCad spaces the baselines evenly, while Altium stands each
line's ink on its own position, so a line with a letter that reaches below the baseline (the S)
has its baseline higher than that spacing says. We therefore match the baseline of the anchored
line: the first of a top frame, the last of a bottom frame, and the middle of the first and last
in a centered one. In KiCad 10.0.9 the ink of the top and centered frames of `text-frames-2` then
lies within 0.001 mm of the frame's top and middle; matching the ink instead left them 0.016 mm
and 0.008 mm low.

**Hinted letters.** KiCad draws an outline font hinted at 358 steps of its em, so a letter's lowest
and highest points are not quite those the font states: on its Gerber plots of Arial and Arial Bold,
the round bottom of a letter lies up to 0.0025 sizes above or below the font's, and the top of an H
up to 0.003 sizes above it. We hint the letters the same way and stand the text on the heights KiCad
draws.

**Ends of lines.** KiCad counts the spaces at the end of a line in the line's width and gives an
empty line at the end no room. In a TrueType frame we therefore leave out those spaces and lines
(with a note), and a line without letters moves nothing. The box of a knockout text keeps its spaces.

KiCad also centers each line on its letters' advances and Altium on
their ink; we move a centered text by the middle of what its lines need. A single line is then
centered by its ink, and two lines can each be off by half of their difference (0.0012 mm for
"SAMPLE" over "TEXT" 1.4 mm high). The same holds for the left edges of left-aligned lines and the
right edges of right-aligned ones; when a line stays more than 0.003 mm off, a note says so. Other
fonts are not measured.

**Centered stroke texts.** KiCad centers a line of its stroke font on the advances too. We center
the pen lines of the whole text, as KiCad draws them, so a single line is centered as in Altium:
without this, KiCad 10.0.9 draws "CM" 0.024 mm left and "CT" 0.048 mm right of the middle at
height 1. The outline-font "CM" and "CT" of `text-kinds`, 0.011 mm and 0.019 mm off before, now
lie within 0.0001 mm of their frames' middle.

## Package identity re-derivation

We generated complete packages with the previous renderer and the measured frame
renderer for every Altium fixture in all three package modes, then recursively
compared every JSON field and every package-file hash. Nine manifest hashes
change: `text-frames`, `text-kinds`, and `all-features`, each in default,
laminate-all-conformal and laminate-all-flat mode. All other files and manifest
fields are identical. Every changed field is under a silkscreen overlay's
`areas`: `outer`, `holes`, `outer_arcs`, or `holes_arcs`. Area counts stay at 88
for text-frames, 29 for text-kinds, and 235 for all-features' affected overlay.
Polygon ordering can change after union; corresponding text-kinds ink boxes
are matched by their known frame locations below (xmin, ymin, xmax, ymax, mm).

| Text | Previous ink box | Measured frame layout ink box |
|---|---|---|
| CB | 22.541107, 4.178417, 23.476930, 4.828165 | 22.532088, 3.987980, 23.467911, 4.637729 |
| CM | 22.541107, 12.178416, 23.480285, 12.828165 | 22.530411, 12.190580, 23.469589, 12.840329 |
| CT | 22.541107, 20.178415, 23.497483, 20.828164 | 22.521812, 20.190580, 23.478188, 20.840328 |
| LB | 2.999999, 4.202600, 3.903943, 4.828859 | 2.999999, 4.000000, 3.903943, 4.626258 |
| LM | 2.999999, 12.202600, 3.907298, 12.828858 | 2.999999, 12.202600, 3.907298, 12.828858 |
| LT | 2.999999, 20.202599, 3.924496, 20.828858 | 2.999999, 20.202599, 3.924496, 20.828858 |
| RB | 42.025587, 4.202600, 42.959732, 4.828859 | 42.065856, 4.000000, 43.000000, 4.626258 |
| RM | 42.025587, 12.202600, 42.963088, 12.828858 | 42.062500, 12.202600, 43.000000, 12.828858 |
| RT | 42.025587, 20.202599, 42.980286, 20.828858 | 42.045302, 20.202599, 43.000000, 20.828858 |

For all-features, only the three FRM glyphs in `Silkscreen top over copper`
move: their 68 x-coordinate fields translate by -0.015205 or -0.015206 mm,
the ink-versus-advance centering correction on the 1 nm output grid. Other
coordinates, clipping, topology, and package properties are identical. In flat
mode the corresponding glyphs are in the combined top silkscreen overlay.
For text-frames, the 3786 changed fields per mode include moved outline points
and regenerated stroke arc annotations. The independent Gerber regression
checks each resulting line's ink box rather than relying on its hash.

For the frame-widening change, only `text-frames-3.PcbDoc` changes, in default,
laminate-all-conformal, and laminate-all-flat modes. Only their manifest hashes
change: centered and right-justified stroke ink moves right within the extended
frame. The first two frame boards and all other fixture hashes remain identical.
