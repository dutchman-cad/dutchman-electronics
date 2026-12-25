# Board model

We propose a document containing a project, boards, shared resources, and optional
future schematics. Each board owns its design objects. Every object has a stable
nonempty ID, optional name, attributes, source reference, and optional locked flag.
An absent flag means unknown, not unlocked. Object references use IDs, never array
positions, net names, or reference designators as identity. Duplicate designators
are validation findings; they must not merge components.

## Units and precision

We recommend finite IEEE 754 binary64 (`f64`) **millimeters and degrees**, matching
our current boundary. Coordinates are Y up; positive angles are counterclockwise
when viewed from above. We reject NaN, infinity, overflow, and invalid dimensions.
Zero normalizes to positive zero for serialization. Numeric conversion at each
source or target boundary is checked and reports any measurable quantization.

Signed 64-bit integer nanometers give exact grid arithmetic and simple equality.
However, source units need not fall on that grid, and rotated points, circle
intersections, and Bézier evaluations do not generally do so. Integers would
require a second numeric domain or repeated rounding. Binary64 keeps a single
geometry domain and today's millimeter contract. Its precision is far finer than
1 nm across our proposed coordinate limit of absolute 100,000 mm. It does not
make numerical geometry exact. Geometric algorithms still need checked predicates,
explicit tolerances, and bounded work. We must not use tolerance to hide lost arcs.

The document declares linear and angular comparison tolerances, proposed defaults
0.000001 mm and 0.000000001 degree. These compare derived geometry; they never
silently snap authored coordinates. Our test-board measurements must also meet
the existing 0.001 mm requirement. A target's coarser grid needs a separate maximum
error and a note, not a relaxed global tolerance. Source integer counts and unit
scales may be retained as provenance without becoming a second authoritative shape.

## Frames and sides

The board frame is right-handed: +X right, +Y up in the top view, +Z toward the top
observer. Z = 0 is the top laminate datum; substrate extends toward negative Z.
Copper, coating, and component seating planes have explicit signed Z values.
Board origin and source-to-board transform are recorded. We do not recenter by
bounds. Unknown thickness or stack planes remain unknown.

Footprint geometry is local, with an origin and +X reference direction. For a
local point `(x,y)`, optional explicit mirror applies `(-x,y)`, then bottom-side
placement applies `(x,-y)`, then board rotation applies, then translation.
Side and explicit mirror are separate fields; readers must not apply either twice.
For example, local `(1,2)` at `(10,20)`, bottom, 90 degrees, no explicit mirror,
becomes board `(12,21)`. Text has its own local mirror and anchor.

A footprint's layers are described the same way, as if its component were on the top. Where a
component places it on the bottom, the layers that the footprint names change places with their
mirror images in the stack: top with bottom (copper, mask, paste, and the other sided layers), and
the first inner copper layer with the last, the second with the second to last, and so on. So a
padstack's layer is the board's layer only for a component on the top. Every adapter describes a
bottom footprint this way, and every writer mirrors the layers back.

A component's local +Z points outward from its seating plane. The bottom-side 3D
transform flips local Y and Z (a proper 180-degree rotation about X), followed by
board rotation and translation. Model-local scale, rotation, and translation
apply first. An explicit mirror is a separate reflection and must survive the
transform. Store the resulting affine transform as well as its declared frame;
validation rejects contradictory decomposed placement and transform values.
We migrate current bottom-at-zero and free-body top-relative frames explicitly.

## Geometry and board boundary

Geometry supports points, lines, circles, circular arcs with signed nonzero sweep in
[-360,360] degrees, ellipses, elliptical arcs, quadratic Béziers, cubic Béziers, and
rational B-splines when a source carries them. A full circle is explicit; equal
endpoints alone never imply one. Splines keep degree, control points, weights,
knots, and parameter interval. We do not facet them on decode.

Paths carry ordered curve uses with direction and trimmed parameter intervals.
A closed contour has continuous endpoints within its declared tolerance. A region
has an outer contour and explicit hole contours; canonical winding is outer
counterclockwise, holes clockwise in the region's local XY frame. Multiple
islands are separate regions. Self-intersections require an explicit fill rule;
ambiguous board boundaries are invalid, not repaired by guessing. An end that misses the start by
no more than the tolerance is not a self-intersection.

A hole takes material away. Without a fill rule, the material of a region is what
lies inside its outer contour and inside none of its holes. So a hole may cross
the outer contour, touch it, overlap another hole, or be the outer contour itself;
the part of a hole outside the outer contour takes nothing away, and a region may
be left with no material. Some of a hole's contour must lie inside the outer
contour or on it, or the hole is invalid (`region.hole_outside`). The answer does
not depend on the point a contour starts at. A writer whose target cannot draw
such contours one by one writes the material that is left, and reports it.

The board boundary is a set of material regions with cutouts, independent of
artwork on outline layers. Drills are separate operations and must not be counted
twice as cutouts. We retain edge cutouts, internal cutouts, exact arcs, and
separate material islands. A writer that cannot preserve topology refuses or
reports the named loss under an explicit lossy policy.

## Layers and stackup

A layer has an ID, source name/identifier, kind, side (`top`, `bottom`,
`internal`, or `none`), purpose roles, and optional paired-layer ID. Kinds include
copper, dielectric, solder mask, paste, silkscreen, fabrication, courtyard,
outline, and mechanical/user. A copper layer may be signal, plane, or mixed;
negative plane polarity is not a different physical material. Logical layer
order is distinct from the physical stack order.

The stack is an ordered top-to-bottom list of physical strata with layer links,
Z bounds, thickness, material name, optional dielectric constant/loss tangent,
copper weight, and finish. Unknown fields stay absent. Preserve nominal board
thickness and measured/declared stratum totals separately; disagreement produces
a finding. A dielectric stratum keeps whether the source calls it a core or a prepreg
(`dielectric_type`). Do not invent an
evenly spaced stack and label it source data. Rendering may derive one with a note.

Board appearance is separate from stack materials: per-side solder mask color
and opacity, per-side silkscreen color, surface finish look, and board-edge
(substrate) color. We keep each as the source states it (a named color such as
KiCad's "Red", or RGBA) with the resolved RGBA beside it, and absent when the
source does not say. A writer that cannot carry a color reports the loss.

Mechanical/user roles include assembly, dimensions, adhesive, stiffener, bend,
route, and user-defined purpose. Role is independent of display name. We align
this identity/name/kind/side/role separation with layer mapping in issue #167:
source adapters map explicit source semantics first, then an explicit user mapping.
We record the mapping origin. Unknown mappings retain source IDs and geometry on
an unclassified layer, with `layer.unmapped`; no name-based fabrication guess.
Many-to-one mappings must list collisions and preserve original associations.

## Components, pads, and drilling

A footprint's name does not include the library it comes from. When the source names one, such as
the nickname in KiCad's `library:name`, the footprint holds it in the attribute `library`; the
value may be empty. Two placements of one name from different libraries keep their own.

A component occurrence references a footprint definition, reference designator,
value, properties, placement, fitted state, optional schematic identity, and model
instances. A footprint owns local pads, graphics, texts, rule areas, and anchors.
Variants reference component IDs and override fitted state, value, footprint, or
model assignment without deleting the base design. We do not flatten all variants
into the selected 3D assembly. Groups reference IDs, allow nesting without cycles,
and preserve names and locks independently of footprint ownership.

A component may state that it is left out of the bill of materials (`exclude_from_bom`) or of
the position files (`exclude_from_position_files`), that it has no schematic symbol
(`board_only`), and that a design check accepts it without a courtyard
(`allow_missing_courtyard`) or with mask openings that bridge two nets
(`allow_solder_mask_bridges`). These are apart from `fitted`; absent means unknown. A
footprint's `net_tie_pad_groups` lists the pad numbers that it joins on purpose although their
nets differ. A copper region, a route, and a graphic may name the component whose footprint it is
part of (`owner`). Such a route is a line or an arc that the footprint draws on copper, not a track.

A component class (parts that a design rule may pick by one name) is a group of components with
that name and the one attribute `kind` with the value `component_class`. A part may be in several.
A group with that attribute that also has another one, a lock, no name, or a member that is no
component is an ordinary group: a writer of classes would lose what it says.

A board can have pads that belong to no part, such as a mounting hole drawn on its own, while
a pad is always held by a footprint. A component that is there only to hold such pads has the
attribute `holds` with the value `pads_of_no_part`. It is no part of the design: it states no
value, property, fitted state, schematic identity, or model, and its footprint has only pads.
A writer whose format can hold a pad without a part writes the pads and not the component; see
[Circuit JSON](tscircuit-writer.md#pads-of-no-part) and [KiCad](kicad-writer.md#pads-of-no-part).
A component with this attribute and anything more is written as a part.

A component with `holds` set to `bodies_of_no_part` is there only to hold 3D models that belong
to no part. It states no value, property, fitted state, or schematic identity, and its footprint
is empty. Its models may be hidden. [The KiCad writer](kicad-writer.md#bodies-of-no-part) keeps
a hidden one, hidden.

Pads have a pad number or pin name (empty when the source states that the pad has none,
absent when the source does not supply it, never guessed), optional component owner, net ID, local placement,
and a padstack. A padstack explicitly associates each physical layer with copper
shape or no copper. Shared definitions may be referenced; missing is unknown,
not automatically the top shape. Shapes include circle, oval/obround, rectangle,
rounded rectangle, chamfered rectangle, trapezoid, polygon, and custom unions or
differences of exact paths/regions, including holes. Shape-specific radii,
chamfers, anchors, offsets, and rotations survive. Paste-only and mask-only pads
are legal. Copper geometry must not be required to carry their other data.

Padstacks preserve per-layer thermal connection mode (inherit, solid, relief,
none), spoke count/angle/width, thermal gap, clearance overrides, and per-side
mask and paste margins. Paste includes absolute and ratio margins, explicitly
ordered as the source defines or marked unresolved. Inheritance is explicit
(instance, footprint, board rule); a missing margin is not zero. Tenting and
explicit drawn mask/paste openings remain distinct from computed expansions.

Drill operations reference their pad/via or stand alone. They carry round diameter,
slot width/total length with rotation, square size and rotation, or an exact
custom profile; offset from the pad center; plating state (`plated`, `unplated`,
`unknown`); optional plating thickness; and start/end layer or physical depth.
Preserve finished-hole versus tool-size meaning when known. Through, blind, and
buried spans are explicit layer references. Back-drill operations reference the
original bore, entry side, tool diameter, stop layer/depth, and remaining stub
constraint. We never turn an unknown partial span into a through hole.

## Routing, vias, and pours

A route is an ordered path with a net, a layer, a width (fixed or a profile, with
end-cap and join semantics), and locks. Tracks keep true lines, arcs, and source
curves. Bézier tracks retain their control points. A target without curves needs a
bounded approximation policy and a `geometry.approximated` note.

Vias have net, placement, a per-layer padstack, drill operations, type
(through, blind, buried, micro, or unknown), connected span, and per-side tenting,
mask margins, plugging/filling/capping when supplied. Stacked microvias remain
separate connected objects or an explicit stack, not one fictitious long drill.

The `protection` of a via says how it is protected:

| Field | It says |
|---|---|
| `filled` | Whether material fills the barrel over the whole span |
| `capped` | Whether metal caps close the ends of the barrel |
| `plugged` | Whether a plug closes the barrel, for `top` and `bottom` apart |
| `covered` | Whether a protective cover lies over the via, for `top` and `bottom` apart |

Each value is `true`, `false`, or absent, and absent means unknown, never no. So a document
without the field stays valid and says nothing. No value follows from another one, from the
tenting of the padstack, or from a setting of the board: a source whose vias follow a default of
the board leaves them unknown, with a note where that default is a yes.

The older `fill` is one word: `filled`, `capped`, or `plugged`, which names no side. It may stand
beside `protection`. A `fill` that `protection` denies is the finding `via.fill_conflict`; for
`plugged` that takes a no on both sides.

A zone stores the **as-designed** boundary and holes, net, layer set, priority,
clearance, minimum feature width, thermal rules, island removal, hatch
pitch/angle/width, and fill style. Preserve explicit precedence and source tie
behavior; do not impose a guessed priority when equal. Optional filled results store
exact region sets by layer, fill engine/version and input digest when known, and
validity (`current`, `stale`, `unknown`). A saved fill never replaces the zone
intent. Refill changes derived results and is reported; no implicit refill.

A plain copper region (a solid fill or polygon drawn on a copper layer, Altium's
fill and region primitives, a KiCad filled graphic on copper) is a copper shape
with layer, net and exact boundary and holes, not a zone. It has no fill rules,
engine, or validity, and a writer must not turn it into a pour, or a pour into
it, without reporting the change.

Keepouts and rule areas are spatial regions with layer scope, affected object
classes (tracks, vias, pads, pours, components), allowed/prohibited operations,
and optional rule overrides. They hold no copper unless separately specified.
A keepout of the board can name the component whose footprint it is part of in `owner`. It keeps
its board coordinates, and a writer puts it in that footprint where the target can.

## Documentation and electrical intent

The `size` of a text is its character height. For a TrueType font it is instead the font's em
size, because programs measure the height of such a text differently and the em does not depend
on that. A writer for KiCad divides the em by 1.4 x 358 / 358.25, which gives the size KiCad
states. Line spacing stays a multiple of the size. The bottom anchor of a one-line TrueType text
lies 0.17 KiCad sizes below its baseline.

The `width` of a text is optional: the width of its letters in the same measure as `size`, when the
source states one apart from it, as KiCad does. The letters are stretched along the line by `width`
over `size`; the pen is not. Absent, the letters have their font's own proportion. The KiCad reader
states it where it differs from the height, and the KiCad writer writes it. Circuit JSON has no
field for it, so its writer notes it.

Text retains literal text, variable expressions with their scope, optional resolved
snapshot, layer, owner, visibility, mirror, anchor, size, pen width, rotation,
line spacing, wrapping, bold/italic, and knockout. Fonts reference a named stroke
font with namespace/version or a TrueType resource. Embedded TrueType bytes stay
as data with digest and license metadata; a missing font remains unresolved, and the
text keeps its name.
A similar-looking replacement is a rendering choice with a note. Outlines may be
cached, but do not replace editable text or assert that substituted glyphs match.

Graphics retain line/curve/area definitions, stroke/fill, layer, owner, and locks.
Frames/boxes retain border and padding, tables retain cells/merges/styles, barcodes
retain symbology/content/options plus optional rendered geometry, and dimensions
retain measured references, type, units, precision, tolerance, arrows, and displayed
text override. Silkscreen, fab, courtyard, and mechanical annotations share these
types. Flattening any of them to artwork is a named degradation.

Nets are ID-bearing records with names, aliases, optional pin membership, net ties,
and class memberships. Unconnected and unknown are distinct. Pad and via nets are
first-class, not inferred from touching copper. A differential pair has its own record that
names its positive and negative net by ID; we never infer a pair from net names. Netclasses carry defaults; rules
carry selectors, scope, priority, and typed constraints for clearance, distance from copper to
the board's edge, track width, hole size,
via size/drill/span, differential pair membership/gap/width/length/skew, and length
constraints. Preserve unsupported rule expressions as named source data with a note.
Storing rules does not claim to run a design-rule checker or autorouter.
A rule holds only what the source states. A size that a writer measures on the board belongs in the
file it writes and in its notes, never here.

## Resources, bodies, and later schematics

Resources have ID, media type, byte length, SHA-256, original name, and either
embedded bytes or an unresolved URI/path. Keep native checksum algorithm/value
separately from SHA-256. Each 3D instance references a resource and local-to-parent
transform, units, visibility, and appearance. A component also states its body
mode: `shown` (instances listed), `hidden` (the source deliberately shows no body,
so a writer must not substitute one), or `unknown` (no model is known). An empty
instance list alone does not say which. Free 3D bodies use the board frame
with no invented component owner. Analytic spheres and extrusions may be stored
as typed bodies; meshes retain their mesh character. A STEP file is a resource,
not the board's electrical design.

Later schematics add sheets and hierarchy, symbol definitions/occurrences, pins,
wires, buses, junctions, labels, power symbols, electrical rules, simulation data,
and cross-probing. Stable component IDs, pin numbers, and net IDs link schematic
to PCB; reference designators remain human labels that can change. Preserve source
cross-links now when available. Missing schematics never prevent PCB conversion.
