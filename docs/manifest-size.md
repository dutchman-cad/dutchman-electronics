# Manifest size: proposal for review

We propose moving overlay areas out of `manifest.json`, with negotiated loader
support. This is a design proposal only; no package contract changes here.

The reported failure is a 21 MB manifest for a 100 × 60 mm, four-layer board
with 700 vias and 300 parts. The package loader refuses manifests over 16 MB.
These are reported numbers, not a reproduced fixture measurement. On decimal
units, we need to save more than 5,000,000 bytes (23.81%); we should confirm
whether the limit is 16,000,000 or 16,777,216 bytes and retain headroom.

## Evidence and measurement status

We ranked committed board inputs by file size, excluding third-party hardware.
Input size does not establish manifest size. The largest candidates are:

| Fixture under `crates/` | Input bytes | Manifest bytes |
|---|---:|---:|
| `altium-pcbdoc/tests/boards/all-features.PcbDoc` | 827,392 | Unmeasured |
| `kicad-pcb/tests/boards/embedded-font.kicad_pcb` | 591,050 | Unmeasured |
| `kicad-pcb/tests/boards/embedded-font-probe.kicad_pcb` | 585,794 | Unmeasured |
| `altium-pcbdoc/tests/boards/dense-board.PcbDoc` | 477,696 | Unmeasured |
| `kicad-pcb/tests/boards/k10-all-features.kicad_pcb` | 328,378 | Unmeasured |

The fixture READMEs declare CC0 for the original boards; embedded fonts in
`all-features.PcbDoc` retain their separate license. The committed Altium
`dense-board` is 50 × 30 mm with two layers, so it is not the reported board.
We must not present its future results as reproduction of the reported failure.

Measurement is blocked: no reader executable is available in the worktree, and
the queued execution service refused the public-code conversion command.
We have no measured top-level field sizes, per-overlay sizes, or savings yet.
Review of the recommendation must remain provisional until these are filled in.

## Options to measure

| Proposal | Saving to report | Loader changes |
|---|---|---|
| One area file per overlay | Unmeasured: remove inline `areas`, add `areas_file`; compare actual manifest lengths. Package bytes move rather than disappear. | Negotiate a new capability or schema; read relative area files with bounded sizes and counts. Reject traversal, missing files, and simultaneous inline/file areas. Load overlays incrementally. |
| Fewer coordinate decimals | Unmeasured: compare original serialization with coordinates rounded to three decimal places, using the same whitespace policy. | JSON numbers need no new syntax. Agree on precision and validate topology before accepting rounded geometry. |
| Share duplicate rings by reference | Unmeasured: compare full serialized lengths after replacing exact repeated rings with table entries and references. | Negotiate ring tables and references; validate reference bounds, winding, and outer/hole roles. Preserve each overlay's placement and appearance. |

We favor separate area files because this removes the geometry payload from the
manifest without changing coordinates. Each file still needs a documented size
limit; one large overlay might exceed 16 MB by itself. If so, chunk its areas
and bound the aggregate allocation. Raising the manifest cap alone postpones the
problem and increases peak memory. The stdout JSON response must use the same
reference representation, or the large payload persists there.

Three decimal places introduce at most 0.0005 mm error per coordinate, but can
collapse narrow gaps or holes. We must check geometry against the original at
0.001 mm and explicitly report any dropped geometry. Round only geometric
coordinates, with separate decisions for arc parameters and transforms.
The current writer already rounds polygon coordinates to six decimal places,
removes consecutive duplicate points, and omits repeated closing points; we
cannot count those as new savings. Some arc-related points retain more precision.

We must not simply delete rings repeated across overlays: the same outline at
different heights or in different colors represents distinct material. Sharing
exact rings can preserve those uses. Measure cyclically equivalent rings
separately from byte-identical ones; do not merge nearby geometry. Report each
option independently and then in combination, since savings overlap.

## Commands and completion criteria

Commands run and observed results:

- `git branch -r`: no remote branch named for manifest size. The open-PR lookup
  failed, and the shared snapshot had no cached entry; overlap remains unverified.
- A `pathlib` scan of `crates/*/tests/boards/**/*`, selecting `.PcbDoc`,
  `.kicad_pcb`, and `.json`, sorted by `stat().st_size`: input byte counts above.
- The following conversion command: refused by execution policy, exit 2;
  zero manifests produced. No tests were run for this documentation-only change.

```sh
buildq run dutchman-electronics /var/home/ray/builds/worktrees/manifest-size-note -- cargo run --release -p dutchman-electronics -- read crates/altium-pcbdoc/tests/boards/dense-board.PcbDoc --out .lane/dense --json --no-downloads
```

When conversion is available, we should run `read` on all five candidates with
identical options and retain outputs under `.lane/`. We should also include the
two generated CC0 stress inputs described in [the performance note](performance.md).
Rank the resulting manifests, not the board inputs. Record the revision,
conversion options, total UTF-8 file bytes, and largest overlay file.

For each top-level field, count its key, colon, value, and surrounding whitespace
as emitted; assign separating commas and braces to a separate framing bucket so
the counts sum exactly to the manifest size. Within `overlays`, record each
entry's name, total bytes, `areas` bytes, ring count, and coordinate count.
Compare each proposed representation using the same serializer and formatting,
including reference overhead. Until those numbers are available, we cannot claim
that any option brings the reported board below the loader limit.

The only required check is `python3 scripts/check-serial-comma.py`; no Rust
behavior changes are proposed.

The design note passes the repository serial-comma checker. The full-root check
flags the unchanged declaration quoted verbatim in `LANE-PR-BODY.md`. Running
the checker with `docs` as its root also flags existing prose because exclusions
and exceptions depend on repository-relative paths; that invocation is not a
valid repository check. `git diff --check` passed for tracked changes.
