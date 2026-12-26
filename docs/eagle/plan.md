# Eagle / Fusion Electronics XML board reader plan

Steps 1–9 are implemented for the pinned boards, with limitations documented in
[the support page](../support/eagle.md). Step 9 found cloud identifiers only,
not usable model assets or dimensions; asymmetric body bounds remain untestable.
The original evidence gates below record the implementation sequence.

We plan `eagle-brd` beside the other reader crates. The first goal is a board
with its stack, outline, copper, holes, and parts in the right places, followed
by text, mask, and model links. This change adds no reader, dependency, or fixture.
For the board data file we also read, from the `.sch` of the same name beside a board, which pad
of each part is which pin of its symbol. [The source register](sources.md#what-we-read-of-a-schematic)
lists those elements, the board of ours that shows each, and what is still assumed. Reading a
schematic as a whole is planned in [schematic-plan.md](schematic-plan.md).

Binary Eagle `.brd` files are outside the initial scope. A `.brd` suffix alone
cannot identify XML Eagle: other board formats use it too.

Read the [source register](sources.md) and [test-board plan](fixtures.md) before
implementation. Every format claim comes from the
openly licensed public boards in the test-board plan, observed and cited per
board, never from importer code, an installation's DTD, or memory.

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
invalid references, and arithmetic overflow with `ReadError`, never a crash.
Do not resolve the external DTD or expand document-defined entities; a normal
export's DOCTYPE may be recognized without loading it. Reject entity declarations
and malformed XML, test entity expansion attempts, and allow only explicitly
supported encodings. Unknown design content receives a counted, useful `Note`;
unsupported major versions return no misleading partial success. Every step must
test its supported version gate and report the design information still dropped.

## Units and coordinates: evidence gate

The proposed interpretation is millimeters for XML lengths. This is **to measure**
on the set: the board outline and part positions in each file must agree with the
board size and placements the maker publishes (product dimensions, assembly
drawings), across the Eagle 6.4 to 9.6.2 files, and with the file's own grid
settings where it states them. There is no checked unit citation yet.

The neutral model requires millimeters, degrees counter-clockwise, and Y up
([model interface](../../crates/board-model/src/lib.rs)). Measure source Y and
angle direction from asymmetric parts placed at known rotations and on the bottom
side in the set; do not borrow KiCad's coordinate transform. Measure the order of
mirror, rotation, and translation, bottom-side layer swaps, package-local versus
board coordinates, and text anchors separately. Convert at the reader edge once.

## Layer mapping worksheet

All proposed assignments below are **hypotheses to measure**, not format claims.
Each file declares its layers (number, name, and whether it is used); we
record what every board in the set declares and uses, and IDs no board uses stay
unverified. The groups cover
every requested number 1–52 without asserting an unsourced standard layer table.
We will replace each row with measured individual IDs and board citations before
coding that mapping. We will not infer a role solely from the numbering below.

| Candidate IDs | Neutral destination if measurement confirms the role | Required evidence |
|---|---|---|
| 1 | `LayerKind::Copper`, `Side::Top` if this is top copper | To measure on the set |
| 2–15 (each individually) | `Copper`, no face side, only when active in the measured stack; never activate all merely because IDs exist | To measure on the set |
| 16 | `Copper`, `Side::Bottom` if this is bottom copper | To measure on the set |
| 17–18 (each) | Initially `Other`; any pad/via aggregate role must expand to measured physical copper spans without drawing duplicate copper | To measure on the set |
| 19 | Initially `Other`; airwire/connectivity objects, if observed, get a Dropped note rather than physical copper | To measure on the set |
| 20 | `Outline` only if measured as board boundary and cutout geometry | To measure on the set |
| 21–22 (each) | `Silkscreen` with measured face if observed as legend artwork | To measure on the set |
| 23–24 (each) | Initially `Other`; classify component-origin or placement aids separately from artwork if observed | To measure on the set |
| 25–28 (each) | Text role and face must be measured; render as silk only when export/UI evidence establishes that role | To measure on the set |
| 29–30 (each) | `SolderMask` with measured face if openings; not opaque positive mask shapes | To measure on the set |
| 31–32 (each) | `Paste` with measured face if paste openings; note unrendered paste content | To measure on the set |
| 33–34 (each) | `Other` with measured purpose/face, possibly assembly finish metadata; never assume mask | To measure on the set |
| 35–36 (each) | `Other`; measured adhesive role can use `LayerPurpose::GluePoints` and face | To measure on the set |
| 37–38 (each) | `Other`; report mechanical/test information until role is established | To measure on the set |
| 39–40 (each) | `Other`; measured component restriction/courtyard meaning must not be silently promoted to rendered geometry | To measure on the set |
| 41–43 (each) | `Other`; measured routing/via restrictions receive notes, never copper solids | To measure on the set |
| 44–45 (each) | `Other`; if drill/slot documentation, distinguish it from actual pad/via drill geometry | To measure on the set |
| 46–48 (each) | `Other`; determine machining/dimension/documentation purposes before assigning one | To measure on the set |
| 49–52 (each) | `Other`; preserve measured names and note unused design data; no guessed geometry | To measure on the set |

For user-defined or renamed layers retain the original name and ID in listing
metadata. Pair sides only from measured rules. An unknown role remains `Other`
with a note. Layer existence does not establish a physical stack position.
Populate `Layer.position` and `Board.stack` from a measured stack definition;
otherwise disclose unknown/default thickness and any evenly spaced approximation.
Do not count inactive copper as real layers. Do not equate a signal plane with
`LayerKind::Plane` unless measured negative-plane semantics actually require it.

## Board edge drawn in a part

A board whose Dimension wires leave a gap can draw the missing piece in a placed package. We
close such an edge with the package's wires and name the part in a note
([format notes](format-notes.md#board-edge-drawn-in-a-part)). An edge drawn only in packages,
with no wire of the board's own, is not read.

## Small implementation pull requests

Every row ends with a runnable command and tests against the named boards.
Commands are future interfaces, not capabilities added by this documentation.
Run tests through the normal project checks when implemented; each geometry test
uses independent README numbers and a 0.001 mm tolerance. Each pull request must
include LEGAL.md's true provenance declaration and report unimplemented content.

| Order | Deliverable and board gate | Runnable result at the end |
|---|---|---|
| 1. Detect / info | Add `fixtures/eagle/fetch.sh` use in CI, add crate, and register `InputFormat`. Recognize XML board structure from evidence, distinguish libraries/schematics/binary files; enforce bounds and version policy. Test malformed XML, truncated headers, wrong `.brd`, entities, and oversized input. | `dutchman-electronics info empty-outline.brd --json` identifies supported XML versions and current limits. |
| 2. Outline and stack | WS2812, Pro Micro, MicroMod ESP32: exact lines, arcs, nested cutouts, measured thickness, and active copper order. Test open/ambiguous contours and unavailable thickness with useful errors/notes. Introduce only measured stack fields. | `dutchman-electronics read outline-cutout.brd --out output --json` produces a board solid, or an explicit missing-thickness diagnostic. |
| 3. Copper | OpenLog, Qwiic Joystick, LiPo Fuel Gauge: tracks and arcs; SMD and through-pad copper; rounded shapes and polygons. Determine whether pour boundaries or resolved fills are actually saved. A polygon intent is not a finished fill; do not invent clearance/thermal results. Start with saved representable geometry and note unresolved pours. | `read copper.brd --out output --json` draws supported copper and states exactly which pours are omitted. |
| 4. Drills / vias | Artemis, Edge panel, MicroMod ESP32: round and any observed shaped holes, plating, annuli, physical spans, blind vias (Artemis); buried vias untested. Validate endpoints against active stack; invalid/unknown spans cannot become through holes silently. | `read vias.brd --out output --json` includes holes and plating at measured depths. |
| 5. Parts at placements | All boards: resolve the library/package definitions saved in the board, reference/value, origins, pads, and graphics, top/bottom rotation/mirroring. Test missing definitions and repeated identifiers. Keep model lists empty until supported. | `read placed-parts.brd --out output --json` includes correctly placed parts and package geometry. |
| 6. Silkscreen / text | All boards: lines/arcs and vector text, anchors, names/values and mirrored bottom text. No extraction or copying of proprietary font programs. If glyphs are absent and no permitted font source exists, note any substitute and its measured limits. | `read vector-text.brd --out output --json` shows supported legend with documented font accuracy. |
| 7. Mask | OpenLog, Artemis: explicit openings, automatic rule-derived openings only after measurement, tenting, and per-side expansion. Keep paste distinct and note it until supported. Test negative/oversized expansions. | `read mask.brd --out output --json` shows measured openings on both faces. |
| 8. Layers listing | All boards: complete measured layer table, names, roles, pairs, and counts, including unused and unknown layers. Add overrides only when geometry can honor them; test listing/read consistency and count vias on their physical spans. | `dutchman-electronics layers placed-parts.brd --json` lists retained and omitted roles. |
| 9. 3D links | All boards: determine whether XML contains a usable model reference, local file, or cloud-only identifier. Preserve supported references via `ModelSource`/`ModelRef`; note unavailable cloud bodies. No implicit fetching, SDK resolution, or fabricated filenames. Test asymmetric top/bottom box bounds and missing assets. | `read model-link.brd --out output --json` includes an explicitly supplied supported model or a precise missing-link note. |

The order follows the existing KiCad reader's board-first progression, using its
[crate README](../../crates/kicad-pcb/README.md) and fixture README conventions,
never its upstream source. Stack interpretation can begin with the outline step;
blind vias are covered by Artemis; buried vias stay untested until a public board has one. Each step is
independently useful and must not advertise later steps as supported.
