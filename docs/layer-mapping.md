# Layer mapping

We use `read --layer SOURCE=ROLE` to draw source artwork in a different package
layer for SolidCraft. `convert` takes the same options for the new design file, and
`layers` takes them to show the roles a mapping gives. We first run `dutchman-electronics layers FILE --json`:
`name` is the source spelling, and `drawn_as` describes the default drawing.
Names depend on the board; the tables below group names rather than promise a
fixed list for every file. Counts describe source objects, not output solids.

## Default behavior by format

“Read” means used in the board model; “noted” means unsupported populated
artwork is omitted with a note. Empty layers can be listed without a drop note.
“Skipped” below means no drawing, even when other information is read.
Inner copper is read but its overlay needs `--copper all` (default: outer).
A `left-out` listing alone does not mean all information on that layer is lost.

| Format | Listed source names | Plain read |
|---|---|---|
| KiCad | `F.Cu`, `In1.Cu`, …, `B.Cu` | Read copper in stack order. |
| KiCad | `F.SilkS`, `B.SilkS`; `F.Mask`, `B.Mask`; `Edge.Cuts` | Read silkscreen, mask openings, and outline. |
| KiCad | `F.Paste`, `B.Paste` | Read paste openings; listing says `left-out`. |
| KiCad | `F.CrtYd`, `B.CrtYd`, `F.Fab`, `B.Fab`, `F.Adhes`, `B.Adhes`, `Dwgs.User`, `Cmts.User`, `Eco1.User`, `Eco2.User`, `Margin`, `User.N` | Noted artwork, skipped drawing unless mapped. Whole layer table is listed, including custom user names. [`convert`](../README.md#convert-a-board-to-another-programs-file) reads all of these but the adhesive layers as drawings of the design. Courtyard information can also support component bodies. |
| Altium | `Top Layer`, `Mid-Layer N`, internal plane names, `Bottom Layer`, `Multi-Layer` | Read copper; Multi-Layer spans copper. Names come from the board's stack, and a layer without a name is listed as `layer N`. Layers are matched by number, not by name. |
| Altium | `Top Overlay`, `Bottom Overlay`; `Top Solder`, `Bottom Solder` | Read silkscreen and mask openings. |
| Altium | `Top Paste`, `Bottom Paste` | Drawings are noted and skipped unless mapped, as the listing's `left-out` says; [`convert`](../README.md#convert-a-board-to-another-programs-file) reads them as openings of the paste stencil. The paste of pads is read separately. |
| Altium | `Drill Guide`, `Drill Drawing` | Drawings and texts are noted and skipped unless mapped; [`convert`](../README.md#convert-a-board-to-another-programs-file) reads them as drawings of the design. |
| Altium | `Mechanical N`, typed names such as `Top Courtyard`, `Bottom Courtyard`, `Top 3D Body`; `Keep-Out Layer`, other occupied layers | Mechanical artwork is noted and skipped unless mapped; [`convert`](../README.md#convert-a-board-to-another-programs-file) reads it as drawings of the design. Outline and 3D bodies are read separately. Typed mechanical layers retain purpose and pair information. Enabled or typed mechanical layers, stack layers, Multi-Layer, and other occupied layers are listed. A project lists its selected board. |
| Gerber | Artwork file names, for example `k10-all-features-F_Cu.gtl`, `k10-all-features-B_Cu.gbl`, `k10-all-features-Edge_Cuts.gm1` | Read copper, mask, legend, and profile according to attributes, job file, or file name. |
| Gerber | Paste and component file names | Read paste openings and component placement; listing says `left-out`. |
| Gerber | `k10-all-features-F_Fab.gbr`, `k10-all-features-B_Fab.gbr`, other unclassified artwork | Noted and skipped unless mapped. |
| Gerber | Drill file names with unknown plating | Listed for mapping; read as plated or unplated from the name, otherwise unplated with a warning. Classified drills are read separately and need not appear in the listing. |
| tscircuit | `top`, `bottom`, inner copper names in the selected board's stack; `outline`; `silkscreen-top`, `silkscreen-bottom`; `mask-top`, `mask-bottom` | Read used copper, outline, silkscreen, and mask openings. Only used layers are listed; unsupported element types receive notes. |
| Eagle XML | Names from the XML layer table: conventionally `Top`, `Bottom`, inner copper names, `Dimension`, `tPlace`, `bPlace`, `tNames`, `bNames`, `tValues`, `bValues`, `tStop`, `bStop` | Read stacked copper, outline (20), silkscreen (21, 22, 25–28), and mask (29, 30). Role follows layer number rather than spelling. |
| Eagle XML | Other declared names, including `tCream`, `bCream`, `tDocu`, `bDocu` | Listing says `left-out`; paste openings are read separately, while unsupported drawing receives notes. |
| IPC-2581 | XML layer names, including `F.Cu`, `In1.Cu`, `In2.Cu`, `B.Cu`, silk, mask, and drill layers | Read by declared function and side: copper, silk, mask, outline, and drills. Other functions list as `left-out`; their drawings are noted and skipped unless mapped; [`convert`](../README.md#convert-a-board-to-another-programs-file) reads them as drawings of the design. Paste openings and stack information are read separately. The outline and the layers of drills, sheets, and via marks cannot be mapped. |
| GenCAD | `TOP`, `BOTTOM`, and the inner names that pads and tracks use (`INNER1` or `INNER-1`, for example, from KiCad); `BOARD` for the outline | Read copper and outline. The file has no other layers, and a layer mapping (`--layer`) does not apply to it. |
| ODB++ | Matrix layer names, including signal, drill, solder mask, silkscreen, and `EDGE.CUTS` document layers | Read by matrix type and side; `EDGE.CUTS` supplies outline. Unknown mask side is noted and skipped. |
| ODB++ | Paste and document matrix names, such as `F.PASTE`, `F.FAB`, `F.COURTYARD`, and `USER.1` | Listing says `left-out`. Noted and skipped unless mapped; [`convert`](../README.md#convert-a-board-to-another-programs-file) keeps paste openings and drawings. |
| ODB++ | Component, dielectric, and drill matrix names, and `EDGE.CUTS` | Read as parts, stack, holes, and outline. They keep their roles: a mapping of one is an error. |

We derive these groups from the readers' layer-listing code and the existing
CC0 fixtures: Altium's shared boards README, KiCad's `k10-feature-sweep`,
Gerber's `kicad-all-features-plain`, tscircuit's `feature-sweep`, and the
IPC-2581 and ODB++ test exports. Eagle names are declarations, not a required
vocabulary; its layer-number rules are in `crates/eagle-brd/src/layers.rs`.

## Choosing a destination

We accept `silkscreen-top`, `silkscreen-bottom`, `mask-top`, `mask-bottom`,
`paste-top`, `paste-bottom`, `copper-N`, and `copper-NAME`. Copper numbers start
at 1 at the top. `none`, `left-out`, and `mechanical` omit artwork; Gerber drills
also accept `plated-holes` and `unplated-holes`. Mask artwork becomes openings.
Mapping artwork to copper adds no net, plating, or automatic mask opening.
For IPC-2581, ODB++, and Gerber, `courtyard`, `courtyard-top`, and
`courtyard-bottom` explicitly keep artwork as courtyard drawings. The first
assigns no side; the others assign the requested face. We keep the source
geometry and mark the destination as `LayerKind::Other` with purpose `Courtyard`.
These are drawings for a design file, with no copper, mask, or silkscreen role.
An ordinary read without these entries stays the same. A later `none` entry
still omits the artwork, including a layer whose original purpose was courtyard.

For Gerber we keep the file's original attributes during the read and apply
its courtyard destination afterward. This preserves the set's pad and net
interpretation and allows courtyard drawings beside a legend of the same side.
We do not infer a courtyard from an unknown file function or a file name.
The geometry comes from the same bounded drawing readers already used for
these formats: the CC0 exports cited above, [IPC-2581 drawings](support/ipc2581.md),
[ODB++ documentation layers](odbpp/format-notes.md#documentation-layers), and
[Gerber drawings](support/gerber.md). Assigning a purpose is a user choice,
not an additional format fact. The `courtyard_mapping` tests in each reader
check the unchanged export geometry and the destination side.

A mask mapped to another role takes its openings along: as openings to the other
face, else as filled areas. In an IPC-2581 board and an ODB++ job, we know which vias are
covered from the mask layers, so that follows them too, and is unknown, with a note, where a
mapping changes a mask in another way. Copper mapped to another role becomes artwork without its nets.
[What `convert` keeps](#what-convert-keeps) has its own section.
A pad that the mapping leaves as it was keeps its solder paste setting. A pad that it
changes loses the setting, with a note; an Altium pad that moves to an outer face keeps it.

We can instead pass `--layer-map FILE`, a UTF-8 file containing one
`SOURCE = ROLE` per line. Blank lines and whole-line `#` comments are allowed.
For example, a file containing `Mechanical 1 = silkscreen-top` replaces the
inline option in the second example. Limits are 64 KiB and 1024 entries.
Options and file entries apply in order; the last entry for a source wins.
`layers` and `convert` take both options too, for the formats that `read` takes them for.
Exact names are case-sensitive; KiCad also accepts unique custom layer names.
`purpose:CourtyardTop` selects layers by purpose and side; purpose matching is
case-insensitive. Exact-name mappings override purpose mappings. Unknown names
or copper targets are errors; an unmatched purpose produces a note.
The layer of the outline keeps its role where the reader refuses an entry for it (IPC-2581, ODB++,
and Circuit JSON). Where the reader accepts one, `convert` keeps the board edge and says so in a
note. A Gerber set is the exception: the role says what a file is, so a mapping can take the outline
from the set.
An Altium board may have two layers with one name. An entry with that name maps
both, and `copper-NAME` with it is an error, so we give the copper number instead.

## Gerber files sharing a role

We can give `layers` a Gerber folder, a job file, or an artwork file in that
folder. The listing works before a mapping exists, even when files share a role
that `read` and `convert` require to be unique. For example, if `top.gbr` and
`top-old.gbr` both state `Copper,L1,Top`, both rows list `copper-1`; each also says
`shares top copper`. JSON adds `"shared_role": "top copper"` to each affected
row and a `hint` sentence to the reply. Rows without a conflict have no
`shared_role`; a reply without conflicts has no `hint`. Existing role sources
and object counts stay available.

Choose which file keeps each shared role with `--layer FILE=ROLE` or
`--layer-map FILE`, and give the other file a different role or `none`.
For example:

```sh
dutchman-electronics layers fab --layer top.gbr=copper-1 --layer top-old.gbr=none
dutchman-electronics read fab --out board-parts --layer top.gbr=copper-1 --layer top-old.gbr=none
dutchman-electronics convert fab --to kicad --out board.kicad_pcb --layer top.gbr=copper-1 --layer top-old.gbr=none
```

A layer-map file with `top.gbr = copper-1` and `top-old.gbr = none` does the
same. We can instead assign `top-old.gbr = copper-2` when that artwork belongs
to another copper layer. Gerber copper numbers name the layers directly;
repeated claims do not count as extra copper layers. Merely leaving a file's
name out of a mapping keeps its original role, so that alone does not resolve
a conflict. Without a resolving mapping, `read` and `convert` name both files
and point to `layers`. No file is chosen or dropped by the listing. Drills and
left-out drawings may share a role without a conflict.

A folder with more than one job file needs a job file's path. To select a
particular board when files state different project identifiers, give that
board's artwork or job file's path.

## What `convert` keeps

`convert` reads the whole design first, as without a mapping, and then moves what is on the layers that
the mapping names. The rest of the new file is the same as without `--layer`, in every format: the
drawings and texts on other layers, the zones with their settings, the keepout areas, the locks and
groups, and the stack. `read` shows a finished board and leaves those out, with a mapping or without.

- A mapped layer stays in the new file, empty, and its objects lie on the layer that has the
  role. When no layer of the board has it, we add one.
- A zone goes with its copper layer when that moves to another place in the stack. A zone on
  several layers loses only those that are copper no more. A zone that has none left is omitted. A note
  names the zone and the layers for each loss. The saved copper of a zone that leaves the copper becomes
  artwork, as other copper does.
- Keepout areas follow in the same way, and a note counts them.
- Two copper layers may get one role, as with `In1.Cu=copper-1`: the copper of both is then on one
  layer, and the other layer is empty. When this shorts two nets, a warning says which nets and
  where: `F.Cu and In1.Cu are one copper layer now, and copper of the nets A and B touches there`.
  Two nets that already touch in the source are not named again. Artwork that becomes copper has no
  net, so we do not check it; the design rule check of the board editor does.
- A pad of a KiCad board that names a mapped mask or paste layer has no opening there anymore: we draw
  the opening on the new layer. We do the same for the paste of the pads of an Eagle board and a Gerber
  set. In the other formats the openings that a pad has by a rule stay with the pad.

Two Gerber files may have one role in `convert` when the mapping gives it to one of them. `read`
still refuses that, because one package layer comes from one file. A solder mask file that
moves becomes filled areas where the mask is open, whatever its polarity.

## Three worked examples

We run these from the repository root against existing CC0 boards. Each command
writes `manifest.json` in its output directory. The excerpts show exact changed
manifest fields, not a complete JSON object: the mapping adds the quoted note
and changes top silkscreen `areas` relative to a read without `--layer`.
We retain the other layers and the board's physical outline and drills.
The command regression test checks the excerpts and the geometry change.

### KiCad courtyard

```sh
dutchman-electronics read crates/kicad-pcb/tests/boards/k10-feature-sweep.kicad_pcb --out .lane/layer-mapping-kicad --json --layer F.CrtYd=silkscreen-top
```

```json
"message": "F.CrtYd drawn as top silkscreen (mapping)"
"kind": "silkscreen"
"side": "top"
```

We draw the front courtyard as ink rather than leaving its artwork out.
The fixture's README records the courtyard; the back courtyard keeps its default.

### Altium mechanical artwork

```sh
dutchman-electronics read crates/altium-pcbdoc/tests/boards/mechanical-layers.PcbDoc --out .lane/layer-mapping-altium --json --layer "Mechanical 1=silkscreen-top"
```

```json
"message": "Mechanical 1 drawn as top silkscreen (mapping)"
"kind": "silkscreen"
"side": "top"
```

We draw the line and two arcs on Mechanical 1. Their known dimensions are in
the shared Altium boards README under “Scripted boards: objects on mechanical
layers.” Mechanical 2 and Mechanical 13 keep their default behavior.

### Gerber fabrication artwork

```sh
dutchman-electronics read crates/gerber/tests/boards/kicad-all-features-plain/k10-all-features-F_Cu.gtl --out .lane/layer-mapping-gerber --json --layer k10-all-features-F_Silkscreen.gto=none --layer k10-all-features-F_Fab.gbr=silkscreen-top
```

```json
"message": "k10-all-features-F_Fab.gbr drawn as silkscreen-top (mapping)"
"kind": "silkscreen"
"side": "top"
```

We draw the front fabrication drawing as the top ink. Two Gerber files cannot share
one role in `read`, so we first leave out the legend file that already holds it. This plain export has no
job file or X2 artwork attributes: file names supply the default roles. Its
README points to the original export's known dimensions. We enter the set by
its copper file so the outline and other files remain available.
