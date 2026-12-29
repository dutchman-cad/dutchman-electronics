# Checking our KiCad boards with KiCad

Our round-trip tests read a written KiCad board back with our own reader. Two matching
mistakes, one in the writer and one in the reader, would pass such a test. So we also give the
written boards to KiCad itself and compare what it says with the neutral document.
We run the published KiCad 10.0.9 container as a program; we never read KiCad's source code.

## Run it

The `test` job of `.github/workflows/ci.yml` runs the check, so a pull request that writes a
board KiCad cannot open, or one of our test boards with wrong nets, pads, connections, or shorts,
cannot merge. It runs on `main` and on every pull request that touches
the board format, the adapter, the board model, the Altium reader, or the check. It converts
every Altium test board, shows the table in the job summary, and keeps the table, the JSON, and
the converted boards as the `written-boards` artifact. By hand, with Podman:

```sh
cargo build -p dutchman-electronics --example board_to_targets
mkdir -p output/converted
find crates/altium-pcbdoc/tests/boards -name '*.PcbDoc' \
  -exec target/debug/examples/board_to_targets {} output/converted \;
podman run --rm --network none --user 0 -v "$PWD/scripts:/scripts:ro,z" -v "$PWD/output:/output:Z" \
  docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793 \
  python3 /scripts/kicad_acceptance.py /output/converted /output
```

The example runs the `convert` command itself, with `--notes`, so the files we check are those a
user gets: the board with its framed texts broken into lines and its Altium texts moved, the project
file, the 3D models in `3dmodels/`, and the command's own notes files. A board that a project file
(`.PrjPcb`) in its folder lists is converted with `--project`, so that project's assembly variants
go with it.

For each board the example also writes `NAME.source.json`, the board as our reader read it, with the
lines of each framed text; `NAME.neutral.json`, the neutral document as the KiCad writer got it; and
`NAME.notes.json`. The notes file lists the notes of the document as each writer got it
(`kicad_document` for KiCad, `document` for Circuit JSON) and of each writer (`kicad` and
`circuit_json`).

That the command's printed report has every note of the document and of the writer is tested in
`crates/dutchman-electronics/tests/convert_report.rs` and `src/convert.rs`, not in this table.

A source that is a KiCad board can also give the board itself, as `NAME.original.kicad_pcb` with its
project as `NAME.original.kicad_pro`. A saved fill can be out of date, so where ours changes at a
refill, KiCad fills the source board too. A net's copper or open connections that come out the same
there are `noted`, not `wrong`.

## What each column compares

| Column | What KiCad prints | Compared with the neutral document |
|---|---|---|
| loads | `pcb drc --format json --refill-zones --save-board` | KiCad must read the file, write its report, and save its own copy. Rule violations are counted in the JSON; they are not failures |
| nets | `pcb export ipcd356` | One record per pad and via: position, net, reference, and pin. KiCad may give a via the net of other copper that it touches: that is `noted` only where a [note on a short of the source](../connectivity.md#shorts-that-the-source-has) names both. A net that the source does not state [needs the writer's note](#what-is-accepted-and-why) |
| stackup | The job file of `pcb export gerbers` | Board thickness, number of copper layers, and the order, names, and thicknesses of copper, dielectric, and solder mask. KiCad's job file lists a mask for every mask layer, so masks are left out when the document states no mask sheet. For each dielectric sheet, sublayers included, also the material and the constants that the document states, from the saved copy. A source that states no stack gives a file [without one](#what-is-accepted-and-why) |
| outline | The saved copy | Every edge of the board and its cut-outs on `Edge.Cuts`: each point lies on an edge of the other, and the lengths agree |
| drills | `pcb export drill --format excellon` | Every hole: position, diameter, slot ends, plating, and the first and last copper layer it joins |
| tracks | The saved copy | [Every line and arc of every track](#tracks-and-vias): layer, net, width, ends, and middle. Also the [copper lines of footprints](#what-is-accepted-and-why) that are no drawing of the document |
| vias | The saved copy | [Every via](#tracks-and-vias): position, type, the layers it joins, and the ring on each of them |
| pads | The saved copy | [Every pad](#pads): number, center, copper on each layer, and mask and paste openings |
| mask | `pcb export gerbers` of `F.Mask` and `B.Mask`, and the saved copy | [Every opening](#mask-and-paste) over a pad or via, and the drawings on the mask |
| paste | `pcb export gerbers` of `F.Paste` and `B.Paste`, and the saved copy | [Every opening](#mask-and-paste) over a pad, and the drawings on the paste layers |
| zones | The saved copy | The net of each copper zone on each of its layers (a zone on two layers counts once on each, however the file divides them), [every copper region](#copper-regions) and drawing on copper, the layers, edge, clearance, smallest width, priority, and thermal gap and spoke width of each zone, and each prohibiting keepout as a rule area with its layer, edge, and what it keeps out |
| refill | The saved copy, whose zones KiCad filled again | For each net on each layer, the area of the union of the saved fills within 0.1 percent, and the same number of separate pieces. [Own-net gap additions](#refilling-gaps-beside-own-net-tracks-and-vias) are `noted` only with the exact zone's cause-specific note and a bounded containment proof. A difference is also `noted` when KiCad's [width and arcs explain it](kicad-writer.md#what-a-refill-still-leaves-out), a note names the zones, the net loses no connection, and no wide copper is gone and none is new. An area that no note names is `wrong` |
| texts | The saved copy, and KiCad's Python module for the ink | [Every text of the board](#texts-and-drawings), with or without a part: string, layer, position, turn, height, alignment, and part. Also [against the source board](#texts-against-the-source): the letters, the lines of a frame, and where the letters start |
| drawings | The saved copy | [Every drawing of the board](#texts-and-drawings), and every dimension, on silkscreen, solder mask, fabrication, courtyard, and mechanical layers, with or without a part. A mechanical layer is the `User` layer that the file gives its name. A circle that is [a via's own opening](kicad-writer.md#mask-settings-of-vias) is left to the mask column |
| parts | The saved copy, and the files beside the board | Each part by its designator: place, side, turn, value, footprint name, and whether it is fitted. A component that only holds pads of no part is out of the bill of materials and the position files. For each 3D model of the source part, [a `model` line and its STEP file](#3d-models), or a note that says why not |
| connections | KiCad's Python module, on the written file and on the saved copy | [The connections each net still needs](#connections) |
| shorts | `pcb drc --format json`, on the file as written and after KiCad filled its zones, and the files themselves | [No two nets may touch](#shorts) that do not touch in the source |
| settings | The saved copy, and the project and custom rules files beside our board | [Locks, line styles, how zones join each pad, zone fills, net classes, and design rules](#settings) |
| notes | Nothing | Number of notes from reading and from writing |

The netlist export keeps only the last 58 characters of a longer net name, so the check reads the whole name from the saved board where one net alone ends so.

The saved copy holds what KiCad read, so we open each board once for `loads` and for the seven columns
that use the copy. KiCad fills zones before it checks and saves. It fills the gaps
that Altium left around tracks and vias of a pour's own net
([why](../altium-region-nets.md#what-a-refill-in-kicad-changes)). We accept that difference only
under the bounds below.

### Refilling gaps beside own-net tracks and vias

The Altium reader gives each eligible pour an Info note:

> Where Altium left gaps around tracks and vias of this pour's own net, KiCad fills them when it fills the zone again

We require that exact cause and the exact neutral zone path, `/boards/ID/zones/ID`.
A general note, a note on another zone, or a note on a field of the zone gives no permission.
We match the named zone to the written outline, layer, net, and priority, then match it to
the refilled zone. Missing, extra, or ambiguous zones stay `wrong`.

We compare each zone's saved and refilled copper separately, even where other zones share its
net. For saved fill missing from the refill, we count the written pads and vias of the same
net on the same layer as present copper, without subtracting drills. We use the existing pad
outlines in board coordinates; unsupported pad shapes authorize nothing. This keeps the ends
of thermal spokes that Altium saves under pads, where KiCad stops at the pad edge.

Every added area must lie inside the zone outline, including its holes. Additions must also
lie within the union of these reaches on the same copper layer, or the edge allowance below:

- A track of the zone's net: its centerline, grown by half its width plus the zone clearance.
- A via of the zone's net whose span includes the layer: its center, grown by half its diameter
  on that layer plus the zone thermal gap.

Pads, other nets, and items on other layers authorize no addition. The converted board does not
carry separate Altium via connection settings; we use the zone's stated thermal gap. If the
gap is unknown, we use only the via's disc. Unknown clearance authorizes no addition. We use
inscribed polygons for round reaches and shrink a track arc's reach by the chord error.

Two edge allowances follow from the zone's own settings:

- **Lost copper:** `0.005 + (sqrt(2) - 1) * min_width / 2` mm. KiCad rounds the corners of a fill
  with half the minimum width as the radius, so a square corner loses this much at its tip.
- **Added copper:** `0.005 + (1 - sqrt(1/2)) * clearance` mm. KiCad rounds a gap around a square
  corner of another net with the clearance as the radius, where Altium keeps the gap square.

The 0.005 mm are for different chords of one arc, and an unknown setting allows nothing more.
Lost fill must be wholly within its allowance of refill or own-net pad/via edges, unless covered
by their copper. Added fill beyond reach must be wholly within its allowance of reach or
saved-fill edges. We don't tell a corner from a straight edge, so a gap that is narrower by less
than the allowance along a whole edge passes here; KiCad's design rule check tests the clearance.
Copper outside the zone outline may come only from KiCad's whole nanometers.

The proof uses five unions: saved fill, refill, zone outline, track/via reaches, and own-net
pad/via copper. It splits strips at every polygon endpoint and intersection. For an edge
allowance, all four corners of a strip piece must lie within it of one same segment.
A segment's distance neighborhood is convex, so this proves the whole piece. Pieces that need
different segments are subdivided along their width or height down to 0.002 mm. An unproven
piece stays `wrong`; checking corners or centers near different edges cannot authorize it.
A spatial index finds candidates but grants no permission. Edge pairs, grid entries, strip
crossings, and subdivision work are bounded; an exhausted proof stays `wrong`.

We compare zone coordinates and priority on KiCad's nanometer grid, and allow outline matches
across a rounding boundary only when every corresponding corner agrees within 0.000002 mm. We use
the matched refill outline to avoid subnanometer strips outside the original decimal outline;
this grants no edge allowance outside it.
Contour order, starting corner, and direction do not matter. Each old zone needs exactly one
new match, and each new zone can be used only once. Saved fills use the same rounding care.
Identical unchanged fills keep their earlier result; ambiguous changed zones stay `wrong`.

For example, 2.4 percent more copper entirely beside the zone's own track is `noted`.
An additional 0.5 mm² far from its own-net items is `wrong`. A vanished neck narrower than
twice the allowance stays `wrong` when no refill or own-net pad/via edge is near it. Turned thermal
spokes stay `wrong`, and a larger total area cannot hide a loss elsewhere. The existing area
tolerance still applies to boards without this cause-specific note. This note explains no
other difference in the zones or settings columns.

Where the writer gave nets new names, its note lists them, and we compare under those names.
Nothing else is renamed. The `nets` cell is `wrong` when the note states an old name the net does
not have, a new name that is not its own, or renames a net whose name no other net has.

Lengths must agree within 0.001 mm. The netlist counts in steps of 0.0001 inch, so its positions
must agree within one step, 0.00254 mm.

## What a cell says

- `right`: everything we compared agrees. The table on top also counts the cells that are right
  only because the board has nothing to compare.
- `wrong: ...`: a difference no loss note explains, with numbers. The table shows the first three;
  the JSON has all of them. When KiCad cannot load a board, its other cells are `wrong` because
  nothing could be measured.
- `noted: ...`: every difference has a KiCad writer note at the path of that object, or of a field
  in question. It is a declared loss, so it is never `right`.

A note on a whole part or object explains that it is missing. It does not explain another net,
number, position, layer, turn, size, or value of it: that takes a note at that field.

Copper that is not in the file at all is `noted` only where a note says that it is left out
(`target.feature_dropped` or `source.unsupported_dropped`). A note that says how a zone or area is
written, such as "becomes fixed copper shapes", excuses neither a missing piece nor another shape
of one; a note at the piece itself may excuse its shape. A zone may be several zones in the file
only as far as the notes on its boundary and layers allow.

Where a note says that cut-outs are joined, the outline is still compared: every edge in the file
is an edge of the document, and every edge of the document that no other cut-out covers is in the
file. Each zone written as a zone joins pads as the document says (solid, by spokes, or not at
all).

A note on a whole collection of a board, such as `/boards/board/netclasses`, names no object, so
it explains no single difference. The same holds for a note on the whole `padstack` or `drills` of
a via.
A pad on no net is written without a net, and the cell is `right` when
KiCad agrees. A pad whose net is unknown in the source is written the same way. That is not the
same statement, so the cell is `noted`, not `right`, and only for a pad that [the note](#what-is-accepted-and-why) names.

For our test boards the check fails (exit code 1) when KiCad cannot load a board or cannot export
what a column needs, and when a `nets`, `pads`, `connections`, or `shorts` cell is `wrong`. A
`wrong` cell of another column is a result: the table shows it. An expected difference of those
four columns stands in `scripts/kicad-known.json`: a list of objects with `board`, `column`,
`difference` as the JSON has it, and `reason`. One that no longer happens fails the check too, so
the list stays true. Exit code 2 means that the check itself broke, for example on a line it does
not know.

The boards of the KiCad and Fusion readers are only opened: CI converts each to a KiCad board,
and with `--opens FOLDER` the check fails when KiCad cannot load one of them.

For real boards, which are only measured, add `--measure`: the check then fails only when KiCad
cannot load a board or when the check breaks.

### What is accepted, and why

A `wrong` cell must mean that something is lost or changed. These four differences between the
document and the file are none, and each is accepted only as far as stated here:

| Column | Accepted | Why | Still `wrong` |
|---|---|---|---|
| nets, tracks, zones | A net that the document does not know and that is no net in the file, `noted`, for exactly the pads, vias, tracks, and copper areas that the note on such nets names. A via may also have the net of copper that it touches | An older KiCad file does not say whether copper without a net is on none, and KiCad has no word for "unknown" | An object that the note does not name, a pad that got a net, and every net that the document states |
| stackup | No stack in the file, `right`, when the document lists only its copper layers, says nothing of them, and has one sheet that stands for all the rest | The source states no stack, and the writer makes none up | Another board thickness, or another number, order, or name of the copper layers. Also a document that states anything of its stack, such as one thickness or one material. When the source's own board lies beside ours as `NAME.original.kicad_pcb` and has a stack, the file must have one too |
| tracks, zones | A line or arc on copper inside a footprint, compared once: with the drawings on copper in the zones column when it is most like one of those, else in the tracks column, there also with its part | KiCad has one form for both, and the document holds the source's as tracks that a part owns. A filled polygon is a copper area and counts in the zones column | A missing line, one too many, and another width, place, layer, or part |
| drawings | A dimension whose number has a decimal point where the document has a decimal comma, `right` | KiCad 10 writes the number again when it opens the board | Another digit, precision, unit, prefix, or suffix, and any change of a text that replaces the number |

The writer's note starts with "The original does not say which net this copper is on". For a KiCad
board the `convert` command names the pads in a note of their own, of severity `Info`: the new file
says of them what the source said, so nothing is lost.

## Connections

A board can hold all its copper and still not be joined in KiCad. So we count, for each net, the
connections that are still open: the groups of copper that touch, less one.

For the source we work this out from the neutral document alone. The copper is its tracks, pads,
vias, copper regions, and current zone fills. Two pieces on one layer touch when they are at most
0.001 mm apart or one lies inside the other. A plated hole joins the copper of its pad or via on all
layers of its span, and copper that reaches the hole there. An unplated hole joins nothing. A square
hole counts as the circle inside it. An arc becomes chords at most 0.0002 mm from it.

Two rules follow what KiCad 10.0.9 does with a board written by hand:

- A track, a via, or a filled shape without a net joins the copper it touches, because KiCad gives
  it that copper's net. A pad or a zone without a net joins nothing.
- A pad on an unplated hole is one item to KiCad. It joins copper on the front-most copper layer the
  pad has and asks for no connection to the pad's copper on other layers. We count that layer only,
  unless the file holds the back ring as a [pad of its own](#pads): then the two faces are counted
  apart, as the document has them, for the hole does not join them.

For KiCad we load the file with its Python module and collect the items that it says are connected.
We do not read this from the report of `pcb drc`, which stops at 499 open connections. The total
must be the count that KiCad's connectivity gives itself. We count the file as written, and the copy
that KiCad saved after it filled its zones again.

KiCad asks for no connection to copper of zones alone, and asks for one to a filled shape that
touches nothing. We measured both with KiCad 10.0.9 on boards written by hand. So a group of zone
fill alone, with no pad, via, track, or copper region, needs no connection when the written file
holds that zone as a zone. When the saved copper of a zone is written as
[filled shapes](kicad-writer.md#saved-fills-and-a-refill), such a group needs one, in the source
count too. KiCad's design check then lists that dead copper as unconnected, and the writer must say
so: the number of such pieces on each net, which we count from the neutral document, must be the
number in its [note](kicad-writer.md#copper-that-touches-no-pad-via-or-track), or the net is
`wrong`. The note excuses no open connection between pads, vias, and tracks. Where the writer says
that it cannot tell, the cell is `noted`.

A net with more or fewer open connections than in the source is `wrong`, and no loss note explains
that. A net that is open in the source stays open. KiCad is stricter than 0.001 mm: it joins copper
only where the pieces [meet or overlap](kicad-writer.md#copper-that-kicad-joins).

## Shorts

Our output must never have a short that the source board does not have. A short is copper of two
nets that touches, or two nets that copper without a net joins. Copper without a net on the copper
of one net is listed too, because KiCad reports it as `shorting_items`. Each entry names both
sides, the layer, and a place. It says `only as saved` or `only after a refill` when the other state
does not have it.

### What KiCad 10.0.9 reports

We measured this on small boards written by hand:

| What touches | What `pcb drc` says |
|---|---|
| A track, via, pad, or filled shape on another net's track, via, pad, or filled shape | `shorting_items`, or `tracks_crossing` for two tracks. Some cases are only `clearance` or `hole_clearance` with `actual 0.0000 mm` |
| A zone fill on a track, via, pad, or filled shape | `clearance` with `actual 0.0000 mm` |
| Two zone fills that overlap | Nothing that says so: a `clearance` with an actual distance that is not zero, or no violation at all |
| Two filled shapes without a net on each other | Nothing |
| A track or via on a pad or track of another net, with no other copper of its own net | Nothing. KiCad gives the track or via the other net when it loads the board |
| A via centered in a pad of another net | `clearance` with an actual distance that equals no real gap |
| Two pads of one footprint with one number, on different nets or one on none, close to each other | `shorting_items`, even where their copper is apart |

Its report is also not the same on each run. Runs on one unchanged board listed quite different
numbers of `shorting_items`, with and without `--all-track-errors`, and few pairs of items were in
every run: KiCad names one item against changing partners. Runs held to one processor core
differed as well. The pairs of nets differed too, though much less. KiCad also stops its list at a
few hundred violations of one kind.

### How we judge

So the verdict comes from the file we wrote, not from KiCad's list. We take every track, via, pad,
plated hole wall, filled shape, line, and zone fill of the file, with the net the file gives it, and
find all pairs that are at most 0.001 mm apart on a layer. We do this with the zone fills as saved
and with those that KiCad filled again. KiCad's two reports are a second witness: a pair it reports
(`shorting_items`, `tracks_crossing`, or a `clearance` or `hole_clearance` of nothing) that we did
not find is added, says `only KiCad reports it`, and is `wrong`.

The cell is `noted` for an entry only where the source board itself has copper of both sides at
every place where the two touch. We prove that by geometry from `NAME.source.json`: its tracks,
vias, pads, plated holes, and copper drawings, and the drawn copper regions of the document that
have no net and no hole. The fill of a zone that came from a KiCad file counts too: the document
marks such a zone with `kicad.zone`, and our KiCad reader fills no zone, so the fill is the one the
file saved. No other fill counts: neither file says which fills the source saved and which we worked
out. A document written by hand has no `NAME.source.json`, and is its own source.
No note of the writer explains a short.

One entry that only KiCad reports is `noted` too: two pads of one part with one number, on
different nets or one on none. `NAME.source.json` must hold both, with that part, number, and net,
each with its center on the copper of our pad, and their copper apart. The names alone do not
count.

Everything else is `wrong`.

This check does not look at copper texts itself; only KiCad's report covers them. A short that our
reader puts into `NAME.source.json` reads as the source's own.

## Tracks and vias

A route of the document is one object for each of its lines and arcs in KiCad, and an arc of more than
180 degrees is two. We pair each one with the KiCad object that has the same middle, and compare
the rest. The two ends may be in either order. The middle also tells an arc from a line: KiCad
saves an arc that leaves its chord by less than a step of its grid as a line.

A via has a ring on each layer where KiCad's copy gives it one. The size of a ring is compared as
an outline, like the copper of a pad. In a `padstack`, copper no larger than the hole is no ring.
KiCad saves a filled board without the names of the rings it kept, so for a removed ring we apply
its rule, which we [measured](kicad-writer.md#rings-on-some-layers-only): the ring is there where a
track or zone of the net reaches the hole, and its copper is there where a filled shape covers the
whole ring.

Where the document has no ring on a layer, a ring in the file is no difference when it lies wholly
inside filled copper of its net on that layer, such as an internal plane: it adds no copper there.
What the drill removes does not count, and neither do the two sides of a bridge to a hole. The ring
is `wrong` where the copper is cleared around the hole, ends under the ring, or is of another net.

Where the document has a ring, KiCad's copy has none, and copper of the net touches only that ring,
the via or plated pad is `wrong` with `not joined to copper on` and the layer. No loss note
explains that.

The layers a hole joins come from the header of each drill file, not from the via.

## Pads

For each copper layer we work out the outline of the pad twice: from the shape, offset, and turn in
the document, and from the tokens in KiCad's copy. The two must agree in area, in place and size,
and in every corner, as copper regions do. That covers the shape, the turn, and the offset from the
hole. We do not compare the angle itself, so a square turned by 90 degrees is the same square.

- **Layers.** A part on the bottom is described as if it were on top, so its layers change places.
- **Center.** The position of the KiCad pad must be the pad center of the document. Where it is not,
  the copper can still be right; the writer says so at `position`.
- **Two pads for one.** A pad with copper on both faces and no hole may become two KiCad pads. That
  is `noted`, and each of the two is compared. One KiCad surface pad on all copper layers is one
  pad; its copper and openings are compared face by face.
- **An unplated pad written as two.** An unplated pad with copper on both faces may be the hole with
  the front copper and a surface pad on the back. The two count as the one pad only when the hole
  has front copper alone, and the surface pad has the same part, number, and net, and on `B.Cu`
  alone exactly the back copper of the document. The netlist then lists the pad twice. The mask
  and paste of each face are compared with the pad of that face, and every other surface pad at the
  place is extra.
- **Holes without copper.** An unplated pad as large as its hole is a hole alone, also when it
  belongs to no part. A round pad no wider than its unplated hole may stand on a layer where the
  document has none, as KiCad saves `F&B.Cu`: the drill leaves nothing of it.
- **Mask and paste.** We compare an opening only when the document says something about it, and only on
  a side where the pad has copper, a hole, or an opening of its own shape. The layer must be open or
  closed as stated, and the margin must agree. An opening of its own shape must be drawn in the same
  part.

The numbers of a KiCad pad have this meaning. Each was measured on a CC0 board of ours, and a test
compares it with the numbers written down for that board or with KiCad's own plot of it:

| Tokens | Meaning | Measured on |
|---|---|---|
| `at` of a pad | Place in the frame of the part; the angle includes that of the part | `pad-shapes-turned` and its Gerber export |
| `rect_delta X Y` | The left side is longer than the right one by twice X, and the bottom one longer than the top one by twice Y, on an unturned pad | Pads 2 to 4 of `pad-shapes` and its Gerber export |
| `chamfer_ratio`, `chamfer`, and `roundrect_rratio` | Parts of the shorter side; corners that are not cut stay round | Pad 5 of `pad-shapes` and its Gerber export |
| `primitives`, `options`, and `anchor` | Filled polygons in the frame of the pad, and the anchor as more copper | Pads 6 and 8 of `pad-shapes` and its Gerber export |
| `drill` with `offset` | The hole stays at the place of the pad, and the copper moves in the frame of the pad | `k10-oval-drills` |
| `padstack` in the mode `front_inner_back` | The pad's own shape is that of `F.Cu` | `k10-padstack` |
| `remove_unused_layers`, `keep_end_layers`, and `zone_layer_connections` | Which layers have a ring | `k10-unused-layers` |
| `blind`, `buried`, `micro`, and `layers` of a via | Its type, and its first and last layer | `k10-buried-via` |
| The two numbers after the plating in `TF.FileFunction` of a drill file | The first and last copper layer, counted from 1 at the top | KiCad 10.0.9's drill export of `k10-buried-via` |

A token or shape outside this table stops the check instead of being guessed.

## Texts against the source

The neutral document is what the command changed last, so a mistake in that change is in both the
document and the board. We therefore also compare each text of the board with the text of the source
board that it came from:

- **Letters.** The string is the source's. A framed text holds the lines that its frame breaks it
  into, and those lines hold every letter of the source. The lines are those that our package draws
  for the frame, which we [compare with Altium's Gerber files](../altium-text-frames.md); we do not
  work out the breaks a second time.
- **Where the letters start.** KiCad's Python module gives the box of the ink that KiCad draws for
  each text, turned and mirrored back into the text's own frame. A stroke font's pen line is that box
  less half the pen.

| Source text | Across | Up |
|---|---|---|
| Stroke font, on its baseline, its left end at the position | The pen starts at the position | The first baseline is at the position |
| Stroke font in a frame | The left or right end of the pen lines is one pen width inside the frame's edge, or their middle is the frame's middle, with what a long word adds to the frame's width | The last baseline is one pen width above the bottom, the capitals' top one pen width below the top, or the two are centered |
| TrueType font in a frame | The left end, right end, or middle of the ink is that of the frame | The bottom, top, or middle of the ink is that of the frame |

The rules are those of [Altium's frames](../altium-text-frames.md) and
[KiCad's text metrics](../kicad-text-metrics.md). The height of a stroke text is compared only when
its lines hold nothing but capitals (without J and Q), digits, and spaces, whose ink stands on the
baseline and reaches the capital height. A stroke text must agree within 0.002 mm, the residual of
the measured rules, and a TrueType text within 0.003 mm. KiCad draws another font in place of one
it lacks, whose letters start and end elsewhere, so such a text's place is not measured: the cell
counts it as `not measured` and names the font (`fc-match` tells which fonts KiCad has). To measure
it, put the font files the board embeds into a font folder KiCad reads, for a container for example
a folder mounted under `/usr/share/fonts`. Spaces at the end of a line and empty lines at the end
show nothing, so we do not compare them. The command centers each line of an
outline font on its ink as nearly as one position for the whole text allows, so the ink of a
centered block can lie a little off the middle (0.0012 mm on our boards).

We compare no place, only the letters, for a knockout text, a stroke text without a frame that is not
on its baseline and left-justified, a TrueType text without a frame, a text in a KiCad font, and a
frame whose letter widths we do not have. A text that the document holds as an expression is compared
with the document alone. A difference is `noted` when a note stands at the text's string or position.

## Settings

This column holds what shows on no plot. Each entry is right, `noted`, or `wrong`, as in every other
column, and the number counts only what is set.

- **Locks** of tracks, vias, pads, parts, texts, drawings, copper shapes, zones, rule areas, and
  dimensions. What the document does not lock must not be locked. KiCad drops the lock of a pad when
  it saves, and the writer notes that.
- **Line styles** of drawings. KiCad's word `default` counts as solid.
- **Pads and zones.** How zones join the pad, the spoke width and angle, the gap, and the pad's own
  clearance. KiCad's saved copy leaves out a spoke angle that is the usual one, 45 degrees for a
  round pad and 90 degrees for the others; we saw that on a board of our own.
- **Zone fills.** Solid or hatched, the hatch's line, gap, and angle, what a refill does with
  islands, and for a zone of a KiCad board also its corner smoothing and the settings of the hatch's
  border.
- **Net classes and rules.** Each class with its values, priority, and nets; each rule for the whole
  board against KiCad's minimum; each rule for one net or one class against the custom rules; and the
  minimums and severities of a KiCad project. KiCad does not write these files back, so we read the
  ones we wrote. A note that a rule goes into the custom rules file does not explain that it is not
  there.

- **Title block and variants.** The date, revision, company, and comments; each variant's
  description, and the marks and fields that it sets for a part.
- **Pictures and barcodes.** Each one's place, layer, and lock; a picture's scale and data, letter by
  letter; and a barcode's text, kind, size, and other settings.

The check fails on none of these entries: a `wrong` one shows in the table.

## 3D models

For each 3D model of a source part, the part in KiCad's copy has a `model` line, its path starts with
`${KIPRJMOD}/`, and the file it names lies beside the board and starts as a STEP file does. A link
of a KiCad source may also stay: the line is the link as the source has it, or its file name after
`${KIPRJMOD}/`, and hidden models have their lines too. A model
without a line is `noted` when a note says why: at the model, or at the part for a body that has no
file or is hidden. Otherwise the cell is `wrong`. Each line's `offset`, `scale`, and `rotate` must
give the model's transform in the document, and its file must hold the document's bytes.

## Mask and paste

These two columns take the openings from KiCad's own plots, not from the tokens in the file. We
plot without aperture macros, so a plot holds flashes of circles, rectangles, and ovals, regions
of lines and arcs, and rings for filled circles.

| The document says | KiCad must plot |
|---|---|
| A margin around the copper of a pad or via | Every point within that margin of the copper, or of the hole when the pad has no copper |
| An opening of its own shape | That shape |
| A covered side, or a margin that leaves nothing | Nothing |
| Nothing | Nothing. An unplated hole may open at most as large as the hole |

KiCad plots an opening that a negative margin leaves nothing of as a flash or region 0.000001 mm
wide, which we
count as nothing. An opening must have the stated place and size within 0.001 mm, and the area of its shape. For a
margin around a polygon, a trapezoid, a chamfered rectangle, or a custom shape we compare the
bounds and the range of area that the margin allows. KiCad plots such an opening as a polygon,
whose edges may leave an arc by 0.005 mm.

A margin that the document does not know is never `right`. A flash that no pad or via asks for is
`wrong`. So is a region, unless the saved board has a filled drawing there, or the layer has texts
or footprint drawings, which KiCad plots as regions too. Where only texts explain it, it is at
most as large as a letter, twice the text's height, or for a knockout text as the text itself. A filled drawing of a footprint that is a
drawing of the document, such as a source's paste artwork, also explains its plot. A difference is `noted` when a note
stands at the margin, the tenting, or the opening's own layer, or at a copper shape that is
already written in part.

## Texts and drawings

These are the texts and drawings that the document has on the board. One that belongs to a part is in
the footprint of that part in KiCad, and we compare it where it is on the board. It must be in the
right part. The designator and the value of a part count as texts when KiCad shows them. Texts and
drawings that the document has in a footprint are not compared. When a board has some, we report no
extra ones in its parts, and we never report an extra shape of a part on the solder mask, because it
can be the opening of a pad. A drawing is compared line by
line as a track is, and a filled one by its outline as a copper region is. KiCad saves two equal
drawings, or two equal filled shapes on copper, as one, and we count that as right. It keeps both
of two equal tracks.

A filled drawing with holes can be several shapes in KiCad's file. It is right when the shapes
together cover all that its outline covers and no hole does, and nothing of a hole or outside the
outline, within the length of its edges times 0.001 mm in square millimeters. Every corner of such a
shape must be on an edge of the drawing. A hole may reach past the outline; what it takes away
there was never covered.

The document's size of a TrueType text is the font's em, and KiCad's size is another measure of it.
We work out the size KiCad should state from [the writer's rule](kicad-writer.md#text-and-graphics).

## Copper regions

An Altium pour, plane, fill, or region is final copper. We write it as a filled shape and not as
a [zone](kicad-writer.md#copper-regions-zones-and-keepouts), so KiCad never fills it again. The
file then has no zone, and that is not a loss.

We compare every piece of every region with the filled polygons and circles on copper that KiCad
saved: layer, net, area, place, and size. Every corner of the document must also be a corner in KiCad's
copy. KiCad's outline may have more corners, where a bridge to a hole starts. Lengths must agree
within 0.001 mm and areas within 0.001 mm², plus the length of the outline times one step of
KiCad's grid, 0.000001 mm. On our test boards no area differs by more than 0.0001 mm².

Thirteen of our Altium boards have copper regions, 62 in all with 741 holes. KiCad 10.0.9 saved
each of them with the right layer, net, and outline. Filled drawings on copper are written in the same
form. A drawing of the document on copper must be there as the same line or filled shape, and a filled
shape on copper that is neither such a drawing nor copper of a region or zone is extra. A filled
shape of a footprint can be such a drawing, and is never counted as extra.

A large area that the writer [wrote in pieces](kicad-writer.md#saved-fills-and-a-refill) is compared
as the union of its pieces. A filled shape of its layer and net is its piece when it lies in the
area's box and a point inside the shape lies in the area. The box alone would give the area the
copper of another area of the same net that lies in one of its holes or notches.

A circle that KiCad saved as `gr_circle` or `fp_circle` has no corners. A document that draws the
same circle as arcs matches it when its area and bounds agree and every point where its arcs meet
lies on the circle.

## What the first run found

| Column | Our 112 Altium boards |
|---|---|
| tracks | Right on all: 410 lines and arcs |
| vias | Right on all: 117 vias, 4 of them blind or buried |
| pads | Right on 108 boards and `noted` on 4, with 393 pads |
| texts | The saved copy, and KiCad's Python module for the ink | [Every text of the board](#texts-and-drawings), with or without a part: string, layer, position, turn, height, alignment, and part. Also [against the source board](#texts-against-the-source): the letters, the lines of a frame, and where the letters start |
| drawings | Right on all: 152 lines, arcs, and filled shapes |

One difference had no note, and the writer was at fault: KiCad saves an unplated pad without its
number. The writer now says so at the pad's `number`. The other pads are `noted` for a square
hole and for mask margins that differ between the two sides of one pad.

We ran the same comparison on openly licensed boards, with the same result: the number of unplated
pads was the only difference without a note.

## The netlist fields we read

We have no public description of IPC-D-356 that we may use, so we read only the fields below.
We found each by exporting our own boards with KiCad 10.0.9 and comparing the lines with
the numbers we had written down. Columns count from 1.

| Field | Columns | Evidence |
|---|---|---|
| Record code | 1 to 3 | `317` for a via or a plated pad, `327` for a surface pad, `367` for an unplated hole, and `307` followed by `027` for a blind or buried via (`k10-all-features`) |
| Net name | 4 to 17 | `GND` on the via of `k10-one-track-arc-via`; `N/C` on pads without a net (`k10-all-features`) |
| Reference | 21 to 26 | `J1`, `U1`, and `R1` of `k10-all-features`; `VIA` for a via. A longer reference is cut |
| Pin | 28 to 31 | Pads 1 to 9 of U1 on `k10-all-features`. A longer pin is cut, and an unplated hole has none |
| X and Y | 43 to 49 and 51 to 57 | `X+055118Y-047244` for the via at page position (140, 120) mm: steps of 0.0001 inch, Y up. We accept only files that say `UNITS CUST 0`, as these do |

A small board with one via per name showed how net names are printed. They are in upper case, and
a space or a letter outside ASCII becomes `?`. A name of more than 14 characters
is replaced by `M0000`, `M0001`, and so on, and a line `P  NNAMEM0000 NAME` gives it in full.
We change the neutral name the same way before we compare, so two nets that differ only in
upper and lower case look the same here. So for each pad and via we also compare the net name in the
saved copy, exactly. We read no other column.

For drill files and the job file we follow [the Gerber sources page](../gerber-sources.md).

## What this does not check

A pad's paste margin is its own, else its footprint's, else the board's. A 3D body that the source
only draws has a STEP file that we make, and it is compared like any other model.

Arcs that go once around are one circle. A line of a part on copper is [compared once](#what-is-accepted-and-why), as a drawing or
as a track. A dimension that the file holds as a KiCad dimension is compared by its kind, layer, two
points, height, and text (but for [the decimal sign](#what-is-accepted-and-why)), and stands for the lines and text that draw it in the document. A table is
compared by its place, layer, sizes, lines, and cells, and stands for what draws it in the same way.

- [Shorts](#shorts) of copper texts beyond what KiCad reports.
- The texts and drawings that the document has in a footprint, and paste drawings on other layers
  than paste.
- Project settings beyond the net classes, minimums, severities, and custom rules listed above.
- A cut-out that the writer merged with another one or with the outline: its note makes every
  difference of the outline `noted`.
- KiCad's own edit and save of our boards. The Circuit JSON output has
  [its own comparison](circuit-json-acceptance.md).

## The same for Circuit JSON

[Comparing our Circuit JSON with its source](circuit-json-acceptance.md) says whether the written
files are the right boards.

The job also reads every written Circuit JSON file with `circuit-json`, the parser tscircuit
publishes (ISC license), pinned in `scripts/circuit-json-check`. It brings `format-si-unit` (MIT, by
the `LICENSE` file in its package; its package metadata names none). CI alone uses it; nothing we
ship does. The job fails when the parser refuses an element. The parser drops a key it does not know
without a word, so the table names such keys; tscircuit's own exports have some, so they are no
failure. By hand, after the commands above:

```sh
npm ci --ignore-scripts --prefix scripts/circuit-json-check
node scripts/circuit-json-check/check.mjs output/converted
```
