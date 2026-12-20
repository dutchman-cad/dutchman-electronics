# Delivery and acceptance

We build one milestone at a time. On 2026-12-20 the owner reordered the milestones
so that the first conversion a user can run is an Altium board written out as a
KiCad board and as a tscircuit board. The table below is the current order.

## Milestones and exit criteria

| Milestone | Scope | Exit criteria |
|---|---|---|
| 0: Review | Approve model, precision/frame, notes, legal boundaries, and target order | Owner decisions recorded for the questions in the overview; required semantics have no conflicting definitions |
| 1: Neutral foundation | Model types, validator, canonical JSON with a generated schema, notes/code registry, semantic comparison; a small library/CLI for neutral decode/dump/check | Valid and invalid examples cover every object family, exact curves, unknown values, and references; schema and semantic validation agree on their separate responsibilities; neutral write/read is semantically equal and canonical reserialization is byte-identical; hostile inputs refuse safely |
| 2: First conversion: Altium in; KiCad and tscircuit out | Altium reader adapter into the neutral document; an editable KiCad writer (`.kicad_pcb` and `.kicad_pro`, one named release); a tscircuit Circuit JSON writer; reading the written files back through the existing `kicad-pcb` and `tscircuit-json` readers, adapted only for the declared envelope | Altium test boards compare against their README numbers after reading. Altium → neutral → KiCad → read and Altium → neutral → tscircuit → read are equal over each target's declared envelope; every feature outside it carries a named encode note. KiCad opens, saves, and exports our written projects; tscircuit's own tooling loads our Circuit JSON. `.kicad_pro` source terms and field coverage are cleared before we write its fields. Unknown design intent remains unknown |
| 3: More reader adapters | KiCad and tscircuit as full sources; Fusion Electronics through `eagle-brd` (see below); retain current 3D output through the parts adapter | Per-reader feature/release matrix and loss ledger; controlled fixtures compare against their README numbers; unknown design intent remains unknown |
| 4: Design coverage | Fill connectivity/rules, padstacks, designed pours, annotations, variants, groups, and layer roles in bounded reader steps | Each added feature has one-change fixtures and independent expected values, successful edit/write/read checks for both writers where representable, and failure/loss checks where not; no silent metadata omissions |
| 5: Other outputs | Optional CBOR; IPC-2581 after clearance; Gerber X2/Excellon; extended STEP and parts output | Binary/JSON semantic equality and deterministic bytes; manufacturing schema/viewer checks and source export comparisons; every output publishes its retained and lost domains |
| 6: More formats | Select one candidate only after source clearance | Published source/terms register, version envelope, controlled fixture series, full transfer accounting, independent application checks, and the same round-trip bar |
| 7: Schematic phase | Linked sheets, symbols, pins, nets, and electrical intent | Stable cross-links across reference renaming and PCB/schematic revisions; dedicated spec review and acceptance suite before claiming schematic interoperability |

Milestone 1 comes first, with hand-sized neutral examples, not another
proprietary decoder. Milestone 2 is the first conversion a user can run; it
supports a small and explicit editable envelope, and it must refuse or name features
outside it. Reading the written KiCad and tscircuit files back is part of its
round-trip check, not a claim that those readers are complete sources; that is
milestone 3. Later milestones do not justify claiming complete conversion early.

## Fusion Electronics reader

Fusion Electronics saves the Eagle XML board format, so its `.brd` export is read
by `eagle-brd`. [The Fusion page](../eagle/fusion.md) measures that reader on our
CC0 Fusion test boards, one feature apart. It already reads the outline with arcs
and cut-outs, copper layer count, tracks, vias (position, drill, span), parts,
pads, unplated holes, and net names on tracks. What a Fusion source adapter
still needs:

- an adapter from `eagle-brd` into the neutral document, with Fusion's version
  envelope recorded per board;
- polygon pours drawn as copper, via diameters, plated pad drills, and nets
  carried only by a via, which the Fusion page lists as not yet read;
- the design-rule and autorouter sections, now counted as not read;
- named losses for what the XML export does not carry: Fusion's 3D package
  links, cloud library links, and the separate `.sch` schematic.

We do not assume that Fusion's native design storage equals the XML export, and
the [candidate register](formats.md) limits still apply.

## Round-trip protocol

For each supported source/target/version pair, let A be the source document,
N its decoded neutral model, W the written target, and N2 the target re-decoded:

```text
A -> decode -> N -> neutral write/read -> N1 -> target write -> W -> decode -> N2
```

Require N = N1 without semantic loss. Require N1 = N2 over the target's declared
supported domains. The complete comparison also lists every unsupported domain
and requires a matching encode note; excluding a domain does not earn a lossless
claim. Keep decode and encode losses separate so preexisting reader omissions
cannot disappear in a comparison between two incomplete reads. Decode notes remain
attached to the provenance of the converted result.

Also open W in the target application, save W2, read W2, and compare again. Exercise
edits (move/rotate a component, change a net, margin, rule, or zone) so byte replay
cannot stand in for a writer. Test source-less neutral generation. Application
acceptance complements our reader; two matching bugs in our own codecs cannot
supply independent evidence.

## Equality by element

We compare IDs directly on neutral round trips. Across formats, establish a unique
bijection using persistent source links where available, then explicit structural
matching. Duplicate labels, symmetric ambiguity, or missing ownership must produce
a comparison failure or an unresolved finding, never an arbitrary nearest match.

| Element | Equality requirement |
|---|---|
| Stack/layers | Role, kind, side, ordered physical strata, materials, polarity, thickness/Z, pairing, and unknown states; compare numbers within declared numeric tolerance |
| Boundary/regions | Same island/hole topology and exact curve families, trim intervals, and direction; contour start and traversal may canonicalize without changing region meaning |
| Curves/routes | Same analytic carrier or spline degree/knots/weights/control points, path order, width, cap/join, layer, and net; faceted arcs/Béziers fail exact equality even when visually close |
| Components/variants | Footprint ownership, pin mapping, side/mirror/rotation/translation and fitted/value/model overrides for every variant; no reliance on designator alone |
| Pads/drills/vias | Per-layer shapes including no-copper states, numbers/nets, thermal/margin inheritance, drill profile/offset, plating, span, back-drill, and tenting |
| Zones/keepouts | As-designed contours, layers/net, priority/tie semantics, fill rules/hatch, constraints, and affected classes; compare saved fill separately with validity and engine metadata |
| Text/graphics | Literal expressions and scope plus snapshot, font identity/data, geometry, anchor/mirror, style, visibility, frame/table/barcode/dimension semantics and references |
| Electrical rules | Net membership, aliases/ties/classes, selectors, priority, and typed values; opaque expressions remain byte-identical but are not treated as executable equality |
| Models/free bodies | Resource bytes/digests or exact link and native checksum, units, transform, ownership, appearance, and visibility; compare transformed test points as well as coefficients |
| Groups/locks | Membership/nesting and explicit/unknown flags, without flattening |
| Fidelity/notes | Neutral cycles preserve opaque bytes, digests, extension values, and notes; operation reports compare stable codes, dispositions, object coverage, and counts, not message wording |

For numeric fields preserved directly by the neutral writer, require identical
binary64 values after parse. For mathematically equivalent normalized geometry,
use declared linear/angular tolerances and verify topology and curve type too.
Target quantization has its own recorded error limit. Do not add errors together
indefinitely across conversions or silently widen tolerances to get a pass.

## Independent measurements and hardening

Each controlled fixture has a CC0 declaration, source application/release, exact
numbers, save options, and one changed feature. Include both sides, rotations,
mirrors, multilayer spans, custom shapes with holes, full circles/major arcs,
Béziers, unknown values, and out-of-envelope features. Never infer expected values
from our decoded model.

For physical 3D output, follow our [STEP comparison
process](../../CONTRIBUTING.md#compare-an-altium-step-export) and [recorded Altium
results](../altium-step-comparison.md), with source export options and origin fixed.
Compare board face boundaries, thickness, cutout/drill counts and sizes, spans, body
transforms, and bounds; compare area/volume where meaningful. Do not fit away
placement errors. Altium STEP omits copper/mask/silk in the observed release, so it
cannot validate those domains. Use applicable source layer exports with their
recorded options instead. Distinguish measured reference limitations from
implementation defects.

For manufacturing, compare layer roles, artwork topology with its boundary error,
drill plating/span/tool geometry, net attributes, and declared output precision
against source exports. For editable projects, verify nets/rules/zone intent in
saved target files as well as the visible board. An independent application or
published schema must check each writer; an attractive image alone is insufficient.

Test deterministic bytes across repeated runs and all three supported platforms.
Fuzz parser framing, numeric conversion, schema parsing, fonts, resources,
validators, and writers; test truncation, malformed references, cyclic groups,
compression bombs, and work exhaustion. Resource refusal must leave no published
partial artifact. Each capability claim needs both positive and negative tests,
a named source/target version, independent evidence, and precise remaining losses.
