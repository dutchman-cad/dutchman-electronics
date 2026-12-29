# Input limits

We reviewed the eight reader/writer crates below against the input-size, count,
recursion, decompression, and generated-geometry limits. We group all loops and
allocations in the same helper into one row. Each of the original 672 candidate
sites is represented by its helper; the review also covers iterator-only helpers
and Gerber assembly, which the initial scan missed after a test-only method.

Paths are relative to `crates/`. The bound column cites the constant declaration
or the literal guard's file and line. A helper inherits the allocating parser's
limits when it only walks or copies that parser's result. Nested joins have the
product of their bounded collection lengths, rather than the bound of one loop.
Fixed primitive corner loops, fixed lookup tables, and fixed-size scalar formatting
are bounded independently of input. Lossy text decoding expands by at most three
UTF-8 bytes per source byte; scalar encoding conversions have that fixed factor. Test-only loops are outside this table.

A byte bound applies to byte-consuming scans and borrowed slices. It does not
replace an expansion bound: macro generation, substitutions, decompression,
tessellation, and STEP geometry have separate rows and limits. These are resource
ceilings, not promises that every combination of maximum-size inputs is fast.

We use only existing reader code and inline synthetic input for this audit. No
format layouts or external implementation sources are introduced. Test-board
README files and the Altium package checksum manifest are unchanged.

## Drawn areas

Drawn areas and mask openings of a board share a budget of points, the points of their chords
(`dutchman-electronics/src/overlay/area_budget.rs`). It is apart from the 200,000-vertex budget for
the holes of copper regions.

- Up to 200,000 points, we draw every area with round ends of 32 sides.
- Past that, lines up to 0.02 mm wide get round ends of 8 sides, the budget is 2,000,000 points
  (`MAX_AREA_POINTS`), and the largest areas are kept. A note counts the areas left out by layer.
- The higher budget is given only while the edges of the kept areas meet in at most 20,000,000
  pairs of bounding boxes (`MAX_AREA_CROWDING`; counting stops there). Otherwise the budget stays
  200,000 points. The time to unite polygons grows with the places where edges meet, so crossing or
  stacked artwork cannot take ten times the work it could before.

The check that a large outline of the result does not cross itself compares only edges whose
bounding boxes touch (`overlay/validity.rs`); comparing every edge with every other took most of a
conversion's time for large drawings.

Memory grows in proportion to the points. To time a made-up board just under the budget, and one
whose edges pile up, run `scripts/art-budget-board.py`.

## Gaps closed

| Previously unbounded resource | Guard and failure behavior | Regression input |
|---|---|---|
| Altium substitution output and repeated diagnostic copies | `MAX_EXPANDED_TEXT` per text and `MAX_INPUT_BYTES` across successful substitutions; borrow parameter values, check before appending, retain original text with a warning on excess; remove unused whole-text copies from unknown-name bookkeeping | Two repeated quoted references, one prefixed unquoted reference, two texts sharing a small budget, and one oversized value |
| Altium container: one FAT sector listed many times, each 4 bytes held as a whole sector | `container::fat_sectors`, before the container is opened: no more FAT sectors than the file has sectors; `ReadError::Invalid` | A small container that names one FAT sector 109 times, and a DIFAT sector that names itself |
| Altium container: a stream's chain followed again for each part read, and a folder that is a list | `MAX_CHAIN_STEPS` and `MAX_NAMES_COMPARED` over all reads of one container; `ReadError::Invalid` | A container of one stream with the budgets spent |
| Altium texts whose substitution fails, each after up to 1 MiB of work | A failed attempt costs `MAX_EXPANDED_TEXT` of the shared budget; the text stays as written, counted | Two texts sharing a small budget, the first too long |
| Altium notes that repeat a name of the file per item | `MAX_NAMED_CODES` pads, `MAX_NAMED_KINDS` kinds of region, and `MAX_NAMED_INVERTED` texts of `MAX_NAMED_CHARS` letters are named; the rest are counted in one note | 25 pads with an unread shape code, 107 kinds of region, and 23 inverted texts that share 5,000 letters |
| Altium linked models that take their name from the list | `NameCopies`, shared with the other names of the file; `ReadError::Invalid` | One nameless body with room for one copy too few |
| KiCad text variables looked up without the text growing | `TEXT_WORK` per text and `BOARD_WORK` over all texts; the text stays as stored, with a counted note | Six values that each use the next one forty times, and an empty last one |
| Crossings and crowded places when a KiCad 5 zone fill is widened | `MAX_CROSSINGS`, `MAX_CROWD`, and `MAX_PLACES` in `Widening`, spent before the outline is widened; the fill is kept as saved, with a warning | A star of 1,001 points, and 2,000 spokes that meet at one place |
| Crossings of a letter's outline before it is united | `MAX_UNION_CROSSINGS`; the letter is left out and counted | A star of 301 points |
| KiCad layer table entries | `MAX_LAYERS`; `ReadError` | 257 layers |
| KiCad layer names, repeated for each text, zone, and sheet | `MAX_LAYER_NAME_BYTES` for the layer table and the stack-up; `ReadError` | A user name of 4,097 bytes, and a stack-up name of 4,097 bytes |
| KiCad names shared by many items: nets, part names, pad numbers, shown layer names | `copies.rs:Copies`, `MAX_INPUT_BYTES` for all copies of a board; `ReadError` | Two copies of a name with room for them and none for a third, and 200 tracks of a net whose name has 2 MiB |
| KiCad pad outlines copied for each inner layer and each layer the pad lies on | `MAX_PAD_PIECES` over the pads of a board; the copy is omitted, with a counted note | One pad of 2,000 corners on 200 layers with a shape of its own on each |
| KiCad layer lists that repeat a wildcard | Each name once before it is spelled out; no new limit | `*.Cu` 200,000 times in one pad and one keep-out zone |
| KiCad table layer node copied for each line and cell | Only the name and the knockout mark are kept | A layer entry with 1 MB of other text and 1,000 cells |
| KiCad notes about zones without copper, each with its net and layers | `MAX_UNFILLED` notes and `MAX_UNFILLED_LAYERS` names in each; the rest share a note | 1,100 zones, each on a net of its own |
| KiCad stack-up sheets, and details that one note lists | `MAX_SHEETS` (the sheets are omitted, with a note) and `MAX_DETAILS` (counted after that) | 1,100 sublayers, and 1,100 unread fields |
| Names of fonts embedded in a KiCad board | `MAX_NAME_BYTES` for one name; a longer record is passed over, and a record is decoded only when it could win | A family name of 2,000 letters before a short one |
| KiCad project file values and the nets that patterns put in classes | `board_model::input_limits::check_json`, and `MAX_MATCHED_NETS`; an error, or a note that nets may be missing | A project of 65 nested lists, and 1,000 patterns that each match 1,001 nets |
| KiCad QR codes | `barcode::MAX_WORK` over all barcodes of a board; the barcode is omitted, with a counted note | A text of 4,000 letters with a budget for less |
| Privacy scan aggregate declared compound-stream bytes | Checked sum before opening any stream; `ReadError::Invalid` on overflow or aggregate excess | Two inline eight-byte streams with a fifteen-byte budget |
| KiCad token accumulation | `MAX_TOKEN_BYTES`; check UTF-8 bytes before every append, including the first character and escapes; parse error becomes `ReadError` | Atoms, quoted strings, pipe data, and multibyte characters with a three-byte budget |
| Gerber inventory and mapped-read entry points | Shared `MAX_SET_FILES` and aggregate `MAX_INPUT_BYTES`, including names, checked before parsing or cloning | Excessive inline file list through all set entry points, and a small combined name/content byte budget |
| Macro output accumulated across primitives | `MAX_MACRO_SEGMENTS`; checked aggregate charge before extending the macro's parts; parse error becomes `ReadError` | Two inline circle primitives with a shared five-unit budget |
| Aperture definitions and object point-cache amplification | `MAX_APERTURE_SEGMENTS` across definitions and `MAX_FLATTENED_POINTS` across objects, charged before caching/retention; parse error becomes `ReadError` | Two calls to one inline circle macro and one rectangular flash under small shared budgets |
| Gerber boolean tessellation and reused output | `MAX_BOOLEAN_POINTS`; charge before input tessellation, check each boolean result before reuse or neutral-model conversion; existing callers return errors or report dropped geometry | A single large-radius arc under a small budget and repeated arcs exceeding the production budget |
| GenCAD lines, words, pieces of drawings, and what parts and tracks copy | `MAX_BYTES` (64 MiB), `MAX_LINES`, `MAX_LINE_BYTES`, `MAX_NAME_BYTES`, `MAX_PIECES` for each drawing, `MAX_JOIN_TESTS` while pieces are joined, `MAX_PINS`, `MAX_SEGMENTS`, `MAX_COPPER`, and `MAX_COPIED_BYTES` over all copied names; `ReadError`. `MAX_LAYERS`, `MAX_INNER`, and `MAX_KINDS` (layers of a padstack, inner layers, kinds of notes) drop what is past them, with a note | 3,000 parts with a shape of 3,000 pins, 200 lines from one point with a small budget, and a name and a line one byte too long |
| ODB++ root-search path iterator | `MAX_TREE_ENTRIES` and `MAX_LINE_BYTES` before inserting each entry, including duplicate entries; error returned to the caller | Three duplicate paths under a two-entry budget, an oversized path, and an infinite duplicate iterator |
| ODB++ files read again for layers whose names differ only in case | One folder for each layer name in `matrix::parse`; `ReadError` | Two layers named `F.CU` and `f.cu` |
| ODB++ pads, vias, hits, and protection records at one position | `MAX_PAD_TESTS` and `MAX_VIA_TESTS`, spent for each pad or via looked at; `ReadError` | 4,500 pads and 4,500 hits at one point, and 4,500 vias and 4,500 plugging records at one point |
| ODB++ points of the separate netlist and the pads at each one | `MAX_POINTS` lines, `MAX_TESTS` pieces of copper looked at, and `MAX_NET_NAME_BYTES` of net names (`odbpp/src/netlist.rs`); `ReadError` | Not tested at the limit |
| ODB++ documentation drawings, package outlines, and part names on them | One budget for all documentation layers, `MAX_PACKAGES`, `MAX_POINTS`, and `MAX_DRAWN` (`odbpp/src/documents.rs`, `odbpp/src/packages.rs`); a layer or a part beyond the budget is omitted with a note | A documentation layer with 250,001 drawings, and one with 40,000 cut-corner pads whose points exceed the shared budget |
| ODB++ surface holes tested against every island | A box for each island, then `MAX_HOLE_TESTS` over all surfaces of a layer; `ReadError` | Two islands and four holes with a budget for three holes |
| ODB++ and IPC-2581 exact outline chains and circles matched to profile contours | One index of the profile vertices by position, then `MAX_MATCH_TESTS` (ODB++) and `MAX_OUTLINE_WORK` (IPC-2581); `ReadError` | Fifty cutouts with a budget smaller than one walk over them, and many contours at one point |
| ODB++ silkscreen strokes, copper features, and pad owners looked up by name | One index of the parts, one layer lookup for each layer, and owners kept by layer; no new limit | A text that names a part on its own side and on the other side |
| ODB++ and IPC-2581 names copied onto many objects | `MAX_NET_NAME_BYTES` and `MAX_PART_NAME_BYTES` (ODB++); `MAX_NAME_BYTES` for one name, then `MAX_COPIED_NAME_BYTES`, `MAX_ENTRY_NAME_BYTES`, and `MAX_COPIED_VALUE_BYTES` over all copies (IPC-2581); `ReadError` | A name of 4,000 bytes on many tracks, strokes, pads, and dictionary references, and a BOM value of 1,000,000 bytes on 70 parts |
| ODB++ notes for unread attributes | `SHOWN_NAMES` notes for each file, then one note that counts the others; names cut at `SHOWN_CHARS` | A layer with 70 attribute names, one of them 4,000 characters long |
| IPC-2581 dictionary polygons copied for each pad and graphic | `MAX_COPIED_SEGMENTS` over all copies, spent before each copy; `ReadError` | Three copies of a triangle with a budget of seven segments |
| IPC-2581 polygons of one dictionary shape, walked at each use | `MAX_PARTS` (256); `ReadError`. Outlines with no stroke beside a filled area are dropped once | 20,000 pads and slots at one point, 20,000 dictionary shapes, and a shape of 257 polygons |
| Boxes of solder mask drawings compared with each via side (ODB++ and IPC-2581) | `MAX_MASK_REACH_TESTS`; past it the sides left are not said to be tented, with a note | One line and two vias, and a budget of no comparisons |
| LibrePCB nesting, values, and numbers of one file | `MAX_DEPTH`, `MAX_VALUES`, and `MAX_NUMBER` while the file is parsed, after `MAX_FILE_BYTES`; `ReadError` | 100,000 nested lists, 4,000,001 values, and a file one byte too long |
| LibrePCB shapes, names, and library files repeated by each placed part | `MAX_PIECES`, `MAX_NAME_BYTES`, and `MAX_LIBRARY_BYTES`, spent before each copy; `ReadError`. `MAX_INNER` and `MAX_LAYERS` for layers, `MAX_TEXT` for a text with its fields | An inner layer count of 4,000,000,000 |
| LibrePCB files of one folder or archive together | `MAX_INPUT_BYTES` over all files read, and `MAX_ZIP_ENTRIES`; error returned to the caller | None yet |
| IPC-2581 vendor field names stored for each part | Spent from `MAX_COPIED_VALUE_BYTES` with the values; `ReadError` | An empty part number and a budget one byte short of its field's name |
| IPC-2581 layers looked up for each feature group, via, and hole | One index of the layers by name; no new limit | 300 added layers with features in two places of the file |
| STEP names and descriptions | `MAX_STEP_TEXT_BYTES` before geometry at every public writer entry; `StepError::TooLarge` | Oversized quoted name through all writer entry points; oversized descriptions; exact-limit accepted sphere name |
| STEP profile cutout and extrusion opening lists | `MAX_OPENINGS` before constructing geometry; `StepError::TooLarge` | Inline neutral models with excessive empty cutouts/openings |
| STEP substrate input items, including unusable copper | `MAX_BOARD_ITEMS` before scanning or cloning; `StepError::TooLarge` | Two inline unusable holes with a one-item budget |
| STEP polyhedron pit list | `MAX_PITS` before face construction; `StepError::TooLarge` | Inline cuboid with excessive pits |
| Items of an Eagle package, looked at again for each placed part, most of them only to be skipped | `PlacedItems`, `MAX_PLACED_ITEMS` (20,000,000) for the copper and again for the legend; `ReadError::Invalid` | 3,000 parts of a package with 10,000 texts (`eagle-brd/tests/copper.rs`) |
| Notes about Eagle parts and pads that are left out, each with the names of the part and its package | `MAX_NAMED` (100) of each kind, then one count; names in them stop at 200 characters | 300 parts of a package with two unread pads (`eagle-brd/tests/copper.rs`) |
| Grid cells that the slanted edges of an Eagle pour go into, up to 16,000 for one edge | `CELLS_PER_EDGE` (16) on average; the cells grow until they fit, and no answer changes | A comb of 400 long edges (`eagle-brd/src/pour_tests.rs`) |
| Comparisons of the edges of Eagle pours with each other, their pads, and their anchors | `OVERLAPS` (200,000,000) for each check; a pair that is not compared counts as meeting, and a pour whose islands are not checked is omitted with a note | A pair with the budget spent (`eagle-brd/src/pour_tests.rs`) |
| Crossings and crowded places of an Eagle pour, of the outline that clips it, and of the copper areas it keeps clear of | `board_model::crossings::CrossingBudget` over all pours of a board: 50,000 crossings, and a limit on how many edges meet in one place; the pour is omitted, with a note that names its net and layer | A star of 2,001 corners, and one of 5 that is still filled (`eagle-brd/tests/pour_zones.rs`) |
| Crossings and crowded places of Gerber regions | One `CrossingBudget` over the set; the region is omitted, with a note that names its place and net, for the first `MAX_NAMED_REGIONS` (20) | Thirty star regions (`gerber/tests/hostile.rs`) |
| Crossings of the outlines in Gerber aperture macros, united at each flash | `MAX_OUTLINE_CROSSINGS` (1,000) over the set; the aperture's error names the primitive | A star as a macro outline (`gerber/tests/hostile.rs`) |
| Each edge of a contour that crosses itself, compared with all others when it is taken apart | A grid of the places and boxes over stretches of edges (`board-neutral/src/copper/course.rs`, `untangle.rs`); no answer changes, and the work limit stays | 70,000 edges with 900 crossings, and an outline of 10,000 edges with 800 holes |
| Files of an ODB++ job folder, each within its own limit | `DirTree`: `MAX_INPUT_BYTES` over all files read, as for an archive; an error that names the file | Three files with room for two |
| JSON tree of a Circuit JSON file | `json.rs`: one element at a time in the large form; no new limit | Our boards and broken texts, compared with the tree of the whole text |
| Holes of all drill files of a Gerber set | `drill.rs:MAX_SET_HOLES` (2,000,000), beside the limit of each file; a file past it is omitted with a warning | The count at its edge (`gerber/src/drill.rs`) |
| Points of the arcs and lines of all layer files of a Gerber set | `layer.rs:MAX_SET_POINTS` (160,000,000), beside the limit of each file; a file past it is omitted with a warning | Two files under a budget for one (`gerber/src/layer.rs`) |
| Net, part, and pin names of a Gerber set, given once for many copper objects | `assemble.rs:MAX_COPIED_NAMES` (`MAX_INPUT_BYTES`), checked before the copies are made; `ReadError::Invalid` | 300,000 flashes of one net with a long name (`gerber/tests/hostile.rs`) |
| Attribute values of a Gerber component layer, given once for many parts | `component.rs:MAX_COPIED_VALUES` (`MAX_INPUT_BYTES`); `ReadError::Invalid` | 10,000 parts with 40 long attributes (`gerber/tests/hostile.rs`) |
| A long net name of a Gerber test netlist, given to each object of its island | `assemble.rs:MAX_COPIED_NAMES`; `ReadError::Invalid` | A name of 1 MiB on an island of 257 objects (`gerber/src/assemble.rs`) |
| A long part name of a Gerber component layer, given to each drawing of the part | `design.rs:MAX_OWNER_NAME` (1,024 bytes); the drawings are not tied to the part, with a note | A name of 1,025 bytes (`gerber/src/design_tests.rs`) |
| Lands of Gerber holes, looked for on every copper layer the job file claims | Each look at a layer counts at least once toward `MAX_PAD_CHECKS`, and the worked points toward `lands.rs:MAX_FACE_POINTS` (100,000,000); a warning says that the holes left stay bare | 10,100 pads through 1,000 layers (`gerber/tests/hostile.rs`), and the count of each look (`gerber/src/lands.rs`) |
| Notes about unmatched rectangles and unknown colors of a Gerber set, each compared with all notes before it | `assemble.rs:MAX_NAMED` (20) of each kind, then one count | 50 of each (`gerber/tests/hostile.rs`) |
| Copies of a Gerber step and repeat that holds nothing | `layer.rs:close_sr` skips it: no copy can add an object | Repeat of nothing with the largest counts (`gerber/tests/hostile.rs`) |
| Search of up to 4,096 ODB++ drill tools for each drill hit | `drills.rs:tool_for`, asked once for each symbol and use of a layer | Tools that share a size (`odbpp/src/drills.rs`) |
| Notes about ODB++ feature attributes on many layers | `attributes.rs:SHOWN_IN_JOB` (2,000) beside 64 for each file; one note counts the rest of a file | 40 layers with 64 attributes each (`odbpp/src/tests.rs`) |
| IPC-2581 line descriptions of up to 1 MiB, read or copied for each line that uses them | `lib.rs:MAX_NUMBER_BYTES` (1,024) for a number, `Named::shown` (200 characters) for a line end in a note | 20,000 lines with a line end or width of 1,000,000 characters (`ipc2581/tests/limits.rs`) |
| Different IPC-2581 element, shape, line end, and package names, each with a note of its own | `lib.rs:MAX_NAMED` (1,000) for each pass, then one note for the others | 1,500 unknown elements, and 1,100 packages (`ipc2581/tests/limits.rs`) |
| Copies of an IPC-2581 geometry and layer name onto each drill record | `copper.rs:MAX_COPIED_NAME_BYTES` (256 MiB, shared with net and part names) | 70,000 holes in a set with a name of 4,096 bytes (`ipc2581/tests/limits.rs`) |
| Copies of a layer name onto the IPC-2581 layers that pair with it | `layers.rs:MAX_COPIED_PAIR_BYTES` (64 MiB) | 17,000 layers that pair with one of a long name (`ipc2581/tests/limits.rs`) |
| Layer name formatted for each IPC-2581 line of zero width | Counted by layer, written once at the end | `ipc2581/tests/reader.rs` (the note is unchanged) |
| Notes of a Circuit JSON read, looked through again for each reported error | `lib.rs:listed_errors` counts them; `MAX_NOTE_TEXT` (2,000 characters) of each error's text | 50,000 errors and 50,000 pads without a net (`tscircuit-json/src/tests.rs`) |
| One note for each Circuit JSON copper item without a net | One note with their count | As above |
| The net of a Circuit JSON trace, looked up in its list of ports for each via of its route | Looked up once for a trace | 60,000 ports and 60,000 route vias (`tscircuit-json/src/tests.rs`) |
| Circuit JSON element types and field names in notes | `lib.rs:MAX_KINDS` (1,000) names of `MAX_NOTE_NAME` (200 characters), then one count | A type of 100,000 characters with 50,000 fields; 3,000 types (`tscircuit-json/src/tests.rs`) |
| Circuit JSON texts past the stroke budget, drawn before they were dropped | `lib.rs:MAX_TEXT_BYTES` (4,000,000) of text for each board, checked first | 60 texts of 80,000 characters (`tscircuit-json/src/tests.rs`) |
| Unpacking ZIP entries of a Gerber set that hold more than the archive says | `gerber_set.rs:MAX_UNDERSTATED` (4), each stopped at the room left of `MAX_INPUT_BYTES`; later files are not tried | 8 entries of 2 MiB that claim 100 bytes (`dutchman-electronics/src/gerber_set.rs`) |
| Bytes a tar.gz unpacks to, whatever its trailer says | `tar.rs:gunzip` measures its output in pieces of 8 KiB against `MAX_INPUT_BYTES` | 1 MiB that claims 10 bytes; a set with an 8 MiB filler (`dutchman-electronics/src/tar.rs`, `gerber_set.rs`) |
| Notes about the records of a pax header, and copies of a global tar path | `tar.rs:pax` gives one for each header; `PATHS_LIMIT` (64 MiB) for all paths | 50,000 records of four bytes; one path for 20,000 entries (`dutchman-electronics/src/tar.rs`) |

We preserve all preexisting Altium note strings. A new warning reports the new
substitution-limit case. The separate first-pass branch owns Gerber job JSON
preflight and excessive moire-ring rejection; we do not duplicate those changes.
At this base, moire generation still uses its existing `MAX_MOIRE_RINGS` clamp.
Gerber job JSON remains dependent on the first-pass preflight change for its
nesting bound; the byte cap alone does not provide that protection.

## Time and memory of each reader

For each reader, this table says what bounds its time and its memory. The limits are
the ones declared in the code; past one, a reader returns an error or leaves
the item out with a note. All readers refuse more than `MAX_INPUT_BYTES` (256 MiB)
first.

| Reader | What bounds its time | What bounds its memory |
|---|---|---|
| Altium | `MAX_CHAIN_STEPS` and `MAX_NAMES_COMPARED` over all reads of the container; the limits on records in each stream; `MAX_EDGE_TESTS` for planes | Each stream once, as bytes, next to the board; `MAX_OUTLINE_CORNERS` for drawn corners, and one budget each for copied names and for unpacked models |
| KiCad | `MAX_NODES` (4,000,000) and `MAX_DEPTH` for the tree, `MAX_FILL_TESTS` for fills, and the crossings and crowded places of a widened fill (`Widening`) | The tree: at most about 200 MB at `MAX_NODES` before long texts (336 MB before). The text of the file is not copied. Then the board, and `MAX_CURVE_PIECES` for curves |
| Gerber set | `MAX_SET_OBJECTS`, `MAX_SET_SEGMENTS`, and `MAX_SET_POINTS` over the set, the `CrossingBudget` of its regions, and `MAX_OVERLAP_CHECKS` for clear objects | The files' bytes and the objects of all layers. A layer's objects go when it is on the board, except copper flashes, which name the nets of holes |
| Circuit JSON | `MAX_JSON_VALUES` (2,000,000) and `MAX_JSON_DEPTH`, counted before anything is read, `MAX_POINTS`, and `MAX_TEXT_STROKES` | The small tree, one element in the large form, and the board; `MAX_COPIED_NAME_BYTES` for names |
| Eagle | 2,000,000 XML elements; `OPERATIONS`, `TOTAL_VERTICES`, and the `CrossingBudget` for pours; `COMPARISONS` and `OVERLAPS` for zones | No tree: elements are read in a stream. The board, `MAX_PLACED_ITEMS`, and `MAX_COPIED_NAME_BYTES` for names |
| ODB++ | `MAX_RECORDS` and `MAX_POINTS` for a layer, and one test budget each for holes, pads, vias, and outlines | One layer file at a time as bytes (`MAX_FEATURE_BYTES`, 32 MiB), all files together `MAX_INPUT_BYTES`; the board; `MAX_NET_NAME_BYTES` and `MAX_PART_NAME_BYTES` for names |
| IPC-2581 | `MAX_COPIED_SEGMENTS` for shapes, `MAX_OUTLINE_WORK` for outlines, and tests for mask and holes; the XML is read in a few passes | No tree: elements are read in a stream. The board, the dictionary, and the byte budgets for copied names and values |
| STEP (written, not read) | `MAX_BOARD_ITEMS`, `MAX_HOLES`, and the limits of its shapes | The solid's faces, within the same limits |

### Memory for each byte of the file

These factors come from reading the code (the sizes of the types on a 64-bit
machine and the copies that are alive together), not from a measurement. Each is
for a file made of the short record that costs the most, which a real file is not.

| Reader | Largest copy | Before | Now | What changed |
|---|---|---|---|---|
| KiCad, a zone point `(xy X Y)` | The tree | About 10 | About 6.5 | Short words are kept inside the node, and closed lists have no spare room |
| Gerber, a draw of about 20 bytes | The objects of a layer, next to what they become | About 60 | About 40 for the layer being placed, and 25 for the layers done | A copper layer with pads was copied whole; the objects of all layers stayed to the end |
| Gerber, a region corner of about 20 bytes | The same | About 12 | About 5, then 2.5 | The outline was kept beside the areas for every layer; now only for the profile |
| Circuit JSON, a point `{"x":1.23,"y":4.56}` | The tree | 20 to 30 | 4 to 6 | An object took a map node of more than 600 bytes; now 40 bytes a field |
| Circuit JSON, a panel | The tree twice | 40 to 60 | 4 to 6 | The chosen board's elements were copied; now the others are let go |
| ODB++, a line record of about 28 bytes | The copper items | 10 to 20 for the board, and 1.6 for the file being read | About 10 for the board, and 1 for the file being read | The list of lines is gone, a file goes when its records are read, and the finished lists give back their spare room |

A list that grows still needs room for its old and its new self for a moment, so
the peak can pass these factors while the last large list grows. One element that
is most of a Circuit JSON file is still held once in the large form.

## KiCad schematics

The schematic reader came after this review. Paths are relative to `crates/kicad-sch/src/`; the
text itself has the limits of `kicad-sexpr` (`MAX_NODES`, `MAX_DEPTH`, and `MAX_TOKEN_BYTES`).

| Resource | Guard and failure behavior | Regression input |
|---|---|---|
| Bytes of the first file and all sheet files | `MAX_INPUT_BYTES` over their sum (`design.rs`); `ReadError` | None |
| Bytes of the project file | `MAX_PROJECT_BYTES` (`folder.rs`); its variables are left out with a note | A project file that is not JSON (the byte limit has none) |
| Uses of sheets, which double when each sheet holds two | `MAX_SHEETS` (`design.rs`); `ReadError` | 20 files that each hold the next one twice |
| Sheets inside sheets | `MAX_SHEET_DEPTH`, and no file inside itself (`design.rs`); the sheet is left out with a note | A file that names itself, and two that name each other |
| Symbols, lines, and labels over all uses of sheets | `MAX_ITEMS` (`design.rs`); `ReadError` | None |
| Places compared with wires and buses | Lines found by their row or column, then `MAX_CHECKS` (`nets.rs`); `ReadError` | None |
| Nets of bus labels | `MAX_MEMBERS` for a label and `MAX_ALIASES` for aliases in a row (`bus.rs`), and `MAX_BUS_NETS` over all (`nets.rs`); the rest is left out with a note, or `ReadError` | `D[0..4000000000]`, and an alias that lists itself twice |
| Text variables | `MAX_DEPTH`, `MAX_LEN`, and `MAX_STEPS` (`vars.rs`); the variable stays as written, with a counted note | A variable that names itself twice |
| References that lead from symbol to symbol inside one variable | One `:` at most (`design.rs`); the variable stays as written | `${R1:R1:...}` with 100,000 references |
| Symbols that extend one another | `MAX_EXTENDS` (`place.rs`); the part is left out with a note | A symbol that extends itself |
| Pins of one stacked number | `MAX_STACKED` (`place.rs`); the number is taken as written | `[0-4000000000]` |

## Altium work bounded by the size of the file

We reviewed the Altium reader again for work and memory that grow faster than the
file: a search of all objects for each object, a list built again for each object,
and long names repeated for each object. A file that stays under these limits
reads as before. Paths are relative to `crates/altium-pcbdoc/src/`.

| Resource | Guard and failure behavior | Regression input |
|---|---|---|
| Search for the `;` of an XML reference in the privacy check | `privacy.rs:split_reference`, `MAX_REFERENCE`: only the 11 bytes after an `&` are looked at | References of 10 and 11 characters; 5,000 `&` with no `;` |
| Split-plane regions times vias, pads, and cutouts | `planes.rs:Work`, shared by all regions: `MAX_HOLE_SEGMENTS` outline pieces and `MAX_EDGE_TESTS` steps, charged before the work; `ReadError::Invalid` past either. A hole or cutout whose reach misses the region's box costs one step | Three square regions with one hole inside, two holes far outside, and a cutout near or far, under small budgets |
| Plane rules for single pads, searched for each pad | `planes.rs:Rules::best_for_pad`, an index built once | Two rules for one pad, the worse one first |
| Copper regions of chamfered and custom pads, searched for each pad | An index by pad and layer, built once in `copper.rs:pads` | Five regions that name three pads, out of order and on two layers |
| Contours drawn for the primitives of one KiCad custom pad | At most 256 primitives and 4096 contours; a filled shape past that keeps its inside, and a note names what is left out | 20,000 lines, a polygon of 10,000 corners, and ten of 1,000 (`kicad-pcb/tests/custom_pad_strokes.rs`) |
| Straight pieces that the curves of one KiCad board become | At most 4,000,000; a note names the curves left out | `reader.rs:curve_room` |
| Straight pieces that the curves of all custom pads of one KiCad board become | At most 500,000 of the 4,000,000 above; a note names the curves left out | 600 pads with one wide curve each (`kicad-pcb/tests/custom_pad_strokes.rs`) |
| Net-tie pad groups of one KiCad footprint, and pads of one group, in a read that keeps a design | At most 256 and 1,024; a note counts what is left out | 258 groups, one with 1,027 pads (`kicad-pcb/tests/marks.rs`) |
| Copies of net names, designators, and stored texts, one for each object that refers to them | `components.rs:NameCopies`, one budget of `MAX_INPUT_BYTES` for the net names and one for the rest; `ReadError::Invalid` past it | Two objects that share one name, with room for one copy |
| Layer and stack names, designators, and linked file names, repeated for each object | `MAX_NAME_BYTES` (1,024) in `board.rs`; the error gives the length, not the name | Names of 1,024 and 1,025 bytes |
| Stack thickness and stack names repeated for each board region | `flex.rs:note` names `MAX_NAMED_REGIONS` (20) regions and counts the rest; stacks are found through an index built once | 25 regions and two stacks with one id |
| Regions that cannot be read, described in one note | `board.rs`: the first `MAX_UNREAD_NAMED` (20) are kept, the rest only counted; `copper.rs` shows at most `MAX_SHOWN_NET` (100) characters of a net's name | 25 regions without vertices |
| Bending lines looked up by number up to a count the record gives | `flex.rs:region` walks the fields the record holds | A count of 1,000,000 in a record with four lines |
| Parts named in notes on 3D models | `MAX_NAMED_PARTS` (20) also for a model that cannot be unpacked; `unread_note` counts through an index | 25 parts with one broken model |
| Project parameters, variant lines, and section names searched again for each line | `project.rs`: names, keys, and Comment values are indexed once, and a section is classified once | A repeated `ParamDesignator` line, whose first value wins |
| A variant's name repeated in each of its notes, and a changed parameter's designator copied for each line | `MAX_VARIANT_NOTES` (20) for each variant, with a note that counts the rest; `MAX_DESIGNATOR` (1,024) | 25 changes in one variant; designators of 1,024 and 1,025 bytes |
| Project parameters searched for each reference in a text | `special_strings.rs:resolve_within`: an index built once | Two parameters whose names differ only in case |
| Embedded fonts searched for each font the texts use | `fonts.rs:read_within`: an index built once | Two fonts of one face |
| Strings of a font's `name` table, limited for each font only | `privacy.rs:check_fonts` also charges them to the shared unpacking budget | A font whose two name records share one string |
| Paths of nested folders, whose lengths add up to the square of the depth | `lib.rs:check_path_length`, `MAX_PATH_BYTES` (1,024); `ReadError::Invalid` | 32 and 33 nested folders with names of 31 characters |
| A note for each component that cannot be read | `components.rs`: `MAX_UNREAD_NOTES` (20), with a note that counts the rest | 25 empty component records |

## Helper verdicts

Every row below names the size driver and the bound that holds it. The one
excluded pending first-pass fix is explicitly marked unbounded in its own row.

### Bound chains

| ID | Scope | Constants and guard locations |
|---|---|---|
| <a id="L01"></a>L01 | `altium-pcbdoc/appearance.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_STACK_XML` (altium-pcbdoc/src/appearance.rs:43) |
| <a id="L02"></a>L02 | `altium-pcbdoc/board.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_VERTICES` (altium-pcbdoc/src/board.rs:50); `MAX_REGIONS` (altium-pcbdoc/src/board.rs:54); `MAX_STACK_LAYERS` (altium-pcbdoc/src/board.rs:52) |
| <a id="L03"></a>L03 | `altium-pcbdoc/components.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_RECORDS` (altium-pcbdoc/src/components.rs:38) |
| <a id="L04"></a>L04 | `altium-pcbdoc/container.rs` | `HEADER_DIFAT` (altium-pcbdoc/src/container.rs:16); sector shift 9–12 at altium-pcbdoc/src/container.rs:51; at most 109 × 1024 entries; `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L05"></a>L05 | `altium-pcbdoc/copper/layer_list.rs` | `MAX_RECORDS` (altium-pcbdoc/src/copper.rs:211); `MAX_LAYER_NUMBER` (altium-pcbdoc/src/copper.rs:213); `MAX_STACK_LAYERS` (altium-pcbdoc/src/board.rs:52); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L06"></a>L06 | `altium-pcbdoc/copper.rs` | `MAX_RECORDS` (altium-pcbdoc/src/copper.rs:211); `MAX_LAYER_NUMBER` (altium-pcbdoc/src/copper.rs:213); `MAX_VERTICES` (altium-pcbdoc/src/board.rs:50); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L07"></a>L07 | `altium-pcbdoc/flex.rs` | `MAX_STACK_LAYERS` (altium-pcbdoc/src/board.rs:52); `MAX_BOARD_REGIONS` (altium-pcbdoc/src/flex.rs:38); `MAX_BENDING_LINES` (altium-pcbdoc/src/flex.rs:40) |
| <a id="L08"></a>L08 | `altium-pcbdoc/fonts.rs` | `MAX_RECORDS` (altium-pcbdoc/src/fonts.rs:39); `MAX_NAME_BYTES` (altium-pcbdoc/src/fonts.rs:43); `MAX_FONT_NOTES` (altium-pcbdoc/src/fonts.rs:45); shared inflated budget `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); text records `MAX_RECORDS` (altium-pcbdoc/src/texts.rs:67) |
| <a id="L09"></a>L09 | `altium-pcbdoc/lib.rs` | `MAX_ENTRIES` (altium-pcbdoc/src/lib.rs:46); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); record helpers enforce their own limits before returning collections |
| <a id="L10"></a>L10 | `altium-pcbdoc/mask.rs` | `MAX_RULE_FIELDS` and `MAX_ALL_RULE_FIELDS` (altium-pcbdoc/src/planes.rs); `MAX_RULES` (altium-pcbdoc/src/planes.rs:69); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L11"></a>L11 | `altium-pcbdoc/models.rs` | `MAX_RECORDS` (altium-pcbdoc/src/models.rs:133); `MAX_VERTICES` (altium-pcbdoc/src/models.rs:134); `MAX_NAMED_PARTS` (altium-pcbdoc/src/models.rs:300); aggregate decompression budget `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L12"></a>L12 | `altium-pcbdoc/planes.rs` | `MAX_RULE_FIELDS` and `MAX_ALL_RULE_FIELDS` (altium-pcbdoc/src/planes.rs); `MAX_OUTLINE_CORNERS` (altium-pcbdoc/src/planes.rs); `MAX_RULES` (altium-pcbdoc/src/planes.rs:69); `MAX_RECORDS` (altium-pcbdoc/src/copper.rs:211); `MAX_LAYER_NUMBER` (altium-pcbdoc/src/copper.rs:213); `MAX_VERTICES` (altium-pcbdoc/src/board.rs:50); flattening ≤72 samples per segment at altium-pcbdoc/src/planes.rs:595 |
| <a id="L13"></a>L13 | `altium-pcbdoc/privacy.rs` | `MAX_ENTRIES` (altium-pcbdoc/src/privacy.rs:50); `MAX_FINDINGS` (altium-pcbdoc/src/privacy.rs:42); `MAX_SHOWN` (altium-pcbdoc/src/privacy.rs:46); `MAX_NAME_TABLE_TEXT` (altium-pcbdoc/src/privacy.rs:231); packed and aggregate inflated budgets `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L14"></a>L14 | `altium-pcbdoc/project.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_SECTIONS` (altium-pcbdoc/src/project.rs:36); `MAX_PARAMETER_VALUE` (altium-pcbdoc/src/project.rs:40) |
| <a id="L15"></a>L15 | `altium-pcbdoc/shape_based.rs` | `MAX_ITEMS` (altium-pcbdoc/src/shape_based.rs:37); checked record framing at altium-pcbdoc/src/shape_based.rs:86 |
| <a id="L16"></a>L16 | `altium-pcbdoc/special_strings.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_EXPANDED_TEXT` (altium-pcbdoc/src/special_strings.rs:57); `MAX_NAMES` (altium-pcbdoc/src/special_strings.rs:60); checked append at altium-pcbdoc/src/special_strings.rs:196 |
| <a id="L17"></a>L17 | `altium-pcbdoc/texts.rs` | `MAX_RECORDS` (altium-pcbdoc/src/texts.rs:67); layer indices are u8; `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L18"></a>L18 | `kicad-pcb/reader.rs` | `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13); input bytes `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L19"></a>L19 | `kicad-pcb/reader/layer_list.rs` | `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13); input bytes `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L20"></a>L20 | `kicad-pcb/stackup.rs` | `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13); input bytes `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L21"></a>L21 | `kicad-sexpr/lib.rs` | `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13); input bytes `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L22"></a>L22 | `kicad-pcb/barcode.rs` | 4096 text bytes at kicad-pcb/src/barcode.rs:40; versions 1–40 at kicad-pcb/src/barcode.rs:93; grid ≤177 × 177; three mode costs per substring; eight masks |
| <a id="L23"></a>L23 | `kicad-pcb/embedded_models.rs` | `MAX_FILES` (kicad-pcb/src/embedded_models.rs:19); `MAX_TOTAL` (kicad-pcb/src/embedded_models.rs:21); `MAX_PACKED` (kicad-pcb/src/fonts.rs:22); `MAX_WINDOW` (kicad-pcb/src/fonts.rs:27) |
| <a id="L24"></a>L24 | `kicad-pcb/fonts.rs` | `MAX_FILES` (kicad-pcb/src/fonts.rs:20); `MAX_PACKED` (kicad-pcb/src/fonts.rs:22); `MAX_TOTAL` (kicad-pcb/src/fonts.rs:25); `MAX_WINDOW` (kicad-pcb/src/fonts.rs:27); table/name scans capped to 256/512 at kicad-pcb/src/fonts.rs:229 and kicad-pcb/src/fonts.rs:246 |
| <a id="L25"></a>L25 | `kicad-pcb/geom.rs` | `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13); `MAX_FILL_LOOPS` (kicad-pcb/src/geom.rs:285); `MAX_FILL_POINTS` (kicad-pcb/src/geom.rs:323); `MAX_FILL_TESTS` (kicad-pcb/src/geom.rs:326); Bezier loop ≤4096 at kicad-pcb/src/geom.rs:554; fallback depth 12 at kicad-pcb/src/geom.rs:624 |
| <a id="L26"></a>L26 | `kicad-pcb/outline.rs` | `MAX_PIECES` (kicad-pcb/src/outline.rs:8); used flags prevent revisiting pieces; polygon helper copies only parsed/bounded points from `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13) |
| <a id="L27"></a>L27 | `kicad-pcb/padshape.rs` | `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13); fixed rectangle/chamfer loops have four sides; custom primitives kicad-pcb/src/reader.rs:2048 |
| <a id="L28"></a>L28 | `kicad-pcb/text_vars.rs` | `MAX_DEPTH` (kicad-pcb/src/text_vars.rs:34); `MAX_LEN` (kicad-pcb/src/text_vars.rs:37); `MAX_NAMES` (kicad-pcb/src/text_vars.rs:40); original strings and names from `MAX_NODES` (kicad-sexpr/src/lib.rs:11); `MAX_DEPTH` (kicad-sexpr/src/lib.rs:8); `MAX_TOKEN_BYTES` (kicad-sexpr/src/lib.rs:13) |
| <a id="L29"></a>L29 | `gerber/aperture.rs` | `MAX_MACRO_WORDS` (gerber/src/aperture.rs:11); `MAX_EXPRESSION_DEPTH` (gerber/src/aperture.rs:15); `MAX_EXPRESSION_OPERATORS` (gerber/src/aperture.rs:18); `MAX_OUTLINE_VERTICES` (gerber/src/aperture.rs:20); `MAX_VARIABLE` (gerber/src/aperture.rs:22); `MAX_MACRO_SEGMENTS` (gerber/src/aperture.rs:13); `MAX_MOIRE_RINGS` (gerber/src/aperture.rs:24); moire ring behavior belongs to the separate first pass |
| <a id="L30"></a>L30 | `gerber/component.rs` | `MAX_PAD_CHECKS` (gerber/src/component.rs:21); `MAX_UNREAD_NAMES` (gerber/src/component.rs:23); `MAX_COMPONENTS` (gerber/src/layer.rs:41); objects `MAX_OBJECTS` (gerber/src/layer.rs:17) |
| <a id="L31"></a>L31 | `gerber/drill.rs` | `MAX_HOLES` (gerber/src/drill.rs:8); `MAX_TOOLS` (gerber/src/drill.rs:10); coordinate format digits 1–7 each at gerber/src/drill.rs:312; total file bytes `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L32"></a>L32 | `gerber/layer.rs` | `MAX_EXTENDED` (gerber/src/layer.rs:25); `MAX_NESTING` (gerber/src/layer.rs:27); `MAX_OBJECTS` (gerber/src/layer.rs:17); `MAX_SEGMENTS` (gerber/src/layer.rs:19); `MAX_APERTURE_SEGMENTS` (gerber/src/layer.rs:21); `MAX_FLATTENED_POINTS` (gerber/src/layer.rs:23); `MAX_APERTURES` (gerber/src/layer.rs:31); `MAX_ATTRIBUTES` (gerber/src/layer.rs:33); `MAX_ATTRIBUTE_NAME` (gerber/src/layer.rs:35); `MAX_ATTRIBUTE_VALUE` (gerber/src/layer.rs:37); `MAX_ATTRIBUTE_FIELDS` (gerber/src/layer.rs:39); `MAX_DIGITS` (gerber/src/layer.rs:29); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31) |
| <a id="L33"></a>L33 | `gerber/lib.rs` | `MAX_SET_FILES` (gerber/src/lib.rs:47); aggregate `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); layer parser object limits; at most 1000 generated copper layers at gerber/src/assemble.rs:576 |
| <a id="L34"></a>L34 | `gerber/shape.rs` | `MAX_OBJECTS` (gerber/src/layer.rs:17); `MAX_SEGMENTS` (gerber/src/layer.rs:19); `MAX_ARC_PIECES` (gerber/src/shape.rs:18); `MAX_BOOLEAN_POINTS` (gerber/src/shape.rs:20); polygon unions check tessellation before allocation and results before reuse |
| <a id="L35"></a>L35 | `gerber/assemble.rs` | `MAX_SET_FILES` (gerber/src/lib.rs:47); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_OBJECTS` (gerber/src/layer.rs:17); `MAX_SEGMENTS` (gerber/src/layer.rs:19); `MAX_OVERLAP_CHECKS` (gerber/src/assemble.rs:21); `MAX_SQUARE_CHECKS` (gerber/src/assemble.rs:32); copper layers ≤1000 at gerber/src/assemble.rs:576; `MAX_BOOLEAN_POINTS` (gerber/src/shape.rs:20) |
| <a id="L36"></a>L36 | `gerber/job.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); nesting preflight belongs to the separate first-pass branch; no duplicate guard here |
| <a id="L37"></a>L37 | `tscircuit-json/lib.rs` | `MAX_JSON_DEPTH` (board-model/src/input_limits.rs:5); `MAX_JSON_VALUES` (board-model/src/input_limits.rs:6); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_ELEMENTS` (tscircuit-json/src/lib.rs:34); `MAX_POINTS` (tscircuit-json/src/lib.rs:36); `MAX_LAYERS` (tscircuit-json/src/lib.rs:38); `MAX_TEXT_STROKES` (tscircuit-json/src/lib.rs:42); `MAX_TEXT_CHARS` (tscircuit-json/src/lib.rs:44); `MAX_LISTED_ERRORS` (tscircuit-json/src/lib.rs:40); parent walk ≤64 at tscircuit-json/src/lib.rs:258; `MAX_PART_MODELS` (64) models of one part, the rest counted in a note |
| <a id="L38"></a>L38 | `tscircuit-json/layer_list.rs` | `MAX_JSON_DEPTH` (board-model/src/input_limits.rs:5); `MAX_JSON_VALUES` (board-model/src/input_limits.rs:6); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_ELEMENTS` (tscircuit-json/src/lib.rs:34); `MAX_POINTS` (tscircuit-json/src/lib.rs:36); `MAX_LAYERS` (tscircuit-json/src/lib.rs:38); `MAX_TEXT_STROKES` (tscircuit-json/src/lib.rs:42); `MAX_TEXT_CHARS` (tscircuit-json/src/lib.rs:44); `MAX_LISTED_ERRORS` (tscircuit-json/src/lib.rs:40); parent walk ≤64 at tscircuit-json/src/lib.rs:258 |
| <a id="L39"></a>L39 | `tscircuit-json/mapping.rs` | `MAX_JSON_DEPTH` (board-model/src/input_limits.rs:5); `MAX_JSON_VALUES` (board-model/src/input_limits.rs:6); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_ELEMENTS` (tscircuit-json/src/lib.rs:34); `MAX_POINTS` (tscircuit-json/src/lib.rs:36); `MAX_LAYERS` (tscircuit-json/src/lib.rs:38); `MAX_TEXT_STROKES` (tscircuit-json/src/lib.rs:42); `MAX_TEXT_CHARS` (tscircuit-json/src/lib.rs:44); `MAX_LISTED_ERRORS` (tscircuit-json/src/lib.rs:40); parent walk ≤64 at tscircuit-json/src/lib.rs:258 |
| <a id="L40"></a>L40 | `tscircuit-json/loss.rs` | `MAX_JSON_DEPTH` (board-model/src/input_limits.rs:5); `MAX_JSON_VALUES` (board-model/src/input_limits.rs:6); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_ELEMENTS` (tscircuit-json/src/lib.rs:34); `MAX_POINTS` (tscircuit-json/src/lib.rs:36); `MAX_LAYERS` (tscircuit-json/src/lib.rs:38); `MAX_TEXT_STROKES` (tscircuit-json/src/lib.rs:42); `MAX_TEXT_CHARS` (tscircuit-json/src/lib.rs:44); `MAX_LISTED_ERRORS` (tscircuit-json/src/lib.rs:40); parent walk ≤64 at tscircuit-json/src/lib.rs:258 |
| <a id="L41"></a>L41 | `tscircuit-json/nets.rs` | `MAX_JSON_DEPTH` (board-model/src/input_limits.rs:5); `MAX_JSON_VALUES` (board-model/src/input_limits.rs:6); `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); `MAX_ELEMENTS` (tscircuit-json/src/lib.rs:34); `MAX_POINTS` (tscircuit-json/src/lib.rs:36); `MAX_LAYERS` (tscircuit-json/src/lib.rs:38); `MAX_TEXT_STROKES` (tscircuit-json/src/lib.rs:42); `MAX_TEXT_CHARS` (tscircuit-json/src/lib.rs:44); `MAX_LISTED_ERRORS` (tscircuit-json/src/lib.rs:40); parent walk ≤64 at tscircuit-json/src/lib.rs:258 |
| <a id="L42"></a>L42 | `eagle-brd/lib.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); XML elements ≤2,000,000/depth 64 at eagle-brd/src/lib.rs:284; attributes ≤128/value 64 KiB at eagle-brd/src/lib.rs:293; `LIMIT` (eagle-brd/src/copper.rs:5); silk work ≤200,000 and mask edges ≤400,000 at eagle-brd/src/silk.rs:253 / eagle-brd/src/silk.rs:276 |
| <a id="L43"></a>L43 | `eagle-brd/layers.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); XML elements ≤2,000,000/depth 64 at eagle-brd/src/lib.rs:284; attributes ≤128/value 64 KiB at eagle-brd/src/lib.rs:293; `LIMIT` (eagle-brd/src/copper.rs:5); silk work ≤200,000 and mask edges ≤400,000 at eagle-brd/src/silk.rs:253 / eagle-brd/src/silk.rs:276 |
| <a id="L44"></a>L44 | `eagle-brd/mapping.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); XML elements ≤2,000,000/depth 64 at eagle-brd/src/lib.rs:284; attributes ≤128/value 64 KiB at eagle-brd/src/lib.rs:293; `LIMIT` (eagle-brd/src/copper.rs:5); silk work ≤200,000 and mask edges ≤400,000 at eagle-brd/src/silk.rs:253 / eagle-brd/src/silk.rs:276 |
| <a id="L45"></a>L45 | `eagle-brd/copper.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); XML elements ≤2,000,000/depth 64 at eagle-brd/src/lib.rs:284; attributes ≤128/value 64 KiB at eagle-brd/src/lib.rs:293; `LIMIT` (eagle-brd/src/copper.rs:5); silk work ≤200,000 and mask edges ≤400,000 at eagle-brd/src/silk.rs:253 / eagle-brd/src/silk.rs:276 |
| <a id="L46"></a>L46 | `eagle-brd/silk.rs` | `MAX_INPUT_BYTES` (board-model/src/lib.rs:31); XML elements ≤2,000,000/depth 64 at eagle-brd/src/lib.rs:284; attributes ≤128/value 64 KiB at eagle-brd/src/lib.rs:293; `LIMIT` (eagle-brd/src/copper.rs:5); silk work ≤200,000 and mask edges ≤400,000 at eagle-brd/src/silk.rs:253 / eagle-brd/src/silk.rs:276 |
| <a id="L47"></a>L47 | `eagle-brd/pour.rs` | `VERTICES` (eagle-brd/src/pour.rs:10); `OPERATIONS` (eagle-brd/src/pour.rs:11); `TOTAL_VERTICES` (eagle-brd/src/pour.rs:13); 10,000 arc samples at eagle-brd/src/pour.rs:83; 5000 semicircle steps at eagle-brd/src/pour.rs:146; 256 pours at eagle-brd/src/pour.rs:627; the comparisons of wide parts with pieces that look for a zone's necks share one `COMPARISONS` budget, and a zone past it keeps the polygon's edge width |
| <a id="L48"></a>L48 | `odbpp/lib.rs` | `MAX_INFO_BYTES` (odbpp/src/lib.rs:37); `MAX_MATRIX_BYTES` (odbpp/src/lib.rs:39); `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_TREE_ENTRIES` (odbpp/src/lib.rs:45); `COUNT_HEAD_BYTES` (odbpp/src/lib.rs:47); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7) |
| <a id="L49"></a>L49 | `odbpp/info.rs` | `MAX_INFO_BYTES` (odbpp/src/lib.rs:37); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_INFO_LINES` (odbpp/src/info.rs:6); `MAX_VALUE_CHARS` (odbpp/src/info.rs:8) |
| <a id="L50"></a>L50 | `odbpp/matrix.rs` | `MAX_MATRIX_BYTES` (odbpp/src/lib.rs:39); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_KEYS_PER_BLOCK` (odbpp/src/matrix.rs:9) |
| <a id="L51"></a>L51 | `odbpp/copper.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_RECORDS` (odbpp/src/copper.rs:13); `MAX_POINTS` (odbpp/src/copper.rs:14); `MAX_CONTOURS` (odbpp/src/copper.rs:15); `MAX_SYMBOLS` (odbpp/src/copper.rs:17); `MAX_NET_FEATURES` (odbpp/src/copper.rs:19); `MAX_HOLE_TESTS` (odbpp/src/copper.rs:22); `MAX_NET_NAME_BYTES` (odbpp/src/lib.rs:52) |
| <a id="L52"></a>L52 | `odbpp/drills.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); 4096 tools at odbpp/src/drills.rs:100; 100,000 combined hits at odbpp/src/drills.rs:239; via pad records from `MAX_RECORDS` (odbpp/src/copper.rs:13); neighboring-cell scan has nine cells; bucket scans ≤the finite parsed record count; `MAX_PAD_TESTS` (odbpp/src/drills.rs:14); `MAX_NET_NAME_BYTES` (odbpp/src/lib.rs:52) |
| <a id="L53"></a>L53 | `odbpp/outline.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_CONTOURS` (odbpp/src/outline.rs:9); `MAX_POINTS` (odbpp/src/outline.rs:10); `MAX_EDGES` (odbpp/src/outline.rs:11); `MAX_SYMBOLS` (odbpp/src/outline.rs:12); chaining consumes a pending edge each iteration; `MAX_MATCH_TESTS` (odbpp/src/outline.rs:15) |
| <a id="L54"></a>L54 | `odbpp/parts.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `LIMIT` (odbpp/src/parts.rs:5); strings ≤`MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_PART_NAME_BYTES` (odbpp/src/lib.rs:54) |
| <a id="L55"></a>L55 | `odbpp/mask.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_PER_CELL` (odbpp/src/mask.rs:17); `MAX_CANDIDATES` (odbpp/src/mask.rs:19); ≤1,000,000 openings and ≤2,000,000 unders at odbpp/src/mask.rs:224 / odbpp/src/mask.rs:316 |
| <a id="L56"></a>L56 | `odbpp/paste.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_OPENINGS` (odbpp/src/paste.rs:9); `MAX_RECORDS` (odbpp/src/copper.rs:13) |
| <a id="L57"></a>L57 | `odbpp/protection.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_RECORDS` (odbpp/src/copper.rs:13) per feature file; nine cells per feature; vias looked at ≤`MAX_VIA_TESTS`; `MAX_VIA_TESTS` (odbpp/src/protection.rs:7) |
| <a id="L58"></a>L58 | `odbpp/silk.rs` | `MAX_FEATURE_BYTES` (odbpp/src/lib.rs:41); `MAX_LINE_BYTES` (odbpp/src/lib.rs:43); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_STEPS` (odbpp/src/matrix.rs:7); `MAX_RECORDS` (odbpp/src/copper.rs:13); `MAX_SHOWN_SET` (odbpp/src/silk.rs:198); `SHOWN_TEXTS` (odbpp/src/silk.rs:10); `SHOWN_CHARS` (odbpp/src/silk.rs:12); `MAX_PART_NAME_BYTES` (odbpp/src/lib.rs:54) |
| <a id="L59"></a>L59 | `odbpp/stack.rs` | `MAX_ATTRLIST_BYTES` (odbpp/src/stack.rs:8); `MAX_ATTRIBUTES` (odbpp/src/stack.rs:12); `MAX_LAYERS` (odbpp/src/matrix.rs:8); `MAX_KEYS_PER_BLOCK` (odbpp/src/matrix.rs:9) |
| <a id="L60"></a>L60 | `ipc2581/lib.rs` | XML bytes ≤128 MiB at ipc2581/src/lib.rs:294; events ≤4,000,000/token ≤1 MiB at ipc2581/src/lib.rs:322; depth ≤64 at ipc2581/src/lib.rs:328; `MAX_EXACT_EDGES` (ipc2581/src/lib.rs:10); `MAX_OUTLINE_WORK` (ipc2581/src/lib.rs:12); ≤4096 profile contours/400,000 points at ipc2581/src/lib.rs:373 / ipc2581/src/lib.rs:385; 100,000 layer/stack rows at ipc2581/src/lib.rs:392; `MAX_NAME_BYTES` (ipc2581/src/lib.rs:15) |
| <a id="L61"></a>L61 | `ipc2581/layers.rs` | XML bytes ≤128 MiB at ipc2581/src/lib.rs:294; events ≤4,000,000/token ≤1 MiB at ipc2581/src/lib.rs:322; depth ≤64 at ipc2581/src/lib.rs:328 (first read completes before inventory); layers ≤100,000; shape counts use checked_add at ipc2581/src/layers.rs:83 |
| <a id="L62"></a>L62 | `ipc2581/parts.rs` | XML bytes ≤128 MiB at ipc2581/src/lib.rs:294; events ≤4,000,000/token ≤1 MiB at ipc2581/src/lib.rs:322; depth ≤64 at ipc2581/src/lib.rs:328 (first read completes first); 100,000 components/BOM entries at ipc2581/src/parts.rs:58 / ipc2581/src/parts.rs:133; 1,000,000 pin joins at ipc2581/src/parts.rs:178; `MAX_COPIED_VALUE_BYTES` (ipc2581/src/parts.rs:6) |
| <a id="L63"></a>L63 | `ipc2581/copper.rs` | XML bytes ≤128 MiB at ipc2581/src/lib.rs:294; events ≤4,000,000/token ≤1 MiB at ipc2581/src/lib.rs:322; depth ≤64 at ipc2581/src/lib.rs:328 (first read completes first); 400,000 primitive/contour points at ipc2581/src/copper.rs:130; 4096 contours at ipc2581/src/copper.rs:341; `MAX_PADS` (ipc2581/src/copper.rs:29); `MAX_HOLES` (ipc2581/src/copper.rs:31); 1,000,000 emitted objects at ipc2581/src/copper.rs:432; 300,000 definitions/1,000,000 references at ipc2581/src/copper.rs:715 / ipc2581/src/copper.rs:742; 64 entries per mask bucket at ipc2581/src/copper.rs:948; `MAX_COPIED_NAME_BYTES` (ipc2581/src/copper.rs:22); `MAX_ENTRY_NAME_BYTES` (ipc2581/src/copper.rs:24); `MAX_COPIED_SEGMENTS` (ipc2581/src/copper.rs:26) |
| <a id="L64"></a>L64 | `board-step/lib.rs` | `MAX_SEGMENTS` (board-step/src/lib.rs:25); `MAX_HOLES` (board-step/src/lib.rs:33); `MAX_OPENINGS` (board-step/src/lib.rs:29); `MAX_BOARD_ITEMS` (board-step/src/lib.rs:31); `MAX_TUBES` (board-step/src/lib.rs:35); `MAX_SOLIDS` (board-step/src/lib.rs:2532); `MAX_PRISM_POINTS` (board-step/src/lib.rs:289); `MAX_MERGED_HOLES` (board-step/src/lib.rs:747); `MAX_UNION_EDGES` (board-step/src/lib.rs:749); `MAX_STEP_TEXT_BYTES` (board-step/src/lib.rs:27); arc sampling ≤72 at board-step/src/lib.rs:271; line densification `MAX_DENSE_PER_LINE` (board-step/src/lib.rs:695); assembly is iterative; fixed sphere topology |
| <a id="L65"></a>L65 | `board-step/mesh.rs` | `MAX_STEP_TEXT_BYTES` (board-step/src/lib.rs:27); faces ≤100,000 at board-step/src/mesh.rs:16; total corners ≤600,000 at board-step/src/mesh.rs:22; ≤256 corners/face at board-step/src/mesh.rs:32; vertices ≤100,000 at board-step/src/mesh.rs:43; each face visited once; adjacency linear in edge uses |
| <a id="L66"></a>L66 | `board-step/notch.rs` | `MAX_NOTCH_EDGES` (board-step/src/notch.rs:4); primitives give at most six candidates; intersection recursion swaps arc/line once; `MAX_SEGMENTS` (board-step/src/lib.rs:25) for unclipped contour containment |
| <a id="L67"></a>L67 | `board-step/union.rs` | `MAX_MERGED_HOLES` (board-step/src/lib.rs:747); `MAX_UNION_EDGES` (board-step/src/lib.rs:749); intersection recursion swaps arc/line once; boundaries consume pending pieces |
| <a id="L68"></a>L68 | `board-step/polyhedron.rs` | `MAX_SHAPES` (board-step/src/polyhedron.rs:16); `MAX_FACES` (board-step/src/polyhedron.rs:10); `MAX_FACE_CORNERS` (board-step/src/polyhedron.rs:14); `MAX_PITS` (board-step/src/polyhedron.rs:12); `MAX_STEP_TEXT_BYTES` (board-step/src/lib.rs:27) |

### altium-pcbdoc

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `appearance.rs:base64` (altium-pcbdoc/src/appearance.rs:104) | Packed stack bytes; inflated XML layers | Bounded: [L01](#L01) |
| `appearance.rs:finishes` (altium-pcbdoc/src/appearance.rs:130) | Packed stack bytes; inflated XML layers | Bounded: [L01](#L01) |
| `board.rs:closed_polygon` (altium-pcbdoc/src/board.rs:342) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:contour` (altium-pcbdoc/src/board.rs:254) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:parse` (altium-pcbdoc/src/board.rs:70) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:region_holes` (altium-pcbdoc/src/board.rs:572) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:region_points` (altium-pcbdoc/src/board.rs:593) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:regions` (altium-pcbdoc/src/board.rs:456) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:stack_thickness` (altium-pcbdoc/src/board.rs:365) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `board.rs:vertex_contour` (altium-pcbdoc/src/board.rs:153) | Board properties, vertices, regions, and stack layers | Bounded: [L02](#L02) |
| `components.rs:designator_texts` (altium-pcbdoc/src/components.rs:249) | Framed components, wide strings, and text records | Bounded: [L03](#L03) |
| `components.rs:read` (altium-pcbdoc/src/components.rs:83) | Framed components, wide strings, and text records | Bounded: [L03](#L03) |
| `components.rs:text_records` (altium-pcbdoc/src/components.rs:177) | Framed components, wide strings, and text records | Bounded: [L03](#L03) |
| `components.rs:wide_strings` (altium-pcbdoc/src/components.rs:203) | Framed components, wide strings, and text records | Bounded: [L03](#L03) |
| `container.rs:fixes` (altium-pcbdoc/src/container.rs:49) | FAT sectors and entries per sector | Bounded: [L04](#L04) |
| `container.rs:normalized` (altium-pcbdoc/src/container.rs:33) | FAT sectors and entries per sector | Bounded: [L04](#L04) |
| `copper.rs:apply_mapping` (altium-pcbdoc/src/copper.rs:477) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:arcs` (altium-pcbdoc/src/copper.rs:1291) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:fills` (altium-pcbdoc/src/copper.rs:1461) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:in_stack` (altium-pcbdoc/src/copper.rs:347) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:into_notes` (altium-pcbdoc/src/copper.rs:715) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:keepout_notes` (altium-pcbdoc/src/copper.rs:772) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:kind_words` (altium-pcbdoc/src/copper.rs:307) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:pads` (altium-pcbdoc/src/copper.rs:865) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:records` (altium-pcbdoc/src/copper.rs:1748) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:regions` (altium-pcbdoc/src/copper.rs:1538) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:tracks` (altium-pcbdoc/src/copper.rs:800) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper.rs:vias` (altium-pcbdoc/src/copper.rs:1371) | Framed copper objects, vertices, and layer copies | Bounded: [L06](#L06) |
| `copper/layer_list.rs:complete` (altium-pcbdoc/src/copper/layer_list.rs:213) | Parsed objects times physical layers | Bounded: [L05](#L05) |
| `copper/layer_list.rs:count_vias` (altium-pcbdoc/src/copper/layer_list.rs:64) | Parsed objects times physical layers | Bounded: [L05](#L05) |
| `copper/layer_list.rs:listing` (altium-pcbdoc/src/copper/layer_list.rs:157) | Parsed objects times physical layers | Bounded: [L05](#L05) |
| `copper/layer_list.rs:pad_layers` (altium-pcbdoc/src/copper/layer_list.rs:24) | Parsed objects times physical layers | Bounded: [L05](#L05) |
| `flex.rs:read` (altium-pcbdoc/src/flex.rs:117) | Sub-stack, region, and bending-line counts | Bounded: [L07](#L07) |
| `flex.rs:region` (altium-pcbdoc/src/flex.rs:164) | Sub-stack, region, and bending-line counts | Bounded: [L07](#L07) |
| `flex.rs:sub_stacks` (altium-pcbdoc/src/flex.rs:53) | Sub-stack, region, and bending-line counts | Bounded: [L07](#L07) |
| `fonts.rs:read_within` (altium-pcbdoc/src/fonts.rs:125) | Font records, names, decompressed bytes, and text assignments | Bounded: [L08](#L08) |
| `fonts.rs:records` (altium-pcbdoc/src/fonts.rs:49) | Font records, names, decompressed bytes, and text assignments | Bounded: [L08](#L08) |
| `lib.rs:container_path` (altium-pcbdoc/src/lib.rs:92) | Compound streams; parsed board records; fixed stream lists | Bounded: [L09](#L09) |
| `lib.rs:count_objects` (altium-pcbdoc/src/lib.rs:514) | Compound streams; parsed board records; fixed stream lists | Bounded: [L09](#L09) |
| `lib.rs:list_streams` (altium-pcbdoc/src/lib.rs:58) | Compound streams; parsed board records; fixed stream lists | Bounded: [L09](#L09) |
| `lib.rs:read_mapped` (altium-pcbdoc/src/lib.rs:183) | Compound streams; parsed board records; fixed stream lists | Bounded: [L09](#L09) |
| `lib.rs:read_stream` (altium-pcbdoc/src/lib.rs:586) | Compound streams; parsed board records; fixed stream lists | Bounded: [L09](#L09) |
| `mask.rs:expansion` (altium-pcbdoc/src/mask.rs:20) | Rule records; fixed rule fields | Bounded: [L10](#L10) |
| `models.rs:attach` (altium-pcbdoc/src/models.rs:213) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:checksum` (altium-pcbdoc/src/models.rs:747) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:linked_models` (altium-pcbdoc/src/models.rs:363) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:model_streams` (altium-pcbdoc/src/models.rs:344) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:outline` (altium-pcbdoc/src/models.rs:842) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:records` (altium-pcbdoc/src/models.rs:888) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:unpack_within` (altium-pcbdoc/src/models.rs:394) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `models.rs:unread_note` (altium-pcbdoc/src/models.rs:305) | Body/model records, vertices, users, and decompressed model bytes | Bounded: [L11](#L11) |
| `planes.rs:contains` (altium-pcbdoc/src/planes.rs:707) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:flatten` (altium-pcbdoc/src/planes.rs:581) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:grown` (altium-pcbdoc/src/planes.rs:611) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:read` (altium-pcbdoc/src/planes.rs:325) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:relief` (altium-pcbdoc/src/planes.rs:535) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:round` (altium-pcbdoc/src/planes.rs:629) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:rule_records` (altium-pcbdoc/src/planes.rs:285) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `planes.rs:rules` (altium-pcbdoc/src/planes.rs:151) | Rules, plane layers, drill joins, and expanded contour edges | Bounded: [L12](#L12) |
| `privacy.rs:check` (altium-pcbdoc/src/privacy.rs:116) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:check_fonts` (altium-pcbdoc/src/privacy.rs:237) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:check_project` (altium-pcbdoc/src/privacy.rs:178) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:check_stacks` (altium-pcbdoc/src/privacy.rs:409) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:check_texts` (altium-pcbdoc/src/privacy.rs:334) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:check_watched` (altium-pcbdoc/src/privacy.rs:356) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:check_within` (altium-pcbdoc/src/privacy.rs:120) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:decode_references` (altium-pcbdoc/src/privacy.rs:486) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:find_all` (altium-pcbdoc/src/privacy.rs:389) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:shorten` (altium-pcbdoc/src/privacy.rs:553) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:text_runs` (altium-pcbdoc/src/privacy.rs:571) | Streams, text runs, findings, and decoded metadata bytes | Bounded: [L13](#L13) |
| `privacy.rs:truetype_names` (altium-pcbdoc/src/privacy.rs:279) | u16 table and record counts (≤65,535), and MAX_NAME_TABLE_TEXT aggregate string bytes. | Bounded: [L13](#L13) |
| `project.rs:read` (altium-pcbdoc/src/project.rs:59) | Project lines, sections, parameters, and variant joins | Bounded: [L14](#L14) |
| `project.rs:variant` (altium-pcbdoc/src/project.rs:156) | Project lines, sections, parameters, and variant joins | Bounded: [L14](#L14) |
| `shape_based.rs:same_record` (altium-pcbdoc/src/shape_based.rs:75) | Compared records and counted outline vertices | Bounded: [L15](#L15) |
| `shape_based.rs:split` (altium-pcbdoc/src/shape_based.rs:56) | Compared records and counted outline vertices | Bounded: [L15](#L15) |
| `special_strings.rs:append` (altium-pcbdoc/src/special_strings.rs:196) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `special_strings.rs:quoted` (altium-pcbdoc/src/special_strings.rs:205) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `special_strings.rs:quoted_names` (altium-pcbdoc/src/special_strings.rs:242) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `special_strings.rs:resolve_texts` (altium-pcbdoc/src/special_strings.rs:69) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `special_strings.rs:resolve_within` (altium-pcbdoc/src/special_strings.rs:73) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `special_strings.rs:substitute` (altium-pcbdoc/src/special_strings.rs:176) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `special_strings.rs:unquoted` (altium-pcbdoc/src/special_strings.rs:259) | Original text and parameter names; generated substitutions | Bounded: [L16](#L16) |
| `texts.rs:read` (altium-pcbdoc/src/texts.rs:108) | Text records, visible layers, and diagnostic names | Bounded: [L17](#L17) |
| `texts.rs:shown_layers` (altium-pcbdoc/src/texts.rs:295) | Text records, visible layers, and diagnostic names | Bounded: [L17](#L17) |

### kicad-pcb

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `barcode.rs:encode` (kicad-pcb/src/barcode.rs:89) | QR text segmentation, versions, masks, and modules | Bounded: [L22](#L22) |
| `barcode.rs:mask_penalty` (kicad-pcb/src/barcode.rs:192) | QR text segmentation, versions, masks, and modules | Bounded: [L22](#L22) |
| `barcode.rs:read` (kicad-pcb/src/barcode.rs:19) | QR text segmentation, versions, masks, and modules | Bounded: [L22](#L22) |
| `barcode.rs:segments` (kicad-pcb/src/barcode.rs:129) | QR text segmentation, versions, masks, and modules | Bounded: [L22](#L22) |
| `embedded_models.rs:read` (kicad-pcb/src/embedded_models.rs:34) | Embedded file list and decompressed model bytes | Bounded: [L23](#L23) |
| `fonts.rs:base64` (kicad-pcb/src/fonts.rs:184) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `fonts.rs:check_frame` (kicad-pcb/src/fonts.rs:144) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `fonts.rs:describe` (kicad-pcb/src/fonts.rs:278) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `fonts.rs:name_of` (kicad-pcb/src/fonts.rs:242) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `fonts.rs:read` (kicad-pcb/src/fonts.rs:46) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `fonts.rs:table` (kicad-pcb/src/fonts.rs:227) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `fonts.rs:unpack` (kicad-pcb/src/fonts.rs:109) | Embedded fonts, packed bytes, inflated bytes, window, and font name tables | Bounded: [L24](#L24) |
| `geom.rs:bezier` (kicad-pcb/src/geom.rs:524) | At most 4096 adaptive steps; fallback uses depth-12 subdivision. | Bounded: [L25](#L25) |
| `geom.rs:bezier_bounded` (kicad-pcb/src/geom.rs:595) | Binary subdivision depth ≤12; at most 4096 emitted segments and 13 pending stack frames. | Bounded: [L25](#L25) |
| `geom.rs:inside` (kicad-pcb/src/geom.rs:297) | Parsed points, fill contours, containment work, and Bezier subdivisions | Bounded: [L25](#L25) |
| `geom.rs:point_bounds` (kicad-pcb/src/geom.rs:331) | Parsed points, fill contours, containment work, and Bezier subdivisions | Bounded: [L25](#L25) |
| `geom.rs:pts_contour` (kicad-pcb/src/geom.rs:227) | Parsed points, fill contours, containment work, and Bezier subdivisions | Bounded: [L25](#L25) |
| `geom.rs:split_fill` (kicad-pcb/src/geom.rs:362) | Parsed points, fill contours, containment work, and Bezier subdivisions | Bounded: [L25](#L25) |
| `outline.rs:join` (kicad-pcb/src/outline.rs:24) | Outline pieces, used flags, chaining, and containment scans | Bounded: [L26](#L26) |
| `outline.rs:polygon` (kicad-pcb/src/outline.rs:107) | Outline pieces, used flags, chaining, and containment scans | Bounded: [L26](#L26) |
| `padshape.rs:arc_stroke` (kicad-pcb/src/padshape.rs:291) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `padshape.rs:from_names` (kicad-pcb/src/padshape.rs:23) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `padshape.rs:join` (kicad-pcb/src/padshape.rs:48) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `padshape.rs:polygon` (kicad-pcb/src/padshape.rs:132) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `padshape.rs:pts_contour` (kicad-pcb/src/padshape.rs:233) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `padshape.rs:rounded_chamfered_rect` (kicad-pcb/src/padshape.rs:75) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `padshape.rs:stroke` (kicad-pcb/src/padshape.rs:397) | Fixed primitive corners and parsed custom-pad vertices | Bounded: [L27](#L27) |
| `reader.rs:audit_metadata` (kicad-pcb/src/reader.rs:89) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:barcode` (kicad-pcb/src/reader.rs:968) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:board_variants` (kicad-pcb/src/reader.rs:2861) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:copper_edge` (kicad-pcb/src/reader.rs:784) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:custom_pad` (kicad-pcb/src/reader.rs:2046) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:footprint` (kicad-pcb/src/reader.rs:1693) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:footprint_variants` (kicad-pcb/src/reader.rs:1880) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:mask_shape` (kicad-pcb/src/reader.rs:704) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:pad` (kicad-pcb/src/reader.rs:2292) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:read` (kicad-pcb/src/reader.rs:2927) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:read_layers` (kicad-pcb/src/reader.rs:2678) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:read_stack` (kicad-pcb/src/reader.rs:2707) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:shown_layer_names` (kicad-pcb/src/reader.rs:2526) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:silk_shape` (kicad-pcb/src/reader.rs:556) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:table` (kicad-pcb/src/reader.rs:1084) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:title_block_variables` (kicad-pcb/src/reader.rs:2545) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader.rs:zone` (kicad-pcb/src/reader.rs:1615) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L18](#L18) |
| `reader/layer_list.rs:complete` (kicad-pcb/src/reader/layer_list.rs:117) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L19](#L19) |
| `reader/layer_list.rs:count` (kicad-pcb/src/reader/layer_list.rs:170) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L19](#L19) |
| `reader/layer_list.rs:list` (kicad-pcb/src/reader/layer_list.rs:19) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L19](#L19) |
| `lib.rs:limit_numbers` (kicad-sexpr/src/lib.rs:118) | Recursive walk/destruction of parser nodes; MAX_DEPTH bounds stack use. | Bounded: [L21](#L21) |
| `lib.rs:parse_limited` (kicad-sexpr/src/lib.rs:161) | Tokens, list nesting, parser nodes, and recursive numeric walk | Bounded: [L21](#L21) |
| `sexpr.rs:push_token` (kicad-sexpr/src/lib.rs:153) | Tokens, list nesting, parser nodes, and recursive numeric walk | Bounded: [L21](#L21) |
| `stackup.rs:fields` (kicad-pcb/src/stackup.rs:39) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L20](#L20) |
| `stackup.rs:read` (kicad-pcb/src/stackup.rs:72) | S-expression children, layer lists, and emitted objects; nested joins use products of these counts | Bounded: [L20](#L20) |
| `text_vars.rs:expand` (kicad-pcb/src/text_vars.rs:149) | Substitution nesting, generated strings, and diagnostic names | Bounded: [L28](#L28) |
| `text_vars.rs:notes` (kicad-pcb/src/text_vars.rs:257) | Substitution nesting, generated strings, and diagnostic names | Bounded: [L28](#L28) |
| `text_vars.rs:resolve` (kicad-pcb/src/text_vars.rs:116) | Substitution nesting, generated strings, and diagnostic names | Bounded: [L28](#L28) |

### gerber

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `aperture.rs:expression` (gerber/src/aperture.rs:255) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:factor` (gerber/src/aperture.rs:285) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:instantiate` (gerber/src/aperture.rs:412) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:instantiate_within` (gerber/src/aperture.rs:416) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:parse_macro` (gerber/src/aperture.rs:372) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:primitive` (gerber/src/aperture.rs:489) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:term` (gerber/src/aperture.rs:268) | Macro words, expression trees, primitive vertices, variables, and generated macro geometry | Bounded: [L29](#L29) |
| `aperture.rs:value` (gerber/src/aperture.rs:204) | Expression evaluation/destruction recursion inherits MAX_EXPRESSION_DEPTH and MAX_EXPRESSION_OPERATORS. | Bounded: [L29](#L29) |
| `assemble.rs:add` (gerber/src/assemble.rs:224) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:appearance` (gerber/src/assemble.rs:1254) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:areas_of` (gerber/src/assemble.rs:945) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:filename_function` (gerber/src/assemble.rs:1594) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:hole` (gerber/src/assemble.rs:1516) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:holes` (gerber/src/assemble.rs:1311) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:image` (gerber/src/assemble.rs:963) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:names` (gerber/src/assemble.rs:231) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:new` (gerber/src/assemble.rs:1477) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:notes` (gerber/src/assemble.rs:1557) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:profile` (gerber/src/assemble.rs:1031) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:read_set` (gerber/src/assemble.rs:237) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:region_net` (gerber/src/assemble.rs:920) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:stack` (gerber/src/assemble.rs:1127) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `assemble.rs:stem` (gerber/src/assemble.rs:914) | Files, roles, object images, profile chaining, stack generation, and drill/flash joins | Bounded: [L35](#L35) |
| `component.rs:notes` (gerber/src/component.rs:164) | Component joins, pad overlap tests, and note names | Bounded: [L30](#L30) |
| `component.rs:pads` (gerber/src/component.rs:311) | Component joins, pad overlap tests, and note names | Bounded: [L30](#L30) |
| `component.rs:read` (gerber/src/component.rs:77) | Component joins, pad overlap tests, and note names | Bounded: [L30](#L30) |
| `drill.rs:read` (gerber/src/drill.rs:161) | Drill lines, tools, holes, and fixed coordinate padding | Bounded: [L31](#L31) |
| `job.rs:read` (gerber/src/job.rs:66) | JSON bytes, recursive values, and file-role lists | **unbounded nesting at this base**; excluded first-pass fix; [L36](#L36) |
| `layer.rs:ad` (gerber/src/layer.rs:624) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:attribute` (gerber/src/layer.rs:712) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:close_sr` (gerber/src/layer.rs:836) | Repeat X × Y ≤MAX_OBJECTS; copied objects/segments share Reader counters; frames ≤MAX_NESTING. | Bounded: [L32](#L32) |
| `layer.rs:digits_value` (gerber/src/layer.rs:346) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:end_region` (gerber/src/layer.rs:1333) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:extended` (gerber/src/layer.rs:495) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:finish` (gerber/src/layer.rs:1358) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:flash` (gerber/src/layer.rs:1191) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:hull` (gerber/src/layer.rs:1484) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:pairs` (gerber/src/layer.rs:410) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:push` (gerber/src/layer.rs:447) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:read` (gerber/src/layer.rs:265) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:read_within` (gerber/src/layer.rs:269) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:segment` (gerber/src/layer.rs:1041) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:unescape` (gerber/src/layer.rs:384) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:wide_arc` (gerber/src/layer.rs:1438) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `layer.rs:word` (gerber/src/layer.rs:893) | Commands, attributes, aperture/block expansion, objects, and segments | Bounded: [L32](#L32) |
| `lib.rs:check_set` (gerber/src/lib.rs:103) | Set files, aggregate input bytes, and repeated layer inventory | Bounded: [L33](#L33) |
| `lib.rs:check_set_within` (gerber/src/lib.rs:107) | Set files, aggregate input bytes, and repeated layer inventory | Bounded: [L33](#L33) |
| `lib.rs:read_set_mapped` (gerber/src/lib.rs:342) | Set files, aggregate input bytes, and repeated layer inventory | Bounded: [L33](#L33) |
| `lib.rs:set_layers_mapped` (gerber/src/lib.rs:180) | Set files, aggregate input bytes, and repeated layer inventory | Bounded: [L33](#L33) |
| `shape.rs:check_areas` (gerber/src/shape.rs:596) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:check_multi` (gerber/src/shape.rs:609) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:check_multi_within` (gerber/src/shape.rs:613) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:contour` (gerber/src/shape.rs:389) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:contour_bounds` (gerber/src/shape.rs:100) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:flatten` (gerber/src/shape.rs:429) | Contour segment count × at most MAX_ARC_PIECES samples; boolean callers additionally preflight MAX_BOOLEAN_POINTS. | Bounded: [L34](#L34) |
| `shape.rs:flattened_points` (gerber/src/shape.rs:418) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:from_multi` (gerber/src/shape.rs:578) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:pieces` (gerber/src/shape.rs:397) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:polygon` (gerber/src/shape.rs:231) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:render` (gerber/src/shape.rs:635) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:signed_area` (gerber/src/shape.rs:462) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:subtract` (gerber/src/shape.rs:664) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:to_polygon` (gerber/src/shape.rs:558) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:transformed` (gerber/src/shape.rs:40) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |
| `shape.rs:union_of` (gerber/src/shape.rs:625) | Area transforms, tessellation, polygon conversion, and boolean output | Bounded: [L34](#L34) |

### tscircuit-json

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `layer_list.rs:list` (tscircuit-json/src/layer_list.rs:5) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L38](#L38) |
| `lib.rs:board_elements` (tscircuit-json/src/lib.rs:203) | Selected elements and parent maps; at most 64 parent hops even for cycles. | Bounded: [L37](#L37) |
| `lib.rs:read` (tscircuit-json/src/lib.rs:139) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L37](#L37) |
| `lib.rs:rect` (tscircuit-json/src/lib.rs:423) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L37](#L37) |
| `lib.rs:silk_text` (tscircuit-json/src/lib.rs:1309) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L37](#L37) |
| `lib.rs:traces` (tscircuit-json/src/lib.rs:1992) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L37](#L37) |
| `loss.rs:notes` (tscircuit-json/src/loss.rs:7) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L40](#L40) |
| `mapping.rs:apply` (tscircuit-json/src/mapping.rs:5) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L39](#L39) |
| `nets.rs:new` (tscircuit-json/src/nets.rs:11) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L41](#L41) |
| `nets.rs:resolve` (tscircuit-json/src/nets.rs:43) | JSON elements, point arrays, layer copies, and diagnostic strings | Bounded: [L41](#L41) |

### eagle-brd

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `copper.rs:draw` (eagle-brd/src/copper.rs:235) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L45](#L45) |
| `copper.rs:shape` (eagle-brd/src/copper.rs:965) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L45](#L45) |
| `layers.rs:prepare` (eagle-brd/src/layers.rs:49) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L43](#L43) |
| `lib.rs:detect` (eagle-brd/src/lib.rs:33) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L42](#L42) |
| `lib.rs:inside` (eagle-brd/src/lib.rs:192) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L42](#L42) |
| `lib.rs:read_with_map` (eagle-brd/src/lib.rs:242) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L42](#L42) |
| `mapping.rs:apply` (eagle-brd/src/mapping.rs:3) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L44](#L44) |
| `pour.rs:append` (eagle-brd/src/pour.rs:358) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:contour_bounds` (eagle-brd/src/pour.rs:194) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:expanded` (eagle-brd/src/pour.rs:343) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:fill` (eagle-brd/src/pour.rs:518) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:geometry` (eagle-brd/src/pour.rs:375) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:points` (eagle-brd/src/pour.rs:44) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:ring` (eagle-brd/src/pour.rs:108) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:stadium` (eagle-brd/src/pour.rs:143) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `pour.rs:stroke` (eagle-brd/src/pour.rs:324) | Sampled arcs, boolean rings, obstacles times pours, and accumulated vertices | Bounded: [L47](#L47) |
| `silk.rs:draw` (eagle-brd/src/silk.rs:232) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L46](#L46) |
| `silk.rs:draw_one` (eagle-brd/src/silk.rs:65) | XML captures, packages times placements, geometry vertices, layers, and text | Bounded: [L46](#L46) |

### odbpp

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `copper.rs:finish_surface` (odbpp/src/copper.rs:530) | Per-layer records, contour points, symbols, nets, and joins | Bounded: [L51](#L51) |
| `copper.rs:inside` (odbpp/src/copper.rs:204) | Per-layer records, contour points, symbols, nets, and joins | Bounded: [L51](#L51) |
| `copper.rs:parse_as` (odbpp/src/copper.rs:253) | Per-layer records, contour points, symbols, nets, and joins | Bounded: [L51](#L51) |
| `copper.rs:parse_nets` (odbpp/src/copper.rs:613) | Per-layer records, contour points, symbols, nets, and joins | Bounded: [L51](#L51) |
| `copper.rs:read` (odbpp/src/copper.rs:685) | Per-layer records, contour points, symbols, nets, and joins | Bounded: [L51](#L51) |
| `copper.rs:ring` (odbpp/src/copper.rs:189) | Per-layer records, contour points, symbols, nets, and joins | Bounded: [L51](#L51) |
| `drills.rs:near` (odbpp/src/drills.rs:38) | Drill tools, hits, pad joins, grid buckets, and matching flags | Bounded: [L52](#L52) |
| `drills.rs:read` (odbpp/src/drills.rs:177) | Drill tools, hits, pad joins, grid buckets, and matching flags | Bounded: [L52](#L52) |
| `drills.rs:tools` (odbpp/src/drills.rs:83) | Drill tools, hits, pad joins, grid buckets, and matching flags | Bounded: [L52](#L52) |
| `info.rs:parse` (odbpp/src/info.rs:40) | Info-file lines and values | Bounded: [L49](#L49) |
| `lib.rs:find_root` (odbpp/src/lib.rs:167) | Raw path count (including duplicates), path bytes, unique-name set, and candidate prefixes. | Bounded: [L48](#L48) |
| `lib.rs:find_root_within` (odbpp/src/lib.rs:171) | Raw path count (including duplicates), path bytes, unique-name set, and candidate prefixes. | Bounded: [L48](#L48) |
| `lib.rs:layer_listing_counted` (odbpp/src/lib.rs:318) | Job files, lines, matrix iteration, archive paths, and counted headers | Bounded: [L48](#L48) |
| `lib.rs:lines` (odbpp/src/lib.rs:136) | Job files, lines, matrix iteration, archive paths, and counted headers | Bounded: [L48](#L48) |
| `lib.rs:not_read` (odbpp/src/lib.rs:499) | Job files, lines, matrix iteration, archive paths, and counted headers | Bounded: [L48](#L48) |
| `lib.rs:text_lines` (odbpp/src/lib.rs:110) | Job files, lines, matrix iteration, archive paths, and counted headers | Bounded: [L48](#L48) |
| `mask.rs:near` (odbpp/src/mask.rs:51) | Openings, candidate buckets, and copper matching | Bounded: [L55](#L55) |
| `mask.rs:pad_outline` (odbpp/src/mask.rs:95) | Openings, candidate buckets, and copper matching | Bounded: [L55](#L55) |
| `mask.rs:read` (odbpp/src/mask.rs:186) | Openings, candidate buckets, and copper matching | Bounded: [L55](#L55) |
| `matrix.rs:parse` (odbpp/src/matrix.rs:70) | Matrix blocks, steps, layers, and keys | Bounded: [L50](#L50) |
| `outline.rs:build` (odbpp/src/outline.rs:373) | Profile contours, points, exact edge chaining, and circle matching | Bounded: [L53](#L53) |
| `outline.rs:parse_edges` (odbpp/src/outline.rs:199) | Profile contours, points, exact edge chaining, and circle matching | Bounded: [L53](#L53) |
| `outline.rs:parse_profile` (odbpp/src/outline.rs:75) | Profile contours, points, exact edge chaining, and circle matching | Bounded: [L53](#L53) |
| `parts.rs:read` (odbpp/src/parts.rs:25) | Component records, IDs, pin joins, and owner mappings | Bounded: [L54](#L54) |
| `paste.rs:read` (odbpp/src/paste.rs:25) | Parsed feature records and accumulated openings | Bounded: [L56](#L56) |
| `protection.rs:read` (odbpp/src/protection.rs:27) | Via spatial index, protection features, and candidate scans | Bounded: [L57](#L57) |
| `silk.rs:notes` (odbpp/src/silk.rs:262) | Feature shapes, text samples, and diagnostic sets | Bounded: [L58](#L58) |
| `silk.rs:outline` (odbpp/src/silk.rs:47) | Feature shapes, text samples, and diagnostic sets | Bounded: [L58](#L58) |
| `silk.rs:read` (odbpp/src/silk.rs:110) | Feature shapes, text samples, and diagnostic sets | Bounded: [L58](#L58) |
| `stack.rs:measured_stack` (odbpp/src/stack.rs:134) | Layer attribute files, rows, and thickness vectors | Bounded: [L59](#L59) |
| `stack.rs:read_sheet` (odbpp/src/stack.rs:62) | Layer attribute files, rows, and thickness vectors | Bounded: [L59](#L59) |
| `stack.rs:sheets` (odbpp/src/stack.rs:140) | Layer attribute files, rows, and thickness vectors | Bounded: [L59](#L59) |

### ipc2581

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `copper.rs:measure_expansion` (ipc2581/src/copper.rs:910) | Primitive definitions, contour arrays, references, masks, and drill/pad joins | Bounded: [L63](#L63) |
| `copper.rs:move_contour` (ipc2581/src/copper.rs:1001) | Primitive definitions, contour arrays, references, masks, and drill/pad joins | Bounded: [L63](#L63) |
| `copper.rs:pad_outline` (ipc2581/src/copper.rs:856) | Primitive definitions, contour arrays, references, masks, and drill/pad joins | Bounded: [L63](#L63) |
| `copper.rs:read` (ipc2581/src/copper.rs:28) | Primitive definitions, contour arrays, references, masks, and drill/pad joins | Bounded: [L63](#L63) |
| `copper.rs:validate_references` (ipc2581/src/copper.rs:693) | Definitions and references capped; iterative ready-list consumes each dependency once and rejects cycles. | Bounded: [L63](#L63) |
| `layers.rs:inventory` (ipc2581/src/layers.rs:4) | Second-pass XML events and parsed layer inventory | Bounded: [L61](#L61) |
| `lib.rs:attrs` (ipc2581/src/lib.rs:85) | XML events, profile loops/points, exact outline edges, layer stack, and containment work | Bounded: [L60](#L60) |
| `lib.rs:contains` (ipc2581/src/lib.rs:178) | XML events, profile loops/points, exact outline edges, layer stack, and containment work | Bounded: [L60](#L60) |
| `lib.rs:detect` (ipc2581/src/lib.rs:128) | XML events, profile loops/points, exact outline edges, layer stack, and containment work | Bounded: [L60](#L60) |
| `lib.rs:read` (ipc2581/src/lib.rs:154) | XML events, profile loops/points, exact outline edges, layer stack, and containment work | Bounded: [L60](#L60) |
| `lib.rs:winding` (ipc2581/src/lib.rs:191) | XML events, profile loops/points, exact outline edges, layer stack, and containment work | Bounded: [L60](#L60) |
| `parts.rs:read` (ipc2581/src/parts.rs:8) | Components, packages, BOM references, and package-pin joins | Bounded: [L62](#L62) |

### board-step

| File:helper | Size driver | Bound (declaration or guard) |
|---|---|---|
| `lib.rs:body` (board-step/src/lib.rs:1858) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:bounds` (board-step/src/lib.rs:542) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:check_text` (board-step/src/lib.rs:1647) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:contour_edges` (board-step/src/lib.rs:401) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:dense` (board-step/src/lib.rs:709) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:drills` (board-step/src/lib.rs:618) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:extrusion` (board-step/src/lib.rs:2597) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:finish` (board-step/src/lib.rs:1979) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:inset_outline` (board-step/src/lib.rs:1199) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:inside` (board-step/src/lib.rs:340) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:keep_clear` (board-step/src/lib.rs:1017) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:merge_overlapping` (board-step/src/lib.rs:846) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:polygon` (board-step/src/lib.rs:280) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:prism` (board-step/src/lib.rs:2140) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:profile` (board-step/src/lib.rs:1285) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:profile_with_filter` (board-step/src/lib.rs:1302) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:real` (board-step/src/lib.rs:1638) | Fixed f64 formatting and removal of trailing zeroes (at most 324 decimal digits). | Bounded: [L64](#L64) |
| `lib.rs:reverse` (board-step/src/lib.rs:389) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:ring` (board-step/src/lib.rs:1769) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:samples` (board-step/src/lib.rs:261) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:side_faces` (board-step/src/lib.rs:1820) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:simple` (board-step/src/lib.rs:302) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:sketch` (board-step/src/lib.rs:2536) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:solids` (board-step/src/lib.rs:2565) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:sphere` (board-step/src/lib.rs:2461) | Fixed sphere topology; radius and text checked at entry. | Bounded: [L64](#L64) |
| `lib.rs:text` (board-step/src/lib.rs:1657) | Name/description UTF-8 bytes; escaping emits at most two bytes per input byte plus quotes. | Bounded: [L64](#L64) |
| `lib.rs:tubes_unions_and_edges` (board-step/src/lib.rs:2277) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:union_outline` (board-step/src/lib.rs:1049) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:write` (board-step/src/lib.rs:2056) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `lib.rs:write_within` (board-step/src/lib.rs:2060) | Neutral-model contours, holes, boundary copies, shape lists, and STEP entities | Bounded: [L64](#L64) |
| `mesh.rs:mesh` (board-step/src/mesh.rs:14) | Faces, corners, vertex maps, edge uses, and component traversal | Bounded: [L65](#L65) |
| `notch.rs:contains` (board-step/src/notch.rs:109) | Pairwise intersections, split edges, deduplication, and boundary chaining | Bounded: [L66](#L66) |
| `notch.rs:intersections` (board-step/src/notch.rs:49) | Fixed line/arc intersections (at most six candidates); one argument swap at most. | Bounded: [L66](#L66) |
| `notch.rs:lining` (board-step/src/notch.rs:243) | Pairwise intersections, split edges, deduplication, and boundary chaining | Bounded: [L66](#L66) |
| `notch.rs:subtract` (board-step/src/notch.rs:156) | Pairwise intersections, split edges, deduplication, and boundary chaining | Bounded: [L66](#L66) |
| `polyhedron.rs:normal` (board-step/src/polyhedron.rs:107) | Shape lists, faces, face corners, edge incidence, and blind pits | Bounded: [L68](#L68) |
| `polyhedron.rs:polyhedron` (board-step/src/polyhedron.rs:119) | Shape lists, faces, face corners, edge incidence, and blind pits | Bounded: [L68](#L68) |
| `polyhedron.rs:shapes` (board-step/src/polyhedron.rs:51) | Shape lists, faces, face corners, edge incidence, and blind pits | Bounded: [L68](#L68) |
| `union.rs:boundaries` (board-step/src/union.rs:196) | Merged-hole boundaries, intersections, insets, and edge chaining | Bounded: [L67](#L67) |
| `union.rs:inset` (board-step/src/union.rs:316) | Merged-hole boundaries, intersections, insets, and edge chaining | Bounded: [L67](#L67) |
| `union.rs:intersections` (board-step/src/union.rs:51) | Fixed line/arc intersections (at most four candidates); one argument swap at most. | Bounded: [L67](#L67) |
| `union.rs:overlaps` (board-step/src/union.rs:170) | Merged-hole boundaries, intersections, insets, and edge chaining | Bounded: [L67](#L67) |
