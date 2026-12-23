# Formats and sources

## Existing readers

We move the existing readers behind the proposed model through explicit adapters
first. These are physical/3D capabilities today, not full editable-design support.
The baseline is the current source and measurement documents, not an exhaustive
conformance claim. New neutral fields remain unknown until backed by source evidence.

| Reader | What it fills today | Gaps before design round trips |
|---|---|---|
| [Altium PCB/project](../../crates/altium-pcbdoc/src/lib.rs) | Outline/cutouts, thickness, sheets of the stack with material and dielectric constant, layer/copper positions, tracks/arcs, pads including some inner/bottom shapes, vias with their spans, fills/regions/planes, drawn mask openings, text with embedded fonts, placements with multiple bodies/free bodies, embedded/linked models, appearance, project text parameters, and fitted/value variants | Loss tangent, copper weight, and core or prepreg of the stack; layer roles; designed pours and priorities instead of only copper results; net registry, pad/via connectivity, the values of netclasses, differential pairs, and rules other than board-wide track width and clearance; complete padstack thermals/paste; back-drill semantics; groups, locks, dimensions, and other annotations; raw variable expressions. No native writer |
| [KiCad PCB](../../crates/kicad-pcb/src/lib.rs) | KiCad 9/10 outline and cutouts, stack-derived physical planes, layers, placements/DNP and model links, tracks/arcs, pads/custom shapes and some padstack overrides, vias, saved zone fill and the settings of copper zones, text/graphics/fonts, appearance, and project text-variable resolution | Complete dielectric/material stack; complete padstacks, back-drills, nets/classes/rules/net ties; keepouts, fab/courtyard objects, groups, and locks; editable tables/dimensions/barcodes; exact Béziers currently approximated in drawing. No native writer |
| [tscircuit Circuit JSON](../../crates/tscircuit-json/src/lib.rs) | Board rectangle/polygon and thickness, holes/cutouts, plated holes, vias, SMT pads, traces, pours, silkscreen, placements, and model references; surrounding command resolves/generated bodies and appearance | Complete semantic connectivity and rule transfer, source-to-PCB identity, layer/material fidelity, padstacks, designed pours, annotations, and exact curve inventory. Compiled JSON is the reader input; compiling executable source must remain an explicit separate operation. No writer |
| [Eagle / Fusion Electronics XML](../../crates/eagle-brd/src/lib.rs) | Outline with arcs and cut-outs, copper layer count and stack, tracks and arcs, vias (position, drill, span), parts with pads, unplated holes, net names on tracks; solder paste of surface pads; core or prepreg of the stack; solid pours as designed pours with their computed fill, where filling them again keeps every connection; copper clearances, the distance from copper to the board's edge, and net classes with their nets ([which](../eagle/format-notes.md#design-rules-and-net-classes)); measured on Fusion test boards in [the Fusion page](../eagle/fusion.md) | Pours that stay fixed copper (see [the format notes](../eagle/format-notes.md#pour-zones)), pour cutouts, thermal relief geometry, hatch geometry, via diameters, plated pad drills, via-only nets, other design rules, net class widths, drills, and clearances, the separate schematic, and links to 3D packages or cloud libraries (not in the XML) |

The current `Board` retains optional net names on tracks, not a complete net
registry or pad/via net assignments. Regions preserve copper shape, not pour
intent. Some texts are already resolved and some graphics flattened; an adapter
cannot reconstruct their expressions or editable types. It must report this
incompleteness, not infer intent from geometry.

Evidence for known limits and measurements:
[KiCad feature gaps](../kicad-feature-gaps.md),
[padstacks and zones](../kicad-padstack-zone.md),
[stackup observations](../kicad-stackup.md),
[KiCad layer comparison](../kicad-layer-comparison.md),
[Altium STEP comparison](../altium-step-comparison.md),
[model formats](../model-formats.md), and [tscircuit](../tscircuit.md).
An audited feature/version matrix must eventually distinguish decoded intent,
derived geometry, opaque retention, dropped content, and write support.

## Candidate source register: all to check

We have not fetched or reviewed these external documents or their current terms
for this proposal. The titles below identify candidates to locate and clear,
not approved sources or evidence of a binary layout. Record exact edition,
publisher URL, retrieval date, terms, and allowed use before analysis. Availability
without payment or login alone does not establish unrestricted use.

| Candidate | Source documents or evidence to check | Terms and gate to check |
|---|---|---|
| EasyEDA / LCEDA | Public Standard PCB JSON/file-format descriptions and separate Pro format documentation if published; our controlled saves for each edition | Documentation reuse/use restrictions, Standard versus Pro coverage, save-file inspection rights; never infer one edition from the other |
| Eagle / Fusion Electronics | Openly licensed published boards and our own CC0 XML saves, as [the Eagle sources page](../eagle/sources.md) lists | No `eagle.dtd` and no file from an Eagle or Fusion installation; no SDK; no assumption that Fusion native internals equal EAGLE XML |
| OrCAD / Allegro | Public vendor ASCII/interchange format specifications if available; our one-change saves and authorized text exports | Cadence terms for publication and derived descriptions; reject NDA, toolkit, or restricted exporter specifications; no promised native binary path |
| PADS | Public PADS ASCII design-format documentation, with declared release; our controlled ASCII and native saves | Siemens publication and redistribution/use terms; ASCII evidence does not define native binary format |
| IPC-2581 | IPC-2581 published standard, revision-specific XML schemas, public consortium guidance, and our exports | IPC/consortium copyright, schema distribution, and implementation permissions; access terms and revision coverage; do not assume an openly readable PDF is unrestricted |
| ODB++ | Public ODB++ Design Format Specification for a named revision and our exported jobs | Siemens specification and trademark terms; implementation and example redistribution rights; no format toolkit; fabrication job coverage is not full editable design coverage |

If no acceptable publication exists, we use only our controlled saves with known
numbers and an evidence log, or defer the format. Every reader addition needs a
bounded feature/version scope, legally cleared sources, and focused CC0 fixtures.

## Writers

Every writer declares target format/release and a capability matrix, plans losses
before writing, validates the input, and returns encode notes. Native target limits
must not reshape the neutral model. Deterministic output means identical document,
resources, target release, and options produce identical bytes on every platform.

| Target | Required behavior and explicit boundary |
|---|---|
| Neutral file | Canonical JSON with a published schema first; optional deterministic CBOR later. Preserves every core value, unknown state, extension, note, and embedded resource without semantic loss |
| KiCad project | Write editable `.kicad_pcb` and `.kicad_pro`, plus required resource files, from KiCad's published file-format documentation and our saves only. Verify documentation coverage for the project file before implementing its fields. Preserve footprints, nets, arcs, zones as designed, rules and annotations within a named target envelope. Report unsupported features. KiCad-compatible applications open/import the emitted project through their own support; we do not claim every application accepts every version |
| tscircuit Circuit JSON | Write a Circuit JSON array of typed board elements that tscircuit's tooling loads. Before implementing, check the license and published element definitions of the Circuit JSON format for a named version. Preserve board outline, holes, pads, vias, traces, pours, silkscreen, and placements within a declared envelope; name everything else, such as rules, padstacks, and layer stacks beyond what the format holds, as encode notes |
| IPC-2581 | Write revision-specific validated XML after terms clearance. Preserve fabrication/assembly/net data that revision supports. Report missing editing semantics, unsupported rules, and unresolved assets; never advertise this as a complete native-design round trip |
| Gerber X2 / Excellon | Write layer artwork with attributes, drill/rout files by plating and supported span, and a manifest of layer roles, units, origin, and precision. Preserve circular interpolation where allowed. Curves requiring approximation need an explicit bound. Unknown/stale fills require refusal or an explicit refill step. These outputs lose editable components, rules, pour intent, and much connectivity; name each domain lost. Unrepresentable square holes or back-drills require a supported route/process description or refusal, never an invented round drill |
| STEP | Exact substrate, cutouts, holes, and supported analytic bodies; placed models and selected material layers where supported. Preserve true analytic geometry. Electrical/design intent and many annotations do not survive; name those losses. Mesh-only components need a declared separate conversion path or a note, never a claim of exact solids |
| Existing parts package | Preserve today's `dutchman.parts/1` external contract through an adapter: board/plating STEP, placed body resources, transforms, overlays, and notes. This is an assembly/display projection, not the neutral editable design file |

Before implementing Gerber/Excellon or STEP extensions, check the published Ucamco
Gerber X2 specification, an unrestricted Excellon drilling/routing description,
and the applicable STEP exchange specification and terms. Existing STEP behavior
remains backed by our current tests. No new external wire-layout claims appear here.

## Per-conversion loss accounting

We compare each path with [every field in the proposed model](model.md), not just
with today's smaller `Board`. A reader's inability to supply a field is not proof
that its source format lacks that field. Likewise, our chosen writer scope is not
proof that a published standard forbids it. We distinguish both below.

We use the codes and report fields in [transfer
accounting](document.md#notes-and-transfer-accounting). The tables specify
**required adapter/plan notes**, not diagnostics already implemented. We retain
existing free-text notes as `legacy.unclassified`, map `Warning` to `Degraded`, and
promote informational descriptions of real loss. We attach stage, object/source
location, field paths, and exact counts. We emit `source.unsupported_dropped`
(`Dropped`) for identified source data absent from the neutral result;
`target.feature_dropped` (`Dropped`) for named neutral data absent from the target;
and `target.intent_flattened` (`Degraded`) when only its rendered result survives.
We do not count an unknown field as a known dropped object. For unaudited coverage
we report `legacy.unclassified` (`Degraded`, `unresolved`) with **unknown, to
measure**, affected field paths, and the evidence still needed. This temporary code
must be replaced by registered coverage codes before implementation. Strict mode
refuses unresolved coverage.

### Field inventory used by every path

These groups enumerate the model fields so that broad labels such as “electrical
intent” cannot conceal omissions. A table reference to a group includes all its
fields unless the row explicitly names a preserved subset. Unknown source
presence stays unknown; we never manufacture defaults and call them source data.

| Group | Objects and fields from `model.md` |
|---|---|
| M01 Identity and document | Project, boards, shared resources, and optional schematics; stable nonempty object ID, name, attributes, source reference, optional lock; ID-based references and duplicate-designator findings |
| M02 Numbers and frames | Millimeters/degrees, checked precision and quantization, declared tolerances, retained source counts/scales; board origin and source-to-board transform; top datum, signed stack/seating planes; footprint origin/+X, side, and explicit mirror; decomposed and affine model placement with declared frame |
| M03 Curves and topology | Points, lines, circles, signed circular arcs/full circles, ellipses/elliptical arcs, quadratic/cubic Béziers, rational B-spline degree/control points/weights/knots/interval; ordered directed trimmed curve uses; contours, holes, winding, islands, fill rule; material boundary/cutouts distinct from outline artwork and drills |
| M04 Layers | ID, source name/identifier, kind, side, purpose roles, paired ID, copper signal/plane/mixed and polarity; logical order versus physical order; mechanical/user roles; mapping origin, unclassified geometry, and collision associations |
| M05 Stack and appearance | Nominal thickness separate from stratum totals; ordered strata, layer links, Z bounds/thickness, material, dielectric constant/loss tangent, copper weight, finish, core/prepreg subdivisions, the color and locked thickness of a sheet, silkscreen material, impedance control, edge connector, castellated, and plated edges; per-side mask color/opacity, silk color, finish look, edge color, original named color, and resolved RGBA |
| M06 Components and footprints | Occurrence/definition reference, designator, value, properties, placement, fitted state, schematic identity, and model instances; local pads/graphics/texts/rule areas/anchors |
| M07 Variants and groups | Component-ID-based fitted/value/footprint/model overrides with base design intact; nested group membership, names, and locks independent of ownership |
| M08 Pad geometry and identity | Number/pin mapping, component owner, net ID, local placement, shared padstack identity; explicit per-layer copper/no-copper/unknown; circle, oval, rectangle, roundrect, chamfer, trapezoid, polygon, exact custom unions/differences/holes; radii/chamfers/anchors/offsets/rotation; independent paste-only/mask-only pads |
| M09 Padstack process fields | Per-layer thermal mode/spoke count/angle/width/gap, clearance overrides; per-side mask/paste absolute/ratio margins and order; instance/footprint/board inheritance; tenting and drawn mask/paste openings separate from expansions |
| M10 Drills | Pad/via reference or standalone; round/slot/square/custom profile, dimensions/rotation/offset, plating state/thickness, finished-hole versus tool-size meaning, layer/depth endpoints, through/blind/buried spans |
| M11 Back-drills | Original-bore reference, entry side, tool diameter, stop layer/depth, remaining stub constraint |
| M12 Routes | Ordered path, net/layer, width/profile, end caps/joins, locks, exact lines/arcs/source curves and Bézier control points |
| M13 Vias | Net, placement, per-layer padstack/drills, through/blind/buried/micro/unknown type, connected span, tenting/mask margins, plugging/filling/capping, distinct stacked-microvia identities |
| M14 Zones | Designed boundary/holes, net, layer set, priority/ties, clearance, minimum width, thermals, island removal, hatch pitch/angle/width and fill style; separate exact filled regions by layer, engine/version/input digest and current/stale/unknown validity |
| M15 Plain copper | Layer, net, exact boundary/holes; identity as plain shape rather than zone and no invented fill rules/engine/validity |
| M16 Keepouts and rule areas | Spatial region, layer scope, affected classes, allowed/prohibited operations, rule overrides; no implied copper |
| M17 Text and fonts | Literal/expression/scope/resolved snapshot, layer/owner/visibility/mirror/anchor/size/pen/rotation/spacing/wrap/bold/italic/knockout; named stroke namespace/version or TrueType reference, bytes/digest/license; unresolved font and optional cached outlines distinct from editable text |
| M18 Graphics and annotations | Line/curve/area, stroke/fill, layer/owner/locks; frame/box border/padding, table cells/merges/styles, barcode symbology/content/options/rendering, dimension references/type/units/precision/tolerance/arrows/text override; silk/fab/courtyard/mechanical types |
| M19 Nets | ID, name, aliases, pin membership, net ties, class memberships, distinct unconnected/unknown, explicit pad/via assignments |
| M20 Rules | Netclass defaults; selectors/scope/priority and typed clearance, track width, via size/drill/span, differential pair membership/gap/width/length/skew and length constraints; unsupported expressions as named source data |
| M21 Resources | ID, media type, length, SHA-256, original name, bytes, or unresolved URI/path; native checksum algorithm/value separate from SHA-256 |
| M22 Bodies | Resource instance, local-to-parent affine transform/frame/units, visibility/appearance; shown/hidden/unknown body mode, free-body board frame; typed spheres/extrusions versus meshes |
| M23 Later schematics | Sheets/hierarchy, symbol definitions/occurrences/pins, wires/buses/junctions/labels/power, electrical rules/simulation/cross-probing; stable component/pin/net cross-links |

### Readers to neutral: shared losses today

These rows apply separately to **Altium → neutral**, **KiCad → neutral**, and
**tscircuit → neutral**. We add their reader-specific rows below; retaining geometry
does not cancel the shared semantic losses. Evidence is our current
[`Board`/`ReadOutcome`](../../crates/board-model/src/lib.rs) and each reader's source,
not another application's implementation.

| Model fields not carried by the current boundary | Required finding/note on each reader path |
|---|---|
| M01 stable IDs, attributes/source references/locks and full project/multiple-board document; M02 declared tolerances, source numeric provenance/origin transform, explicit mirror, and declared/affine frames | We report unresolved coverage for unavailable source fields. Where source identity/metadata is identified but omitted, we emit `source.unsupported_dropped`; generated IDs/frame migration receive `legacy.unclassified` with their derivation, never a source-identity claim. Numeric changes require `numeric.quantized` with error. |
| M03 ellipses, Béziers, and splines with parameters, directed trimmed paths, fill rules, and multiple outer material regions (current outline has one outer) | We report identified discarded shapes with `source.unsupported_dropped`; replaced exact curves require `geometry.approximated` (`Degraded`) and a bound. Source inventory beyond measured fixtures is **unknown, to measure**. We refuse ambiguous material topology. |
| M04 complete role/pairing/polarity/mapping provenance; M05 complete physical strata/material/electrical properties and separate nominal/stratum totals, original color names beside RGBA | We report `layer.unmapped` (`Degraded`) for unresolved roles, mapping collisions explicitly, and `source.unsupported_dropped` for observed omitted stack/color fields. Complete source coverage is **unknown, to measure**. Derived planes/colors require a note identifying assumptions, not fabricated materials. |
| M06 reusable footprint/local geometry/anchors/properties/schematic identity; M07 stable-ID variants, footprint/model overrides and nested named/locked groups | We emit `source.unsupported_dropped` for observed omitted definitions/metadata; converting owned geometry to board coordinates needs a `legacy.unclassified` degradation naming lost locality. Source fields not audited remain **unknown, to measure**. Placement alone is not footprint preservation. |
| M08 pad numbers/pin/net IDs, shared padstack identity, and explicit no-copper/unknown distinctions; M09 complete thermals/clearances/paste/inheritance; M10 standalone drill IDs/ownership, plating thickness, tool/finished meaning and arbitrary custom profiles; M11 back-drill semantics | We emit `source.unsupported_dropped` for identified omitted fields. Effective mask expansion cannot claim to preserve its inheritance. Unmeasured source process/profile fields remain **unknown, to measure**; we never infer plating, tool size, or span from a displayed hole. |
| M12 ordered route identity, width profiles/joins/caps/locks; M13 net, full per-layer padstack, microvia/stack identities and plugging/filling/capping; M14 designed zones and fill provenance/validity; M15 region net IDs | We report identified intent loss with `source.unsupported_dropped`; shape-only zone conversion is a `legacy.unclassified` degradation naming lost intent. We emit `zone.fill_stale` (`Degraded`, unresolved) when saved fill cannot be established as current. Unmeasured source fields remain **unknown, to measure**. |
| M16 typed restrictions/overrides; M17 expression/scope plus snapshot, font namespace/version/digest/license; M18 editable frame/table/barcode/dimension types; M19 complete net registry, aliases/ties/membership/pad/via assignments; M20 complete classes and rules | We emit `source.unsupported_dropped` for observed discarded fields, with unresolved coverage for the rest. Retained track net names do not establish connectivity. Opaque rules get `rule.opaque_retained` (`Info`, unresolved semantics), only if bytes actually survive. We never claim opaque retention from a diagnostic alone. |
| M21 complete resource metadata/digests; M22 explicit unknown versus shown body mode and declared affine frame; M23 schematic graph and cross-links | We report missing metadata coverage as **unknown, to measure**, unavailable referenced bytes with `resource.unresolved` (`Degraded`), and observed discarded metadata/graphs with `source.unsupported_dropped`. A PCB-only input does not imply a known dropped schematic. We preserve deliberately hidden bodies and never generate substitutes for them. |

### Altium PCB/project → neutral

We base these rows on [`altium-pcbdoc`](../../crates/altium-pcbdoc/src/lib.rs),
including `board`, `copper`, `mask`, `planes`, `texts`, `models`, `fonts`, `project`,
and `special_strings`. We also use the linked model/STEP measurement documents
above. There is no Altium `*-feature-gaps.md` in this checkout; we do not invent
an equivalent measurement baseline.

| Fields lost or uncertain beyond the shared rows | Current behavior and required finding/note |
|---|---|
| M03/M05 boundary/thickness for unsupported region records, absent V9 stack or multiple stacks | Existing notes identify unread regions or unknown thickness, including the multi-stack case. We retain those diagnostics and report unresolved geometry/stack coverage; any omitted known regions require `source.unsupported_dropped`. We do not infer rigid-flex material topology. |
| M08/M09 bottom/inner pad shapes and pad process fields outside the measured envelope | `copper.rs` notes unsupported bottom shapes and substituted unknown shape codes; `mask.rs` notes narrower scoped expansion rules not read. We keep each loss, promote substitutions to `Degraded`, and use `source.unsupported_dropped` for discarded scoped rules. Complete padstack transfer is **unknown, to measure**, even when top/bottom/inner contours survive. |
| M12/M15/M18 objects on unsupported layers, region kinds or unread record tails | Existing counted layer/region/unread-tail notes remain. We identify affected fields with `source.unsupported_dropped`; a shape-based stream mismatch currently warns that only the plain stream was read, so we report `Degraded` unresolved curved-geometry coverage. |
| M14/M20 pour settings/priorities and scoped plane rules; complete fill provenance | `/Polygons6/Data` settings are not retained: existing Info says poured copper is read as regions. Plane handling derives some geometry from rules. The reader hands over every rule as written; board-wide track width, clearance, and hole size become neutral rules, and the rest get `rule.opaque_retained` ([design rules](../altium-design-rules.md)). Existing scoped-rule/connection-style/spoke substitutions need loss severity, not a claim of editable thermals. We report dropped settings/rules, intent degradation, and `zone.fill_stale` for unknown validity. |
| M17 raw special-string expressions/project scope, unhandled text layers/fonts | Project parameters and special strings can become resolved text; we report expression/scope loss separately from a usable snapshot. Existing unread-text/font notes remain; unresolved expressions use `text.variable_unresolved`, missing fonts `resource.unresolved`, and explicit replacement uses `text.font_substituted` (`Degraded`). |
| M18 dimensions; M20 differential pairs; M07 variants beyond fitted/value overrides | `/Dimensions6/Data` already gets a Dropped “not read yet” note, and `/DifferentialPairs6/Data` a counted one. Project variants carry names and designator-based fitted/value changes, not full component-ID/footprint/model overrides. We report observed omitted overrides; their full source inventory is **unknown, to measure**. |
| M21/M22 unsupported model types, failed unpacking, unmatched linked models, unsupported body rotations | Existing body/type/unpack notes identify losses. We emit `source.unsupported_dropped` for discarded bodies; unresolved links use `resource.unresolved`, checksum failure `resource.checksum_mismatch` (`Degraded`). Command-level resolution or negotiated pass-through is separate from what this reader decoded. Full instance visibility/mirror semantics remain **unknown, to measure**. |

### KiCad PCB → neutral

We base these rows on [`kicad-pcb`](../../crates/kicad-pcb/src/lib.rs), especially
`reader`, `outline`, `padshape`, `geom`, `fonts`, and `text_vars`, and on [feature
gaps](../kicad-feature-gaps.md) and [padstacks/zones](../kicad-padstack-zone.md).
Those probes establish measured cases, not full version conformance.

| Fields lost or uncertain beyond the shared rows | Current behavior and required finding/note |
|---|---|
| M03 exact Bézier artwork; M18 original editable curve | Feature-gap probes show chord strokes with a 0.001 mm bound and Info; subdivision is bounded at 4096 chords. We emit `geometry.approximated` (`Degraded`) with that bound/method; unusable curves retain counted drop notes. Exact spline/ellipse support is **unknown, to measure**. Rounded graphic rectangles now retain exact quarter arcs; we do not list that fixed gap as a current loss. |
| M05 material/copper weight/core/prepreg data and independent nominal thickness | Physical planes are derived from stack values or an assumed default; default-stack Info explicitly says materials/copper weights are not read. We report those known omissions and identify assumed planes. Nominal-versus-stack disagreement must remain a finding; the derived substrate thickness is not both original values. |
| M08/M09 paste-only pads, complete padstacks/margins/inheritance | A pad with no copper and no hole becomes filled areas on the paste layers it names and openings on its mask layers, with an Info note; a number it has is not kept, and it is no pad in the document. A package read keeps no paste without a layer mapping and says “pad(s) with no copper layer and no hole.” Inner contours now survive saved Front/Inner/Back or custom stacks; missing entries use the front shape. We report dropped paste-only identity/process data and any lost explicit missing-state semantics; complete padstack coverage remains **unknown, to measure**. |
| M14 as-designed zones, owner, and saved-fill provenance | Ordinary reads retain footprint-zone saved copper; `read_for_step` intentionally drops footprint-owned zones with a note. Both paths lack designed zone semantics; we report that loss plus `zone.fill_stale` for unverified saved results. The STEP-only omission must not be attributed to the ordinary reader. |
| M16 keepout restrictions; M18 fabrication/courtyard and structured annotations | A conversion reads KiCad rule areas and Altium keepout areas; an Altium one has a note, as we do not read what it keeps out. A package gets counted Dropped notes (“they hold no copper”); the feature probe counts fab/courtyard rectangles by layer. We report their lost semantics/geometry even though they add no STEP material. Editable tables/dimensions/barcodes remain outside the stated reader scope; exact field coverage is **unknown, to measure**. |
| M01/M07/M18 locks; M19 net ties | The probe documents geometry retained but locks and net-tie group metadata omitted **without dedicated notes**. We require `source.unsupported_dropped` for each identified omission; existing successful shape comparisons do not satisfy that requirement. |
| M17 hidden text, raw variables, and font metadata | Hidden footprint fields are suppressed; text variables may already be expanded. We report omitted hidden editable fields and expressions/scope separately from display geometry. The board-text `HIDDEN` probe saved no hide flag, so source visibility coverage is **unknown, to measure**. Font substitution/unresolved resources use their specific codes. |
| M06/M07/M19/M20 project data, variants, nets/classes/rules and schematic links | `read_with` accepts text variables, not a full editable project. Track net names and DNP placements do not preserve pad/via connectivity or project rules. We require omission notes for observed metadata; project-wide coverage is **unknown, to measure**. |
| M21/M22 linked models | The reader carries model links/transforms, not resolved model bytes. The command's resolver has its own missing/checksum/mesh substitution notes. We report `resource.unresolved` until bytes are supplied; retaining a path does not verify its resource, digest, units, or exact body geometry. |

### tscircuit Circuit JSON → neutral

We base these rows on [`tscircuit-json`](../../crates/tscircuit-json/src/lib.rs)
and [tscircuit measurements](../tscircuit.md). We distinguish the reader from the
command's source compiler, model downloader, and generated-body renderer. There is
no tscircuit `*-feature-gaps.md` in this checkout.

| Fields lost or uncertain beyond the shared rows | Current behavior and required finding/note |
|---|---|
| M01 additional boards; M03 source curve/topology inventory | Only the first `pcb_board` is read, with a Dropped count for the rest. We emit `source.unsupported_dropped` for them. Board rectangles/polygons and supported line/circular geometry survive; exact ellipse/Bézier/spline inventory is **unknown, to measure**. We never reconstruct executable source from compiled JSON. |
| M04/M05 layer/material/weight/appearance fidelity | Layers and evenly spread depths are synthesized; unspecified copper uses 0.035 mm. Existing Info describes these assumptions and the viewer appearance defaults. `copper_weight` is explicitly skipped because its definition is not established; board material receives default FR4 appearance. We report known discarded values and unresolved material semantics, retaining original color names separately only when actually available. |
| M06 source-to-PCB identity, properties/value/fitted intent and unnamed placements | Source IDs are used to look up names/kinds, not retained as stable cross-links; unnamed `pcb_component` records can be skipped without a note. A placement is fitted unless `do_not_place` is `true`, and its comment is empty. We require identified omission notes, not a claim that every source component is fitted or valueless. Full source identity/variant coverage is **unknown, to measure**. |
| M08/M09 pad identity/process, solder paste | Owner lookup, pad numbers, and pad nets survive, but not the full padstack. `pcb_solder_paste` is counted as skipped. We emit `source.unsupported_dropped` for identified process data and paste openings. Some SMT mask openings survive; that does not imply paste or inheritance support. |
| M10/M13 partial via spans and process fields; M12 route connectivity; M14/M15 pour intent/net | Vias get a span only from `topmost_drill_layer` and `bottommost_drill_layer`, otherwise `layers: None`; track net is `None`; pours become regions. We report unknown span/type rather than assert through-hole semantics, lost source connectivity where present, and lost zone intent. Unsupported source fields and curve-route coverage remain **unknown, to measure**. Saved-result validity requires `zone.fill_stale`. |
| M17 editable silkscreen text/knockout/glyphs; M18 filled silk/artwork | Text is stroked into graphics, not `Text`. Knockout becomes plain ink, unsupported characters blank, filled silk shapes become outlines; those cases have counted skip notes. We report editable text loss as degradation, dropped glyphs as loss, and substitution explicitly. Undocumented `pcb_silkscreen_graphic` elements are counted and dropped. |
| M18 courtyards/fabrication notes; M16/M19/M20/M23 other semantics | Courtyard and fabrication-note families are counted as skipped; other `pcb_*` types get “not read yet” counts. Unhandled non-PCB records may be ignored, so there is no blanket semantic-coverage guarantee. We require identified source losses and mark unaudited rules/net/schematic fields **unknown, to measure**. |
| M21/M22 resources/bodies | CAD model references are retained; bytes/resolution, mesh conversion, and generated bodies belong to the command. We emit unresolved-resource notes until resolved and separate generated/substituted body notes. A compiled model URL does not preserve source code or guarantee an analytic body. |

### Neutral to writers

We apply the entire M01–M23 inventory to each writer. These are planning
obligations, not claims that the proposed writers exist. We have **not** reviewed a
cleared, revision-specific published target specification for this matrix. The
candidate register and writer gates above remain in force. We make no new target
wire-layout or schema-support claims from reader code, other PCB applications, or
memory. The published KiCad [common
syntax](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/),
[board](https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/) and
[footprint](https://dev-docs.kicad.org/en/file-formats/sexpr-footprint/) documents
are already named by our reader; links alone do not establish complete writer or
`.kicad_pro` coverage. For IPC-2581, Gerber X2, Excellon, and STEP we still need
exact edition, publisher URL, terms, and relevant clauses before marking any
individual field representable or impossible in the standard.

“Scope loss” below means our chosen projection omits data, not that the target
standard necessarily cannot carry it. For an unknown capability, we emit the
unresolved coverage note defined above and refuse strict conversion. Once a
published target document proves an omission, we replace uncertainty with
`target.feature_dropped`, or `target.intent_flattened` if rendered geometry survives.
Neutral sidecars retain data only if we declare them part of the output contract;
they do not make a target application's design round trip lossless.

| Path | Fields not carried, or not yet established | Required finding/note and evidence gate |
|---|---|---|
| Neutral → canonical neutral JSON | None by the proposed contract: M01–M23, including unknown states, exact curve carriers, resources, and optional schematics, must survive. The document's extensions, source-fidelity records, and inherited notes must also survive. | We do not emit a loss note for exact preservation. Unsupported schema/version, unencodable field, or budget exhaustion refuses output, never silently drops it. Actual implementation fidelity is **unknown, to measure** until schema and semantic round-trip tests exist. Any measurable numeric change requires `numeric.quantized` and violates the exact canonical round-trip goal. |
| Neutral → editable KiCad project | M01–M23 field coverage is **unknown, to measure** for a named release, especially `.kicad_pro` variants (its variables, net classes, and board minimums are in [the writer page](kicad-writer.md#project-file)), generic attributes/IDs/locks, independent frames/mirrors, spline/ellipse carriers, material properties, padstack/process/back-drill fields, zone precedence/fill provenance, annotation styles, resources/body modes and schematic links. Reader omissions are not evidence of writer limitations. | We emit unresolved coverage findings for each affected group/field until published documentation establishes a mapping; no blanket “editable” or lossless claim. Documented omissions require `target.feature_dropped`; text/annotations/zones reduced to geometry require `target.intent_flattened`; bounded curves `geometry.approximated`; target-grid changes `numeric.quantized`; unresolved assets `resource.unresolved`. We must verify board, footprint, **and project** document coverage before writing. |
| Neutral → tscircuit Circuit JSON | [Geometry, named connectivity, and board annotation envelope](tscircuit-writer.md), based on vendored ISC definitions at commit `878683fc6c22e787b35c9257f05a0a62e7a43417`; rules, padstack process fields, materials, designed pour intent, and unsupported annotation styles remain outside scope | `target.feature_dropped` per omitted field or object group; strict refusal on loss. Independent application loading remains unverified. |
| Neutral → IPC-2581 | M01–M23 field coverage is **unknown, to measure** pending revision/schema/terms review, including which component, net/pin, padstack, material, and manufacturing fields survive, and whether rules, designed-zone intent, variants, annotations, source identities, and resources have equivalents. We do not predeclare these fields absent from IPC-2581. | We report unresolved coverage by field. After a published revision proves a gap, we emit `target.feature_dropped` or `target.intent_flattened` for that field. We validate against the cleared revision; schema validity alone does not prove semantic preservation. Missing assembly/model assets require `resource.unresolved`. |
| Neutral → Gerber X2 / Excellon | Our artwork/drill scope loses M01 editable project/identity/locks; M06 footprint/component definitions and placement intent; M07 groups/variants; M08 pad/pin/padstack identity; M09 thermal/margin/inheritance settings; M12 route editability; M14 designed pour rules; M16 keepout constraints; M17 expressions/font/text editability; M18 structured annotations; M19 complete net graph/ties/classes; M20 rules; M21 model/font resources; M22 bodies; M23 schematics. Geometry/attributes may retain subsets, **unknown, to measure**. | We emit `target.feature_dropped` for absent fields and `target.intent_flattened` for pads/routes/zones/text/annotations rendered as artwork. X2 attributes must not be assumed to preserve all connectivity. We list loss per object/field even where artwork looks identical. These are projection scope losses, not newly asserted restrictions of X2. |
| Neutral → Gerber X2 / Excellon (physical fields) | M02 coordinate precision/origin; M03 supported curves/topology; M04 layer roles/polarity; M05 stack/material/color/finish; M08 custom shapes; M09 drawn mask/paste geometry; M10/M11 plating, slots/squares/custom profiles, spans/back-drills; M13 via geometry/process; M14 filled results; M15 plain copper; M18 graphic stroke/fill: **unknown, to measure** against named Ucamco and unrestricted drill/routing publications. | We emit unresolved coverage by field. Manifest roles/origin/precision do not imply drill-file support for a process. Unsupported profiles/spans/back-drills require a documented route/process or refusal, never round-hole substitution. Approximation needs `geometry.approximated` with bound; grid changes `numeric.quantized`. Unknown/stale fill requires `zone.fill_stale` and refusal or an explicit reported refill. Colors/materials absent from the selected output require `target.feature_dropped`. |
| Neutral → STEP | Our mechanical scope loses M01 editable project/source identity/attributes/locks; M06 editable footprints/properties/schematic identity/fitted intent; M07 variant definitions/groups; M08 pad/pin/net/padstack identity; M09 process rules/inheritance; M10/M11 drill/back-drill operation intent; M12 routing intent; M13 via electrical/process identity; M14 designed zones/fill provenance; M16 keepouts; M17 editable text/expressions/font identity; M18 structured annotations; M19 nets; M20 rules; M23 schematics. Selected geometry can survive without this intent. | We emit `target.feature_dropped` for absent fields and `target.intent_flattened` for operation/text/annotation/route/pour intent reduced to solids or surfaces. Placed body shape is not an editable component or variant. These are our projection scope losses, not a claim about every STEP application protocol. |
| Neutral → STEP (physical fields) | M02 frames/precision; M03 analytic curves/splines/topology; M04/M05 layer/material/appearance mapping; physical subsets of M06, M08–M15, M17/M18; M21 resources/native metadata; M22 assemblies/transforms/visibility/body mode/mesh versus analytic shape: **unknown, to measure** against a named published exchange specification/application protocol and terms. | We report unresolved coverage, then named omissions under a documented target envelope. Mesh-only resources require an explicit separate conversion path; approximation uses `geometry.approximated`, missing assets `resource.unresolved`, substitutions a `Degraded` note. We never label a faceted mesh an exact analytic solid. Current exact substrate/plating tests are implementation evidence, not published proof of all STEP field support. |
| Neutral → existing parts package | This host-specific adapter is also named above. Its display scope has the same intent losses as the STEP projection, plus M04/M05 nonselected layers/material strata, M17/M18 original text/annotation carriers and M21 general resource metadata. Exact field coverage of M01–M23 beyond `dutchman.parts/1` is **unknown, to measure**. | We report scope losses per field with `target.feature_dropped`/`target.intent_flattened`, and carry the full neutral report separately from legacy package notes. This is our own documented package contract, not evidence for an external standard. We report generated bodies, defaults, substitutions, and simplification separately; preserving today's package does not establish neutral design preservation. |

For a complete reader → neutral → writer conversion, we combine the reader rows
(shared and specific) with the selected writer rows. We retain decode findings
even when neutral JSON preserves the already incomplete result perfectly. Encode
notes describe only additional loss; they cannot erase or double-count the source
loss. A loss-free picture or valid target file is not evidence of a loss-free design.

## Clean-room boundary

We follow [LEGAL.md](../../LEGAL.md). KiCad knowledge comes only from its published
file-format documentation and our own controlled saves and exports. We never read,
fetch, clone, browse, or search KiCad's source, including its importers or mirrors.
We apply the same prohibition to any GPL, LGPL, or AGPL PCB application's source.
Using an application to save our test design or compare its exports does not permit
reading its implementation. We do not use vendor SDKs, scripting documentation for
reader knowledge, decompiled programs, NDA material, or access-control bypasses.
Test-board builders remain separate from readers.

Every layout claim needs an allowed publication or controlled-file observation,
exact known numbers, and provenance. We do not open customer or employer boards,
upload boards, or treat anonymous sample files as evidence. If forbidden material
is encountered, stop, delete fetched material, and record the incident in
[the provenance log](../provenance-log.md). No forbidden material was used for
this proposal. Permissive source reuse needs attribution and retained notices.

Circuit JSON silkscreen ownership: we write the emitted component's ID on lines, paths,
circles, rectangles, and texts. Other owners retain an encode loss note. Ownership does not
move coordinates into the component frame: coordinates remain in the board frame. Our CC0
one-resistor-silkscreen fixture places its owned line at (24, 15.8) to (26, 15.8) mm,
width 0.150 mm (Altium test boards README.txt, lines 318–320); the writer test checks those
same board coordinates. The small-board fixture checks R1, R2, and R3 ownership and free
drawings. A text with no lost field gets no encode note; a stated different font gets a
font loss note. An unstated font is not a lost field.

| Field | Evidence (measured from vendored definitions) |
| --- | --- |
| Line component ID | third_party/circuit-json/src/pcb/pcb_silkscreen_line.ts:16, `pcb_component_id: z.string(),` |
| Path component ID | third_party/circuit-json/src/pcb/pcb_silkscreen_path.ts:14, `pcb_component_id: z.string(),` |
| Circle component ID | third_party/circuit-json/src/pcb/pcb_silkscreen_circle.ts:18, `pcb_component_id: z.string(),` |
| Rectangle component ID | third_party/circuit-json/src/pcb/pcb_silkscreen_rect.ts:11, `pcb_component_id: z.string(),` |
| Text component ID | third_party/circuit-json/src/pcb/pcb_silkscreen_text.ts:19–22, optional string, “Owning component, omitted for board- or group-level text” |

The current Circuit JSON reader does not restore silkscreen owners, so this envelope
preserves ownership in the written file, without claiming ownership round trips.
