# Eagle and Fusion fixture plan

We will make these boards ourselves, export them from Eagle or Fusion
Electronics, and retain each predecessor. No downloaded boards or stock library
packages are evidence. Planned dimensions below are authoring instructions,
**not observations of XML layout**. All numbers are millimeters and degrees.

## Two authoring routes

**F: Fusion Electronics on our existing Mac.** Record the installed Fusion build,
macOS version, license entitlement, electronics workspace version if separate,
and the exact command used to export XML `.brd`. We have not verified a build
that can export these boards. First create a local electronics design, set a
millimeter grid and an explicit origin, draw the rectangle, save, export `.brd`,
close, and reopen the export. Verify it is XML, not an archive or binary board.
Record both native-save and export versions. Do not upload boards to another
service for inspection; any required authoring-service use needs to be resolved
before choosing this route.

Where the installed electronics API supports creating an object and setting its
properties, use our own builder script with the values below. Record the exact
API/build capability per operation rather than assuming Fusion's mechanical API
can edit electronics. Where it cannot, use the electronics UI: layer selector and
wire/arc tools for contours and tracks; via properties for spans; library editor
for our packages and pads; polygon tool and pour/recalculate for pours; text
properties for vector font; layer-stack dialog for stack; component properties
for placements; package/model editor for our own box. Record actual menu labels
and every dialog value in README.txt. Save and export after each single change.
We do not claim these operations are all scriptable.

**E: Eagle 9.x free on Linux.** Target Eagle 9.6.2 only if an official installer,
activation, and terms can be verified; record the actual complete version.
Use a new local board, millimeter grid, our own local library, drawing tools and
property dialogs, then save, close and reopen the `.brd`. Our own command script
may automate supported authoring operations; use the UI for unsupported ones.
We have not verified that installers remain published or that the free license
permits this purpose. Required verbatim terms and official download evidence are
listed in [sources](sources.md). Do not install or generate fixtures until those
gates pass. Do not assume free Eagle permits four layers or partial-depth vias.

In the table, **F?** means planned for Fusion pending capability and entitlement
verification; **E?** means planned for Eagle subject to the above free-license
check. **E excluded** means the free route must not be relied on for that feature.
No fixture has been exported yet; README.txt must name the actual exporter, not
merely repeat these targets.

## Fixture graph

Each child copies its named parent and changes only the stated property or adds
one object. Numbered families are not cumulative across unrelated features.
For “each” below, create a separate child for each value; never combine changes
in a comparison pair. Keep authoring defaults fixed and record them. Every child
inherits its parent's exact numbers and lists its one delta.

| Family / parent | What to draw and exact numbers to record | Routes / exporter |
|---|---|---|
| F01 empty / new | Rectangle corners (0,0), (50,0), (50,30), (0,30), outline stroke 0; if zero is unavailable record the actual width. Two copper layers; target thickness 1.6, outer copper 0.035 each. Record whether thickness is actually stored, all layer names/IDs, origin and grid. No parts or copper. | F?, E? |
| F02a curved edge / F01 | Replace only right edge by semicircle through (50,0), (65,15), (50,30), center (50,15), radius 15. Record direction and endpoints as displayed. | F?, E? |
| F02b cutout / F02a | Add inner rectangle (20,10), (25,10), (25,15), (20,15). Record nesting, widths, and resulting area. Expected ideal area: 1500 + 112.5π - 25 square mm. | F?, E? |
| F03a track / F01 | One top track (5,5) to (15,5), width 0.5. Record net, cap shape, layer, endpoints and length 10. | F?, E? |
| F03b arc / F03a | Add one track arc, center (20,10), radius 5, endpoints (25,10) and (20,15), CCW 90, width 0.5. Record measured sweep and arc length 2.5π. | F?, E? |
| F04a through via / F01 | At (10,10), drill 0.3, diameter 0.7, top-to-bottom span. Record actual annulus, mask/tenting, plating, and whether automatic sizing overrides 0.7. | F?, E? |
| F04b blind / F09 | Add via (10,10), top to first inner copper, drill 0.3, diameter 0.7. Record physical depth, stack setup and actual permitted span. | F? with suitable entitlement; E excluded |
| F04c buried / F09 | Add via (20,10), inner-to-inner, drill 0.3, diameter 0.7. Separate sibling of F04b. Record actual span/depth. | F? with suitable entitlement; E excluded |
| F05 SMD / F01 | Place our one-pad package at (10,10), angle 0, top; pad center at local (1,0.5), size 2 by 1, roundness 0%. Children change only roundness to 50%, then 100%. Separate children change only rotation to 30 or side to bottom. Record actual corner radius and transformed center. | F?, E? |
| F06 through pad / F01 | Our package origin (10,10), one pad at local (1,0.5), drill 0.8, diameter 1.8, rotation 0. Start round. Separate children change only shape to square, octagon, long, offset, or any additional shape the installed UI offers. Record all resulting bounds, extension ratios, hole offset and rotation; do not assume shape formulas. A child rotates each shape 30 degrees. | F?, E?; unsupported UI shapes recorded as unavailable |
| F07 pour / F03a | Add top polygon corners (3,3), (18,3), (18,8), (3,8), width 0.2, isolation 0.3, same net as track, solid fill. Save before/after recalculation as separate observations. Sibling children change only isolation to 0.5 or fill style to hatch. Record actual filled area, island/thermal settings, stored-fill presence and CAM boundary measurements. | F?, E? |
| F08 vector text / F01 | Add `AB09` at (5,20), height 2, rotation 0, top legend, vector font, ratio 10% if supported. Children change only angle to 90, mirror, side, or content to `gyp`. Record anchor, actual width, stroke width, glyph bounds and exporter font choice; UI text size alone does not establish glyph geometry. | F?, E? |
| F09 stack / F01 | Change only stack definition to four copper layers: 0.035 copper, 0.2 dielectric, 0.0175 copper, 1.095 dielectric, 0.0175 copper, 0.2 dielectric, 0.035 copper = 1.6 total. Record actual accepted layer IDs/order, each material/thickness, mask excluded from this target, setup strings, and total shown by exporter. If UI cannot set these values, record actual numbers before exporting; never silently adopt target values as observations. | F? with four-layer entitlement; E excluded |
| F10 placement / F01 | Our asymmetric library package with pads at local (1,0.5) and (-2,1), sizes 1 by 0.6, and local line (0,0) to (3,2). Place U1 at (20,10), top, 0 degrees. Sequential children change only angle to 90, then side to bottom, then angle to 30. Record library/package identity, reference/value, mirror flag, pad world centers, local origin and package-graphic bounds for every child. | F?, E? |
| F11 model link / F10 base | Attach our own 3 by 2 by 1 box, local offset (0.4,0.7,0.2), rotation (0,0,30), scale 1. Record model origin, model/package identifiers, whether `.brd` retains a link or bytes, and measured world bounds in top/bottom sibling exports. Add the link before separate placement changes. If Fusion exports no link, preserve that negative observation rather than inventing XML. | F?; E? only if installed build can attach/export it |
| F12 mask / F05 base | Change only pad mask expansion to 0.1 if UI permits; sibling disable automatic opening. Add separate manual top opening rectangle (5,5) to (8,7) to F01. Record actual opening bounds and board-level rules. | F?, E? |
| F13 layer roles / F01 | One child per available layer ID 1–52: line (5,5) to (7,6), width 0.2, or the single object type that layer requires. Record selected role/name, side, IDs and whether export retains it. Do not create invalid objects merely to force a numeric ID. Repeat unavailable inner-copper probes from F09. | F?; E? for accessible two-layer roles; E excluded for inner stack |

## README.txt and acceptance

Each future fixture belongs in `crates/eagle-brd/tests/boards/` with a
`<name>.README.txt` beginning exactly:

```text
Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
```

Record original authorship, program/full build, OS, export command/options,
file-format version as saved, date, entitlement route, parent filename, one delta,
all inherited dimensions, counts, nets, layer IDs/names/order, active stack,
angles, mirror state, thickness source, rules affecting computed geometry, and
expected neutral-model values. Include actual observed XML evidence only after
export, with locations and checksums of the comparison pair. Keep package/model
assets our own and CC0 too. Check for private paths, account names and identifiers
before committing; stop if sanitization would require guessing at format fields.

Use authoring UI measurements and our own CAM/3D exports as independent references,
never the new reader's output as the expected answer. Check positions, dimensions,
arc boundaries and stack depths within 0.001 mm; record exact target angles and
counts. A rule-generated pad/pour must record its resulting measured geometry.
Cross-export unchanged designs through both routes only as a separate compatibility
pair, naming both versions. Do not describe a target version as tested until its
export exists. We can start with F01 on the available entitled route while the
other route's access and licensing remain unresolved.
