# JST standard bodies

We generate JST XH and PH through-hole headers as exact STEP prisms when a KiCad
part needs a standard body. We keep usable linked or embedded models. The default
`Part bodies: Standard` also replaces a plain board-defined extrusion. We recognize
vertical B*n*B-XH-A / B*n*B-PH-K and side-entry S*n*B-XH-A / S*n*B-PH-K names,
with 2–16 circuits. We require the `_1xNN_P2.50mm_Vertical` (or PH 2.00 mm,
or Horizontal) tokens to agree. Unsupported suffixes and variants are refused.

We check every through-hole pad center against `(i * pitch, 0)` within 0.02 mm
on each axis, after undoing placement rotation and bottom-side mirroring. Pin 1
is at the footprint origin, with the row along positive X. Duplicate layer
copies at one center count once. A missing/extra pad, wrong pitch, surface pad,
ambiguous ownership, or unsupported JST name produces a Degraded refusal note.
We never substitute the generic pin-header body for a JST footprint.

## Sources and dimensions

We used only the public **JST XH Connector datasheet (eXH.pdf)** and
**JST PH Connector datasheet (ePH.pdf)** from
`https://www.jst-mfg.com/product/pdf/eng/eXH.pdf` and
`https://www.jst-mfg.com/product/pdf/eng/ePH.pdf`.
We used no KiCad source, model files, or generator scripts.
All dimensions below are millimeters; `n` is the circuit count.

| Drawing and dimension | XH | PH |
|---|---|---|
| Header table: A, pin span | `(n-1)*2.5` | `(n-1)*2.0` |
| Header table: B, housing length | `A+4.9` | `A+3.9` |
| Top entry: housing depth, height | 5.75, 7 | 4.5, 6 |
| Top entry: row to nearer housing edge | (2.35) | (1.7), assembly layout |
| Side entry: mating depth | C=9.2 (without -1 suffix) | 7.6 |
| Side entry: height above board | (6.1), assembly layout | (4.8), assembly layout |
| Side entry: row to mating edge | approximate 7.6 | (6.25), assembly layout |
| Side entry: contact axis height | 4.5 | approximate 1.7 |
| Square post | 0.64 | approximate 0.5 |
| Solder tail below mounting plane | (3.4) | (3.4) |

XH references are pages 2 and 5; PH references are pages 1 and 3. Parentheses
are the drawings' reference dimensions. These are bare headers, without the
mating cable plug. We place the vertical cavity across Y = -3.4 to +2.35 for XH
and -2.8 to +1.7 for PH. Side-entry mouths face negative Y, with housing bounds
-7.6 to +1.6 for XH and -6.25 to +1.35 for PH. We mark the pin-1 end with a
small notch in the rear rim near X=0.

## Approximate details

The product drawings do not dimension the cavity walls/floor, polarizing slots,
internal contact reach, marker, or the PH square post. We choose conservative
simple details inside the documented envelope: XH walls 0.65, PH walls 0.5,
a 1 mm floor, end slots 0.8 wide by 2 deep (XH) or 1.8 deep (PH), a pin-1 rim
notch 0.4 wide by wall thickness by 0.2 deep, and contact tips 0.8 short of the
mouth. PH posts are 0.5 square; horizontal PH contact height is 1.7.
For horizontal XH we choose a 1.6 rear-edge-to-row offset, leaving 7.6 to the
mouth. These choices are approximate, not dimensions asserted by JST.
We omit floor pin bores, molded lettering, ribs, fillets, draft, pin tapers, and
clinching. The floor overlaps the pins where the omitted bores would be.
These bodies are visualization models, not mating or clearance certifications.

Both header drawings specify natural (white) resin and tin-plated contacts.
We use warm white `#f2eee3` with roughness 0.6 and tin `#c8c8cc` with roughness
0.35. The RGB values are approximate visual choices, not vendor color measurements.
PH's table shows the natural-white `-S` resin option; we use that white appearance
for the footprint family without a color suffix too.

The manifest uses `model_source: "standard"` for the housing and leads. Both
parts carry the datasheet citation and an **approximate** note listing the
assumptions and omitted details. Existing standard-body placement handles both
sides of the board. We enable this family only for KiCad input, preserving
Altium output bytes and all existing body policies.

Tests cover all recognized counts, both families and entries, reversed pad order,
wrong pitch/count/direction, hostile and surface pads, rotated/back-side placement,
manifest sources/refusal notes, closed STEP shells, envelopes, and volumes. Volume
expectations derive from the published envelopes plus the stated prism dimensions;
we retain the existing frozen Altium package identity test without changing hashes.
