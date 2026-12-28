# Library, command line, and 3D output

## Library boundary

We propose pure Rust on Windows, macOS, and Linux, with unsafe code forbidden.
Applications can decode bytes without launching a process. A reader receives
bounded bytes and options, returning a neutral document plus a structured report,
or a typed refusal. It does not open files, execute source, download models, or
search system fonts. An explicit resource resolver, owned by the caller, supplies
linked project files, models, and fonts under a declared policy.

A writer receives a validated document, target release, resource resolver,
encoding options, and loss policy. It first returns a conversion plan listing
unsupported features, required resources, approximations, and refusals, then writes
to a bounded sink or staged artifact directory. No incomplete destination is
published on failure. The plan and final report use the same stable note codes.

Shared functions cover detect, decode, canonical dump, semantic check, plan,
encode, and semantic comparison. `DecodeResult`, `CheckReport`, `ConversionPlan`,
`EncodeResult`, and `Refusal` are versioned public contracts, not CLI-only strings.
The registry describes format/release identities separately from implementation
capabilities. Detection ambiguity is explicit; an extension is only a hint.
Each adapter owns source-specific parsing and target-specific encoding decisions.

### Work and size limits

A caller sets a `Budget`. These rules hold for validation, both writers, and the reader adapter:

- Work is counted in units of about one comparison or one curve sample. Each stage counts from
  zero and refuses past `max_work_units` with the code `budget.max_work_units`.
- Output is checked while it grows, because a shared footprint repeats for every part that uses
  it, and a short arc may become tens of thousands of chords. We check after each object, each
  pad, and each arc. Past `max_output_bytes` we refuse with `budget.max_output_bytes`.
- A loss report is output too. The notes of one operation have the same limit, counted on their
  own, so a small file with an endless report also refuses. A path repeats the ID of its board,
  so objects that are left out are counted as they come too.
- Before a writer starts, it adds up the paths of all objects. If the paths alone are longer than
  `max_output_bytes`, it refuses, because its working lists hold such paths too.
- What many parts share is found once, or paid for each time: a pad of a shared footprint costs
  work for its size and for the layers it looks at, for every part that uses it.
- A refusal is the whole result: there are no partial bytes and no partial document.

Contours and holes are compared through an index of their bounds (`BoxIndex` in the model
crate). Only those near each other are compared, and every box we look at costs a unit. A limit
never changes what is written; the same document gives the same bytes under any budget that is
large enough.

### Angles

Any finite angle is valid in the document, so the sum of two may be too large for a number. Where
a writer adds the turns of a part, a pad, a slot, or a text, it brings each angle into one turn
first and then the sum. The remainder by 360 is exact, so this keeps the direction, and there is
always a result; we do not refuse such a board. The sum keeps its sign: -90 stays -90, and 450
becomes 90. KiCad footprint text is the exception: its angle is from 0 up to 360, as before.

No writer prints a number that is not finite. A size that would pass the largest number is left
out with a note, such as the gap of a KiCad hatch or the diameter of an unplated round hole.

## Proposed crate layout and migration

| Proposed crate | Responsibility and current starting point |
|---|---|
| `dutchman-board-model` | Typed board/project document, units, geometry, and invariants; `board-model` moves here and evolves after approval |
| `dutchman-board-core` | Codec traits, reports, conversion planning, budgets, resource interfaces; no application-specific types |
| `dutchman-board-format-neutral` | JSON/schema and later CBOR encoding/decoding |
| `dutchman-board-format-altium` | `altium-pcbdoc` moves here, including project input; depends only on model/core, never on the CLI |
| `dutchman-board-format-kicad` | `kicad-pcb` moves here; add project writer after documented target scope is proven |
| `dutchman-board-format-tscircuit` | `tscircuit-json` moves here; no implicit executable-source compilation |
| `dutchman-board-write-step` | `board-step` moves here and evolves; exact substrate/plating output |
| `dutchman-board-write-ipc2581`, `dutchman-board-write-fabrication` | Later bounded manufacturing targets |
| `dutchman-board-write-parts` | Extract package/overlay projection from the current command crate; preserve its contract |
| `dutchman-board-registry` | Assemble optional codecs and their capability tables |
| `dutchman-board` | Public library facade with feature-selected codecs; ordinary application dependency |
| `dutchman-board-cli` | `dutchman-board` executable, filesystem/resource policy, reports, and command dispatch |

These are proposed responsibilities, not a demand to rename everything at once.
We first add adapters while keeping current crates and entry points usable. We
move model references, variant handling, and resource policy out of the command
crate in separately tested steps. Geometry and model crates never depend on the
registry or CLI. Resource converters and source compilers are optional explicit
integrations, not transitive requirements for reading a board.

## Repository and packaging

The format lives in this repository as self-contained crates named `dutchman-board-*`,
under their own top-level folder (owner decision, 2026-12-17):

- They depend on no Dutchman Electronics crate and no Dutchman code. The
  reader, model, and STEP crates above move into these crates rather than being wrapped:
  they already depend on nothing else in this repository. The dependency runs
  one way: Dutchman Electronics (the command and package crate) uses them through
  its public API only, as any other application would.
- They carry their own license file, README, documentation, and tests, and build
  and test on their own (`cargo test` in that folder alone passes).
- Types, commands, and documents carry no "Dutchman" in their names; only the crate
  prefix does. The format gets its public name when we first publish it outside
  this repository.
- What is specific to the Dutchman CAD host stays in Dutchman Electronics: the
  parts package and its manifest, the overlays for the CAD host, and the host
  protocol. In the table above, `dutchman-board-write-parts` is therefore a Dutchman
  Electronics crate built on the format crates, not part of them.

There is no separate repository for now. If the format later moves out to be
published on its own, it takes its history and its public name then, and Dutchman
Electronics depends on a pinned released version. Until then, a change to the format
crates and their use in Dutchman Electronics may land in one pull request, but the
format crates' tests must pass without Dutchman Electronics.

## CLI contract

The following are proposed commands, not commands available today:

```text
name decode input.PcbDoc --out board.name.json --json
name dump input.kicad_pcb --out board.name.json --json
name check board.name.json --json
name convert board.name.json --to kicad --target-version RELEASE --out project/ --json
```

`decode` parses native or neutral input and writes the normalized neutral artifact
plus decode report; it does not imply semantic validation succeeded. `dump` is the
canonical JSON inspection path and accepts the same inputs, optionally using `--out
-` for stdout. `check` decodes/parses and validates the document; it returns
findings and inherited decode notes. `convert` decodes, checks, plans losses, then
encodes. Invalid structure always refuses conversion. `--from` resolves explicit
format selection; `--to` and target release must select a supported writer envelope.
`formats --json` lists read/write capabilities by release and feature domain.

`--json` reserves stdout for exactly one report object with `report_version`,
command, status (`ok`, `refused`, `failed`), source and target identities,
artifact paths/digests, validation findings, notes, loss counts, and a structured
refusal or null. Human progress goes to stderr. `--out -` and `--json` conflict;
artifact stdout instead permits `--report FILE` for machine-readable diagnostics.
Usage errors with `--json` still produce a report. Missing inputs or unwritable
reports cannot turn a failure into status `ok`.

Default conversion allows representational loss with a report; `--strict` refuses
Degraded/Dropped notes and unresolved semantic coverage before output is published.
Approximation, font substitution, resource fetching, refill, generated component
bodies, and source execution each require an explicit option even without strict
mode. The CLI is offline by default. An explicit allowed-code policy can approve
known losses without suppressing their notes. No overwrite occurs without an
explicit option. Unknown output versions and ambiguous formats refuse.

| Exit code | Meaning |
|---|---|
| 0 | Operation completed under the chosen policy; notes may still exist |
| 1 | Invalid input or structural/semantic validation error |
| 2 | Usage or option error |
| 3 | Unsupported format/version/feature or strict loss-policy refusal |
| 4 | File/resource I/O, missing required resource, or checksum failure |
| 5 | Resource/work/output budget exceeded |
| 6 | Unexpected internal failure; never a successful partial artifact |

When several failures apply, report all known findings and use the first fatal
stage's code. Reports distinguish refusal causes from loss severity. Cancellation
uses a structured failure when reporting is still possible; platform termination
status is outside this portable exit-code contract.

## License and application use

New library code, CLI code, schema, and original specification text are
**Apache-2.0**, the same as the repository (owner decision, 2026-12-17). Apache-2.0
provides an explicit patent grant. Offering MIT as well stays possible later;
withdrawing it once offered would not be. GPL applications
can use the library subject to their own combined-work obligations; that does not
require us to read their source. Any application may implement the format.

The repository currently declares Apache-2.0. This proposal does not relicense
existing work: existing contributions and adapted documentation require a rights
review and contributor authorization before offering MIT for the whole library.
Dependencies still follow the repository's MIT/Apache-2.0/BSD policy and need a
stated reason. Third-party models, fonts, fixtures, and attributed documents keep
their own licenses; embedding them does not grant redistribution rights. We must
publish clear notices for exceptions. No implementation may depend on copyleft
PCB code to learn or translate a file format.

## 3D projection on the same model

The 3D path is another writer pipeline:

```text
source board -> reader -> neutral design -> 3D projection -> STEP / parts package -> CAD application
                           |
                           +-> editable project / fabrication output
```

The projection consumes stack planes, outline, drill operations, copper/mask
geometry, text/fonts, fitted variant, component model instances, and free bodies.
It derives substrate and plating solids, coatings/overlays, and placements without
mutating the design. Appearance defaults, assumed plating, model substitution,
text outlines, tessellation, and overlay simplification are reported projection
choices. Saved fill validity is checked before using it. A 3D preview is not a
refill engine or evidence that design rules survived.

The existing parts-package adapter translates the proposed top-datum frame to
today's package frame and keeps model deduplication and transforms; it maps new
notes to the current report vocabulary without losing details in the separate
report. CAD integration stays outside the neutral model. A source-tool STEP
comparison tests this projection; it does not prove connectivity, rules, or editability.

The KiCad writer checks preserved title blocks, variants, pictures, tables, and
barcodes before constructing their working strings. Shared picture bytes count
for every placement. Table cells and variant fields check the output budget
while they are written, group processing spends work for memberships and
expanded forms, and final number formatting counts the bytes it scans. A limit
returns a structured refusal, with no partially written board. Ordinary board
output keeps the same order and content.
