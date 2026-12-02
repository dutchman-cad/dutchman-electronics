# Embedded-font outline probes

We measure KiCad 10.0.8 as a tool on our own CC0 `embedded-font-probe` board.
Its README lists 105 texts: five glyphs (`l`, `H`, `o`, `x`, `.`), seven sizes
(0.5, 0.75, 1, 1.333333, 2, 5, and 10 mm), and regular, bold, and italic
requests. The generator removes the original fixture's texts and rectangle,
including forms whose name is followed by a newline. It supplies one board
rectangle, (100,100)–(220,420), and no saved render caches.

The regular and bold fonts are the original fixture's embedded DejaVu Sans
Mono files. They retain the Bitstream Vera license in `LICENSE-DejaVu.txt`,
not CC0. The board does not embed an italic face. Our reader reports this and
substitutes its first embedded face. We retain all 35 KiCad italic measurements
but do not assign them an unverified font or claim they pass. A Fontconfig
oblique-file lookup alone did not establish which face KiCad actually used.

## The resolved regular and bold rule

We find these steps from the sweep:

1. Render at a fixed **358-pixel em**, using the font's embedded TrueType
   instructions and normal smooth hinting. Horizontal points use 26.6 fixed
   point coordinates. Vertical hints adjust stems and align heights.
2. Flatten quadratics at this nominal size with adaptive sampling at a
   **0.5-pixel tolerance**. Requested size changes do not change the vertices:
   regular l has 22 boundary vertices at every measured size.
3. Multiply nominal pixel coordinates by `height * 1.4 / 358.25` for
   millimeters. The centered baseline is `0.415 * height` below the text
   position, as measured previously.

We use Fontations' `skrifa` 0.44 interpreter (MIT or Apache-2.0), and adapt
Kurbo 0.11.3's quadratic sampler (MIT; copyright and license retained in
`LICENSE-kurbo.txt`, which the existing release packager includes). Sources:
[Fontations](https://github.com/googlefonts/fontations) and
[Kurbo](https://github.com/linebender/kurbo). We do not consult KiCad source.
We retain our composite and output-point limits; the interpreter also bounds
its instruction count. Failed glyphs follow existing counted notes. Altium
keeps its existing unhinted outline path.

## Derivation

`TransformShapeToPolygon` returns text boxes rather than glyph vertices.
Across all seven sizes, upright regular boxes give these nominal coordinates:

| Glyph | Left | Right | Bottom | Top |
|---|---:|---:|---:|---:|
| l | 27.96875 | 180.75 | 0 | 272 |
| H | 23.953125 | 191.59375 | 0 | 261 |
| o | 23.953125 | 191.59375 | -5 | 201 |
| x | 13.28125 | 202.25 | 0 | 196 |
| . | 85.484375 | 129.53125 | 0 | 53 |

We subtract the text position and centered baseline. The 10 mm H box is
10.199582 mm high; dividing by 261 gives 0.0390788582 mm per nominal pixel,
consistent with `10 * 1.4 / 358.25` to one nanometer at the measured endpoints.
Horizontal extrema fit raw font points scaled to 358 pixels and rounded to
1/64 pixel. Vertical rounding alone cannot explain regular l: its raw
1567-unit top would reach about 274 pixels rather than 272. Normal smooth
hinting reproduces all five boxes exactly; monochrome changes the widths.
An ascender clamp cannot explain the adjustments to H, x, and period.

The original fixture also fixes spacing independently of glyph shape.
Subtracting measured nominal bearings from the saved polygons gives pen
positions 215.5, 431, 646.5, 862, 1077.5, and 1293 pixels for e, g, u, l, a,
and r in `Regular 123`. Its raw advance would be 215.5341796875 pixels.
We use half-pixel nominal advances for this measured layout. At height 2 mm,
the difference accumulates to 0.001069 mm after four characters.

We capture `GetEffectiveTextShape` triangles with
`fixtures/kicad/measure_embedded_font.py`. Canceling shared edges recovers
boundaries saved in `embedded-font-probe-effective.json`. The parent shape
must stay alive while reading subshapes. Rust regression checks cover the
70 resolved regular/bold boundaries in both directions at a 0.001 mm limit;
their final cargo run remains blocked by the queue. The completed package
comparison against all 70 effective boundaries has a maximum difference of
**0.0000570742 mm**. The 35 italic records remain available for further work.

## STEP and package results

The full comparison changes from **336 PASS / 6 FAIL** to **337 PASS / 5 FAIL**
over the same 342 rows, without losing a passing row. Embedded-font top
silkscreen passes: its maximum boundary distance falls from 0.014991318 to
**0.004013722 mm**, its symmetric ink difference from 1.366702% to 0.117895%,
and its net area difference is 0.079875%. The circular-rim failure count stays
78. A before/after CLI package audit matches every file byte for byte in all
**321 Altium fixture/mode cases**. No reference hashes or limits change.

The stricter all-probe goal remains incomplete. Of the 70 resolved
regular/bold cases, **20 STEP boundaries exceed 0.001 mm**, with a maximum
of **0.007900956 mm**. Matching the effective polygon does not reproduce
KiCad's later chord/circle fitting. The 35 italic cases also need verified
face resolution. Final library tests and Clippy each waited 60 minutes
without a buildq slot and were canceled under the lane's queue limit; the
remaining format job was canceled at handoff. Direct rustfmt checks pass.
