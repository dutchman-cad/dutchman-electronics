# Gerber reader: the specifications it follows

The `gerber` crate (issue #198) reads Gerber X2 layer files, XNC (Excellon) drill files and the
Gerber job file. Everything it knows about these formats comes from the three public
specifications below, published by Ucamco on ucamco.com, and from Gerber and drill files we
exported ourselves from our own CC0 test boards (Altium Designer 26.12.2 and KiCad 10.0.8).
No other reader's code was used.

The PDFs are not in this repository: their terms forbid passing them on (see below). Download
them from Ucamco's site; the SHA-256 lets you check you have the same file.

| Specification | Revision | Pages | SHA-256 of the PDF |
|---|---|---|---|
| The Gerber Layer Format Specification | 2026.05 | 219 | `ac9e9899f573d69e472b2112f1ae879c70f6cd13e17db41a1c885caf69961662` |
| The Gerber Job Format Specification | 2020.08 | 30 | `9e15ca9986c6de8e2a96a5236afc3aa0dfa092381f68652011738a5438c8aeaa` |
| XNC, the PCB CAD to CAM Exchange NC format (a subset of IPC-NC-349, aka Excellon) | 2021.11 | 21 | `e583ad3bece77b8f5b00dca90027b2b13bd16991bbfd4e899ac4e8ba2a61e4be` |

File names as downloaded: `gerber-layer-format-specification-revision-2026-05_en.pdf`,
`gerber-job-format-specification-revision-2020-08_en.pdf`,
`xnc-format-specification-revision-2021-11_en.pdf`.

## What their terms say, in short

Each document is © Ucamco NV, Gent, Belgium, with all rights reserved. In our own words:

- **The documents themselves** may not be redistributed, reproduced, published, or translated
  without Ucamco's written permission (Layer Format section 1.4, Job Format section 5, XNC's
  closing "Copyright" page). XNC adds one exception: the software organizations named on its
  front page may publish it unchanged.
- **No license is granted** to the intellectual property in the Layer and Job Format
  specifications by publishing them.
- **Developers of software interfaces** that use the name Gerber Format or the specifications
  agree, per the Layer and Job Format texts, to make a reasonable effort to follow the latest
  revision (including the Layer Format's conformance section 2.12), and not to rename the
  format, associate it with data that does not conform, make derivative versions or extensions
  without Ucamco's approval, interpret the data differently, or suggest Ucamco does not own it.
- **Gerber Format** is a registered trademark of Ucamco.
- All three are provided as is, without warranty.

## What we do because of that

- We never commit the PDFs, and we do not copy their text into code, comments, or docs. Code
  names commands and attributes by their identifiers (`%FS`, `G36`, `.FileFunction`) and cites
  the section, for example "Layer Format 4.10".
- The reader follows the latest revision we have (table above). When Ucamco publishes a new
  one, we update this table and the reader.
- We read only what the specifications define. Anything else a file contains is a `Note`, and
  we add no extensions of our own to the format.
- We call the format by its own name and use "Gerber Format" only to say which files the reader
  works with (see LEGAL.md, Trademarks).

LEGAL.md names these three documents as allowed sources (section "Gerber and XNC"), as agreed
on issue #198.

## What we learned from our own exports

The reader accepts these things the three documents do not define, because the writers
put them into the exports of our own test boards (`crates/gerber/tests/boards/`, each folder's
README.txt says how it was made). Each was checked against the board the file came from.

| What | Where we saw it | What the reader takes it to mean |
|---|---|---|
| `SolderMask` and `SolderPaste` as `.FileFunction` values in the job file | KiCad 10.0.8, `kicad-all-features/*.gbrjob` | The same as the Layer Format's `Soldermask` and `Paste`. All role names are compared without regard to case. |
| `;TYPE=PLATED` and `;TYPE=NON_PLATED` comments in a drill file's header | Altium 26.12.2, `altium-all-features/all-features-*-Plated.TXT` | Whether the file's holes are plated, for a file without a `TF.FileFunction` attribute. A note says which files' plating came from it. |
| `;FILE_FORMAT=a:b` comment and `METRIC,LZ` | Altium 26.12.2, the same file | Coordinates without a decimal point have `a` integer and `b` decimal digits, leading zeros kept and trailing zeros left out (checked against the board's hole positions). |
| `F` and `S` values in a tool declaration (`T01F00S00C0.3000`) | Altium 26.12.2, the same file | Ignored: they do not change the hole. |
| `FMAT,2` and `G90` in a drill file | KiCad 10.0.8, every `.drl` | Ignored: absolute coordinates, as the XNC body is anyway. |
| `X..Y..G85X..Y..` in a drill file | KiCad 10.0.8, `kicad-oval-drills/*.drl` | A slot of the tool's width from the first point to the second, the same slot as KiCad's routed export of the same board (`kicad-oval-drills/route/`). |
| A drill hit giving only `X` or only `Y` (`X0022`, `Y0005`) | Altium 26.12.2, `altium-all-features/all-features-RoundHoles-Plated.TXT` | The coordinate left out keeps its last value, so the hit lies on the same row or column as the one before (checked against the board's hole positions). |
| Round, slot, and square holes in three files (`-RoundHoles-`, `-SlotHoles-`, `-SquareHoles-Plated.TXT`), the square hole as a round tool of its side | Altium 26.12.2, `altium-all-features/` | Every file is read alike. The square hole is square because the X2 drill file of the same plating (`all-features_PTH_Drill.gbr`, `Plated,1,4,PTH,Drill`) flashes `R,0.70000X0.70000` at its center, the tool's diameter (agreed on issue 198); without that flash it would be a round hole of the tool's diameter. |

## What a design file keeps

`convert` reads more than a package draws. From the Layer Format Specification, revision 2026.05:

| What | Layer Format | How the reader uses it |
|---|---|---|
| The file functions besides copper, mask, legend, profile, component, and drill: `Paste`, `Glue`, `Carbonmask`, `Goldmask`, `Heatsinkmask`, `Peelablemask`, `Silvermask`, `Tinmask`, `Depthrout`, `Vcut`, `Viafill`, `Drillmap`, `FabricationDrawing`, `Vcutmap`, `AssemblyDrawing`, `ArrayDrawing`, `Other`, and `OtherDrawing` | 5.6.3 | Paste openings, and drawings on layers of that side and purpose ([the whole list](support/gerber.md#file-functions)). `Pads` repeats the copper files and is omitted. No file function is a courtyard. |
| Component layers: `ComponentOutline` with `Body`, `Lead2Lead`, `Footprint`, or `Courtyard`, drawn as connected draws and arcs that close, with the `.C` of the part | 5.6.10, 5.6.15 | One outline for each run of draws of one type and part that start where the last one ended. One that stays open is kept, with a Warning. |
| `ComponentPin` flashes with `.P`: the part, the number, and a function that may be missing | 5.6.10, 5.6.14 | The mark of the pin, with its number and function. It names no copper as a pad. |
| Component attributes `.CMfr`, `.CMPN`, `.CMnt`, `.CPgN`, `.CPgD`, `.CLbN`, `.CLbD`, and `.CSup` (pairs of a supplier and a part name) | 5.6.16 | Data fields of the part. |

From our own export k10-fab-set of KiCad 10.0.9 (`crates/gerber/tests/fab-set/full`): KiCad writes
`Glue,Top` and `Glue,Bot` for its adhesive layers, `AssemblyDrawing,Top` and `AssemblyDrawing,Bot`
for its fabrication layers, `Drillmap` for a drill map in Gerber form, `Other,User` for the courtyard
layers, the margin, and the user layer, `Other,Comment` for User.Comments, and `OtherDrawing,Comment`
for User.Drawings. In the component layers it draws each part's courtyard (`ComponentOutline,Courtyard`)
and its pins, with a number and no function. The same board exported without attributes
(`tests/fab-set/plain`) has the same files under the same names, so `convert` knows these names too:
`-F_Adhesive` and `.gta`, `-B_Adhesive` and `.gba`, `-F_Fab`, `-B_Fab`, `-F_Courtyard`,
`-B_Courtyard`, `-Margin`, `-User_1` (or another number), `-User_Comments`, and `-User_Drawings`. A
name makes nothing a courtyard: these two files are drawings here as well.

The same export shows what a line is there. KiCad plots each line of the board's drawings as a draw
with a circle aperture as wide as the line, between the line's own ends, and the four sides of a
rectangle as four draws that go on from each other. It plots a filled circle of radius 0.2 without an
edge as two half circles of radius 0.1, drawn 0.2 wide. Before the drawings of a part it writes `.C`
with the part's designator, on the glue, fabrication, and courtyard layers. So `convert` keeps such
draws as lines and arcs of that width, and as drawings of that part. That other apertures, clear
objects, and negative layers give no plain line is our own caution, not a statement of the format.

## Contours that cross themselves

The Layer Format allows a contour to touch itself only along a cut-in, and it allows no contour to
cross itself. It gives an invalid contour no interpretation (Layer Format 4.10.3; outline primitives
of macros are contours too, 4.5.1.6). So the specification names neither the nonzero nor the
even-odd rule for such a contour. Our choice is that it loses no copper:

| The contour | What the reader takes as inside |
|---|---|
| Crosses itself into lobes, like a figure eight | Every lobe. The nonzero and even-odd rules agree here. A warning counts such contours and names one place where one crosses |
| Crosses itself and goes around an area twice | That area, once (the nonzero rule), with the same warning |
| Only touches itself, at a point or along a line, as a cut-in does | What it enclosed before we looked for crossings: a part that it goes around twice stays a hole. No note |
| Is a region of the profile | The board's edge follows the contour as drawn, and a second warning says to check it. Equal lobes bound no board and are omitted, with a note |

A crossing that changes less than a strip 0.0005 mm wide along the whole contour (the distance that
straight pieces may stray from an arc) is read like no crossing.

## Component layers (Gerber X3)

The parts of a set come from its component layers (issue #316). What we took from the Layer
Format Specification, revision 2026.05, by section:

| What | Layer Format | How the reader uses it |
|---|---|---|
| The attribute dictionary: `TA` and `TO` add or change an attribute, `TD` deletes one or all; an aperture takes the aperture attributes in force when `AD` or `AB` makes it, an object the object attributes in force when it is made | 5.1, 5.3, 5.4, 5.5 | Followed as written, for every layer file. At most 64 aperture and 64 object attributes at once, names of at most 128 bytes, and values of at most 1024 bytes and 64 fields; others are skipped with a note (a skipped value deletes the attribute, so no older value stays in force). Attributes written as `G04 #@!` comments (5.1) are not read. |
| Fields and their escapes (`\u` and 4 hex digits, `\U` and 8) | 3.4.3, 3.4.4 | Values are split at commas and unescaped; a field with a malformed escape is read as written, with a note. |
| `.FileFunction` `Component,L<p>,(Top\|Bot)` | 5.6.3 | The file is a component layer for the parts on the top or bottom of copper layer `p`; one file per layer and side. Only the outer ones are placed (`L1,Top` and the last layer's `Bot`); an embedded-component layer is left out with a Dropped note, also beside an outer one on the same side. The last layer is the job file's `LayerNumber`; without it, the highest copper or component layer of the set, so a missing bottom copper file does not make the bottom component layer embedded (an embedded `Bot` layer in a set without its outer `Bot` layer and without a job file is then taken as the outer one). |
| `.AperFunction` `ComponentMain` | 5.6.10 | Each flash of such an aperture is one part, placed at the flash (its reference point). The layer's other objects (`ComponentOutline` draws, `ComponentPin`, and fiducial flashes) are not placements; `convert` draws the outlines and the pins. A `ComponentMain` flash in a block or step and repeat is left out with a note; at most 10000 per file. |
| `.C` | 5.6.15 | The part's designator. A `ComponentMain` flash without one is left out with a Warning (the reader does not make one up); the same designator on several parts is a Warning, and all are placed. |
| `.CRot` | 5.6.16 | The rotation, counterclockwise seen from the top. A bottom-side part's zero is the top side's flipped along X (x negated), and the board model's bottom-side frame is flipped about X (y negated), so the model's rotation is `.CRot` + 180 on the bottom. Missing or not a decimal: 0 degrees, with a Warning. |
| `.CFtp`, `.CVal` | 5.6.16 | The footprint and the comment (value). |
| `.CHgt` | 5.6.16 | The part's height, in the file's unit, as `Placement.height` in mm. Not a decimal, not above 0, or above 1000 mm: no height, with a Warning. A standard body takes it as its height, when the part gets one. |
| `.CMfr`, `.CMPN`, `.CMnt`, `.CPgN`, `.CPgD`, `.CLbN`, `.CLbD`, `.CSup`, and any other attribute on a `ComponentMain` flash | 5.6.16 | Not read (the board model has no place for them yet); one Info note per attribute name, with the number of parts carrying it, for the first 64 names; one more note counts the rest. |
| `.P` on a pad of a copper layer, and the pad functions `SMDPad`, `BGAPad`, and `ComponentPad` | 5.6.10, 5.6.14 | On the copper layer a component layer names, the objects whose `.P` names one of its parts become pads that part owns, numbered by the second field of `.P`, so the package can recognize the part's package from its pads: all of them, when each is a dark `SMDPad` or `BGAPad` flash, or a through-hole pad (below), outside blocks and step and repeat, with no hole in its shape and no later clear object touching it; otherwise none, and an Info note names the part. A through-hole pad is made from such flashes centered on a plated through hole of the drill files, one on each outer copper layer at least; its surface pads of a refused part stay plain copper, and it belongs to no part. Past 10,000,000 pad-against-clear-object checks on one layer, no pad of it is taken, with a Warning. |

From our own exports (`kicad-all-features` and `kicad-oval-drills`, KiCad 10.0.8,
`kicad-cli pcb export pos --format gerber`): KiCad writes `.CRot` -90 and -30 for its
bottom-side parts at 90 and 150 degrees, which is the reading above; it writes `.CLbN` and
`.CMnt` on every part and no `.CHgt`; and its job file does not name the component layers.

## Test netlists (IPC-D-356)

The standard is a paid document, and we did not use it. The records of the work on this reader show
no copy of it and no page about the format among what was opened: only our own exports and the
Gerber Layer Format Specification listed above. What the reader knows comes from files
KiCad 10.0.9 wrote for our own boards; [its own page](gerber/ipc-d-356.md) says which columns hold
what, and which pair of files shows it.

## Placement files

The file a pick-and-place machine gets (`.pos` or `.csv`) follows no published document that we
use. Everything the reader knows comes from files KiCad 10.0.9 wrote for our CC0 board k10-fab-set
with `kicad-cli pcb export pos` (`crates/gerber/tests/fab-set`; its README.txt gives the numbers of
the parts). A file of another program is read only where it is laid out the same way.

| What | Where we saw it | What the reader takes it to mean |
|---|---|---|
| A header line with `Ref`, `Val`, `Package`, `PosX`, `PosY`, `Rot`, and `Side` | Every file; after `#` in the text form | What each column holds. The file is known by a header with at least `Ref`, `PosX`, and `PosY`, not by its name. Without `Rot` or `Side` it is omitted. A column with another name is omitted, with a note. |
| `## Unit = mm, Angle = deg.` and `## Unit = inches, Angle = deg.` | `plain/k10-fab-set.pos` and `placements/k10-fab-set-in.pos` | The unit. KiCad's CSV form has no such line (`placements/k10-fab-set-mm.csv` and `-in.csv` differ only in their numbers), so it is omitted with a note that says what to do. We accept the same line at the start of a CSV. |
| Columns set apart by spaces, and only spaces for an empty value | `plain/k10-fab-set.pos`, `D1` | The four last columns count from the end; the texts before them stand where their names start in the header. |
| `100n,_X7R` for our value `100n, X7R` | The text form | `_` may be a space. Another file of the set that has the space wins. The CSV form keeps the space, in quotes. |
| `Rot` 30 for our part R2, turned by 30 degrees on the bottom, and -45 for D1 | Every file | The board model's turn on both sides, unlike `.CRot` of a component layer (-150 for R2). |
| `PosX` and `PosY` | Compared with the board | The part's place, Y up, from the same corner as the Gerber files. With `--use-drill-file-origin` it is from the drill and place origin (`-origin.pos`), as the test netlist always is. |
| X with the other sign on bottom parts only, and the same `Rot` | `--bottom-negate-x`, `-neg.pos` | Nothing in the file says so. |

We read other separators (`;` and tab) and a decimal comma, where the comma does not split the line,
as programs that edit tables write them. That is our own choice, and no export of ours shows it.

A file's places are used only if they fit: on each side at most one part in four may lie more than
1 mm outside the board, and at most one in four away from its own pads. The reader tries the places
as stated, then with the X of the bottom parts turned back, then both again moved by the shift found
for the test netlist. A note says which one fit. If none does, the file is omitted. KiCad lists
a part marked "do not populate" like any other, so every part is read as fitted. A test netlist cuts
designators to 6 characters; the placement file gives the whole name when only one of its parts can
be meant. Where several parts share a designator, a line is the part that lies where it says, else
the nearest one left. After 10,000,000 comparisons, remaining repeated names are paired without
comparing their places, with a warning. Pin labels on component drawings are limited to 64 characters, with a
counted note when shortened.

## ZIP archives: PKWARE's APPNOTE.TXT

A Gerber set can be passed as one ZIP of fab outputs (issue #309). The command reads the archive
itself (`crates/dutchman-electronics/src/zip.rs`), from PKWARE's public ZIP specification,
*APPNOTE.TXT - .ZIP File Format Specification* (version 6.3.10, revised 2022-11-01), published at
`https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT`. Its section 1.4 permits using it to
make programs that read and write ZIP files, and forbids passing the document on, so it is not in
this repository; we copy none of its text and cite sections ("APPNOTE 4.3.12"). Deflate
data is inflated with the `miniz_oxide` crate (MIT, Zlib, or Apache-2.0). No other ZIP reader's
code was used.

What we took from it:

| What | APPNOTE | How the reader uses it |
|---|---|---|
| End of central directory record, its comment | 4.3.16 | Found from the end of the file; one whose comment runs past the end is an error. Several disks are refused. |
| Central directory file header | 4.3.12 | The list of entries, at most `gerber::MAX_SET_FILES` of them; a directory cut short is an error. |
| Local file header | 4.3.7 | Must be where the directory says and agree with it (method, encryption, name, and the CRC-32 and sizes unless a data descriptor (4.3.9) follows); entries' data may not overlap or run into the directory. |
| General purpose bit flags | 4.4.4 | Bit 0 and bit 6 (encryption) and bit 13 (masked headers) refuse an entry; bit 3 (data descriptor) takes the sizes from the directory; bit 11 says the name is UTF-8. |
| Compression methods | 4.4.5 | Only 0 (stored) and 8 (deflate) are read; 99 is taken as encrypted; others are refused with a note. |
| CRC-32 | 4.4.7 | The common CRC-32 (ISO 3309, reflected polynomial 0xEDB88320; APPNOTE gives its magic number 0xdebb20e3 and the all-ones conditioning). Checked for every file of the set read; a mismatch is an error (the archive is damaged). |
| File names | 4.4.17 | Forward slashes only. A name with `..`, a leading `/`, a drive letter or colon, a backslash, or an empty part is refused with a note. |
| ZIP64 extended information extra field | 4.5.3 | Read for an entry's sizes and offset; an entry beyond the limits is refused. A ZIP64 end record (4.3.14, 4.3.15) is not read: an archive that needs one is beyond the limits. |

Sizes in the headers are never trusted for memory: every entry is inflated with a limit, and the
set may inflate to at most the model's input limit in all, counted while inflating.

### Mixed-plating drill exports

We observed KiCad 10.0.8's default drill export of our original CC0
`k10-oval-drills` and `k10-all-features` boards. A combined file declares
`TF.FileFunction,MixedPlating,1,2` (or `1,4`). Each tool definition is preceded
by `TA.AperFunction,Plated,PTH,ComponentDrill`,
`TA.AperFunction,NonPlated,NPTH,ComponentDrill`, or
`TA.AperFunction,Plated,PTH,ViaDrill`. We retain plating per tool, including
G85 slots; an unattributed tool in a mixed file leaves its holes out with a note.
A round plated hole of a `ViaDrill` tool reads as a via, in mixed and separate
drill files alike, as does a round hole with a `ViaPad` flash, or with plain
round lands that no mask opens. Every other plated through hole with flashed
lands on both outer layers reads as a through-hole pad; the rest are hole-only
pads.
We take mask openings from the mask images, without adding an opening merely
because a plated drill reaches a face. This preserves tented blind vias.
The regression snippets are original hand-written CC0 text.

## Plain sets: observed file names

Our CC0 `kicad-all-features-plain` export (KiCad 10.0.8, made from
`k10-all-features.kicad_pcb` with attributes removed and job omitted) supplies these rules:

| Name suffix or extension | Role |
|---|---|
| `-F_Cu`, `.gtl` | Top copper |
| `-B_Cu`, `.gbl` | Bottom copper, after the numbered inner layers |
| `-In<n>_Cu`, `.g<n>` | Inner copper n, after top copper |
| `-F_Mask` / `-B_Mask`, `.gts` / `.gbs` | Top / bottom mask |
| `-F_Silkscreen` / `-B_Silkscreen`, `.gto` / `.gbo` | Top / bottom silkscreen |
| `-F_Paste` / `-B_Paste`, `.gtp` / `.gbp` | Paste, left out with a note |
| `-Edge_Cuts`, `.gm1` | Outline |
| `.gko`, when no other file is the outline (below) | Outline |

`.gko` is not from that export, and no file says what it means: it is a naming convention for the
keep-out layer, which many programs use for the board outline. So it is our choice to take such a
file as the outline, by its name alone, and only when no attribute, job file entry, other file name,
or layer mapping gives the set an outline and there is one `.gko` file without a role. A note says
so and how to change it. Its lines are then read as those of a `.gm1`. A `.gko` file
that gives no closed path is not taken, so it does not stop the search by shape.

Gaps in an outline: the draws of a circle aperture have a width, so two path ends no farther apart
than the narrower of the two apertures look joined in the drawing. That we close such a gap is our
choice; no source says that a reader should. We do so for any profile file, only between ends that
do not already close, only up to 0.2 mm, only when each end has no other end within that reach, and
with a straight line that moves no drawn point. When a line runs past the point where the next one
starts, or both run past their corner, we cut it back there instead, because a line back along it
would make the outline touch itself. A note gives the number of gaps and the largest.

Our CC0 Altium 26.12.2 export
`crates/gerber/tests/boards/altium-all-features/` supplies these additional
`.gbr` stem suffixes (compared without regard to case):

| Suffix | Export's FileFunction |
|---|---|
| `_Legend_Top` / `_Legend_Bot` | Legend,Top / Legend,Bot |
| `_Soldermask_Top` / `_Soldermask_Bot` | Soldermask,Top / Soldermask,Bot |
| `_Paste_Top` / `_Paste_Bot` | Paste,Top / Paste,Bot |
| `_Profile` | Profile,NP |
| `_PTH_Drill` | Plated,1,4,PTH,Drill |
| `_NPTH_Drill` | NonPlated,1,4,NPTH,Drill |

Paste remains left out with a note. Gerber drill images supply only square-hole
shapes matched to holes of the named plating from separate drill files, just as
when their attributes are present; they do not independently supply holes.
Copper names remain handled by their physical-order comments.

A mask file known only by its name is read as negative: its dark image is the openings. The same
export's X2 mask files state `.FilePolarity,Negative`, and with the attribute removed the plain file's
image is unchanged, so the openings read the same as from the X2 set.

A file that a layer mapping makes a solder mask is read the same way when neither it nor its job
file entry states a polarity, with a note. A file that states a solder mask function but no polarity
is still read as positive, and a note says so: the Job Format warns that masks are normally negative.

Attributes take precedence, followed by job-file roles, then names. We do not infer
Altium `.GP<n>` plane roles from names; the layer-comment fallback below can identify them.
No existing fixture or package hash changes: this is a new fixture.

### A number template in the unit line

Some drill files write `METRIC,LZ,000.000` (or `INCH,TZ,00.0000`). XNC does not define the third
field, and none of our own exports has it, so what we take it to mean is read from the line itself:
zeros around one point, as many as a coordinate has digits before and after its point. The only
outside description we used is the FlatCAM project's page about file formats
(<https://flatcam.org/fileformats>, read on 2026-12-29; the page states no license). About
coordinates without a point it says: "If the units are inches the base format is 00.0000. If the
units are millimeters, it's 000.000." and "If leading zeros, it means all zeros to the left are
already present." It does not describe the third field of the unit line.

With `METRIC,LZ,000.000`, `X218180Y080594` is therefore 218.180 mm and 80.594 mm, and digits that
are left out at the right are zeros. Each side of the point has 1 to 7 zeros. A third field of any
other shape makes the file unreadable, and so does a template that disagrees with a
`;FILE_FORMAT=` comment in the same file: we do not guess between them.

### Drill files without a header, and coordinates in rout mode

XNC 3.2 puts `M48` on the first line. A file with tool lines and hole coordinates but no `M48`
is not read, and a note names it: its units and tools have no defined place.

In rout mode (after `G00`) every move has its own command (XNC 3.7 and 3.12 to 3.14); coordinates
alone are a drill hit in drill mode only (3.9). So coordinates alone in rout mode never make a
hole. With the tool down, the whole path is omitted with a count; with the tool up, they count as a
line that XNC does not define.

### Drill files of several boards in one folder

XNC attributes follow the Gerber ones (XNC section 4), so a drill file may state `TF.ProjectId`.
A drill file that states another board's is omitted. When it states none, the job file does not
list it, and the folder holds layer files of another board, its name decides: it belongs to the
board whose layer files share the longer start of the name, up to a separator (`board-PTH.drl`
beside `board-F_Cu.gtl`). This is a reader policy, not a claim from the format. When the names
decide nothing, the holes are read and a note says that the board is not known.

### Unknown drill plating

We use the existing CC0 plain-set drill files with their attribute comments
removed to test the unplated default and explicit plating overrides. This default
is a reader policy, not a plating claim from the format.

KiCad names its separate plated and unplated drill files. We exported our CC0
`k10-all-features` board with KiCad 10.0.8
(`kicad-cli pcb export drill --format excellon --excellon-separate-th`, kept in
`crates/gerber/tests/boards/kicad-all-features-separate-drills/`):

| File | Its own `TF.FileFunction` |
|---|---|
| `k10-all-features-PTH.drl` | `Plated,1,4,PTH` |
| `k10-all-features-NPTH.drl` | `NonPlated,1,4,NPTH` |
| `k10-all-features-front-in1.drl` | `Plated,1,2,Blind` |
| `k10-all-features-in1-in2.drl` | `Plated,2,3,Buried` |

So a drill file that does not say its plating, but whose name (before the
extension, any case) ends in `-PTH` or `-NPTH`, is read as plated or unplated,
with a note, and `layers` gives it `role_source: "file name"`. Other drill files
of unknown plating are read as unplated with `role_source: "default"`. The blind
and buried via files carry no such ending, so without their comments they fall
to the default.

## Altium copper layer comments

We compared every layer file in our CC0 Altium 26.12.2
`crates/gerber/tests/boards/altium-all-features/` export:

| File | Layer_Physical_Order | FileFunction |
|---|---|---|
| all-features_Copper_Signal_Top.gbr | 1 | Copper,L1,Top,Signal |
| all-features_Copper_Plane_1.gbr | 2 | Copper,L2,Inr,Plane |
| all-features_Copper_Plane_2.gbr | 3 | Copper,L3,Inr,Plane |
| all-features_Copper_Signal_Bot.gbr | 4 | Copper,L4,Bot,Signal |
| all-features_Legend_Top.gbr | absent | Legend,Top |
| all-features_Legend_Bot.gbr | absent | Legend,Bot |
| all-features_Soldermask_Top.gbr | absent | Soldermask,Top |
| all-features_Soldermask_Bot.gbr | absent | Soldermask,Bot |
| all-features_Paste_Top.gbr | absent | Paste,Top |
| all-features_Paste_Bot.gbr | absent | Paste,Bot |
| all-features_Profile.gbr | absent | Profile,NP |
| all-features_PTH_Drill.gbr | absent | Plated,1,4,PTH,Drill |
| all-features_NPTH_Drill.gbr | absent | NonPlated,1,4,NPTH,Drill |

Only copper files carry this comment: N is the copper position counted from the
top, planes included. After attributes and job entries, and before known file
names, a file whose GenerationSoftware is Altium can use this comment as its role (`layer comment` in
the layer listing); a note names these files. The largest copper position is
the bottom without a job stack.

Our CC0 `crates/altium-pcbdoc/tests/gerber/plane-polygon-connect.GP1`
and its README identify the first internal GND plane: physical order 2.
It writes GenerationSoftware and FilePolarity as `G04 #@! TF...` comments.
We read these two metadata comments as well as their attribute forms.
Negative copper is the clearances subtracted from the solid board outline,
using the same path as the X2 planes. A GP-number extension or negative copper
polarity identifies a plane after its copper position is known.

Removing all FileFunction lines and the job from the all-features set preserves
the four copper images, mask openings, silkscreen, outline, and holes, including
the square hole, using the observed names above and copper comments.

## Tar and gzip archives

We also accept `.tar`, `.tar.gz` and `.tgz` Gerber sets by content. See
[Tar and gzip archives](../LEGAL.md#tar-and-gzip-archives) for the framing sources
and sections. The same set selection and file-role rules apply as for ZIP.
Inflated archive size, entry size, entry count, and path length are bounded;
concatenated gzip members are refused. Only regular files are read.

## Via protection audit of k10-via-fill

We inspected the set's X2 file and aperture attributes, job FileFunction entries,
and both drill files. The through drill declares MixedPlating,1,4 and
Plated,PTH,ViaDrill; the blind drill declares Plated,1,2,Blind and
Plated,Buried,ViaDrill. Copper apertures declare ViaPad. None of these files
declares filling, plugging, capping, or covering. We leave those values unknown
and emit a note; we derive no new protection command layout from this set.
