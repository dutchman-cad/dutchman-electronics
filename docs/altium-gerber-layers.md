# Altium packages against Altium's Gerber X2

Altium Designer 26.12.2 exports STEP without board layers, so we use its Gerber
X2 as the layer reference for Altium boards. We compare our own CC0 boards only.

## Method

[`tools/layer-compare/altium_gerber.py`](../tools/layer-compare/README.md#altium-packages-against-altiums-gerber-x2)
reads each board with `--copper all --accept-overlay laminate` and compares every
copper, solder mask and silkscreen overlay with the Gerber layer of the same X2
`FileFunction`.

- **Cap.** For the full `all-features` set it is built from the Gerber files: the
  profile outline less the non-plated drill image and the holes of the plated X2
  drill file (17 pad holes, 45 via holes; 43 vias are open on each face). Both
  sides are clipped to it. The single-layer references have no drill files, so
  both sides are clipped to our board solid's cap.
- **Vias.** As in our overlays, a via hole cuts inner copper, and cuts an outer
  face only where the Gerber mask opens over it. Pad holes cut every layer.
- **Ink.** Our overlays cut silkscreen at mask openings and open drills, so we cut
  the Gerber ink the same way and report what that removes as a stated
  difference. This export draws no ink over its mask openings (0 mm² removed), so
  no row is STATED.
- **Not compared.** Paste (packages have no paste overlay), laminate and finish.
- **Limits.** PASS: net area difference <= 0.5 % and boundary Hausdorff <= 0.01 mm,
  as in the KiCad comparison.
- **Reader.** The measurement reader now also takes 4.4 and 4.5 coordinates,
  circular interpolation, and the center line, circle, outline and thermal macro
  primitives Altium writes.

## Results

18 rows: 3 PASS, 15 FAIL. Both board rows and the `plane-polygon-connect` plane
pass. Every net area difference of copper and mask on the X2 set is under 0.16 %.

| board | reference | layer | Gerber mm² | package mm² | net area diff % | Hausdorff mm | result |
|---|---|---|---:|---:|---:|---:|---|
| all-features | X2 set | board top | 1455.946 | 1455.997 | 0.004 | 0.007732 | PASS |
| all-features | X2 set | board bottom | 1455.946 | 1455.997 | 0.004 | 0.007732 | PASS |
| all-features | X2 set | copper bottom | 1231.942 | 1231.462 | 0.039 | 0.012040 | FAIL |
| all-features | X2 set | copper inner 1 | 1278.473 | 1276.498 | 0.154 | 0.400001 | FAIL |
| all-features | X2 set | copper inner 2 | 1270.637 | 1268.670 | 0.155 | 0.400001 | FAIL |
| all-features | X2 set | copper top | 1098.060 | 1097.508 | 0.050 | 0.012040 | FAIL |
| all-features | X2 set | mask bottom | 1362.726 | 1362.312 | 0.030 | 0.014446 | FAIL |
| all-features | X2 set | mask top | 1270.323 | 1269.935 | 0.031 | 0.014446 | FAIL |
| all-features | X2 set | silkscreen bottom | 7.863 | 7.301 | 7.146 | 0.190474 | FAIL |
| all-features | X2 set | silkscreen top | 43.984 | 42.884 | 2.501 | 0.319506 | FAIL |
| all-features | all-features.GP1 | copper inner 1 | 1285.610 | 1276.506 | 0.708 | 0.906352 | FAIL |
| all-features | all-features.GP1 | copper inner 1 outside later pads | 1254.409 | 1254.847 | 0.035 | 0.016961 | FAIL |
| all-features | all-features.GP2 | copper inner 2 | 1278.237 | 1268.672 | 0.748 | 0.906352 | FAIL |
| all-features | all-features.GP2 | copper inner 2 outside later pads | 1248.097 | 1248.579 | 0.039 | 0.016961 | FAIL |
| plane-polygon-connect | plane-polygon-connect.GP1 | copper inner 1 | 1411.372 | 1411.035 | 0.024 | 0.005722 | PASS |
| text-frames | text-frames_Legend_Top.gbr | silkscreen top | 25.826 | 25.720 | 0.410 | 0.266263 | FAIL |
| text-frames-2 | text-frames-2_Legend_Top.gbr | silkscreen top | 44.571 | 44.347 | 0.503 | 0.430225 | FAIL |
| text-frames-3 | text-frames-3_Legend_Top.gbr | silkscreen top | 47.106 | 46.246 | 1.827 | 0.389944 | FAIL |

## Causes

We traced the failing points with the difference polygons and witnesses.

| cause | layers | Hausdorff mm | kind |
|---|---|---:|---|
| Plane clearance of a slot or square pad hole is drawn round (the slot's length or the square's diagonal). Altium grows the slot by the clearance, and draws a square of side hole + twice the clearance with sharp corners. Pads OCT, RND and SQH. | copper inner 1, 2 | 0.400 | reader limitation, already named in a package note |
| Rounded board corners: along the bottom and left edges the straight mask and laminate edges are 0.0145 mm inside the board. The tangent points are gone from the ring and the circumscribed corner points are moved radially onto the arc: 3 × (1 − cos 5.625°). Mask loses 0.644 mm² (bottom) and 0.355 mm² (left). | mask top, bottom | 0.0144 | overlay bug |
| Circles drawn with 32 sides: the two 5.0 mm pads (r 2.5: sag 0.01204), their mask openings (r 2.6: 0.0125) and plane clearances (r 2.108: 0.0102). | copper, mask | 0.0125 | overlay chord tolerance (0.02 mm) is coarser than the limit |
| Octagon pads' mask openings: we offset the pad outline by the expansion; Altium draws an octagon of the grown size. | mask top, bottom | 0.0122 | overlay or reader difference |
| Round board cutout in a plane: our grown cutout is a 32-sided ring (radius 1.9983 to 2.0080); Altium's pull-back reaches 2.0080 to 2.0153. | copper inner 1, 2 | 0.0169 | our chords plus Altium's polygonized pull-back |
| Altium's stroke fonts (Default, Sans Serif, Serif) are drawn with Hershey letter shapes. The embedded TrueType text agrees. | silkscreen | up to 0.43 | known substitution |
| Where ink is split at the edge of the coat over copper, a piece under 0.001 mm² is dropped; at (12.75, 17.95) this flattens a 0.15 mm round stroke end. The round ends at (40.2, 15.4) and (40.2, 21.5) show the same size, and J2's outline at y 11.2 is just over the limit. These do not set any row's maximum. | silkscreen top | 0.010 to 0.015 | overlay sliver rule |
| `all-features.GP1` and `.GP2` were exported before pads OCT, RND and SQH were added. With 2 mm windows round those pads removed, only the cutout and 32-side causes remain. | GP1, GP2 | 0.906 | stale reference |

One comparison bug was found and fixed: stroking a circle no wider than its pen
left a pinhole in the reference, which no plot has.

## Follow-ups

None of these is fixed here: each changes package geometry on many fixtures.

1. Keep the tangent points of circumscribed board corners through rim annotation
   (0.0145 mm on mask and laminate edges).
2. Clear slot holes in planes as grown slots and square holes as squares
   (0.400 mm). Thermal reliefs of such pads on their own net still need a
   measured board.
3. Draw large circles of Altium overlays, including grown cutouts, finely enough
   for 0.01 mm (0.0102 to 0.0125 mm; it also reduces the cutout's 0.0169 mm).
4. Open octagon pads' mask as Altium does (0.0122 mm).
5. Altium stroke font letter shapes (up to 0.43 mm).
6. Keep silk slivers at the split over copper, or join them to the neighboring
   piece (0.015 mm).
7. Export fresh single-layer planes of the current `all-features` board, or drop
   `.GP1`/`.GP2` from this comparison in favor of the X2 set.
