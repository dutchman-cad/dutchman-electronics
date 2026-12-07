# Planned Eagle / Fusion Electronics XML board reader

We plan `eagle-brd` beside the other reader crates. The first goal is a board
with its stack, outline, copper, holes and parts in the right places, followed
by text, mask and model links. This change adds no reader, dependency or fixture.
Binary Eagle `.brd` files are outside the initial scope. A `.brd` suffix alone
cannot identify XML Eagle: other board formats use it too.

Read the [source register](sources.md) and [fixture plan](fixtures.md) before
implementation. External verification is blocked: we have not obtained the
Autodesk DTD or XML documentation, quoted their terms, checked current Linux
installer availability, or established free-license permission for our fixtures.
No XML layout or layer-number meaning is established by this plan. We can
resolve those gates from allowed documentation or our own entitled exports;
we must not fill them from importer code or memory.

## Boundary and parser

`eagle-brd` will implement `board_model::InputFormat` and return `ReadOutcome`
with `Board`, `Note`, and any supported model data. Its only workspace dependency
will be `board-model`; it will have no Dutchman or SolidCraft dependencies.
The command crate registers it and gathers any explicitly requested local model
files. Parsing bytes must not read a filesystem or access a network.

We propose the pure Rust `quick-xml` streaming parser, subject to verifying the
pinned release's expected MIT license and all transitive licenses as described
in [sources](sources.md). We need XML tokenization and attribute decoding, not
another application's Eagle importer. No Eagle parser code will be consulted.
Confirm compatibility with the workspace's unsafe-code policy before adding it.

Before recognizing geometry, enforce `MAX_INPUT_BYTES`, bounded nesting, attribute
lengths, decoded text bytes, object counts, vertices, and loop work. Publish the
chosen limits and test every boundary. Reject non-finite and out-of-range values,
invalid references and arithmetic overflow with `ReadError`, never a crash.
Do not resolve the external DTD or expand document-defined entities; a normal
export's DOCTYPE may be recognized without loading it. Reject entity declarations
and malformed XML, test entity expansion attempts, and allow only explicitly
supported encodings. Unknown design content receives a counted, useful `Note`;
unsupported major versions return no misleading partial success. Every step must
test its supported version gate and report the design information still dropped.

## Units and coordinates: evidence gate

The proposed interpretation is millimeters for XML lengths. This is **to measure
on F01 and F03a**, not yet a verified vendor-format fact: compare the known 50 by
30 outline and 10 by 0.5 track to their saved numeric values; repeat with a
changed display grid/unit to distinguish storage units from UI units. The allowed
evidence will be those CC0 exports and their README.txt files, or an explicitly
cleared document section added to the source register. There is no checked unit
citation available yet.

The neutral model requires millimeters, degrees counter-clockwise and Y up
([model interface](../../crates/board-model/src/lib.rs)). Measure source Y and
angle direction on F02/F03 and asymmetric package F10; do not borrow KiCad's
coordinate transform. Measure order of mirror/rotation/translation, bottom-side
layer swaps, package-local versus board coordinates, and text anchors separately.
Convert at the reader edge once. Check top and bottom world coordinates and 3D
axes against our own exports before setting `Placement` and `ModelRef` fields.

## Layer mapping worksheet

All proposed assignments below are **hypotheses to measure**, not format claims.
F13 records the actual name, number, role and side from the authoring program
and exported file for every ID; unavailable IDs stay unverified. The groups cover
every requested number 1–52 without asserting an unsourced standard layer table.
We will replace each row with measured individual IDs and fixture citations before
coding that mapping. We will not infer a role solely from the numbering below.

| Candidate IDs | Neutral destination if measurement confirms the role | Required evidence |
|---|---|---|
| 1 | `LayerKind::Copper`, `Side::Top` if this is top copper | To measure on F01, F03a, F13-1 |
| 2–15 (each individually) | `Copper`, no face side, only when active in the measured stack; never activate all merely because IDs exist | To measure on F09 and F13 for each available ID |
| 16 | `Copper`, `Side::Bottom` if this is bottom copper | To measure on F01, F05-bottom, F13-16 |
| 17–18 (each) | Initially `Other`; any pad/via aggregate role must expand to measured physical copper spans without drawing duplicate copper | To measure on F04/F06 and F13-17/18 |
| 19 | Initially `Other`; airwire/connectivity objects, if observed, get a Dropped note rather than physical copper | To measure on F03 and F13-19 |
| 20 | `Outline` only if measured as board boundary and cutout geometry | To measure on F01/F02 and F13-20 |
| 21–22 (each) | `Silkscreen` with measured face if observed as legend artwork | To measure on F08/F10 and F13-21/22 |
| 23–24 (each) | Initially `Other`; classify component-origin or placement aids separately from artwork if observed | To measure on F10 and F13-23/24 |
| 25–28 (each) | Text role and face must be measured; render as silk only when export/UI evidence establishes that role | To measure on F08/F10 and F13-25 through F13-28 |
| 29–30 (each) | `SolderMask` with measured face if openings; not opaque positive mask shapes | To measure on F12 and F13-29/30 |
| 31–32 (each) | `Paste` with measured face if paste openings; note unrendered paste content | To measure on F05 and F13-31/32 |
| 33–34 (each) | `Other` with measured purpose/face, possibly assembly finish metadata; never assume mask | To measure on F13-33/34 |
| 35–36 (each) | `Other`; measured adhesive role can use `LayerPurpose::GluePoints` and face | To measure on F13-35/36 |
| 37–38 (each) | `Other`; report mechanical/test information until role is established | To measure on F13-37/38 |
| 39–40 (each) | `Other`; measured component restriction/courtyard meaning must not be silently promoted to rendered geometry | To measure on F10 and F13-39/40 |
| 41–43 (each) | `Other`; measured routing/via restrictions receive notes, never copper solids | To measure on F04/F07 and F13-41/42/43 |
| 44–45 (each) | `Other`; if drill/slot documentation, distinguish it from actual pad/via drill geometry | To measure on F06 and F13-44/45 |
| 46–48 (each) | `Other`; determine machining/dimension/documentation purposes before assigning one | To measure on F02 and F13-46/47/48 |
| 49–52 (each) | `Other`; preserve measured names and note unused design data; no guessed geometry | To measure on F13-49/50/51/52 |

For user-defined or renamed layers retain the original name and ID in listing
metadata. Pair sides only from measured rules. An unknown role remains `Other`
with a note. Layer existence does not establish a physical stack position.
Populate `Layer.position` and `Board.stack` from a measured stack definition;
otherwise disclose unknown/default thickness and any evenly spaced approximation.
Do not count inactive copper as real layers. Do not equate a signal plane with
`LayerKind::Plane` unless measured negative-plane semantics actually require it.

## Small implementation pull requests

Every row ends with a runnable command and tests against the named fixtures.
Commands are future interfaces, not capabilities added by this documentation.
Run tests through the normal project checks when implemented; each geometry test
uses independent README numbers and a 0.001 mm tolerance. Each pull request must
include LEGAL.md's true provenance declaration and report unimplemented content.

| Order | Deliverable and fixture gate | Runnable result at the end |
|---|---|---|
| 1. Detect / info | Clear source/authoring gates, export F01, add crate and register `InputFormat`. Recognize XML board structure from evidence, distinguish libraries/schematics/binary files, enforce bounds and version policy. Test malformed XML, truncated headers, wrong `.brd`, entities and oversized input. | `dutchman-electronics info empty-outline.brd --json` identifies supported XML versions and current limits. |
| 2. Outline and stack | F01/F02/F09: exact lines, arcs, nested cutouts, measured thickness and active copper order. Test open/ambiguous contours and unavailable thickness with useful errors/notes. Introduce only measured stack fields. | `dutchman-electronics read outline-cutout.brd --out output --json` produces a board solid, or an explicit missing-thickness diagnostic. |
| 3. Copper | F03/F05/F06/F07: tracks, arcs, SMD and through-pad copper, rounded shapes and polygons. Determine whether pour boundaries or resolved fills are actually saved. A polygon intent is not a finished fill; do not invent clearance/thermal results. Start with saved representable geometry and note unresolved pours. | `read copper.brd --out output --json` draws supported copper and states exactly which pours are omitted. |
| 4. Drills / vias | F04/F06/F09: round and any observed shaped holes, plating, annuli, physical spans, blind and buried vias where fixtures exist. Validate endpoints against active stack; invalid/unknown spans cannot become through holes silently. | `read vias.brd --out output --json` includes holes and plating at measured depths. |
| 5. Parts at placements | F10: resolve only our saved library/package definitions, reference/value, origins, pads and graphics, top/bottom rotation/mirroring. Test missing definitions and repeated identifiers. Keep model lists empty until supported. | `read placed-parts.brd --out output --json` includes correctly placed parts and package geometry. |
| 6. Silkscreen / text | F08/F10: lines/arcs and vector text, anchors, names/values and mirrored bottom text. No extraction or copying of proprietary font programs. If glyphs are absent and no permitted font source exists, note any substitute and its measured limits. | `read vector-text.brd --out output --json` shows supported legend with documented font accuracy. |
| 7. Mask | F12/F04/F05: explicit openings, automatic rule-derived openings only after measurement, tenting and per-side expansion. Keep paste distinct and note it until supported. Test negative/oversized expansions. | `read mask.brd --out output --json` shows measured openings on both faces. |
| 8. Layers listing | F13 plus all geometry fixtures: complete measured layer table, names, roles, pairs and counts, including unused and unknown layers. Add overrides only when geometry can honor them; test listing/read consistency and count vias on their physical spans. | `dutchman-electronics layers placed-parts.brd --json` lists retained and omitted roles. |
| 9. 3D links | F11: determine whether XML contains a usable model reference, local file or cloud-only identifier. Preserve supported references via `ModelSource`/`ModelRef`; note unavailable cloud bodies. No implicit fetching, SDK resolution or fabricated filenames. Test asymmetric top/bottom box bounds and missing assets. | `read model-link.brd --out output --json` includes an explicitly supplied supported model or a precise missing-link note. |

The order follows the existing KiCad reader's board-first progression, using its
[crate README](../../crates/kicad-pcb/README.md) and fixture README conventions,
never its upstream source. Stack interpretation can begin with the outline step;
partial-depth hole support waits for an entitled four-layer export. Each step is
independently useful and must not advertise later steps as supported.
