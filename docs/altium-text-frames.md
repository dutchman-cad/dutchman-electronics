# Altium text-frame comparison

We compare the eight bottom-justified frames of our CC0 `text-frames.PcbDoc`
with Altium Designer 26.12.2's own `text-frames_Legend_Top.gbr` export.
The regression reads the export's 4.5 millimeter coordinates, regions and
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

These observations cover Default stroke at height 1 mm, pen 0.15 mm, and
DejaVu Sans Mono at height 1.4 mm, with left, center and right justification.
Other sizes and fonts use the same scaled rules; this fixture does not measure
them, or top and center vertical justification. Ordinary text without a frame
keeps its existing layout.

## Package identity re-derivation

We generated complete packages with the previous renderer and the measured frame
renderer for every Altium fixture in all three package modes, then recursively
compared every JSON field and every package-file hash. Nine manifest hashes
change: `text-frames`, `text-kinds` and `all-features`, each in default,
laminate-all-conformal and laminate-all-flat mode. All other files and manifest
fields are identical. Every changed field is under a silkscreen overlay's
`areas`: `outer`, `holes`, `outer_arcs` or `holes_arcs`. Area counts stay at 88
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
coordinates, clipping, topology and package properties are identical. In flat
mode the corresponding glyphs are in the combined top silkscreen overlay.
For text-frames, the 3786 changed fields per mode include moved outline points
and regenerated stroke arc annotations. The independent Gerber regression
checks each resulting line's ink box rather than relying on its hash.
