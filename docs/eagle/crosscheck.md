# Eagle CAM cross-check status

This cross-check covers **1 of the 10 pinned boards**, Edge. Measurements have
not yet been run on the build host. The other nine boards have no matching
published Gerbers; their inventory rows remain unchanged in
[gerbers.tsv](../../fixtures/eagle/gerbers.tsv).

Edge is pinned at `9efcf61f287932238491e4a1fd18f7a280a244c0`.
The reference is the whole panel, not a single board extracted from it.

## Reproduce on the build host

With `DUTCHMAN_EAGLE_BOARDS` pointing to the pinned `<name>.brd` files and
`DUTCHMAN_EAGLE_GERBERS` pointing to the reference root:

```sh
tools/layer-compare/run_eagle_crosscheck.sh
```

The script builds the command and neutral-geometry example through buildq,
checks both fixture hashes, stages our explicit role job, writes both packages,
exports both readers' neutral geometry, and prints comparison tables and notes.
It uses `~/harness/venv-lc/bin/python` unless `EAGLE_CROSSCHECK_PYTHON` is set.
All output is under `.lane/eagle-crosscheck/`; `result.json` retains the result.
A queued build must finish before the script can use its programs.

The comparison uses `read-geometry.json`, never the drawn overlays or STEP
solids. The package drawing budget and face limit cannot remove measured
regions. Both readers' geometry is clipped to the Eagle panel outline and
cutouts, with no registration or fitting. Curves use 1024 segments per circle.
Copper rows measure retained copper images; mask rows measure openings.
Hole rows measure the union of retained drills, separately from copper images.
All notes from both packages and both raw reads are retained in the result.
Omitted reader data is absent from measured geometry, not treated as agreement.
Text is explicitly excluded and counted. These are not fabrication certificates.

## Build-host results to insert

**PLACEHOLDERS — replace with the printed tables; no measured bounds claimed.**

| Row | Symmetric difference (mm²) | Largest boundary distance (mm) |
|---|---|---|
| Copper 1 | PENDING BUILD HOST | PENDING BUILD HOST |
| Copper 2 | PENDING BUILD HOST | PENDING BUILD HOST |
| Copper 3 | PENDING BUILD HOST | PENDING BUILD HOST |
| Copper 4 | PENDING BUILD HOST | PENDING BUILD HOST |
| Mask openings top | PENDING BUILD HOST | PENDING BUILD HOST |
| Mask openings bottom | PENDING BUILD HOST | PENDING BUILD HOST |
| Retained holes | PENDING BUILD HOST; see drill rejection below | PENDING BUILD HOST |

**PLACEHOLDER: paste all notes and exclusions from `result.json` here.**

Individual pad/via matching, rounded-pad and octagon classification and
approximated-diameter attribution are still unavailable. The helper must not
infer those identities from merged Gerber copper. No measured claims in the
support guide have been changed. Text font/anchors and the 8 percent stroke
approximation remain unsettled; equal mask clamps cannot establish the
expansion multiplier for unequal clamps.

## Found

The build host reports that both readers read the panel. Paste is omitted;
2196 open profile paths and 88 closed paths outside the board edge are dropped.
The package drawing loses 15713 areas at its 200000-point budget and flattens
some overlays. Those display limits no longer supply the measured geometry.

The drill-file warning is not caused by numeric suffixes or path matching.
Content detection previously discarded files beginning `%` then `M48`, so the
job called them missing. Detection now gathers such candidates; the existing
strict drill parser rejects the leading percent with a specific omission note.
The reference files additionally use `M72` and fixed coordinates without the
unit and format declarations required by our documented rules. We do not guess
a scale or add undocumented drill syntax from third-party CAM files. Full drill
measurements remain blocked on an allowed source for those constructs or a
conforming independently generated reference. The regression is hand-written.
