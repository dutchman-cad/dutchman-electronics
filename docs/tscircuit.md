# Linking a tscircuit board

A linked board uses one mode. Choose it when linking the `.tsx` entry:

```sh
dutchman-electronics read src/power.board.tsx --out parts --json --tscircuit-mode follow-build
```

With `package.json` in the project root, this reads
`dist/src/power/circuit.json`. The final extension and a trailing `.board` or
`.circuit` are removed from the entry path. Follow-build never runs tsci and
never scans source imports. Run `tsci build` yourself to create or update the
file. A missing file gives an error naming the expected path.

Choose `--tscircuit-mode build` to run `tsci export -f circuit-json` into a
temporary file instead. Dutchman writes nothing to dist. A saved dist file is
ignored in this mode. Without an option, an existing dist file selects
follow-build; otherwise build is selected. The saved output's age is irrelevant.

The manifest records `circuit_json_source` as an object with `mode` and, for
follow-build, the project-relative `path` to Circuit JSON. Build mode omits
`path`. Follow-build tracks only the saved file in `source_inputs`, with role
`circuit-json`. Build tracks the entry, imports, package manifests, configuration,
and lockfiles, with fingerprints and flags for imports outside the project.
Linking a `.circuit.json` directly records mode `circuit-json` with its relative
path, and tracks only itself. All manifest paths use `/`.

Rust callers can use one selection for reading and packaging:

```rust,ignore
let selection = package::Selection {
    tscircuit_mode: Some(package::TscircuitMode::FollowBuild),
    ..Default::default()
};
let bytes = package::read_input_selected(&entry, &selection)?;
let parts = package::build_selected(&entry, &bytes, &[], &[], &selection)?;
```

Callers using `package::open` set the same mode in `package::Open` and in the
packaging selection. Source opening performs the read or export once;
packaging uses those bytes. The CLI does this automatically.

## Models that lie beside the file

A link that is a relative path, such as `./3dmodels/part.step`, is loaded from the folder of the Circuit JSON file.
`convert --to tscircuit` writes its models this way, so a board that we converted keeps them when it is read again.
`convert` and `read` both load them, for the formats that we take from the web, and a material or texture file that a
mesh names is read the same way. `--no-downloads` does not stop this: nothing is downloaded. A link may use `/` or `\`,
start with `file://` before a relative path, or be written with percent escapes.

The file may come from anyone, so we read nothing outside its folder. A link is not followed when it is an absolute
path, has a drive letter, names a network computer or a variable, holds `..`, or leads out of the folder through a
symbolic link. A note names each such link, and each file that is not there. The limits are those of downloaded models:
50 MB for one file, and the same limits on their number and total size. With `--models DIR`, `read` then looks for
what is left by its file name in those folders.

## Models linked by URL

A part can link OBJ, STEP, GLB, glTF, STL, or WRL by URL (`model_obj_url`, `model_step_url`, `model_glb_url`, `model_gltf_url`, `model_stl_url`, `model_wrl_url`). We preserve OBJ then STEP preference, followed by GLB, glTF, STL, and WRL. We download it once, over `https` only, into the Dutchman
cache folder, and read it from there afterward:

```sh
dutchman-electronics read board.circuit.json --out parts --json --no-downloads
```

A part's footprint name is the `footprinter_string` of its `cad_component`, or else
`metadata.kicad_footprint.footprintName` of its `pcb_component`
([definition](../third_party/circuit-json/src/common/kicadFootprintMetadata.ts)).

`--no-downloads` (or `DUTCHMAN_NO_DOWNLOADS=1`) turns the download off; a model already in the cache is still used.
The limits are 3 redirects, 50 MB, and 30 seconds for one model, with no cookies or credentials. A model that cannot
be had gets the generic body of its footprint string and a note.
OBJ geometry becomes faceted STEP solids; non-closed pieces remain surface shells with a Degraded note.
Diffuse colors come from inline materials or referenced MTL files, downloaded under the same rules.
Opacity and unsupported records are reported when omitted. Geometry is limited to 100000 vertices,
100000 faces, 256 corners per face, and 600000 corners in total.
GLB and JSON glTF 2.0 support triangle primitives, float positions, unsigned 8/16/32-bit
indices, non-indexed geometry, scene node matrices and TRS, and baseColorFactor colors.
Buffers may be embedded base64 data URIs or external resources (at most 16, 50 MB combined).
External buffers use the same HTTPS/cache/offline rules as MTL files. Texture files use the same rules.
Required extensions (including Draco and meshopt) and sparse accessors cause fallback with a note;
non-triangle primitives are omitted with a note. Vertex colors, animation,
skinning, morph targets, and opacity are reported when omitted. Binary and ASCII STL use gray
with a note. All meshes share OBJ's vertex/triangle limits and faceted STEP/shell conversion.
We follow the installed MIT `circuit-json-to-gltf` 0.0.169 frame: GLB/glTF coordinates
match OBJ; STL reverses model Y. Model units default to millimeters, including glTF
(the viewer does not apply glTF's standard meter conversion); `model_unit_to_mm_scale_factor`
overrides that. Node transforms apply before CAD placement. WRL uses the STEP frame described below.
The rules are on one page in [privacy](privacy.md).

Rust callers pass a `download::Downloader` in `Selection::downloads`; without one nothing is downloaded and no cache
is read.

### WRL (VRML97) models

We derive the WRL reader from **ISO/IEC 14772-1:1997**: clauses 4.4.4–4.4.5
(transformation hierarchy and units), 4.6–4.7 (DEF/USE and fields), clause 5
(field types), clause 6 (node reference), and Annex A (UTF-8 grammar).
The source pages are `concepts.html`, `fieldsRef.html`, `nodesRef.html`, and
`grammar.html` in the public VRML97 specification.
We support Transform and Group nesting, Shape, Appearance/Material diffuseColor,
IndexedFaceSet, and Coordinate, with DEF/USE reuse. Transform uses the specified
`T × C × R × SR × S × inverse(SR) × inverse(C)` order; rotations are radians
inside WRL. We preserve polygon winding, including `ccw FALSE`.

We inspected the MIT package `circuit-json-to-gltf` **0.0.169**, `dist/index.js`:
functions `loadCadComponentBox` and `getDefaultModelTransform`. Its viewer has
no WRL loader. We therefore place WRL through the same path as `model_step_url`,
including CAD rotation, origin, side, and `model_unit_to_mm_scale_factor`.
Raw WRL coordinates use that model scale (default 1 mm per model unit), rather
than imposing VRML's world-meter convention on circuit model assets. We apply
no additional axis swap or 2.54 scale assumption.

We report omitted nodes and fields: transparency and other material
properties, normals, per-vertex colors, PROTO/EXTERNPROTO,
Inline, IndexedLineSet, PointSet, and Box/Cylinder/Sphere/Cone primitives.
We fetch only ImageTexture images among WRL external references. Non-convex IndexedFaceSet geometry
(`convex FALSE`) cannot be converted and keeps the generic body with a reason.
Gzip-compressed WRL (`.wrz`) also keeps the generic body with a reason: our
existing direct dependencies provide no enabled inflate interface. We add no
dependency for WRL geometry.

Alongside the shared mesh limits above, we bound WRL to 100000 nodes,
100000 expanded scene visits, 100000 stored vertices, 100000 faces,
600000 total face corners, 256 corners per face, 64 nesting levels,
4096 definitions, 1000000 tokens, and 65536 bytes per token. We reject invalid
indices, incomplete input, cyclic or unknown USE references, and non-finite or
out-of-range positions. Unsupported features receive Dropped notes; geometry
conversion failures receive a reason and use the existing fallback.

### Texture colors

We decode PNG and JPEG textures for OBJ MTL `map_Kd`, glTF/GLB
`baseColorTexture` (embedded buffer views, base64 data URIs, or external images),
and WRL `ImageTexture` with `TextureCoordinate` and optional `texCoordIndex`.
We average 64 equal-area triangle samples in UV space, then quantize each RGB
channel to four levels. We share the resulting materials across faces: at most
64 texture colors per model, with a note explaining the approximation. We keep
the original triangles; lettering and detail within a triangle become one color.
OBJ multiplies by `Kd`; glTF converts sRGB texels to linear values before
averaging and multiplying by `baseColorFactor`, then returns to sRGB. VRML97 RGB
textures replace `diffuseColor`. OBJ and WRL use bottom-left UV origins; glTF uses
top-left. We support repeat, glTF mirrored-repeat, and clamp, and WRL repeat flags.
Texture alpha, MTL map options, and texture transforms are omitted with notes.

We allow at most 16 textured materials, 50 MB of encoded texture data, 4096×4096
pixels per image and 128 MiB of decoder allocations. Invalid, oversized, or
unavailable images keep the base material color and produce a note. Missing UVs
also keep that color with a note. External images use the existing HTTPS,
redirect, timeout, cache, offline, and board-wide byte-budget rules. We never
upload images or boards. WRL Inline and EXTERNPROTO remain unfetched.

We add `image` (MIT OR Apache-2.0), with only its PNG and JPEG features, because
the workspace lockfile had no image decoder. Its decoders run in pure Rust.

## Generic bodies

A part with no model of its own, or whose model could not be had, gets the body tscircuit itself draws for its
footprint string (chips 01005 to 2512, SOIC, TSSOP, MSOP, SOT-23, SOT-23-5, SOT-223, SOD-123 and its flat variants, DIP,
QFN, QFP, TQFP, LQFP, pin headers, female headers, SMD LEDs), as exact STEP solids with tscircuit's colors. The string's
options set the size (`soic8_w7.5mm`, `pinrow6_p2.54`, `pinrow4_rows2`, `pinrow2_female`) and the color
(`led0603_color(red)`). A part tscircuit draws no body for falls back to a standard body recognized from its pads.
The package says which: `model_sources.standard` counts them, and each part has a note naming the body. The source of
the bodies is credited in [THIRD-PARTY-tscircuit.md](../THIRD-PARTY-tscircuit.md).

## Look

A tscircuit board takes the look of tscircuit's own 3D view unless the board names a color: solder mask `#0f4f30`
(opaque), `#17613b` over copper and `#22663d` over a copper pour (the view lets a pour show through a little), pads
and plating `#ffe066`, bare board in mask openings `#c9a26e`, silkscreen `#ffffff`, board edge `#386f50`. A
board-named mask (`solder_mask_color`) is read as the view reads it: its own names (`green` is the default; `red`,
`blue`, `purple`, `black`, `white`, `yellow`, `gray`), `#rgb`, `#rrggbb` or `rgb(...)`. Over copper such a mask is
mixed 0.32 toward white, or 0.28 toward black on a light mask (luminance 0.6 or more), the board edge 0.24 (light:
0.14) toward black, and the silkscreen defaults to white, or near-black `#111827` on a light mask. A flex board with
no mask color is amber `#cc9c33`. Only a color that the board names goes on to another format as
the board's own. Copper pours may be rectangles, polygons, or boundary representations (an outer ring
and inner rings, edges bulging into arcs); a pour not covered with mask is bare copper.

The mask is opened as the view opens it. An uncovered pad, plated hole, or via is opened by itself (no fab margin). A
covered SMT pad with no `soldermask_margin` stays under the mask; a covered pad or plated hole with a margin is opened
by the pad grown by it, so a fiducial (a 1 mm dot with a 1 mm margin) shows its dot inside a 3 mm ring of bare board.
A rectangle's per-side margins (`soldermask_margin_left` and so on) open a rectangle of their own. A covered hole with
a margin gets the same ring. A via is open unless it or the board tents it (`tented_on_top`, `is_tented`,
`default_via_tented_on_top`, and the bottom equivalents).

Silkscreen text is drawn as the view draws it: the stroke glyphs of tscircuit's own alphabet (`@tscircuit/alphabet`,
credited in [THIRD-PARTY-tscircuit.md](../THIRD-PARTY-tscircuit.md)), the pen 0.09 of the font size, each character
0.692 of it apart, the ink's bounds placed on the anchor by `anchor_alignment`, turned `ccw_rotation` about it, and
mirrored when `is_mirrored` says so (when it is absent, on the bottom). `font_size` is 0.2 mm when absent. A character
the alphabet lacks is left blank and counted in a note. Silkscreen is printed over pads, as in the view; only drills
cut it.

A text and a drawing belong to the part that their `pcb_component_id` names, under the part's designator, and stay at
the board coordinates the file gives. An empty name means no part. A name that no `pcb_component` has, or one without
a named source component, gets a note. Parts that share a designator cannot be told apart by it. We note a font other
than `tscircuit2024` and a value of the wrong kind. A knockout text is drawn as plain ink, without its box and its
`knockout_padding`, and noted. `convert` keeps it as a text cut out of a box, in the letters of the new program.

In SolidCraft's default display style (shaded with edges) every body is outlined in black. Silkscreen strokes are
0.04 to 0.15 mm wide, so at a whole-board zoom the outline covers the white ink and the text reads black; zoomed in,
or in the shaded style, it is white.

## Earlier comparison with tscircuit's STEP export

The OBJ-model and board-edge changes and measurements below supersede the mesh and board-edge limitations recorded in this historical section.

The comparison uses the installed tscircuit exporter and generated test
boards; no KiCad source was used. A failure below remains a failure in the table unless
only its color differs and that color is in the measured viewer palette.

Linked models now use the CAD component's position, three rotation angles,
model origin, and elevation. These can differ from the PCB pad envelope's
center and angle. The neutral component frame still follows the PCB placement;
the model carries the difference. Bottom CAD frames turn about Y; the neutral
frame turns about X, so the reader explicitly converts between them. Tests
cover a model with a displaced origin and a bottom model with elevation.

Vias now expose their explicit drills in the surface copper. Previously an
unspecified tenting value made the package writer fill the surface copper over
the drill. Both explicit vias and vias in trace routes use the same rule, and
an Info note identifies the assumed mask coverage. The board and plated barrel
already had the correct drilled geometry. Via copper now uses the same
96-side minimum as round pads and their drills; 32 sides lost too much area
on a small annulus. A package regression checks both the annulus area and the
0.3 mm bottom via drill of the traces-vias fixture.

Our comparison now includes `pins`, `marking`, and `lens` material groups in the
same component as its body, as it already did for `leads`. Comparing just a
header's plastic body with the complete reference header falsely reported an
8.5 mm height difference and a separate extra pins component. Viewer colors
are accepted only for the measured pairs: board edge `#386f50` versus STEP
`#339933`, and chip body `#856c4d` or `#333333` versus STEP `#cccccc`.
Other colors and all geometry discrepancies still fail.

### Mesh-only models

The 11 formerly missing reference components below have OBJ URLs and no STEP
URL. We now select mesh URLs directly and pass them through the shared mesh
converter, retaining diffuse material groups and colors. A STEP URL is not
required. We ignore empty URL fields so an empty OBJ or STEP field cannot
hide a later GLB/glTF URL. Non-closed geometry remains a shell with a note;
we do not describe it as a closed solid.

We use the already cited MIT `circuit-json-to-gltf` 0.0.169 placement behavior:
CAD `position` is relative to the board midplane; `rotation`,
`model_origin_position`, side, and `model_unit_to_mm_scale_factor` register
the mesh relative to that position. Mesh rotation in board coordinates applies
Z, then Y, then X with positive angles. GLB node transforms precede that
registration. The package converts the midplane height to its board-face frame.
We keep the microphone U1 standard approximation only when its mesh cannot be
obtained or converted. The existing comparison later in this document records
its OBJ geometry replacing that approximation.

Our small CC0 mesh-only fixture checks OBJ/MTL and GLB colors, both board sides,
a displaced model origin, CAD placement different from the footprint, empty URL
fields, and unavailable-mesh fallback. The reference sizes and volumes below
are historical export measurements, not new fixture definitions. The final
19-board comparison is recorded later in this document.

| Board | Part | Reference size x/y/z (mm) | Reference volume (mm³) |
|---|---|---|---|
| sf-qwiic-shield-thing-plus | J1 | 6.0000 / 4.9500 / 2.9100 | 38.8742 |
| sf-qwiic-shield-thing-plus | J2 | 6.0000 / 4.9500 / 2.9100 | 38.8742 |
| sf-qwiic-shield-thing-plus | J3 | 6.0000 / 4.9500 / 2.9100 | 38.8742 |
| sf-qwiic-shield-thing-plus | J4 | 6.0000 / 4.9500 / 2.9100 | 38.8742 |
| sf-audio-jack | U1 | 14.2000 / 12.0000 / 8.5000 | 679.4666 |
| sf-de9-female | P1 | 18.5000 / 30.9000 / 15.8118 | 3591.6395 |
| sf-qwiic-multiport | JP1 | 6.0000 / 4.9500 / 2.9100 | 38.8742 |
| sf-qwiic-multiport | JP4 | 6.0000 / 4.9500 / 2.9100 | 38.8742 |
| sf-qwiic-multiport | JP2 | 4.9500 / 6.0000 / 2.9100 | 38.8742 |
| sf-qwiic-multiport | JP3 | 4.9500 / 6.0000 / 2.9100 | 38.8742 |
| sf-electret-microphone | U1 | 3.0126 / 2.9000 / 1.2491 | 5.1142 |
| sf-electret-microphone | MIC | 9.6809 / 9.7000 / 7.5000 | 326.0249 |

The eight Qwiic connectors share model UUID
`96ff162c26934a308e7bbf01d083d593` (C160404). The other mesh-only models are
C16684 (audio jack U1), C75749 (DE9 P1), C233955 (MIC), and C131974
(microphone U1). Merely matching a connector by pad count would invent its
body dimensions and would not restore these models.

### Reference geometry and remaining differences

A reference volume can be unreliable even when its bounding box is correct.
For synth-4layer-thick C1, the 3.2 × 1.6 × 0.9 mm chip has a box volume of
4.6080 mm³; the sewn reference reports 4.9873 mm³ and a center of mass displaced
0.0610 mm in X. The exact body plus terminals total 4.6080 mm³. The MIT
jscad-electronics A1206 definition uses these same three adjacent boxes.
This is evidence of an invalid reference measurement, not evidence that the
viewer uses a larger capacitor.

The installed MIT renderer (`circuit-json-to-gltf` 0.0.169,
`COORDINATE_TRANSFORMS`, `loadCadComponentBox`) swaps circuit Y/Z into its
scene frame and applies CAD rotations there. We first read that as
Ry(−CAD y) Rz(−CAD z) Rx(−CAD x) for linked models. Loading a STEP file with
known angles through the renderer shows Rx(x) Ry(y) Rz(z) in board
coordinates, a positive CAD Z angle turning counterclockwise, and linked
models of every format are now turned so. PCB pads retain their
counterclockwise neutral placement. Generic bottom
bodies also keep the viewer's Y flip. A package regression checks the actual
matrix at 30 degrees on both sides. Before this correction,
synth-rotated-both-sides R2 had identical 2.3571 × 2.0825 × 0.5500 mm bounds
and 1.3750 mm³ volume, but its module XY inertia term was −0.120939 rather
than the reference +0.120939 mm⁵. This was a real rotation error.
The SOIC lead profile formerly mistook separate collinear edges for an
intersection and substituted a thinner strip. The intersection check now tests
the segment bounds first. Native jscad-electronics measures each default lead
at 0.2648697873 mm³; the repaired module matches that value (eight leads total
2.1189582978 mm³, formerly 1.5600 mm³). We now cut the pin-1 pit at the native position on the sloped edge. The MIT
jscad-electronics 0.0.243 `ChipBody` subtracts a 0.25 mm high cylinder with
32 sides; we reproduce those planes as an exact closed STEP solid, including
the clipped floor and walls, without relocating the cutter. SOIC-8's cutter
has radius 0.3498 mm and local center (0, 2.21755, 1) mm, before the
0.275 mm body lift. Its plastic volume is 12.2173838067 mm³; with the eight
leads the total is 14.3363421045 mm³ (formerly 14.3053672 mm³).
The shared construction also fixes MSOP, SOT-23, and SOT-23-5 edge pits and
preserves the original positions in TSSOP, DIP, QFP, TQFP, and LQFP bodies.
Regressions compare four independently generated native surfaces in both
directions at corners and barycentric samples, within 0.001 mm, and volumes
within 0.0001 mm³. The STEP writer checks edge closure for every supported
body. The fixture README records the source, dimensions, and derivation.

The sf-qwiic-multiport Circuit JSON outline has area 328.6759 mm², the same as
the module; the reference's filled top face has area 332.9193 mm², a 1.2746%
difference with identical 25.4 × 25.4 mm bounds. Two cutouts touch the edge and
are explicitly reported as not cut. The reference board volume is 549.2305 mm³
versus 523.9588 mm³ before fixing duplicate route drills. This outline discrepancy remains unexplained beyond the measured
difference between the supplied polygon and the export; no replacement outline
was inferred from the exporter.

Extra drilled holes are retained. tscircuit's STEP omits vias and rectangular-pad
plated drills that are explicitly present in Circuit JSON. For example,
traces-vias has a 0.3 mm drill at (0,8), components has a 1 mm drill at
(11.19,−10), and synth-holes-cutout has a 1 mm drill at (−21.35,10).
Removing these holes to match STEP would discard input geometry. The table
keeps the mismatch visible. The per-board measurements below enumerate it.

Via route points use `via_hole_diameter`; explicit via elements use
`hole_diameter`. The reader now reads both names in their appropriate records.
When a trace-route point references an explicit via at the same coordinates,
it reuses that via instead of cutting a second default-sized drill. An Info
note counts these references. The Qwiic boards had 0.2 mm drills with duplicate
0.3 mm route defaults before this fix, explaining the remaining copper-area
shortfall after opening the drills. A regression covers the reference before
the explicit via in the input, so input order cannot change its diameter.

### STEP versus the renderer's own GLB models

A second comparison, against tscircuit's 3D-view (GLB) export, confirms that the renderer prefers OBJ
when a component links both OBJ and STEP. The model URLs can therefore have
different geometry or registration even for the same component. GLB node
transforms and vertex positions were measured in board coordinates (undoing
the export's common X mirror and swapping its Y/Z). These measurements expose
remaining differences; they are not used to mark a failed geometry row PASS.

| Board / part | Viewer GLB center x/y/z (mm) | Module center x/y/z (mm, board midplane frame) | Remaining cause |
|---|---|---|---|
| buck / U1 | 2.540013 / 0.635127 / 1.324602 | 2.539987 / 0.634873 / 1.325103 | Viewer agreement within 0.001 mm; STEP comparison's 0.0508 mm Z discrepancy follows the explicit model origin |
| buck / L1 | 4.556000 / -4.191000 / 1.705000 | 4.556000 / -4.191000 / 1.710000 | OBJ height 1.8100 mm versus STEP height 1.8200 mm; same 4 × 4 mm footprint |
| buck / J1 | -9.200000 / 1.090005 / 3.300007 | -9.200000 / 1.409495 / 3.300007 | 0.31949 mm OBJ/STEP registration difference remains after applying the model origin |
| fuse / J1 | -28.138500 / 2.840012 / 6.050007 | -29.138500 / 2.240488 / 6.050007 | OBJ/STEP registration differs by 1.0000 mm X and 0.59952 mm Y |
| fuse / J3 | 28.011500 / -2.840012 / 6.050007 | 29.011500 / -2.240488 / 6.050007 | Same registration difference, rotated 180 degrees |
| fuse / F1 | 5.651487 / 0.099999 / 4.050008 | 5.651513 / -0.100000 / 4.050008 | OBJ/STEP registration differs by 0.2000 mm Y |
| fuse / F2 | 5.651500 / 0.000000 / 5.874849 | 5.651500 / -0.000500 / 5.874850 | Viewer agreement within 0.001 mm; STEP comparison's 3.1497 mm Z discrepancy follows the explicit model origin |

These linked STEP parts cannot all be made to match the viewer by just copying
the CAD position or changing an angle: the preferred OBJ and available STEP
have different local registrations. The reader now applies the documented
origin and CAD frame; it does not hard-code corrections for individual URLs.
OBJ support or separate STEP registration metadata is needed to remove the
remaining model-source differences. The new STEP-table offsets on buck U1
and fuse F1/F2 are deliberately reported; they have not been hidden to improve
the score. F1 remains wrong against the viewer as well; U1 and F2 agree with
the viewer within the comparison's position tolerance.

### Remaining numerical discrepancies in the STEP table

These rows remain FAIL; a measured source difference or reference problem does
not silently turn into a geometry pass. Native chip volumes below come from
the installed jscad-electronics generator, measured with JSCAD.

| Board / part | Module volume (mm³) | Sewn STEP volume (mm³) | Native chip volume (mm³) |
|---|---|---|---|
| sf-electret-microphone / R2 | 0.816000 | 0.871000 | 0.816000 |
| sf-electret-microphone / R4 | 0.816000 | 0.875500 | 0.816000 |
| synth-4layer-thick / C1 | 4.608000 | 4.987294 | 4.608000 |
| synth-4layer-thick / R1 | 0.816000 | 0.850000 | 0.816000 |
| synth-rotated-both-sides / C2 | 0.816000 | 0.875500 | 0.816000 |

| Board | STEP holes / module holes | Worst matched center/size difference (mm) |
|---|---|---|
| components | 3 / 4 | 0.0000 / 0.0000 |
| sf-electret-microphone | 4 / 5 | 0.0000 / 0.0000 |
| sf-qwiic-multiport | 0 / 17 | 0.0000 / 0.0000 |
| sf-qwiic-shield-thing-plus | 32 / 47 | 0.0000 / 0.0000 |
| synth-4layer-thick | 0 / 1 | 0.0000 / 0.0000 |
| synth-holes-cutout | 12 / 13 | 0.0000 / 0.0000 |
| traces-vias | 0 / 1 | 0.0000 / 0.0000 |

After fixing duplicate route drills, multiport has module filled-outline
area 328.6759 mm² versus reference 332.9193 mm² (1.2746% symmetric difference),
and substrate volume 525.0269 mm³ versus 549.2305 mm³. Its remaining outline
failure is independent of the now-passing copper cross-check.

The extra generic female headers are buck J3, DE9 J2, and microphone J1.
They remain present for the viewer even though the STEP exporter supplies no
reference component for them. The fuse board body also retains a bounding-box
discrepancy caused by two tiny detached reference islands: its filled main
outline passes, but the full STEP body extends 9.4236 mm farther in Y.

The approximate microphone U1 has 1.7175% volume difference and 0.2126 mm
maximum extent difference from the OBJ-derived reference (center difference
0.4754 mm). This historical approximation was replaced when OBJ support became available (see below).

## OBJ models and board-edge drills

The reader now prefers the OBJ URL, matching the installed MIT
circuit-json-to-gltf 0.0.169 renderer. Linked models follow the renderer’s mesh rotation path: board Z, Y, then X, with positive angles.
Generated bodies retain their separate path. A displaced-origin
90-degree regression and a bottom-side default-flip regression cover this distinction. The mesh parser and faceted STEP writer are Rust;
no new dependency was added. Regression tests cover OBJ indices, colors,
relative material URLs, offline cache reuse, closed solids, and open shells.
The C160404 connector source has 26 unmatched triangle edges after welding
coordinates to 0.0000001 mm; it is correctly retained as a shell, not labeled
a closed solid.

The substrate now cuts circular edge cutouts as exact circular notches when
they cross two straight outline segments. Distant existing circular notches
are preserved. Intersecting curved edges, tangencies, and cuts that would split
the board into separate pieces keep the existing explicit Dropped note.

Fuse's reference contains three substrate solids. The supplied outline has
area 823.24739048 mm² and bounds Y ±6.5882 mm. Two input plated slots are
centered at (5.6515, ±10.999978) mm, outside that outline; STEP turns them
into detached substrate islands rather than discarding them. They expand its
Y bounds to ±11.2999774 mm and add 1.88429342 mm² of filled outline. Its
1309.20445073 mm³ reference body therefore does not represent just the
supplied board. The converter preserves the input outline and reports the
outside drills; it does not add these islands.

Multiport's two 3.048 mm circular holes have centers (3.9, 3.9) and
(−3.9, −3.9) mm at concave corners of its cross-shaped outline. The input
polygon area is 328.6759 mm². The STEP export adds 4.24341860 mm² outside
that polygon, forming round lobes, and reports three substrate solids and
549.23052064 mm³. Our former output skipped the edge holes; we now cut them
as notches. The reference outline and body failures remain visible because
adding material where a drill belongs would change the board incorrectly.

Our table generator accepts a STEP-omitted drill only when every
extra module hole matches an explicit Circuit JSON via or rectangular-pad
plated drill in center and diameter within 0.001 mm, all reference holes
remain present, and matched reference holes have no position or size error
above 0.001 mm. Those rows read `PASS (viewer: drilled)` and state the
number verified. Negative tests reject missing, moved, or incorrectly sized
drills. No component shape or offset failures are reclassified by this rule.

Multiport's corrected body is one solid of 508.46998788 mm³. Its filled
outline area is 318.33242682 mm² after the two circular edge notches,
versus the source polygon's 328.6759 mm² before drilling. Its 17 internal
drills remain explicit; the crossing edge holes are not internal rings.

After the OBJ rotation fix, all seven former linked-model offset cases agree
with the saved viewer GLB centers and extents within 0.001 mm. The old
STEP-to-OBJ registration explanation alone was incomplete: OBJ also needs
the viewer's mesh rotation path. The corrected centers below use the board
midplane frame, the same as the GLB measurements above.

| Board / part | center x / y / z (mm) |
|---|---|
| buck / U1 | 2.54001270 / 0.63512700 / 1.32460250 |
| buck / L1 | 4.55600000 / −4.19100000 / 1.70500000 |
| buck / J1 | −9.20000000 / 1.09000540 / 3.30000700 |
| fuse / J1 | −28.13850000 / 2.84001210 / 6.05000700 |
| fuse / J3 | 28.01150000 / −2.84001210 / 6.05000700 |
| fuse / F1 | 5.65148730 / 0.09999980 / 4.05000800 |
| fuse / F2 | 5.65150000 / 0.00000000 / 5.87484950 |
| microphone / U1 | 2.85800000 / 0.00000000 / −1.82541790 |
| microphone / MIC | −5.08000000 / 0.00000000 / 1.55000000 |

Microphone U1 now uses its OBJ geometry: 3.012556 × 2.9 × 1.249083 mm,
replacing the former approximation. The five generic-chip volume failures
in the historical numerical table remain: their module volumes equal the
native generator, while sewn STEP volumes exceed them. L1 remains 1.81 mm
high in the OBJ and viewer, versus 1.8200002 mm in STEP. Extra female headers
(buck J3, DE9 J2, microphone J1) remain visible because the viewer draws them;
STEP supplies no corresponding reference parts. No geometry failure is
turned into a pass merely because a different model source explains it.

New GLB exports also verify the newly visible STEP-offset failures below.
Each center and extent matches the module within 0.001 mm; the table keeps
the measured STEP mismatch rather than calling it an implementation pass.

| Part | Module and viewer center x / y / z (mm) | Center difference from STEP (mm) |
|---|---|---|
| audio / U1 | −6.900000 / 0 / 2.150000 | 1.2000 |
| DE9 / P1 | −8.6971695 / 0 / 5.544078 | 15.9943 |
| multiport / JP2 | −10.750000 / −2.000000 / 2.245000 | 3.0806 |
| multiport / JP3 | 7.750000 / 1.000000 / 2.245000 | 3.0806 |

The final table has 22 geometry/component FAIL rows, down from 37:
five sewn-reference chip volumes, three generic headers missing only from
STEP; eleven linked-model registration or model-content differences (all
verified against viewer geometry), and three substrate body/outline rows
explained by the edge-hole artifacts above. All 11 formerly missing parts
are present. All seven STEP-omitted-drill rows pass the explicit-input check.


## Comparing the viewer scene as a second reference

Our comparison now runs both `tsci export <board> -f step` and
`tsci export <board> -f glb`. The GLB is the viewer scene, including the
renderer’s preferred OBJ models and generated bodies. STEP remains a separate
reference; its measurements are retained in the table’s original columns.
A failed STEP row becomes `PASS (viewer)` only when the GLB comparison passes
all applicable geometry tolerances: center and each extent below 0.01 mm,
volume below 0.5%, filled-outline symmetric difference below 0.5% with bounds
below 0.01 mm, and hole centers and sizes below 0.01 mm with equal counts.
The note records both comparisons. Unknown color differences still fail.
For multi-material models, all RGB groups must match within 0.03 per channel
and their surface-area shares within 0.5 percentage points.

The Python measurement uses pygltflib, NumPy, and trimesh in our comparison. It follows
the complete node hierarchy, applies each node’s matrix or translation,
quaternion, and scale, and combines all material primitives for each named
component before measuring its bounds and mesh volume. Signed triangle volumes
are summed before taking the absolute value; taking each material’s absolute
volume separately would give incorrect results for open material boundaries.
Scene coordinates become board coordinates as `(-X, Z, Y)`. The package’s
Z coordinates are shifted by half its board thickness to use the viewer’s
board midplane. There is no position fit to either the board bounds or the
components, so a misplaced part cannot pass through alignment.

Board outline and hole measurements come from the union of the GLB board’s
top triangles, with coordinates rounded to 0.000001 mm to join floating-point
seams. The outline fills internal rings; holes are measured separately.
Our comparison's regression tests reject center, extent, and volume errors,
unverified alternate-reference passes, and unknown color errors, and check
an independently constructed nested scene with known dimensions and placement.

The following former STEP failures all pass against GLB. STEP differences
are recorded separately; values below compare the unchanged module geometry
with the newly exported viewer scene. Center and extent differences are mm.

| Board / part | STEP center / extent / volume % difference | GLB center / extent / volume % difference |
|---|---|---|
| synth-4layer-thick / C1 | 0.0000 / 0.0000 / -7.605 | 0.0000000 / 0.0000000 / -0.0000003 |
| synth-4layer-thick / R1 | 0.0000 / 0.0000 / -4.000 | 0.0000000 / 0.0000000 / -0.0000083 |
| synth-rotated-both-sides / C2 | 0.0000 / 0.0000 / -6.796 | 0.0000000 / 0.0000000 / -0.0000051 |
| sf-audio-jack / U1 | 1.2000 / 0.0000 / 0.000 | 0.0000001 / 0.0000002 / 0.0000049 |
| sf-buck-regulator / J1 | 0.3132 / 0.0010 / 0.083 | 0.0000002 / 0.0000004 / 0.0000028 |
| sf-buck-regulator / L1 | 0.2684 / 0.0100 / -0.106 | 0.0000000 / 0.0000001 / 0.0000023 |
| sf-buck-regulator / U1 | 0.0513 / 0.0010 / -0.010 | 0.0000000 / 0.0000001 / 0.0000037 |
| sf-de9-female / P1 | 15.9943 / 0.0000 / 0.000 | 0.0000003 / 0.0000005 / -0.0000052 |
| sf-electret-microphone / R2 | 0.0000 / 0.0000 / -6.315 | 0.0000000 / 0.0000000 / -0.0000083 |
| sf-electret-microphone / R4 | 0.0000 / 0.0000 / -6.796 | 0.0000000 / 0.0000000 / -0.0000083 |
| sf-fuse-breakout / F1 | 0.1000 / 0.0000 / -0.001 | 0.0000004 / 0.0000005 / -0.0000048 |
| sf-fuse-breakout / F2 | 3.1497 / 0.0010 / -0.121 | 0.0000001 / 0.0000003 / 0.0000016 |
| sf-fuse-breakout / J1 | 0.3103 / 0.0010 / 0.040 | 0.0000002 / 0.0000002 / 0.0000006 |
| sf-fuse-breakout / J3 | 0.3103 / 0.0010 / 0.040 | 0.0000002 / 0.0000002 / 0.0000006 |
| sf-qwiic-multiport / JP2 | 3.0806 / 0.0000 / 0.000 | 0.0000001 / 0.0000001 / -0.0000041 |
| sf-qwiic-multiport / JP3 | 3.0806 / 0.0000 / 0.000 | 0.0000001 / 0.0000001 / -0.0000041 |

Buck J1 also illustrates why a single dominant color is insufficient for a
multi-solid model. GLB’s largest total colored surface is green `#5ede96`;
the STEP loader’s largest-volume-solid summary chooses metal `#a59e96`.
The full material comparison finds the same four colors on both models:
white 53.046750 / 53.046751 mm², green 829.357503 / 829.357502 mm²,
metal 681.908515 / 681.908541 mm², and dark gray 0.732848 / 0.732848 mm²
(GLB / module). Their normalized surface-area shares differ by at most
0.000000966 percentage points. This measured agreement permits a viewer pass;
an unknown color or unmatched material still fails.

The three remaining substrate rows also pass against GLB:

| Board / measurement | Module | Viewer GLB | Difference |
|---|---|---|---|
| Fuse / body Y extent (mm) | 13.176400 | 13.1764002 | 0.0000002 mm; STEP extent differs by 9.4236 mm |
| Fuse / body volume (mm³) | 1306.187684 | 1306.313060 | −0.009598% |
| Multiport / body volume (mm³) | 508.469988 | 509.520660 | −0.206208%; STEP difference −7.421389% |
| Multiport / filled outline (mm²) | 318.332427 | 318.450407 | 0.037067% symmetric difference; STEP 4.381510% |

The GLB board uses polygonal drill walls; the module keeps exact circular
cuts, which explains the small remaining area and volume differences. The
DE9 center and Multiport outline therefore need no further code correction.
The earlier claims that extra female headers are visible in the viewer were
incorrect: fresh GLB exports contain no buck J3, DE9 J2, or microphone J1.
They were standard bodies inferred from pads after tscircuit’s own generic
body lookup failed. That fallback is now disabled for tscircuit boards.
Supported footprint bodies and linked models remain; omitted components
receive Dropped notes. A package regression uses two 1 mm plated drills at
2.54 mm pitch to verify omission and the note, and verifies that the same
pads still receive a standard header outside tscircuit mode.

Seven explicit-input drill exceptions remain, with the counts listed in the
historical table above. GLB also omits some of these drills: Multiport has
0 internal viewer rings versus 17 module drills, and traces-vias has 0 versus
1. Those rows keep `PASS (viewer: drilled)` only under the existing explicit
Circuit JSON validation rule, rather than claiming a GLB geometry match.
Matched ring dimensions, any missing rings, and both reference counts remain
in each table note. Preserving these input drills is deliberate.

The final table covers 19 boards with zero FAIL rows: 19 former failures
pass against the independently measured viewer scene, and three extra parts
were removed. This is agreement within the stated tolerances, not identical
meshes. It does not remove the recorded open OBJ shells or STEP/viewer export limitations. Regression tests cover the alternate-reference rules.

## Exact edge openings and the multiport area discrepancy

We now use the shared `board-step` subtraction for every reader. It splits
line/line, line/circle, and circle/circle intersections analytically, retains
outer walls outside the opening and reversed opening walls inside the board,
and joins those walls into the new outline. Circular walls stay circular in
STEP. This covers rectangular, rotated rectangular, rounded rectangular,
circular, and polygonal tscircuit cutouts, as well as slot-shaped holes.
Flush straight edges are removed too. A cut that separates the board into
multiple pieces, a point junction that cannot form a manifold wall, or a
subtraction exceeding the 4096-edge budget still receives a Dropped note.
Interior cutouts retain their existing separate inner loops.

We traced the multiport discrepancy to two different export paths, rather
than rounded board corners or a hidden border radius. The installed MIT
[circuit-json-to-gltf 0.0.169](https://github.com/tscircuit/circuit-json-to-gltf)
(`dist/index.js`, `createBoardMesh`, `createBoardOutlineGeom`, and
`cutBoardMeshOutsideBoardBoundary`) uses the supplied polygon unchanged,
detects boundary-crossing hole loops, and subtracts the union of hole solids.
Our exact subtraction implements that operation with circular arcs rather
than the viewer's polygonal cylinders. No implementation code was copied.

The MIT [circuit-json-to-step 0.0.63](https://github.com/tscircuit/circuit-json-to-step)
code bundled under that package's section of `@tscircuit/cli` 0.1.2491
`dist/cli/main.js` takes a different path for `pcb_hole` records:
`createCircularHoleGeometry` makes two semicircles, and `circuitJsonToStep`
attaches their complete loops as `FaceBound`s to the original top and bottom
faces. Unlike `applyCutoutsToBoardOutline` for `pcb_cutout`, it never clips
these holes to the outline. Those inner loops extend outside the outer loop.
They are invalid face boundaries, which explains the reconstructed lobes and
three solids reported for this STEP export. Adding those lobes would disagree
with the viewer and with subtraction from the supplied polygon.

We can derive the numbers independently. The cross is two 25.4 by 7.61 mm
rectangles with their shared 7.61 mm square counted once:
`2 × 25.4 × 7.61 − 7.61² = 328.6759 mm²`. Both circular holes have
`r = 1.524 mm`; their centers are displaced outward from the concave corners
by `a = 3.9 − 3.805 = 0.095 mm` along each axis. The total circular area
outside the polygon is

```text
2 × [πr²/4 + a sqrt(r² − a²) + r² asin(a/r) + a²]
  = 4.245088575911 mm².
```

Thus the exact polygon after subtracting both holes has area
`328.6759 − 2πr² + 4.245088575911 = 318.327813177903 mm²`.
Our regression checks this analytical area, the original polygon area, and
the preserved concave circular walls. We also check closed STEP topology for
rectangles, polygons, circles, and rotated slots at an edge.

The older table's **4.24341860 mm²** came from sampling an invalid STEP face and repairing it with OpenCascade and Shapely, which this project no longer uses. We cannot reproduce or check that figure now, so we do not cite it. The physical board follows the viewer's subtraction and the exact area above, not the invalid STEP face. Earlier sampled module areas in this document are historical values,
not analytical areas of the exact arcs.

### Verification of the exact notch subtraction

We reran the comparison with exact edge subtraction. For
`sf-qwiic-multiport`, both boundary openings are reported as successful exact
notches. The outline retains the 25.4 × 25.4 mm bounds.

| Multiport measurement | Exact module | Sampled module in comparison | Viewer GLB |
|---|---|---|---|
| Filled outline (mm²) | 318.327813178 | 318.332326040 | 318.450407477 |
| Drilled body volume (mm³) | 508.469987883 | 508.469987883 | 509.520659959 |

The comparison samples STEP arcs before measuring outline area; its
318.332326040 mm² is therefore distinct from the analytical
318.327813178 mm². The sampled module/viewer outline symmetric difference is
0.037098863%, with zero bounds difference. The body volume difference is
−0.206207944%. Both remain within the existing viewer tolerances. We retain
all 17 explicit internal via drills; the viewer contains zero internal rings,
so the holes row still uses the existing explicit-input drill validation.

The complete rerun covers 19 boards: 127 part/board rows, 29 applicable layer
rows, and 225 viewer-look rows pass, with zero failed results. One viewer-look
row is informational and 162 layer rows are not applicable. We keep the
reference discrepancies in the notes and use the existing tolerances and
explicit-input drill exceptions unchanged.

## Feature coverage beyond component boards

We track unusual pads, holes, filled markings, panels, and unsupported source
options in [tscircuit feature gaps](tscircuit-feature-gaps.md). Its CC0 probes
include generated Circuit JSON for offline reader tests and retain measured
reference differences separately from measured corrected-package geometry.

For tscircuit panels, we read the first board by default. Use
`read panel.circuit.json --out out --board 2` to read the second board.
Choices are one-based indices in file order because exported boards may have
no unique names. We keep the chosen board's panel position and omit the
panel substrate and unassigned PCB/CAD geometry with notes. Unknown indices
return an error listing the choices. `layers panel.circuit.json --board 2`
lists the layers of the same board.

## Layer roles

We accept `--layer NAME=ROLE` and `--layer-map FILE` for the exact names shown by
`layers`: copper in stack order, silkscreen, and mask openings; the outline is the
board edge and keeps its role. We apply
mappings after `--board` selects a panel board. Unmapped layers keep their roles;
an empty mapping preserves the original output. We report each override in notes.
