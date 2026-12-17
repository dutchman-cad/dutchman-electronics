# KiCad STEP layer comparison

Not measured now: this page recorded our layer-by-layer comparison of KiCad
10.0.8 STEP exports with our packages (pass and fail counts, area, and boundary
distances, per-board tables, and the residual inventories). The comparison tool
that produced all of it was removed, because it depended on OpenCascade and
Shapely, which this project no longer uses. We withdrew every result that came
from it, including the 386 PASS / 28 FAIL summary and the 175-board table.
Independent STEP checks will return later using SolidCraft's own tools.

KiCad is still only a command-line tool for us, and we consult no KiCad source.

## Rules the KiCad overlay path follows

The KiCad overlay path emits planar mask at copper thickness + 0.015 mm and ink
at copper thickness + 0.040 mm from the substrate face, mirrored on the bottom.
Altium keeps its existing conformal and flat choices. KiCad pads extend another
0.005 mm above the ordinary copper, and an additional pad-only copper overlay
preserves that step without raising tracks, zones, or vias. KiCad's coatings are
planar STEP faces, not conformal solids.

KiCad geometry uses a 0.0005 mm chord limit and 0.0001 mm thinning limit
instead of the shared 0.020/0.005 mm limits. We extend that fine chord limit to
contour-based custom pads. Text centers on its advance width.

The limits we hold the layers to are union area, two-sided boundary distance at
most 0.01 mm, net area difference at most 0.5%, height within 0.01 mm, and volume
within 0.5%. Symmetric difference is a diagnostic only.

Other pages, such as [the stackup notes](kicad-stackup.md) and
[the text metrics](kicad-text-metrics.md), describe the individual rules in more
detail.
