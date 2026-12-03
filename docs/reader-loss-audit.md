# Reader loss accounting

We compare source records with `board-model`, which retains physical shapes,
layer positions, appearance, text, placements, model references and variants.
It does not retain complete source records, editing state, connectivity graphs,
electrical rules, schematic drawings or manufacturing instructions.

Counts describe source records, not generated shapes: a record can create many
shapes. A partial-record Info note covers the fields beyond the neutral model;
more specific existing notes still describe approximations and dropped geometry.
We keep their wording unchanged. Info means source metadata or display intent;
Warning becomes Degraded in a package; Dropped means unrepresented content.

## KiCad

| Record | Retained | Loss accounting |
|---|---|---|
| Version, board general, layers, setup | Thickness, stack positions, mask margin, tenting, appearance | Existing stack material/weight note; counted source settings notes |
| Generator, paper, title block, properties, nets | Display-variable lookup and net names where used | Counted Info for source settings, not a retained source document |
| Footprint/module | Placement, reference, value, fitted flag, variants, models | Counted partial record Info; attributes other than DNP counted separately; unknown footprint child records Dropped |
| Pad | Copper shape, drill, layer span, owner, mask settings | Counted partial record Info; existing shape, pad-stack and connectivity notes |
| Segment, track arc, via | Copper geometry, net where supported, span and tenting | Counted partial record Info; existing unsupported geometry notes |
| Zone | Saved copper fill, contours, holes | Counted partial record Info for fill recipes and source rules; existing keepout, absent-fill and unsupported-layer notes |
| Board/footprint graphics | Shapes on supported layers, outline edges, mask openings | Counted partial record Info; existing layer and approximation notes |
| Board/footprint text | Displayed text and its attributes | Counted partial record Info; hidden footprint fields counted as Info, values used only for text resolution |
| Model | File, placement, scale, opacity, visibility behavior | Counted partial record Info; existing hidden, missing and scale notes |
| Jumper and embedded-font footprint flags | Lookup/display behavior only where used | Counted Info for source settings |
| Net-tie groups | Pad geometry only | Info per group |
| Locked flags | Object geometry only | Info per object carrying a lock field/flag |
| UUIDs, timestamps, paths, sheets, descriptions, tags | Not retained | Info per field |
| Clearance, thermal, paste, teardrop and unused-layer settings | Resulting saved geometry where available | Info per field, with the partial record count covering remaining rule/editing data |
| Other board records | Not retained | Existing counted Dropped dispatch |

## Altium

We use only the framing already established by the reader and our CC0 boards.
We do not assign meanings to unknown bytes. A partial record note explicitly
reports that only modeled fields survive, including for records whose binary
payload is not completely understood.

| Stream record | Retained | Loss accounting |
|---|---|---|
| Board6 | Outline, thickness, layers, origin conversion, appearance | Counted partial record Info for remaining board settings |
| Components6 | Placement, pattern, visibility used by texts | Counted partial record Info for other component fields |
| Nets6 | Names used by copper | Counted partial record Info for other electrical data |
| Tracks6, Arcs6, Fills6 | Copper/graphic/mask geometry and ownership where supported | Counted partial record Info; existing layer/keepout/plane notes |
| Pads6 | Shape, holes, mask settings, owner | Counted partial record Info across each six-block pad; existing stack/shape/net notes |
| Vias6 | Copper, drill, span, mask settings | Counted partial record Info; existing unsupported span/net notes |
| Regions6 | Cutouts, copper/graphic/mask regions, holes | Counted partial record Info; existing region-kind and missing-hole notes |
| Texts6 | Text, font/display attributes, component comments | Counted partial record Info across body and string blocks |
| ComponentBodies6 | Model references or generated bodies and placements | Counted partial record Info; existing body/model approximation notes |
| Models, ModelsNoEmbed | Model lookup fields | Counted partial record Info; existing unavailable-payload notes |
| Polygons6 | Internal plane geometry; ordinary pours use saved regions | Counted partial record Info; existing polygon settings note |
| Rules6 | Mask and plane settings where supported | Counted partial stream Info, with byte size; no guessed record count |
| WideStrings6, shape-based copies, embedded fonts, model payload streams | Backing data for text, exact arcs, fonts, model bytes | Counted partial stream Info for lookup structure and unused backing content; existing mismatch, unused-font and unavailable-model notes |
| Dimensions6 | Not retained | Existing Dropped note including byte size |
| Other streams | Not retained | One counted note per stream with its path and byte size; headers are Info, other streams Dropped |

## Circuit JSON

| Element | Retained | Loss accounting |
|---|---|---|
| pcb_board | Outline, thickness, layers, appearance | Partial element Info; unretained fields counted by name (Info for identifiers/rules, Warning for other fields); additional boards Dropped |
| pcb_hole, pcb_cutout | Cutout contours, supported mask rings | Partial element Info; unsupported or unusable shape Dropped |
| pcb_plated_hole, pcb_smtpad, pcb_via | Copper, holes, mask, ownership/span where supported | Partial element Info; unretained fields counted by name (Info for identifiers/rules, Warning for other fields); existing shape/span notes |
| pcb_trace, pcb_copper_pour | Saved copper geometry | Partial element Info; unretained fields counted by name (Info for identifiers/rules, Warning for other fields); existing route/pour notes |
| pcb_silkscreen text and shapes | Stroke geometry | Partial element Info; unretained fields counted by name (Info for identifiers/rules, Warning for other fields); existing glyph, knockout and filled-shape notes |
| pcb_component | Named placements | Partial element Info; fields counted by name; unnamed components Dropped |
| pcb_port | Pad-owner lookup only | Counted partial element Info; no connectivity graph retained |
| source_component, cad_component | Names, kinds, footprint/model lookup and transforms | Counted partial element Info; no complete source/CAD document retained |
| Source identifiers | Lookup links only | Counted Info per identifier field |
| Paste, courtyard, fabrication and unknown PCB elements | Not retained | Existing counted Dropped dispatch |
| Source and schematic elements | Not retained | Counted Info by element type (no board geometry) |
| Unknown non-PCB elements | Not retained | Counted Dropped by element type |
| Error elements, elements without type | Diagnostics only | Existing bounded errors and unusable-element notes |

We test the four locks and one net-tie group against the CC0 feature sweep,
Circuit JSON counts against the CC0 component board, and Altium board/stream
accounting against the CC0 empty outline. Additional synthetic fields test that
new data cannot bypass the accounting paths.

## Test expectation derivation

We previously asserted that hidden properties produced no note. The CC0
`k10-text-vars` board has six hidden footprint properties, including the two
SECRET fields in README rows 39 and 43. Their displayed text remains absent;
the new expectation is one Info note with count six.

We previously excluded all diagnostics on several simple Altium boards. We now
exclude only the new accounting messages from those geometry assertions. The
package identity test independently verifies each added message and severity at
its declared array index, removes those entries, and reproduces the previous
manifest SHA-256. The [complete derivation](altium-loss-note-derivation.json)
records every fixture and mode. Existing diagnostic fields and order remain
unchanged. All non-manifest file hashes remain unchanged.

We previously asserted that the supported Circuit JSON pour emitted no note
containing its element type. It now emits a partial-element Info note; the test
continues to reject Dropped notes for that pour and checks the same geometry.
