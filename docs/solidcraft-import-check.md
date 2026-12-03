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

Each file record includes body and face counts, per-body closed/valid flags,
volume, structured warnings/errors/refused/dropped diagnostics, and text output.
We require nonempty, closed bodies with positive volume and a reported positive
face count. A file is counted as **clean** only when the command also succeeds,
all bodies explicitly report `valid: true`, and no diagnostics are found.
Missing validity fields are recorded as `null` (unknown), never inferred from a
successful command. Such files fail the conservative check and need review.
The test also fails on packaging errors or packages without STEP files.
We flag imported counts below the source file's explicit BREP or face entity
counts as possible geometry loss. These lexical counts are conservative: unused
entities or importer face merging can also produce a difference, requiring review.
Face counts alone do not establish that an importer retained every source face;
we preserve raw reports and diagnostics for that review.

## Measurements

The SolidCraft CLI **0.54.1** campaign remains unmeasured as of December 3,
2026. Files checked: **0**; clean: **0**; writer fixes: **0**; confirmed kernel
repros: **0**. These zeros describe missing measurements, not a successful check
or a verified executable version. No per-file geometry evidence is available yet.
We must complete every batch before reporting matrix totals, classifying writer
or kernel problems, or certifying the packaged STEP output.
We have not changed writer code or the frozen Altium package expectations.

## Kernel repros

We have no confirmed kernel repros yet. We classify a failure only after comparing
the retained STEP with its fixture's known geometry. When the writer is wrong,
we fix it with a regression test. When the kernel is wrong, we retain a minimal
STEP and describe the expected geometry, actual result, CLI version, and exact
import command here. An unavailable measurement is not evidence of a kernel bug.
