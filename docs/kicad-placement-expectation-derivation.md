# Frozen overlay expectation for the placement fix

We update only `one-thru-hole-pads-overlays.json`. This is our CC0 fixture,
with its dimensions recorded in `crates/kicad-pcb/tests/boards/one-thru-hole-pads.README.txt`.
The old snapshot includes stroke-text placement before the measured integer
advance and justification rules in [the measurements](kicad-union-nm.md).

We derive the new snapshot by reading this fixture with the placement-only
comparison binary (`placement-nm-1202d`), default read options, no models,
and no accepted laminate overlay. We serialize the manifest's `overlays`
array in the existing compact, sorted-key JSON representation. A round trip
of both original frozen overlay files through that representation is byte
identical, including exponent formatting. We checked every overlay before
replacement: only `Silkscreen top` differs. Copper, pad/drill arcs, mask and
all other overlays are byte identical. `via-default-open-overlays.json`
remains entirely identical and is not updated.

The first changed coordinate is Y=-115.599730 to Y=-115.599729 mm at byte
24839. The complete snapshot changes from 68631 to 68595 bytes, excluding
the trailing newline: the corrected endpoints also change the intersections
and surviving outline vertices. No cap, union or outline rule is changed.
The independent endpoint observations, rather than this generated snapshot,
verify the placement rule itself.

SHA-256 of the compact arrays, excluding the final newline:

- Before: `8a830c8ba59324db89b501c8ccd0544a4e539a2e0584eb7bd301124e6c13e50d`
- After: `07e2cab8cf0f396cd69d7c2ed8d9ef8a81c780b86dde0e2d4afe8ac24bd45409`

The dispatcher must put this expectation update and this derivation in their
own commit, separately from the placement implementation, as the lane rules
require. We leave all changes uncommitted.
