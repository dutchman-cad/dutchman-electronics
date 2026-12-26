# Package manifest fields

We write compact JSON to `manifest.json` and return the same object from
`read --json`. Whitespace is not part of the interface. This reference describes
successful `dutchman.parts/1` packages, not command error replies.

We use millimeters, degrees, counter-clockwise angles, and Y up. No manifest
rotation field stores an angle directly: part rotations are matrix coefficients. The
board bottom is z = 0, and its top is z = board thickness. Overlay points use
the board frame. Model coordinates become board coordinates through transform.

We derive these fields from the JSON writers in
[package.rs](../crates/dutchman-electronics/src/package.rs),
[overlay.rs](../crates/dutchman-electronics/src/overlay.rs),
[arc annotations](../crates/dutchman-electronics/src/overlay/arcs.rs),
[source inputs](../crates/dutchman-electronics/src/source_inputs.rs), and
[Circuit JSON selection](../crates/dutchman-electronics/src/tsx.rs).
The [JSON Schema](../schemas/dutchman.parts-1.schema.json) gives structural constraints.
Optional fields may be absent; arrays may be empty. `[]` means an array element,
including nested arrays; rows for containers also describe empty containers.
A dash in the units column means no physical unit.

| Key path | JSON type | Units | Meaning |
|---|---|---|---|
| `schema` | string | — | Package version: `dutchman.parts/1`. |
| `ok` | boolean | — | Successful conversion: `true`. |
| `name` | string | — | Board or package name. |
| `connectivity` | object | — | Copper connectivity summary. |
| `connectivity.complete` | boolean | — | Whether the bounded connectivity check finished. |
| `connectivity.nets` | array | — | Per-net connectivity results. |
| `connectivity.nets[]` | object | — | A named net and its island count. |
| `connectivity.nets[].net` | string | — | Net name. |
| `connectivity.nets[].islands` | integer | — | Separate copper islands containing a pad, via, track, or arc. |
| `connectivity.isolated` | array | — | Per-net islands containing only region copper. |
| `connectivity.isolated[]` | object | — | Per-net islands containing only region copper. |
| `connectivity.isolated[].net` | string | — | Net name. |
| `connectivity.isolated[].areas` | integer | — | Number of islands containing region copper alone. |
| `connectivity.shorts` | array | — | One sorted array of net names per island joining multiple nets. |
| `connectivity.shorts[]` | array | — | One sorted array of net names per island joining multiple nets. |
| `connectivity.shorts[][]` | string | — | One net name on the shorted island. |
| `nets` | array | — | Sorted unique names found on copper items. |
| `nets[]` | string | — | One net name. |
| `units` | string | — | Length unit: `mm`. |
| `source` | object | — | Input format identification. |
| `source.format` | string | — | Input format identifier. |
| `source.format_name` | string | — | Display name of the input format. |
| `board_data` | object | — | The [board data](board-data.md) file, when there is something to write in it; absent otherwise. |
| `board_data.schema` | string | — | `dutchman.board-data/1`. |
| `board_data.file` | string | — | `board-data.json`, relative to the package folder. |
| `models` | array | — | Unique geometry files. |
| `models[]` | object | — | Unique geometry files. |
| `models[].id` | string | — | Model identifier referenced by parts. |
| `models[].file` | string | — | Geometry file name relative to the package folder. |
| `models[].format` | string | — | Optional negotiated format: sldprt, iges, or parasolid_text; absent means STEP. |
| `parts` | array | — | Placed instances, including Board and optional Plating. |
| `parts[]` | object | — | Placed instances, including Board and optional Plating. |
| `parts[].name` | string | — | Stable instance name: Board, Plating, component designator, or additional body name. |
| `parts[].model` | string | — | Identifier of an entry in models. |
| `parts[].motion` | object | — | Optional motion of a separate standard cap, shaft, or lever. Fixed pieces omit it. |
| `parts[].motion.kind` | string | — | `press`, `turn`, or `slide`. |
| `parts[].motion.axis` | array | dimensionless | Unit direction in design coordinates; positive press/slide follows this direction, and turn uses the right-hand rule. |
| `parts[].motion.axis[]` | number | dimensionless | One of the three direction components, x, y, and z. |
| `parts[].motion.through` | array | mm | A point on the motion axis in design coordinates, after placement, rotation, and bottom-side flip. |
| `parts[].motion.through[]` | number | mm | One of the three point coordinates, x, y, and z. |
| `parts[].motion.travel` | number or null | mm or degrees | Total typical excursion: mm for press/slide, degrees for turn. Null means we do not know the excursion. |
| `parts[].motion.typical` | boolean | — | True when the motion or travel is a rounded typical estimate rather than a dimension saved in the input. |
| `parts[].transform` | array | mm translation; dimensionless rotation | Three rows of four numbers: affine local-to-board matrix; translation is the fourth column. |
| `parts[].transform[]` | array | mm translation; dimensionless rotation | Three rows of four numbers: affine local-to-board matrix; translation is the fourth column. |
| `parts[].transform[][]` | number | mm translation; dimensionless rotation | Three rows of four numbers: affine local-to-board matrix; translation is the fourth column. |
| `parts[].notes` | array | — | Reported omissions, assumptions, and conversion details. |
| `parts[].notes[]` | object | — | Reported omissions, assumptions, and conversion details. |
| `parts[].notes[].severity` | string | — | `Info`, `Degraded`, or `Dropped` (reader warnings become Degraded). |
| `parts[].notes[].message` | string | — | Explanation of the conversion detail. |
| `parts[].color` | string | — | RGB color as `#rrggbb`. |
| `parts[].opacity` | number | — | Opacity from 0 (transparent) to 1 (opaque). |
| `parts[].metallic` | number | — | Metallic appearance fraction, 0 to 1. |
| `parts[].roughness` | number | — | Surface roughness fraction, 0 to 1. |
| `parts[].group` | string | — | Optional folder: Components top, Components bottom, or Free bodies. |
| `parts[].model_source` | string | — | Where the body came from: embedded, file, project, kicad, user, standard, or board. |
| `parts[].comment` | string | — | Changed component comment from the selected assembly variant. |
| `overlays` | array | — | Flat areas attached to the board. |
| `overlays[]` | object | — | Flat areas attached to the board. |
| `overlays[].name` | string | — | Display name of the rendered layer. |
| `overlays[].part` | string | — | Parent part name, Board. |
| `overlays[].group` | string | — | Suggested folder: Layers. |
| `overlays[].kind` | string | — | Overlay material: laminate, copper, silkscreen, or mask. |
| `overlays[].finish` | string | — | Optional bare-metal finish marker: `bare`. |
| `overlays[].side` | string | — | Board face: top, bottom, or inner. |
| `overlays[].z` | number | mm | Lower surface height in the board frame. |
| `overlays[].thickness` | number | mm | Optional upward extrusion height. |
| `overlays[].color` | string | — | RGB color as `#rrggbb`. |
| `overlays[].metallic` | number | — | Metallic appearance fraction, 0 to 1. |
| `overlays[].roughness` | number | — | Surface roughness fraction, 0 to 1. |
| `overlays[].opacity` | number | — | Opacity from 0 (transparent) to 1 (opaque). |
| `overlays[].areas` | array | — | Polygon areas (or isolated region-island count in connectivity). |
| `overlays[].areas[]` | object | — | Polygon areas (or isolated region-island count in connectivity). |
| `overlays[].areas[].outer` | array | mm | Outer boundary as an array of [x, y] points. |
| `overlays[].areas[].outer[]` | array | mm | Outer boundary as an array of [x, y] points. |
| `overlays[].areas[].outer[][]` | number | mm | Outer boundary as an array of [x, y] points. |
| `overlays[].areas[].holes` | array | mm | Hole boundaries as arrays of point rings. |
| `overlays[].areas[].holes[]` | array | mm | Hole boundaries as arrays of point rings. |
| `overlays[].areas[].holes[][]` | array | mm | Hole boundaries as arrays of point rings. |
| `overlays[].areas[].holes[][][]` | number | mm | Hole boundaries as arrays of point rings. |
| `overlays[].areas[].outer_arcs` | array | — | Optional exact circular edges of the outer ring. |
| `overlays[].areas[].outer_arcs[]` | object | — | Optional exact circular edges of the outer ring. |
| `overlays[].areas[].outer_arcs[].from` | integer | — | Zero-based start vertex in the corresponding ring. |
| `overlays[].areas[].outer_arcs[].to` | integer | — | Zero-based end vertex; equal to from denotes a full circle. |
| `overlays[].areas[].outer_arcs[].center` | array | mm | Circle center as [x, y]. |
| `overlays[].areas[].outer_arcs[].center[]` | number | mm | Circle center as [x, y]. |
| `overlays[].areas[].outer_arcs[].radius` | number | mm | Circle radius. |
| `overlays[].areas[].outer_arcs[].ccw` | boolean | — | True for a counter-clockwise circular edge. |
| `overlays[].areas[].holes_arcs` | array | — | Optional arc arrays aligned with the hole rings. |
| `overlays[].areas[].holes_arcs[]` | array | — | Optional arc arrays aligned with the hole rings. |
| `overlays[].areas[].holes_arcs[][]` | object | — | Optional arc arrays aligned with the hole rings. |
| `overlays[].areas[].holes_arcs[][].from` | integer | — | Zero-based start vertex in the corresponding ring. |
| `overlays[].areas[].holes_arcs[][].to` | integer | — | Zero-based end vertex; equal to from denotes a full circle. |
| `overlays[].areas[].holes_arcs[][].center` | array | mm | Circle center as [x, y]. |
| `overlays[].areas[].holes_arcs[][].center[]` | number | mm | Circle center as [x, y]. |
| `overlays[].areas[].holes_arcs[][].radius` | number | mm | Circle radius. |
| `overlays[].areas[].holes_arcs[][].ccw` | boolean | — | True for a counter-clockwise circular edge. |
| `notes` | array | — | Reported omissions, assumptions, and conversion details. |
| `notes[]` | object | — | Reported omissions, assumptions, and conversion details. |
| `notes[].severity` | string | — | `Info`, `Degraded`, or `Dropped` (reader warnings become Degraded). |
| `notes[].message` | string | — | Explanation of the conversion detail. |
| `variants` | array | — | Available assembly variant names. |
| `variants[]` | string | — | Available assembly variant names. |
| `variant` | string | — | Selected assembly variant; absent for the base design. |
| `model_sources` | object | — | Component counts by body source, including missing. |
| `model_sources.embedded` | integer | — | Number of components using this body source. |
| `model_sources.file` | integer | — | Geometry file name relative to the package folder. |
| `model_sources.project` | integer | — | Number of components using this body source. |
| `model_sources.kicad` | integer | — | Number of components using this body source. |
| `model_sources.user` | integer | — | Number of components using this body source. |
| `model_sources.standard` | integer | — | Number of components using this body source. |
| `model_sources.board` | integer | — | Number of components using this body source. |
| `model_sources.missing` | integer | — | Number of components using this body source. |
| `missing_models` | array | — | At most 1000 unresolved or partly resolved component model records. |
| `missing_models[]` | object | — | At most 1000 unresolved or partly resolved component model records. |
| `missing_models[].designator` | string | — | Component designator. |
| `missing_models[].footprint` | string | — | Component footprint name. |
| `missing_models[].link` | string | — | First external model link, or an empty string. |
| `missing_models[].fallback` | string or null | — | Replacement source: standard, board, or null. |
| `missing_models[].partial` | boolean | — | True when only some bodies are missing. |
| `kicad_install_found` | boolean | — | Whether a KiCad installation was found during model lookup. |
| `kicad_version_used` | string | — | Optional KiCad version used for lookup. |
| `source_inputs` | array | — | Inputs fingerprinted for tscircuit synchronization. |
| `source_inputs[]` | object | — | Inputs fingerprinted for tscircuit synchronization. |
| `source_inputs[].path` | string | — | Project-relative path using forward slashes. |
| `source_inputs[].sha256` | string | — | Lowercase hexadecimal SHA-256 of the input bytes. |
| `source_inputs[].role` | string | — | Input role assigned by source collection. |
| `source_inputs[].outside_project` | boolean | — | True when the source path lies outside the project. |
| `circuit_json_source` | object | — | How Circuit JSON was supplied. |
| `circuit_json_source.mode` | string | — | `circuit-json`, `follow-build`, or `build`; build has no path. |
| `circuit_json_source.path` | string | — | Project-relative Circuit JSON path; absent in build mode. |

### Moving standard pieces

We name moving extras `<ref> cap`, `<ref> shaft`, `<ref> lever`, or
`<ref> lever 3` for the third DIP way. Names remain unique with the usual
` (2)` suffix when a designator already uses that name. These pieces have their
own model and placement, so a viewer can move them independently. No `role`
field is needed. Motion points and directions are already in the design frame;
applying the piece transform to them again would place them twice.

We draw controls in a neutral position. Slide travel is the total excursion
centered on that position; press travel starts there and follows the axis.
Encoder turn travel is null because the file does not establish stops. Toggle
turn travel is also null because the angle is unknown. We mark the typical
0.25 mm tact press, 2 mm slide travel, and 0.8 mm DIP travel with `typical: true`.
The metadata describes an intended motion, not a collision-free animation or an
electrical state. We omit encoder push motion and DIP ON direction with notes.
Altium push buttons retain the historical key or housing path, without motion,
to preserve existing package bytes. Parts without a moving piece keep the same
manifest fields and geometry.
