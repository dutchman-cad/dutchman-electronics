# IPC-2581 reader plan

We plan to read whole-board IPC-2581 exports into the neutral board model,
starting with board shape and stack, then copper, drills, and placed parts.
Steps 1–9 are done for our CC0 exports. We also read their measured revision B
counterparts, with the [documented differences](format-notes.md#revision-b).
This is not general support for either revision.

The [sources ledger](sources.md) explains why the standard and its schema are
not used: the standard is sold and copy-protected. The reader is derived from
our own exports. The [fixture plan](fixtures.md) identifies F1–F11 and their
known numbers. Element names, reference rules, and revision layouts are taken
only from those exports; "to measure" below is a research task, not a format
claim. The XML policy matches the [Eagle plan](../eagle/plan.md).

## Boundary and hostile input

We add `crates/ipc2581` beside the other readers. Its only workspace dependency
is `board-model`; it implements `InputFormat` and returns `ReadOutcome`,
`ReadError`, and `Note`. It has no Dutchman or SolidCraft types. The command
registers the reader and supplies bytes; the reader never opens files or uses
the network. A streaming XML library, if needed, must be pure Rust with an
MIT, Apache-2.0, or BSD license, with a recorded reason and license review before
addition. No library is selected by this plan.

We stream XML events rather than building an unbounded document tree. We reject
DTDs and entity declarations, disable external entities and all external resource
loading, and never retrieve schema locations, XInclude targets, or stylesheets.
Only predefined XML escapes and bounded numeric character references are
accepted; unknown entities are errors. We do not expand user-defined entities.
Namespaces, root identification, and revision checks are to measure on F1 and
then verify against a cleared description. An `.xml` suffix alone cannot give
`Detection::Yes`; unknown revisions return a clear unsupported result.

Proposed implementation limits (our policy, not standard limits): input no larger
than `MAX_INPUT_BYTES` (currently 256 MiB), depth 64, four million events,
64 attributes per element, 1 MiB per token/text value, 100,000 layer/definition
entries, one million total reference edges, and one million emitted objects,
400,000 contour points and 4,096 loops per feature. Limit total buffered
strings/definitions to 128 MiB and reference traversal to one million visits.
Use checked counters and bound forward-reference storage; reject duplicate IDs,
unresolved references, and reference cycles rather than guessing. Reject limits
with `ReadError`, never return a silently truncated board. Reject nonfinite
numbers and overflow; proposed coordinate/size bounds are 100 m/10 m after
conversion. Bound work before allocating or joining contours. Exercise every
limit, malformed nesting, entity attacks, cycles, and truncated XML in tests.

## Proposed mapping, pending evidence

The destination types below come from
[board-model](../../crates/board-model/src/lib.rs). All source semantics remain
to measure on the named fixtures; none is inferred from another reader's code.
IPC-2581's declared units are a requirement to investigate: declaration location,
allowed unit values, scope, and conversion are **to measure on F1 and F10**.
We must not assume millimeters because an export was requested in millimeters.
We normalize once at the boundary to millimeters, degrees counterclockwise and
Y up, checking F2 arc sweep and F6/F11 bottom transforms independently.

| Source concept to investigate | Proposed neutral destination | Required evidence |
|---|---|---|
| Board profile and internal openings | `Board.outline` contours with exact line/arc segments, separate cutouts | To measure on F1/F2: profile selection, closure, winding, arc sense, origin, and multiple-board/panel behavior. Panels outside initial scope receive a clear unsupported result. |
| Layers and stack-up | `Board.layers`, `thickness`, and `stack` where physical planes are established | To measure on F4/F10: layer roles/order; dielectric and copper thickness, total versus substrate thickness, mask planes. Do not infer physical heights from layer names. The model does not retain a complete material/electrical stack table; unused material properties need notes. |
| Copper features and reusable shape definitions | `Board.copper` tracks, arcs, pads, polygon pads, and filled pours | To measure on F3/F5/F7/F8: units, references, widths, polarity, holes, transforms, and layer assignment. Preserve exported fill; do not implement a zone-filling engine. |
| Padstacks and drill features | Pad shape/side/inner overrides, `Hole`, plating, and via layer span | To measure on F4/F7: reuse/reference resolution, round/oval shapes, plating, blind/buried endpoints; prevent duplicate holes when pad and drill descriptions refer to one feature. Additional controlled fixtures required for slots and per-layer pad shapes. |
| Components and packages | `Board.components` (`Placement`), designator, footprint, comment, side, rotation, and fitted state | To measure on F5/F6/F11: package links, local versus board coordinates, bottom reflection, and whether DNP state survives. Add a CC0 DNP pair before implementing fitted-state semantics. |
| BOM and component references | Join value/identity to existing placements where representable | To measure on F5/F11 and a later controlled BOM-field pair: designator matching, quantity, duplicate entries, and missing joins. Never create placements from quantity alone. The model has no full procurement BOM; report manufacturer, supplier, part-number, and other fields it cannot retain. |
| Silkscreen graphics and text | `Board.graphics` / `texts` | To measure on F9: semantic text versus stroked/filled geometry, glyph availability, alignment, and transforms. Keep exported outlines as graphics when appropriate; never claim recovered text from contours. |
| Mask features | `mask_openings`, per-pad/per-via mask behavior and appearance where supported | To measure on F4/F5/F7: explicit openings versus expansion, tenting, and side roles. Add one-change opening/expansion pairs for cases absent here. Do not infer color or opacity. |
| Package bodies and model references | `Placement.models`, `ModelRef`, `ReadOutcome.models`, or `free_models` | To measure on F11 and later original box-body fixtures: body availability, units, local axes, offsets, height, and external versus embedded data. Do not assume IPC exports carry STEP or the original KiCad model references. |

Anything skipped gets a `Note`, including electrical connectivity, fabrication
instructions, BOM fields, material data, unsupported geometry, and package-body
representations. Group repetitive notes with counts and named feature categories;
unknown structural bookkeeping may be ignored only after proving it carries no
design information. Missing essentials produce an error or an explicit loss,
never plausible invented geometry. Default assumptions must be reported.

## Small runnable steps

Each numbered step is a separate PR with fixture README assertions (0.001 mm),
hostile-input tests and the provenance declaration from LEGAL.md. Commands below
are future acceptance checks using the installed command, not commands run by
this planning change. `F1.xml` and the other names stand for the recorded exports.

1. **Detect/info — implemented.** Establish root, namespace, and revision from F1; register
   `ipc2581` and expose it through `dutchman-electronics info --json`. A small
   read test accepts F1's measured header and rejects unrelated XML, unsupported
   revisions, entities, and truncated input. Until geometry is implemented, reading
   F1 reports the omitted outline explicitly.
2. **Outline and stack — implemented.** Read F1/F2/F10 profiles, cutouts, thickness, and physical
   stack; `dutchman-electronics read F2.xml --out output --json` produces a board
   with the measured rounded corner and three cutouts. F10 tests compare every
   measured layer thickness, not just the total.
3. **Copper — implemented for the measured exports.** Read F3/F5/F7/F8 tracks, arcs, pad shapes, and saved fill, with
   bounded shape-reference resolution. `read F8.xml --out output --json` produces
   the pour with its measured clearance. Unsupported shapes receive named notes.
4. **Drills/vias — implemented for round holes in the measured exports.** Read F3/F4/F7 holes, plating, and spans; add controlled slot
   fixtures before supporting slots. `read F4.xml --out output --json` shows
   through, blind, and buried holes without cutting through unrelated faces.
5. **Parts at placements — implemented for the measured exports.** Join components, packages, and measured BOM data;
   F5/F6/F11 pin side, origin, rotation, and pad ownership. `read F11.xml --out
   output --json` places four parts; missing bodies get notes. Add the BOM and
   DNP pairs described above before claiming those semantics.
6. **Silkscreen/text — implemented for the measured exports.** F9 checks line/arc geometry and HELLO as text or measured
   exported outlines. `read F9.xml --out output --json` produces the silk and
   reports any unavailable font or text semantics.
7. **Mask — implemented for explicit mask pads in the measured exports.** Measure explicit openings and tenting with F4/F5/F7 and controlled
   mask pairs. `read F4.xml --out output --json` preserves each measured side's
   opening behavior and notes exporter omissions.
8. **Layers listing — implemented for the measured exports.** Implement `layers`, counts, roles, and explicit mapping;
   `dutchman-electronics layers F10.xml --json` lists every measured layer in
   order. Unknown roles and unsupported mappings cannot silently disappear.
9. **3D/package bodies — the exporter supplies none.** F12 (F11 with every model resolvable) exports identically to F11: no body, model reference, or height. Each package gets a note that no body is available; the command's model search and standard bodies apply as for other formats. Original plan: use F11 and original asymmetric box-body pairs to
   establish transforms, then support only measured representations.
   `read F11.xml --out output --json` includes supported bodies at measured
   positions or explicitly reports that the exporter supplies none. External
   resources remain command responsibilities, with no reader file/network access.

We broaden revision and exporter coverage only after independent export pairs
show what differs. Later Altium exports use our original boards and the same
measurement and terms rules. A successful KiCad export is not proof of full
IPC-2581 revision compliance.

Final-pass coverage adds polygon dictionary geometry, detailed omission notes, F7/F8 assertions and command acceptance tests.
