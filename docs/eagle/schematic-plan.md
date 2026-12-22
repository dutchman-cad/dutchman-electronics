# Eagle / Fusion Electronics schematic plan

**Status:** `eagle_brd::schematic` now reads these files, and
[the schematic page](../neutral-format/schematic.md#from-a-fusion-electronics-sch) says what it
keeps and leaves out. The rest of this page is the evidence inventory and plan it was built from.
The missing files named at the end are still missing.

We planned to read XML `.sch` files into a neutral schematic model. We keep the
existing `Board` and `InputFormat` boundary intact. A schematic needs sheets and electrical connections
rather than a board substrate.

## Sources and limits

We use only our CC0 fixtures under
[`crates/eagle-brd/tests/boards/fusion`](../../crates/eagle-brd/tests/boards/fusion),
their `README.txt` numbers, and their `expected.json` records. The companion
`.sch.scr` files describe construction intent; the saved `.sch` files are the
XML evidence. We use no installation DTD, importer source, or external format
specification. The files declare `<!DOCTYPE eagle SYSTEM "eagle.dtd">`; a future
reader must never resolve that external reference.

The README headers still contain `FUSION-VERSION` and `DATE` placeholders.
The XML root says `<eagle version="9.7.0">`; we record that observed value without
claiming a measured Fusion release or compatibility with other versions.

| Fixture directory and matching `.sch` basename | Observed contents | `expected.json` schematic coverage |
|---|---|---|
| `f08-4layer` | One sheet, six parts, six instances, and four library pins | `schematic: null` |
| `f09-blind-buried` | One sheet, six parts, six instances, and four library pins | `schematic: null` |
| `f10-custom-part` | One sheet, seven parts, seven instances, and seven library pins | `schematic: null` |
| `f11-schematic` | Two sheets, seven parts, seven instances, seven library pins, two nets, three segments, and one bus | Explicit schematic expectations below |
| `f12-design-rules` | Same schematic counts as f11 | Same schematic expectations as f11 |

The four or seven pins above count definitions across library symbols, not pins
expanded across every placed instance. f08–f10 contain no sheet nets or buses.
All five files lack `pinref`, `junction`, and `label` elements. We cannot give an
observed XML shape for those absent elements.

## Observed XML and expected fields

Every example line in the following table is copied from
[`f11-schematic.sch`](../../crates/eagle-brd/tests/boards/fusion/f11-schematic/f11-schematic.sch).
Paths start at `eagle/drawing/schematic`; library paths continue through
`libraries/library`. These are observed shapes, not an exhaustive grammar.

| Element | Observed path, fields, and example line | Fields recorded in `expected.json` |
|---|---|---|
| Sheets | `sheets/sheet`, with `plain`, `instances`, `busses`, and `nets` children. Example: `<sheet>`. The sheet has no identifier attribute; we number these two sheets by document order. | `schematic.sheets = 2`; `schematic.sheet_parts` has keys `"1"` and `"2"`. |
| Parts | `parts/part`: `<part name="R1" library="fixtures" deviceset="R0603" device="" value="10k"/>`. The empty device name is an observed value. | `parts.count` and `parts.list[].ref`, `.value`, and `.package` describe board parts with matching references. No schematic library, deviceset, or device fields are recorded. |
| Instances | `sheets/sheet/instances/instance`: `<instance part="R1" gate="G$1" x="20" y="20" smashed="yes">`. It contains text attributes, for example `<attribute name="NAME" x="-44.516" y="84.516" size="1.778" layer="95"/>`. | `schematic.sheet_parts` records membership only. It does not record instance coordinates, gate, smashed state, or text placement. `parts.list[].x`, `.y`, `.rot`, and `.side` are board placements. |
| Pins | `libraries/library/symbols/symbol/pin`: `<pin name="1" x="-193.548" y="32.258" length="short" direction="pas"/>`. These are local symbol definitions. | None: no pin coordinates, lengths, directions, or connectivity expectations. |
| Nets | `sheets/sheet/nets/net`: `<net name="D0" class="0">`, containing a segment. | `schematic.stub_nets = ["D0", "D1"]`. Top-level `nets.count` and `nets.names` describe board nets B1, GND, and SIG in f11, not these schematic stubs. No schematic class expectation. |
| Segments | `sheets/sheet/nets/net/segment` and `sheets/sheet/busses/bus/segment`: `<segment>`, each containing one wire here. | No segment count or membership field. |
| Wires | Net segment: `<wire x1="20" y1="60" x2="20" y2="50" width="0.1524" layer="91"/>`. Bus segment: `<wire x1="10" y1="60" x2="60" y2="60" width="0.762" layer="92"/>`. Library symbols and packages also contain wires; their parent path distinguishes graphics from net geometry. | No schematic endpoint, width, or layer fields. Top-level `tracks` measures board copper only. |
| Junctions | Absent in f08–f12; no observed example line or attribute shape. | None. |
| Labels | Absent in f08–f12; no observed example line or attribute shape. Library `text` and instance `attribute` elements are present, but do not establish a `label` shape. | None. |
| Buses | `sheets/sheet/busses/bus`: `<bus name="D[0..1]">`, containing a segment and its wire. The saved container spelling is `busses`. | `schematic.bus = "D[0..1]"` and `schematic.bus_count = 1`. No bus geometry or explicit member relationship fields. |

We also observe the resolution chain needed to place symbols. In that same file,
`<deviceset name="R0603" prefix="R" uservalue="yes">` contains
`<gate name="G$1" symbol="R" x="0" y="0"/>`, and its devices contain
`<device name="" package="R0603">` with
`<connect gate="G$1" pin="1" pad="1"/>`. We must distinguish this library
pin-to-pad mapping from a net's connection to a placed pin: no `pinref` is present.
None of those gate or connect fields has a schematic expectation in the JSON.

In both f11 and f12, `schematic.sheet_parts` records R1, R2, R3, and J1 on
sheet 1, and R4, R5, and U1 on sheet 2. The bus and both stubs are on sheet 1;
sheet 2 has empty `busses` and `nets` containers. The JSON does not record those
net and bus sheet assignments. The stubs touch the drawn bus line, but these
files provide no explicit bus membership or connected-pin evidence. We must not
invent connections from that drawing or from matching board net names.

## Future neutral model and implementation order

We propose a format-independent schematic model with ordered sheets, part
identities and values, reusable symbol definitions, placed gate instances, local
pins, nets with explicit pin references, drawn segments, junctions, labels, and
buses. We keep symbol-local coordinates distinct from sheet coordinates and
board placements. Lengths will be millimeters; angles will be degrees,
counter-clockwise, with Y up. We retain source identifiers for diagnostics, while
keeping Eagle library resolution details inside a future format reader.
This is a proposed boundary, not a Rust API or a new crate in this change.

1. **Inventory and detection.** Recognize the observed `eagle/drawing/schematic`
   path separately from a board or library. Bound input bytes, XML depth, string
   lengths, object counts, and reference resolution. Reject malformed XML,
   nonfinite numbers, duplicate identities, and unresolved required references
   with a clear error. Never fetch external entities or library assets.
2. **Sheets and parts.** Retain document order and resolve each part through its
   library, deviceset, device, gate, and symbol. Use f11 and f12 to test the exact
   two-sheet membership above; use f08–f10 as single-sheet comparisons.
3. **Symbols and instances.** Preserve local pin geometry and sheet placements
   separately. Add independent schematic coordinate expectations before testing
   placement or transforms. The unusually large symbol coordinates in the XML
   must not be silently rescaled to look plausible. All observed gates are
   `G$1`; multiple gates, instance rotation, and mirroring need new fixtures.
4. **Net and bus drawings.** Preserve explicit names, segment grouping, wire
   endpoints, and widths from f11 and f12. Assert the recorded stub names and bus
   count now; add independent geometry expectations before a reader implements
   this step. Keep buses distinct from electrical nets. Range expansion and
   connections across sheets need controlled evidence before implementation.
5. **Electrical connections and annotations.** Wait for new CC0 fixtures with
   connected pins, junctions, and labels. Compare one controlled change at a
   time, then document the observed shapes and implement them. No reader change
   may fill these gaps from assumptions.

Anything a future reader omits must produce a `Note`, including unsupported
symbol graphics, text attributes, electrical classes, and bus semantics. We must
retain electrical connectivity explicitly or report its loss; successful drawing
alone cannot count as a successful electrical import. No implicit cloud fetches
or guessed package models belong in this plan.

## Test gates and missing evidence

We can test the existing JSON's two-sheet membership, part references, part values,
stub net names, bus name, and bus count. We cannot use `schematic: null` as an
expectation of an empty schematic: f08–f10 have placed parts. Board positions,
track lengths, via spans, and design rules do not establish schematic geometry.

Before implementing geometry, we need an updated CC0 schematic README and
expected record listing sheet coordinates, symbol-local pins, instance angles,
wire endpoints, wire widths, segment grouping, and text placement. Comparisons
must use a 0.001 mm tolerance against those independent numbers.

Before implementing electrical references and annotations, we need a new CC0
fixture pair, for example `schematic-connected-pins`, with two explicitly wired
pins and a written net membership table; a controlled junction variant with
known coordinates; and a label variant with exact text, anchor, and orientation.
We also need a same-name net on two sheets and explicit bus member connections
to establish cross-sheet and bus behavior. We cannot supply XML example lines
for these features until the saved files exist.

Future reader tests must cover malformed XML, missing definitions, duplicate
identifiers, oversized counts, nonfinite coordinates, and unsupported content
with notes. This documentation change can be checked independently by comparing
every quoted XML line and the inventory counts against the existing CC0 files.
