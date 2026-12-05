# SolidCraft STEP import check

We check every STEP written in the packages for our original CC0 Altium,
KiCad, and saved tscircuit fixtures. Each board gets all four combinations of
`--bodies standard|file` and `--mask conformal|flat`, with all copper and the
laminate overlay enabled. We include nested Altium fixtures and the package
regression fixtures. We require their CC0 declarations before packaging them.
We exclude boards made by others, even when their licenses permit reuse.

We can repeat the check with the optional Rust integration test:

```sh
SOLIDCRAFT_CLI=/path/to/solidcraft-cli cargo test --release -p dutchman-electronics --test solidcraft_import -- --nocapture
```

Without `SOLIDCRAFT_CLI`, we look for `solidcraft-cli` on PATH and print a skip
message if it is absent. An explicit executable that is missing or broken fails
the test. We retain `--help` and `--version` output with each run. We use the
existing `eval --in file.step --json-out report.json` interface. We limit each
package build and import to 120 seconds, and continue after individual failures.

We save packages, raw JSON reports, stdout, stderr, and `results.json` in a
fresh run directory. `SOLIDCRAFT_IMPORT_OUTPUT` sets the parent output directory.
Fresh run directories prevent stale reports from passing.
Every STEP in every package is imported, even when another combination wrote
identical bytes. Counts therefore describe imports, not unique STEP hashes.
Installed KiCad libraries and model downloads are disabled for reproducibility;
model URLs without cached data use the package's ordinary fallback behavior.
The retained package manifest records those fallbacks and any dropped content.
This check does not certify unavailable remote models.

For a batch, set `SOLIDCRAFT_IMPORT_BATCH_COUNT` to the number of batches and
`SOLIDCRAFT_IMPORT_BATCH_INDEX` to a zero-based index. For example, use count
`8` with indices `0` through `7`, running the command above separately for each
index. We partition the sorted CC0 inventory by position modulo the batch count;
all four option combinations stay with their board. The default is one batch
containing all boards. Invalid indices, zero batches, and counts exceeding the
fixture count fail before importing. We build the release test for each batch.

We retain the executable's actual version in `version.txt`, `batch.json`, and
the campaign metadata in `results.json`; the test does not require version
0.53.0. The current campaign targets **SolidCraft CLI 0.54.1**. `batch.json`
also records the selected fixture paths, total inventory size, batch index, and
batch count so we can check coverage when combining results. Results from
different versions, source revisions, or batch counts must not be combined.

Each file record includes merged and kernel face counts, per-body closed flags,
kernel shell counts, volume, body notes, structured diagnostics, and text output.
CLI 0.54.1 has no per-body `valid` field. We retain it as `null`, meaning
unknown, without requiring it for a clean import. If an executable does report
`valid: false`, we reject that body. A clean import requires nonempty closed
bodies, positive volume, positive face and kernel shell counts, a successful
command, and no timeline errors/warnings, body notes, skipped open bodies, or
other structured/text diagnostics. This is an import check, not independent
proof of kernel validity. Packaging errors and packages without STEP still fail.

We compare source face entities with the sum of **`bodies[].kernel.faces`**.
The top-level per-body `faces` count merges faces and can legitimately be smaller
(for example, 82 merged faces versus 144 source/kernel faces). We also compare
explicit source BREP counts with imported body counts. Missing kernel counts or
counts below the source flag possible geometry loss. These lexical comparisons
are conservative; unused source entities can require manual review. Face counts
alone do not establish that an importer retained every source face.

We can reclassify saved reports without executing the writer or SolidCraft:

```sh
SOLIDCRAFT_RECLASSIFY_ROOT=/path/to/saved-campaign cargo test -p dutchman-electronics --test solidcraft_import reclassify_saved_reports -- --ignored --exact
```

This writes `reclassified.json` alongside the saved batch directories, preserving
the original results and reports. It uses the same classifier as fresh imports.
The saved campaign directory must contain only the batches we intend to combine;
check their version, revision, inventory and coverage before reporting totals.

## Measurements

On December 3, 2026, we reclassified all eight saved **SolidCraft CLI 0.54.1**
batches offline. They cover **255 distinct CC0 boards**, **1,020 board/option
combinations**, and **1,948 STEP imports**. Every selected board appears once
across the batches; all four combinations are present. No extra packaging
failures appear in the saved failure lists.

| Batch | Files | Clean | Warning files |
|---|---:|---:|---:|
| 0 | 330 | 326 | 4 |
| 1 | 248 | 240 | 8 |
| 2 | 198 | 194 | 4 |
| 3 | 202 | 202 | 0 |
| 4 | 300 | 300 | 0 |
| 5 | 222 | 222 | 0 |
| 6 | 248 | 244 | 4 |
| 7 | 200 | 200 | 0 |
| Total | 1,948 | 1,928 | 20 |

| Remaining warning kind | Files | Decision |
|---|---:|---|
| Seam edges added on spherical faces | 12 | Kernel seam normalization; retained as warnings |
| Intersecting face loops at tangent slots | 4 | Kernel modeling limitation at an exact point contact |
| Edge/vertex and vertex/face gaps | 4 | Kernel tolerance investigation; reduced repro needs replay |

All 20 have closed bodies, positive volume, retained source/kernel face counts,
one kernel shell, no body notes, and no skipped open bodies. There are no command
failures, timeline errors, or possible geometry losses under the corrected checks.
We fixed **two classifier errors**, recovering **1,928 false failures**;
**writer fixes: 0**. We retained **three small repro cases**, of which two are
unchanged campaign inputs and one is a reduced candidate awaiting targeted
replay. We have not established three kernel defects: seam normalization and
singular point contacts have different implications from a tolerance failure.
Warning files remain non-clean. We have not rerun the campaign or changed writer
code or frozen Altium package expectations.

## Kernel repros

We retain the STEP files, real report excerpts, dimensions and provenance in
[solidcraft-reports](../crates/dutchman-electronics/tests/fixtures/solidcraft-reports/README.txt).
For each repro, use CLI **0.54.1** with the exact command pattern:

```sh
solidcraft-cli eval --in crates/dutchman-electronics/tests/fixtures/solidcraft-reports/body-sphere.step --json-out sphere-report.json
solidcraft-cli eval --in crates/dutchman-electronics/tests/fixtures/solidcraft-reports/k10-holes-point-touch.step --json-out slots-report.json
solidcraft-cli eval --in crates/dutchman-electronics/tests/fixtures/solidcraft-reports/rounded-corners.step --json-out corners-report.json
```

**Sphere seams (12 imports).** `all-features.PcbDoc` (four combinations),
`body-led-lying.PcbDoc` (four), and `body-sphere.PcbDoc` (four) report
“2 seam edges added to faces that wind around their surface.” The unchanged
`body-sphere.step` is the smallest representative: two hemispheres of radius
0.499999 mm sharing an equator. Expected and measured volume agree at
0.5235956340119285 mm³; the report has two kernel faces and one merged spherical
face. We classify this as kernel seam normalization, with no measured loss or
writer defect. We keep the warning rather than silently accepting repaired
imports as clean.

**Touching slots (four imports).** The unchanged `k10-holes-point-touch.step`
contains only a rectangular substrate and two 3 × 1 mm slots, radius 0.5 mm,
whose centers are 3 mm apart. Their interiors are disjoint, with a single exact
point contact. The known fixture requires that geometry; widening a slot would
change it. Expected and measured volume agree at 2256.5880975465398 mm³.
CLI 0.54.1 retains all 14 faces and one closed shell but reports two
`SmFace::Test #38 Intersecting Face Loops` failures (the two cap faces).
We classify this as a kernel modeling limitation on the intentionally singular
boundary, rather than changing the writer's documented point-contact policy.
It is not evidence that this singular solid supports subsequent modeling.

**Rounded-corner gaps (four imports).** `k10-all-features.kicad_pcb` retains
all 42 faces but reports 32 failures: eight each of `SmBrep::Test #0` through
`#3` (edge/vertex and vertex/face gaps at edgeuse start/end). We checked the
four outer arc walls: their source vertices agree with their circle and cylinder
radii within 0.000000001 mm, below the STEP uncertainty of 0.000001 mm.
The saved arc precision produces slightly noninteger centers/radii, listed in
the repro README. We classify this for kernel tolerance investigation; the
available evidence does not justify changing the writer's exact geometry.
`rounded-corners.step` removes all holes and their walls, retaining just eight
outer walls and two caps with unchanged coordinates. Its expected volume is
approximately 10558.334244 mm³. **This reduced candidate has not been replayed**;
`edge-gaps.json` is the full board's report, not a result for the reduction.
A targeted replay must establish whether the reduced candidate preserves the
warning before we call it a confirmed minimal kernel defect.

## SolidCraft 0.55.0 follow-up

We accept only the exact timeline warning `solid 'NAME': 2 seam edges added to
faces that wind around their surface`. We retain it in the campaign diagnostics.
The sphere writer uses two spherical hemispheres with opposite traversals of the
same two equatorial edges: two vertices, two edges, two faces, one closed shell.
Each edge belongs to both faces. The geometric boundary is closed without a
pole-to-pole edge; the receiving kernel adds seams for its periodic surface
parameterization. This differs from the cylindrical walls we write, where the
seam joins the two rim loops. The stored sphere report retains both kernel faces
and the expected volume. No sphere STEP bytes or Altium package hashes change.
The repository identifies ISO 10303-21/AP214 but contains no normative text for
spherical-face seam constraints; a direct normative-standard cross-check remains
unverified. We base acceptance on the explicit closed topology and measured report,
not on a claim that we consulted unavailable standard text.

The point-touch report names `SmFace::Test #38 Intersecting Face Loops` twice.
These are the two planar substrate caps (`#422` and `#428` in the retained STEP):
both contain the two tangent inner
loops. The hole walls are separate, but their common vertical contact makes the
solid singular. We now inset the later drill wall by 0.0001 mm, limited to one
quarter of its width for tiny drills. We retain centers, rotation, hole count,
and plating count, and line the corrected opening. A Warning states the change.
The maximum dimensional change is 0.0002 mm, below the fixture tolerance of
0.001 mm. We do not classify this repair warning as accepted.

The complete follow-up campaign is queued; no fresh 0.55.0 outcome is claimed.
The retained worker script runs the original point-contact report, the checks,
and every package mode, with real exit statuses. Until that run finishes, the
four point-contact imports require confirmation; the twelve sphere imports have
an exact-warning acceptance regression, pending replay against 0.55.0.
