# Unread export records

We count the `{count} {kind} not read` notes across all twelve committed
IPC-2581 exports. Counts include nested XML records, not physical objects.
The table records the baseline before paste pads were retained. Zero means
that the kind produces no such note in that board. A via's pads name no pin
because a via belongs to no part; we no longer count them. We read the
approved vendor list for part fields, so of the BOM and sourcing references only
`BomRef` and `AvlRef` remain. F1–F12 are defined in
[the fixture inventory](fixtures.md).

| Kind | F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12 | Total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| material properties | 57 | 57 | 57 | 87 | 57 | 57 | 57 | 57 | 57 | 87 | 57 | 57 | 744 |
| reusable graphic definitions | 10 | 25 | 17 | 17 | 16 | 16 | 35 | 17 | 27 | 10 | 18 | 18 | 226 |
| components and packages | 0 | 0 | 0 | 0 | 8 | 8 | 22 | 0 | 0 | 0 | 10 | 10 | 58 |
| silkscreen and documentation features | 0 | 0 | 0 | 0 | 13 | 13 | 0 | 0 | 0 | 0 | 0 | 0 | 26 |
| BOM and sourcing references | 0 | 0 | 0 | 0 | 2 | 2 | 2 | 0 | 0 | 0 | 2 | 2 | 10 |
| design metadata | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 2 | 24 |
| paste features | 0 | 0 | 0 | 0 | 2 | 2 | 0 | 0 | 0 | 0 | 8 | 8 | 20 |
| text records retained as strokes; font and anchor unavailable | 0 | 0 | 0 | 0 | 1 | 1 | 1 | 0 | 1 | 0 | 4 | 4 | 12 |
| BOM entries | 0 | 0 | 0 | 0 | 1 | 1 | 1 | 0 | 0 | 0 | 1 | 1 | 5 |
| pads that cover or tent a via (the file does not say which) | 0 | 0 | 0 | 4 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 4 |

## Selection

Material properties dominate, but the neutral model has no individual dielectric
material records. The exports give unspecified colors, so we cannot infer a color
mapping. Reusable definitions already supply the supported copper, mask, and silk
shapes; their blanket note also counts dictionary containers and descriptions.
The table describes an earlier read of a finished board. `convert` now also reads
package outlines and courtyard, fabrication, and documentation drawings, as
[the support page](../support/ipc2581.md) describes. A plain `read` still omits
them unless a layer mapping requests the drawings. BOM references and metadata
are not geometry.

Paste pads are the most frequent remaining omitted geometry with a direct
measured counterpart in the KiCad result: the four SMD exports contain 20
rectangular paste pads matching their copper rectangles. We now retain them as
filled graphics on their paste layers, including owner, position, and rotation.
The paired resistor README gives 0.9 × 0.95 mm pads; the placement README gives
1 × 1 and 1.5 × 0.8 mm pads. Tests compare every corner against the paired
KiCad copper pad within 0.001 mm, on both sides and with rotated placements.
Paste never creates a mask opening, a drill, or a via-tenting observation.
Unsupported paste shapes still receive a counted note. Other categories remain
reported. This is evidence for these exports, not general paste syntax.
