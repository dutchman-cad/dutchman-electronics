# KiCad 10 board annotations

We made `k10-dims-tables` with KiCad 10.0.8, using our CC0 builder and
coordinates in its README.txt. We inspected the STEP layer geometry generated
with tracks, pads, zones, silkscreen and soldermask enabled. We used the
comparison harness's `ref_layers` geometry and intersected it with horizontal
bands separating each kind of board item. For mask we measured openings:
the board rectangle minus the exported mask sheet.

| Item | Copper / silk area per face (mm²) | Mask opening area per face (mm²) |
|---|---:|---:|
| Aligned dimension | 0 | 0 |
| Orthogonal dimension | 0 | 0 |
| Radial dimension | 0 | 0 |
| Leader dimension | 0 | 0 |
| Center dimension | 0 | 0 |
| Grouped rectangle | 5.141119 | 5.141119 |
| Table with cell text | 23.440491 | 23.432224 |
| QR barcode and caption, top | 33.838649 | 35.005235 |
| QR barcode and caption, bottom | 33.838628 | 33.844100 |
| Image on top silk | 0 | 0 |

We leave dimensions and images out with Info notes because the STEP export
also leaves them out. A group is only metadata; its members are read once
as ordinary board items. Tables become border segments and cell texts.
Mask cell texts cut openings rather than adding ink. This rendering policy
is confined to KiCad; the other readers retain their drawing policy.

Barcode rendering remains unfinished: the current reader reports it as
Dropped. The measured QR encoding, caption placement and mask differences
must be implemented before this change is complete. We must not
label barcodes as omitted by KiCad.

We still need a comparison of the completed reader against these reference
areas and boundaries, including merged cells, header-only borders, text wrapping,
noncentered text, rotated items and other barcode types. The initial full
comparison built successfully but reached an occupied comparison lock; we
canceled it rather than waiting. It did not validate the final reader.
