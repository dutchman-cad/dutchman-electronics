# Input limits

We distinguish byte limits from expansion and work limits. A byte limit bounds a
linear scan of serialized input; it does not establish a practical bound on a
Cartesian product, recursive expansion, or generated geometry. STEP consumes the
neutral model rather than serialized bytes, so reader byte limits do not protect
its public entry points.

This inventory is **in progress**. The source-site table records candidates for
review, not a completed proof of bounded resource use. In particular, sites marked
unbounded need a traced limit or a regression-tested guard before we can call the
full audit complete. Line numbers identify the initial inspection locations.

## Traced limits

| Crate | File:function | Size driver | Bound |
|---|---|---|---|
| altium-pcbdoc | lib.rs:list_streams | Compound streams and declared sizes | MAX_ENTRIES = 100,000; combined streams <= MAX_INPUT_BYTES = 256 MiB |
| altium-pcbdoc | lib.rs:read_stream | Stream bytes | MAX_INPUT_BYTES, bounded Read::take |
| altium-pcbdoc | appearance.rs:unpack_stack | Inflated stack XML | MAX_STACK_XML = 16 MiB |
| altium-pcbdoc | board.rs:region_points | Declared vertices | MAX_VERTICES = 100,000 |
| altium-pcbdoc | board.rs:region_holes | Declared holes | MAX_VERTICES = 100,000; each contour independently limited |
| altium-pcbdoc | models.rs:body_outline | Declared vertices | MAX_VERTICES = 100,000 |
| altium-pcbdoc | components.rs:text_records | Records | MAX_RECORDS = 1,000,000 |
| altium-pcbdoc | components.rs:wide_strings | String records | MAX_RECORDS = 1,000,000; bytes bounded by stream |
| altium-pcbdoc | fonts.rs:read | Font names and records | MAX_NAME_BYTES = 4096; MAX_RECORDS = 10,000 |
| altium-pcbdoc | project.rs:read | Sections and parameter values | MAX_SECTIONS = 100,000; MAX_PARAMETER_VALUE = 64 KiB |
| altium-pcbdoc | planes.rs:flatten | Arc sweep | 72 pieces per segment |
| altium-pcbdoc | special_strings.rs:quoted | Parameter substitutions | unbounded generated string; no independent output budget traced |
| kicad-pcb | sexpr.rs:parse | Nested lists and nodes | MAX_DEPTH = 64; MAX_NODES = 4,000,000 |
| kicad-pcb | sexpr.rs:parse_limited | Atom, quoted string, and embedded-data bytes | New MAX_TOKEN_BYTES = 64 MiB; error during accumulation |
| kicad-pcb | sexpr.rs:limit_numbers | Recursive tree walk | Parser MAX_DEPTH = 64 |
| kicad-pcb | outline.rs:chain | Pieces and chaining work | MAX_PIECES = 5000 |
| kicad-pcb | geom.rs:split_fill | Fill loops, points, and containment tests | MAX_FILL_LOOPS = 4096; MAX_FILL_POINTS = 400,000; MAX_FILL_TESTS = 40,000,000 |
| kicad-pcb | geom.rs:bezier | Subdivision stack | Depth budget in iterative subdivision; needs site review below |
| kicad-pcb | barcode.rs:segments | QR text and quadratic segmentation | 4096 input bytes at barcode::read |
| kicad-pcb | barcode.rs:mask_penalty | QR grid | QR version <= 40 |
| kicad-pcb | fonts.rs:read | Packed and inflated fonts | MAX_FILES = 64; MAX_PACKED = 48 MiB; MAX_TOTAL = 16 MiB; MAX_WINDOW = 32 MiB |
| kicad-pcb | embedded_models.rs:read | Embedded model data | MAX_FILES = 64; MAX_TOTAL = 256 MiB |
| kicad-pcb | text_vars.rs:expand | Recursive substitution | MAX_DEPTH = 8; MAX_LEN = 4096 |
| gerber | lib.rs:read_set | Files and combined bytes | MAX_SET_FILES = 1000; MAX_INPUT_BYTES = 256 MiB |
| gerber | job.rs:parse | JSON tree | Separate first-pass branch adds preflight; not duplicated here |
| gerber | aperture.rs:primitive | Moire rings | Separate first-pass branch changes excessive-ring behavior; not duplicated here |
| gerber | aperture.rs:expression | Expression recursion and operators | MAX_EXPRESSION_DEPTH = 64; MAX_EXPRESSION_OPERATORS = 256 |
| gerber | aperture.rs:primitive | Outline vertices and macro statements | MAX_OUTLINE_VERTICES = 5000; MAX_MACRO_WORDS = 10,000 |
| gerber | layer.rs:sr | X/Y repeats and frame stack | Product <= MAX_OBJECTS = 2,000,000; MAX_NESTING = 16 |
| gerber | layer.rs:push | Expanded objects and segments | MAX_OBJECTS = 2,000,000; MAX_SEGMENTS = 8,000,000 |
| gerber | layer.rs:extended | Extended-command strings | MAX_EXTENDED = 4 MiB |
| gerber | layer.rs:attributes | Attribute names, fields, and values | MAX_ATTRIBUTES = 64; MAX_ATTRIBUTE_NAME = 128; MAX_ATTRIBUTE_VALUE = 1024; MAX_ATTRIBUTE_FIELDS = 64 |
| gerber | drill.rs:parse | Drill holes and tools | MAX_HOLES = 1,000,000; MAX_TOOLS = 10,000 |
| gerber | shape.rs:arc | Arc tessellation | MAX_ARC_PIECES = 4096 |
| gerber | assemble.rs:assemble | Declared copper layer count | 1000 layers before generated stack |
| gerber | component.rs:ownership | Pad overlap tests | MAX_PAD_CHECKS = 10,000,000 |
| tscircuit-json | lib.rs:read | JSON allocation and nesting | Shared check_json: depth 64; lexical values 2,000,000; 256 MiB |
| tscircuit-json | lib.rs:select_board | Subcircuit ownership chains | 64 parent hops |
| tscircuit-json | lib.rs:points | Outline and route vertices | MAX_POINTS = 1,000,000 |
| tscircuit-json | lib.rs:layers | Declared copper layers | MAX_LAYERS = 64 |
| tscircuit-json | lib.rs:text | Generated silkscreen | MAX_TEXT_CHARS = 100,000; MAX_TEXT_STROKES = 2,000,000 |
| eagle-brd | lib.rs:read | XML elements, depth, and attributes | 2,000,000 elements; depth 64; attribute checks before capture |
| eagle-brd | layers.rs:Inventory::prepare | Package objects times placements | 200,000 expanded layer objects |
| eagle-brd | copper.rs:draw | Expanded package geometry | Explicit expanded geometry, hole, and pad limits |
| eagle-brd | pour.rs:points | Arc sampling | 10,000 samples per arc; VERTICES aggregate check |
| eagle-brd | pour.rs:stadium | Radius-driven semicircle samples | 5000 half-circle steps before allocation |
| odbpp | lib.rs:text_lines | File and line bytes | Caller-specific MAX_INFO_BYTES, MAX_MATRIX_BYTES, or MAX_FEATURE_BYTES; MAX_LINE_BYTES = 4096 |
| odbpp | matrix.rs:parse | Steps, layers, and keys | MAX_STEPS = 256; MAX_LAYERS = 4096; MAX_KEYS_PER_BLOCK = 64 |
| odbpp | copper.rs:parse | Feature records, vertices, contours, and symbols | MAX_RECORDS = 1,000,000; MAX_POINTS = 1,000,000; MAX_CONTOURS = 10,000; MAX_SYMBOLS = 4096 |
| odbpp | outline.rs:parse | Profile contours, vertices, and exact edges | MAX_CONTOURS = 10,000; MAX_POINTS = 1,000,000; MAX_EDGES = 10,000 |
| odbpp | mask.rs:matching | Spatial candidate sets | MAX_PER_CELL = 64; MAX_CANDIDATES = 64 |
| odbpp | stack.rs:read | Attribute records | MAX_ATTRLIST_BYTES = 64 KiB; MAX_ATTRIBUTES = 1000 |
| ipc2581 | lib.rs:read | XML events, tokens, and nesting | 4,000,000 events; 1 MiB token; depth 64 |
| ipc2581 | lib.rs:chain | Exact outline chaining | MAX_EXACT_EDGES = 20,000 |
| ipc2581 | lib.rs:read | Outer-contour point tests | MAX_OUTLINE_WORK = 50,000,000 |
| ipc2581 | copper.rs:validate_references | Definitions, references, and cycles | 300,000 definitions; 1,000,000 references; iterative dependency removal rejects cycles |
| board-step | lib.rs:contour_edges | Neutral-model segments | MAX_SEGMENTS = 200,000 per contour |
| board-step | lib.rs:samples | Arc samples | 72 pieces per arc |
| board-step | lib.rs:dense | Line samples | MAX_DENSE_PER_LINE = 1000 |
| board-step | lib.rs:drills | Output holes | MAX_HOLES = 200,000; separate hole-limit work exists |
| board-step | lib.rs:merge_overlapping | Hole group comparisons | MAX_MERGED_HOLES = 64 |
| board-step | lib.rs:union_outline | Union boundary edges | MAX_UNION_EDGES = 512 |
| board-step | lib.rs:prism | Polygon simplicity comparisons | MAX_PRISM_POINTS = 4096 |
| board-step | lib.rs:solids | Solid count | MAX_SOLIDS = 10,000 |
| board-step | polyhedron.rs:shapes | Shapes, faces, and corners | MAX_SHAPES = 10,000; MAX_FACES = 1024; MAX_FACE_CORNERS = 256 |
| board-step | polyhedron.rs:polyhedron | Pits per shape | New MAX_PITS = 1024; TooLarge before constructing geometry |
| board-step | mesh.rs:mesh | Faces, corners, and vertices | 100,000 faces; 600,000 aggregate corners; 256 per face; 100,000 vertices |
| board-step | lib.rs:text | Escaped STEP names | unbounded for public callers; no name byte limit traced |

## Source-site checklist

We include literal loops and allocation sites so follow-up review can check coverage.
An entry below is **unbounded until reviewed**; the traced table above may establish
its bound, but we have not reconciled every entry with that table yet. Fixed-size
loops and test modules are excluded where identifiable. Iterator pipelines and
indirect recursion still require manual review beyond this checklist.

| Crate | File:function (line) | Size-driving source | Bound status |
|---|---|---|---|
| altium-pcbdoc | appearance.rs:base64 (105) | `let mut out = Vec::with_capacity(text.len() / 4 * 3);` | unbounded until reviewed |
| altium-pcbdoc | appearance.rs:base64 (107) | `for c in text.bytes() {` | unbounded until reviewed |
| altium-pcbdoc | appearance.rs:finishes (143) | `for (i, (type_id, body)) in layers.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:parse (74) | `for field in text.split('&#124;') {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:vertex_contour (160) | `for i in 0..=MAX_VERTICES {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:contour (262) | `let mut edges = Vec::with_capacity(vertices.len());` | unbounded until reviewed |
| altium-pcbdoc | board.rs:contour (264) | `for (i, v) in vertices.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:contour (309) | `for e in &mut edges {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:closed_polygon (349) | `let mut segments = Vec::with_capacity(pts.len());` | unbounded until reviewed |
| altium-pcbdoc | board.rs:closed_polygon (350) | `for (i, from) in pts.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:stack_thickness (371) | `for n in 0..=MAX_STACK_LAYERS {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:stack_thickness (384) | `for part in ["DIELHEIGHT", "COPTHICK"] {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:regions (466) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:region_holes (579) | `for _ in 0..n {` | unbounded until reviewed |
| altium-pcbdoc | board.rs:region_points (601) | `let mut points = Vec::with_capacity(n);` | unbounded until reviewed |
| altium-pcbdoc | board.rs:region_points (602) | `for k in 0..n {` | unbounded until reviewed |
| altium-pcbdoc | components.rs:read (94) | `let mut designators = vec![None; records.len()];` | unbounded until reviewed |
| altium-pcbdoc | components.rs:read (99) | `let mut placement_of = vec![None; records.len()];` | unbounded until reviewed |
| altium-pcbdoc | components.rs:read (101) | `for (index, record) in records.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | components.rs:text_records (180) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | components.rs:wide_strings (207) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | components.rs:designator_texts (257) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | container.rs:normalized (37) | `for at in &offsets {` | unbounded until reviewed |
| altium-pcbdoc | container.rs:fixes (64) | `for k in 0..fat_sectors {` | unbounded until reviewed |
| altium-pcbdoc | container.rs:fixes (67) | `for i in 0..per_sector {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:pad_layers (27) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:pad_layers (36) | `for block in 0..PAD_BLOCKS {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:count_vias (67) | `for via in vias {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:count_vias (69) | `for (number, name) in layers.names.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:count_vias (89) | `for body in super::records(data, 0x03, "/Vias6/Data", &mut notes)? {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:listing (159) | `for n in 0..10_000usize {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:listing (166) | `for (number, name) in self.names.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:complete (215) | `for listed in self.listing(board, tally.unwrap_or(&none)) {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:complete (235) | `for index in 0..self.layers.len() {` | unbounded until reviewed |
| altium-pcbdoc | copper/layer_list.rs:complete (251) | `for (index, other) in pairs {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:kind_words (311) | `for (i, &c) in chars.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (354) | `for n in 0..10_000usize {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (398) | `let mut by_number = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (399) | `let mut names = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (400) | `for n in 0..=MAX_LAYER_NUMBER {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (447) | `let mut mech_pairs = vec![None; usize::from(MAX_LAYER_NUMBER) + 1];` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (448) | `for i in 0..=usize::from(MAX_MECHANICAL) {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:in_stack (455) | `for (this, other) in [(a, b), (b, a)] {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:apply_mapping (489) | `for (number, name) in self.names.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:apply_mapping (519) | `for (index, target) in resolved {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:apply_mapping (520) | `for (number, name) in self.names.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:into_notes (717) | `for (layer, count) in self.on_plane {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:into_notes (734) | `for (layer, count) in self.off_copper {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:keepout_notes (787) | `for (layer, count) in flagged {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:tracks (813) | `for body in records(data, TRACK_RECORD, "/Tracks6/Data", notes)? {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:pads (883) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:pads (903) | `for block in 0..PAD_BLOCKS {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:arcs (1301) | `for body in records(data, ARC_RECORD, "/Arcs6/Data", notes)? {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:vias (1380) | `for body in records(data, VIA_RECORD, "/Vias6/Data", notes)? {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:fills (1471) | `for body in records(data, FILL_RECORD, "/Fills6/Data", notes)? {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:regions (1553) | `for (n, region) in others.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:regions (1638) | `for (what, count) in not_copper {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:regions (1655) | `for (layer, count) in on_paste {` | unbounded until reviewed |
| altium-pcbdoc | copper.rs:records (1756) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | flex.rs:sub_stacks (55) | `for n in 0..MAX_STACK_LAYERS {` | unbounded until reviewed |
| altium-pcbdoc | flex.rs:read (121) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | flex.rs:region (180) | `for n in 0..count.min(MAX_BENDING_LINES) {` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:records (52) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:records (57) | `let mut names = Vec::with_capacity(3);` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:records (58) | `for _ in 0..3 {` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:read_within (154) | `for t in texts {` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:read_within (165) | `let mut taken = vec![false; records.len()];` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:read_within (166) | `for ((_, bold, italic), (name, n)) in &used {` | unbounded until reviewed |
| altium-pcbdoc | fonts.rs:read_within (207) | `for message in missing.iter().take(MAX_FONT_NOTES) {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:list_streams (67) | `for (seen, entry) in container.walk().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:container_path (94) | `for part in path.components() {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:read_mapped (223) | `for (copy, plain, data, kind) in [` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:read_mapped (422) | `for (index, comment) in read.comments {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:read_mapped (468) | `for (path, what) in NOT_READ_YET {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (522) | `for (data, stream, kind, what) in [` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (533) | `for body in copper::records(data, kind, stream, &mut notes).map_err(invalid)? {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (541) | `for body in models::records(data, &mut notes).map_err(invalid)? {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (551) | `for region in found.others.iter().filter(&#124;r&#124; r.pad_index.is_none()) {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (557) | `for record in components::text_records(data, "/Polygons6/Data").map_err(invalid)? {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (573) | `for layer in copper::layer_list::pad_layers(data).map_err(invalid)? {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:count_objects (578) | `for layer in texts::shown_layers(data, components).map_err(invalid)? {` | unbounded until reviewed |
| altium-pcbdoc | lib.rs:read_stream (596) | `.and_then(&#124;s&#124; s.take(MAX_INPUT_BYTES as u64).read_to_end(&mut data))` | unbounded until reviewed |
| altium-pcbdoc | mask.rs:expansion (26) | `for rule in rule_records(data)? {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:attach (233) | `for (n, body) in records(bodies6, notes)?.into_iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:attach (274) | `for p in &mut components.placements {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:unread_note (307) | `for owner in owners {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:model_streams (346) | `for (n, record) in text_records(data, "/Models/Data")?.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:linked_models (365) | `for record in text_records(data, "/ModelsNoEmbed/Data")? {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:unpack_within (403) | `for p in placements.iter() {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:unpack_within (404) | `for m in &p.models {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:unpack_within (413) | `for m in free.iter() {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:unpack_within (424) | `for (id, designators) in &users {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:unpack_within (465) | `for p in placements.iter_mut() {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:checksum (750) | `for &byte in file.iter().skip(1) {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:outline (847) | `let mut points = Vec::with_capacity(n);` | unbounded until reviewed |
| altium-pcbdoc | models.rs:outline (848) | `for k in 0..n {` | unbounded until reviewed |
| altium-pcbdoc | models.rs:records (891) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:rules (160) | `for rule in &records {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:rules (229) | `for (priority, pad, rule) in for_pads {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:rule_records (288) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:read (351) | `for record in text_records(data, "/Polygons6/Data")? {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:read (380) | `for drill in drills {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:read (413) | `for cutout in cutouts {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:relief (539) | `for (i, &from) in SPOKES_DEG.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:flatten (583) | `for segment in &contour.segments {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:flatten (596) | `for k in 0..steps {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:grown (613) | `return vec![circle(center, radius + by)];` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:grown (617) | `let mut out = vec![cutout.clone()];` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:round (632) | `for s in &c.segments {` | unbounded until reviewed |
| altium-pcbdoc | planes.rs:contains (710) | `for (a, b) in points.iter().zip(next) {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check (120) | `for word in &options.watch {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check (131) | `for (seen, entry) in container.walk().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check (144) | `for path in paths {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check (149) | `.and_then(&#124;s&#124; s.take(MAX_INPUT_BYTES as u64).read_to_end(&mut data))` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_project (171) | `for word in &options.watch {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_project (181) | `for line in bytes.split(&#124;&b&#124; b == b'\n') {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_fonts (237) | `for (i, r) in records.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:truetype_names (288) | `let mut out = Vec::with_capacity(count);` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:truetype_names (290) | `for i in 0..count {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_texts (324) | `for (offset, text) in texts {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_texts (325) | `for kind in classify(&text) {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_watched (350) | `for word in &options.watch {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_watched (358) | `for pattern in [utf8, utf16] {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_watched (359) | `for offset in find_all(&folded, &pattern) {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_stacks (406) | `for at in find_all(data, STACK_KEY.as_bytes()) {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_stacks (419) | `for at in find_all(data, &wide_key) {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:check_stacks (432) | `for (n, (offset, value)) in values.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:decode_references (479) | `let mut out = String::with_capacity(text.len());` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:decode_references (482) | `while let Some(amp) = rest.find('&') {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:text_runs (564) | `for (i, b) in data.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:text_runs (578) | `for align in 0..2usize {` | unbounded until reviewed |
| altium-pcbdoc | privacy.rs:text_runs (584) | `for (k, pair) in tail.as_chunks::<2>().0.iter().enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | project.rs:read (103) | `for line in text.lines() {` | unbounded until reviewed |
| altium-pcbdoc | project.rs:variant (166) | `for (key, line) in keys {` | unbounded until reviewed |
| altium-pcbdoc | project.rs:variant (183) | `for (designator, parameter, new_value) in &params {` | unbounded until reviewed |
| altium-pcbdoc | project.rs:variant (200) | `for (key, line) in keys {` | unbounded until reviewed |
| altium-pcbdoc | shape_based.rs:split (59) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | shape_based.rs:same_record (110) | `for (k, v) in vertices.iter().take(n).enumerate() {` | unbounded until reviewed |
| altium-pcbdoc | shape_based.rs:same_record (115) | `for (offset, coord_at) in [(1usize, at), (5, at + 8)] {` | unbounded until reviewed |
| altium-pcbdoc | special_strings.rs:resolve_texts (71) | `for i in 0..board.texts.len() {` | unbounded until reviewed |
| altium-pcbdoc | special_strings.rs:resolve_texts (88) | `for name in names {` | unbounded until reviewed |
| altium-pcbdoc | special_strings.rs:resolve_texts (124) | `for (name, n, _) in left.values().take(MAX_NAMES) {` | unbounded until reviewed |
| altium-pcbdoc | special_strings.rs:quoted (171) | `while let Some(open) = rest.find("'.") {` | unbounded until reviewed |
| altium-pcbdoc | special_strings.rs:quoted_names (199) | `while let Some(open) = rest.find("'.") {` | unbounded until reviewed |
| altium-pcbdoc | texts.rs:read (123) | `while at < data.len() {` | unbounded until reviewed |
| altium-pcbdoc | texts.rs:read (245) | `for (layer, n) in other_layers {` | unbounded until reviewed |
| altium-pcbdoc | texts.rs:read (257) | `for what in &inverted {` | unbounded until reviewed |
| altium-pcbdoc | texts.rs:shown_layers (299) | `while at < data.len() {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:read (58) | `for row in 0..size {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:read (59) | `for col in 0..size {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:encode (90) | `for (min, max, widths) in [` | unbounded until reviewed |
| kicad-pcb | barcode.rs:encode (107) | `for mask in 1..8 {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:segments (132) | `let mut paths = vec![(usize::MAX, 0, 4); bytes.len() + 1];` | unbounded until reviewed |
| kicad-pcb | barcode.rs:segments (138) | `for end in 1..=bytes.len() {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:segments (147) | `for start in 0..end {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:segments (150) | `for (mode, width) in [4, 2, 1].into_iter().zip(widths.into_iter().rev()) {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:segments (170) | `while end > 0 {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:mask_penalty (196) | `for y in 0..n {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:mask_penalty (197) | `for x in 0..n {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:mask_penalty (210) | `for transpose in [false, true] {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:mask_penalty (211) | `for a in 0..n {` | unbounded until reviewed |
| kicad-pcb | barcode.rs:mask_penalty (221) | `for b in 0..n {` | unbounded until reviewed |
| kicad-pcb | embedded_models.rs:read (39) | `for (i, file) in files.children("file").enumerate() {` | unbounded until reviewed |
| kicad-pcb | fonts.rs:read (52) | `for (i, file) in files.children("file").enumerate() {` | unbounded until reviewed |
| kicad-pcb | fonts.rs:unpack (127) | `.read_to_end(&mut out);` | unbounded until reviewed |
| kicad-pcb | fonts.rs:check_frame (168) | `for (i, b) in bytes.iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | fonts.rs:base64 (185) | `let mut out = Vec::with_capacity(text.len() / 4 * 3);` | unbounded until reviewed |
| kicad-pcb | fonts.rs:base64 (188) | `for c in text.bytes() {` | unbounded until reviewed |
| kicad-pcb | fonts.rs:table (229) | `for i in 0..n.min(256) {` | unbounded until reviewed |
| kicad-pcb | fonts.rs:name_of (246) | `for i in 0..count.min(512) {` | unbounded until reviewed |
| kicad-pcb | fonts.rs:describe (302) | `let mut answers = vec![family.clone()];` | unbounded until reviewed |
| kicad-pcb | geom.rs:pts_contour (232) | `for item in pts.args() {` | unbounded until reviewed |
| kicad-pcb | geom.rs:inside (299) | `for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {` | unbounded until reviewed |
| kicad-pcb | geom.rs:point_bounds (340) | `for p in points {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (380) | `for item in pts.args() {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (388) | `while let (Some(&a), Some(&b)) = (ring.first(), ring.last()) {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (410) | `for &p in ring.iter().chain(std::iter::once(&first)) {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (415) | `for q in &tail {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (461) | `for (hole, _) in holes {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (476) | `'pieces: for (i, (outer, (olo, ohi), _)) in pieces.iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | geom.rs:split_fill (484) | `for p in &samples {` | unbounded until reviewed |
| kicad-pcb | geom.rs:bezier (554) | `for _ in 0..4096 {` | unbounded until reviewed |
| kicad-pcb | geom.rs:distance (618) | `let mut stack = vec![(a, b, c, d, 0u8)];` | unbounded until reviewed |
| kicad-pcb | geom.rs:distance (620) | `while let Some((a, b, c, d, depth)) = stack.pop() {` | unbounded until reviewed |
| kicad-pcb | outline.rs:join (32) | `let mut used = vec![false; pieces.len()];` | unbounded until reviewed |
| kicad-pcb | outline.rs:join (33) | `for i in 0..pieces.len() {` | unbounded until reviewed |
| kicad-pcb | outline.rs:join (41) | `let mut chain = vec![first.clone()];` | unbounded until reviewed |
| kicad-pcb | outline.rs:join (44) | `loop {` | unbounded until reviewed |
| kicad-pcb | outline.rs:join (49) | `for (j, p) in pieces.iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | outline.rs:join (89) | `for c in contours {` | unbounded until reviewed |
| kicad-pcb | outline.rs:polygon (109) | `for (i, a) in points.iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | padshape.rs:from_names (25) | `for n in names {` | unbounded until reviewed |
| kicad-pcb | padshape.rs:join (51) | `for (start, arc, end) in pieces {` | unbounded until reviewed |
| kicad-pcb | padshape.rs:rounded_chamfered_rect (88) | `for (sx, sy, cut, a0) in corners {` | unbounded until reviewed |
| kicad-pcb | padshape.rs:polygon (134) | `for (i, &from) in points.iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | padshape.rs:pts_contour (238) | `for item in pts.args() {` | unbounded until reviewed |
| kicad-pcb | padshape.rs:arc_stroke (315) | `return vec![circle(center, radius + h)];` | unbounded until reviewed |
| kicad-pcb | padshape.rs:stroke (399) | `for seg in &c.segments {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:list (25) | `for entry in entries.args() {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:list (37) | `for item in root.args() {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:list (40) | `for inner in item.args() {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:list (47) | `for item in root.args().iter().filter(&#124;n&#124; n.head() == Some("via")) {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:list (49) | `for (index, layer) in layers.iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:list (60) | `for layer in &layers {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:complete (119) | `for layer in layers.iter_mut() {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:complete (140) | `for (layer, pair) in layers.iter_mut().zip(pairs) {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:count (197) | `for layer in list.args().iter().filter_map(Node::text) {` | unbounded until reviewed |
| kicad-pcb | reader/layer_list.rs:count (203) | `for layer in on {` | unbounded until reviewed |
| kicad-pcb | reader.rs:audit_metadata (97) | `for _ in node.args() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:audit_metadata (104) | `for item in node.args() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:silk_shape (593) | `for s in &c.segments {` | unbounded until reviewed |
| kicad-pcb | reader.rs:mask_shape (738) | `for seg in &c.segments {` | unbounded until reviewed |
| kicad-pcb | reader.rs:mask_shape (768) | `for (contour, holes) in pieces {` | unbounded until reviewed |
| kicad-pcb | reader.rs:mask_shape (775) | `for _ in 0..too_thick {` | unbounded until reviewed |
| kicad-pcb | reader.rs:copper_edge (785) | `for s in &c.segments {` | unbounded until reviewed |
| kicad-pcb | reader.rs:barcode (1018) | `for contour in modules {` | unbounded until reviewed |
| kicad-pcb | reader.rs:table (1126) | `for style in [border, separators].into_iter().flatten() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:table (1140) | `for (cell, (a, b)) in cells.iter().zip(bounds) {` | unbounded until reviewed |
| kicad-pcb | reader.rs:table (1145) | `for (x1, y1, x2, y2, external, horizontal) in [` | unbounded until reviewed |
| kicad-pcb | reader.rs:zone (1623) | `for fp in n.children("filled_polygon") {` | unbounded until reviewed |
| kicad-pcb | reader.rs:zone (1664) | `for _ in 0..split.orphan_holes {` | unbounded until reviewed |
| kicad-pcb | reader.rs:zone (1671) | `for piece in split.pieces {` | unbounded until reviewed |
| kicad-pcb | reader.rs:footprint (1753) | `for item in fp.args() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:footprint (1828) | `for n in local_notes {` | unbounded until reviewed |
| kicad-pcb | reader.rs:footprint (1833) | `for m in fp.children("model") {` | unbounded until reviewed |
| kicad-pcb | reader.rs:footprint_variants (1881) | `for entry in fp.children("variant") {` | unbounded until reviewed |
| kicad-pcb | reader.rs:footprint_variants (1896) | `for item in entry.args() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:custom_pad (2075) | `for prim in all.iter().take(MAX_PRIMITIVES) {` | unbounded until reviewed |
| kicad-pcb | reader.rs:pad (2359) | `for l in pad` | unbounded until reviewed |
| kicad-pcb | reader.rs:pad (2369) | `for n in ["F.Cu", "B.Cu"] {` | unbounded until reviewed |
| kicad-pcb | reader.rs:pad (2391) | `targets = vec![self.all_copper()];` | unbounded until reviewed |
| kicad-pcb | reader.rs:pad (2394) | `targets = vec![self.all_copper()];` | unbounded until reviewed |
| kicad-pcb | reader.rs:pad (2451) | `for layer in targets {` | unbounded until reviewed |
| kicad-pcb | reader.rs:shown_layer_names (2529) | `for entry in layers.args() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:title_block_variables (2550) | `for (key, name) in [` | unbounded until reviewed |
| kicad-pcb | reader.rs:title_block_variables (2560) | `for c in tb.children("comment") {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read_layers (2681) | `for (order, entry) in layers.args().iter().enumerate() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read_stack (2747) | `for layer in entries.into_iter().rev() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read_stack (2755) | `for value in values {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read_stack (2821) | `for (i, name) in names.into_iter().rev().enumerate() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read_stack (2831) | `for layer in layers {` | unbounded until reviewed |
| kicad-pcb | reader.rs:board_variants (2863) | `for v in root` | unbounded until reviewed |
| kicad-pcb | reader.rs:board_variants (2885) | `for e in entries {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (2956) | `for (name, _) in &mut canonical.0 {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (2970) | `for layer in &mut with_purposes {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (2975) | `for (index, target) in resolved {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (2986) | `for n in root.children("net") {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (3031) | `r.fonts_unused = vec![true; r.embedded.len()];` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (3033) | `for n in font_notes {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (3037) | `for item in root.args() {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (3108) | `for (e, unused) in r.embedded.iter().zip(&r.fonts_unused) {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (3130) | `for (text, (raw, owner, layer)) in r.texts.iter_mut().zip(&r.sources) {` | unbounded until reviewed |
| kicad-pcb | reader.rs:read (3135) | `for item in r.copper {` | unbounded until reviewed |
| kicad-pcb | sexpr.rs:limit_numbers (129) | `for item in items.iter_mut().skip(1) {` | unbounded until reviewed |
| kicad-pcb | sexpr.rs:parse_limited (158) | `while let Some(c) = chars.next() {` | unbounded until reviewed |
| kicad-pcb | sexpr.rs:parse_limited (183) | `loop {` | unbounded until reviewed |
| kicad-pcb | sexpr.rs:parse_limited (205) | `loop {` | unbounded until reviewed |
| kicad-pcb | sexpr.rs:parse_limited (220) | `while let Some(&next) = chars.peek() {` | unbounded until reviewed |
| kicad-pcb | stackup.rs:fields (46) | `for field in nodes {` | unbounded until reviewed |
| kicad-pcb | stackup.rs:fields (59) | `for flag in field.args().iter().skip(1) {` | unbounded until reviewed |
| kicad-pcb | stackup.rs:read (78) | `for entry in stack.args() {` | unbounded until reviewed |
| kicad-pcb | text_vars.rs:resolve (125) | `for name in unknown {` | unbounded until reviewed |
| kicad-pcb | text_vars.rs:expand (160) | `while let Some(i) = rest.find("${") {` | unbounded until reviewed |
| kicad-pcb | text_vars.rs:notes (272) | `for (name, n) in self.unknown.iter().take(MAX_NAMES) {` | unbounded until reviewed |
| kicad-pcb | text_vars.rs:notes (292) | `for (name, n) in &self.cycles {` | unbounded until reviewed |
| gerber | aperture.rs:expression (256) | `while let Some(op @ (b'+' &#124; b'-')) = self.peek() {` | unbounded until reviewed |
| gerber | aperture.rs:term (268) | `loop {` | unbounded until reviewed |
| gerber | aperture.rs:factor (311) | `while self.peek().is_some_and(&#124;c&#124; c.is_ascii_digit()) {` | unbounded until reviewed |
| gerber | aperture.rs:factor (323) | `while self.peek().is_some_and(&#124;c&#124; c.is_ascii_digit() &#124;&#124; c == b'.') {` | unbounded until reviewed |
| gerber | aperture.rs:parse_macro (375) | `for word in words {` | unbounded until reviewed |
| gerber | aperture.rs:instantiate (412) | `for (i, v) in values.iter().enumerate().take(MAX_VARIABLE as usize) {` | unbounded until reviewed |
| gerber | aperture.rs:instantiate (416) | `for word in &self.words {` | unbounded until reviewed |
| gerber | aperture.rs:primitive (580) | `for _ in 0..rings {` | unbounded until reviewed |
| gerber | aperture.rs:primitive (598) | `for (w, h) in [(cl, ct), (ct, cl)] {` | unbounded until reviewed |
| gerber | component.rs:read (86) | `for flash in &file.components {` | unbounded until reviewed |
| gerber | component.rs:read (94) | `for (key, _) in &flash.attributes {` | unbounded until reviewed |
| gerber | component.rs:notes (189) | `for p in parts {` | unbounded until reviewed |
| gerber | component.rs:notes (245) | `for (name, count) in &tally.unread {` | unbounded until reviewed |
| gerber | component.rs:pads (320) | `for p in &file.pads {` | unbounded until reviewed |
| gerber | component.rs:pads (340) | `for (part, list) in by_part {` | unbounded until reviewed |
| gerber | drill.rs:read (210) | `for _ in digits.len()..(f.integers + f.decimals) {` | unbounded until reviewed |
| gerber | drill.rs:read (228) | `while let Some(letter) = rest.chars().next() {` | unbounded until reviewed |
| gerber | drill.rs:read (272) | `for raw in text.lines() {` | unbounded until reviewed |
| gerber | layer.rs:read (292) | `while i < bytes.len() && !r.ended {` | unbounded until reviewed |
| gerber | layer.rs:digits_value (346) | `for _ in 0..missing {` | unbounded until reviewed |
| gerber | layer.rs:unescape (372) | `let mut out = String::with_capacity(text.len());` | unbounded until reviewed |
| gerber | layer.rs:unescape (374) | `while let Some(c) = chars.next() {` | unbounded until reviewed |
| gerber | layer.rs:pairs (397) | `while let Some(letter) = rest.chars().next() {` | unbounded until reviewed |
| gerber | layer.rs:extended (547) | `for w in words.iter().skip(1) {` | unbounded until reviewed |
| gerber | layer.rs:attribute (687) | `for field in value.into_iter().flat_map(&#124;v&#124; v.split(',')) {` | unbounded until reviewed |
| gerber | layer.rs:attribute (697) | `for net in &values {` | unbounded until reviewed |
| gerber | layer.rs:close_sr (803) | `for ix in 0..x {` | unbounded until reviewed |
| gerber | layer.rs:close_sr (804) | `for iy in 0..y {` | unbounded until reviewed |
| gerber | layer.rs:close_sr (806) | `for o in &objects {` | unbounded until reviewed |
| gerber | layer.rs:word (871) | `for (letter, value) in parts {` | unbounded until reviewed |
| gerber | layer.rs:segment (1021) | `for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {` | unbounded until reviewed |
| gerber | layer.rs:flash (1177) | `for o in &block {` | unbounded until reviewed |
| gerber | layer.rs:end_region (1294) | `for c in contours {` | unbounded until reviewed |
| gerber | layer.rs:finish (1318) | `while let Some(frame) = self.frames.last() {` | unbounded until reviewed |
| gerber | layer.rs:wide_arc (1402) | `return Ok(vec![Area::solid(shape::circle(center, reach))]);` | unbounded until reviewed |
| gerber | layer.rs:hull (1444) | `for &p in points.iter() {` | unbounded until reviewed |
| gerber | layer.rs:hull (1445) | `while let [.., a, b] = lower.as_slice() {` | unbounded until reviewed |
| gerber | layer.rs:hull (1455) | `for &p in points.iter().rev() {` | unbounded until reviewed |
| gerber | layer.rs:hull (1456) | `while let [.., a, b] = upper.as_slice() {` | unbounded until reviewed |
| gerber | lib.rs:set_layers_mapped (191) | `for f in files {` | unbounded until reviewed |
| gerber | lib.rs:set_layers_mapped (312) | `for l in &mut result {` | unbounded until reviewed |
| gerber | lib.rs:read_set_mapped (343) | `for (name, _) in &mapping.0 {` | unbounded until reviewed |
| gerber | lib.rs:read_set_mapped (366) | `for (name, role) in effective.iter().copied() {` | unbounded until reviewed |
| gerber | lib.rs:read_set_mapped (442) | `for (name, role) in effective {` | unbounded until reviewed |
| gerber | shape.rs:contour_bounds (104) | `for s in &c.segments {` | unbounded until reviewed |
| gerber | shape.rs:polygon (230) | `let mut segments = Vec::with_capacity(points.len());` | unbounded until reviewed |
| gerber | shape.rs:polygon (231) | `for (i, &p) in points.iter().enumerate() {` | unbounded until reviewed |
| gerber | shape.rs:flatten (429) | `for s in &c.segments {` | unbounded until reviewed |
| gerber | shape.rs:flatten (440) | `for i in 0..n {` | unbounded until reviewed |
| gerber | shape.rs:signed_area (463) | `for (i, p) in points.iter().enumerate() {` | unbounded until reviewed |
| gerber | shape.rs:render (604) | `while let Some(&(dark, _)) = objects.get(i) {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (38) | `for e in elements.iter() {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (49) | `for segment in &board.outline.outer.segments {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (59) | `for (i, layer) in stack.iter().enumerate() {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (79) | `for track in tracks {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (95) | `for (i, l) in stack.iter().enumerate() {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (117) | `for g in graphics {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (120) | `for segment in contour.segments {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (149) | `for item in &board.copper {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (153) | `for (i, l) in stack.iter().enumerate() {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (168) | `for opening in &board.mask_openings {` | unbounded until reviewed |
| tscircuit-json | layer_list.rs:list (181) | `for l in stack {` | unbounded until reviewed |
| tscircuit-json | lib.rs:board_elements (258) | `for _ in 0..64 {` | unbounded until reviewed |
| tscircuit-json | lib.rs:rect (448) | `for ((cx, cy), start) in corners {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (583) | `for i in 1..copper_count.saturating_sub(1) {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (624) | `for (i, layer) in layers` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (683) | `for e in elements {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (700) | `for side in [Side::Top, Side::Bottom] {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (759) | `for via in vias {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (807) | `for _ in 0..missing {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (936) | `for item in &mut copper {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (955) | `for part in &mut components {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (1029) | `for column in &mut columns {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (1030) | `for (axis, degrees) in turns {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (1058) | `for (axis, degrees) in local_rotation.into_iter().enumerate() {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (1136) | `for (what, count) in std::mem::take(&mut self.skipped) {` | unbounded until reviewed |
| tscircuit-json | lib.rs:read (1142) | `for (kind, count) in std::mem::take(&mut self.unusable) {` | unbounded until reviewed |
| tscircuit-json | lib.rs:silk_text (1331) | `for (row, line) in lines.iter().enumerate() {` | unbounded until reviewed |
| tscircuit-json | lib.rs:silk_text (1340) | `for (i, c) in line.iter().enumerate() {` | unbounded until reviewed |
| tscircuit-json | lib.rs:silk_text (1344) | `for run in runs {` | unbounded until reviewed |
| tscircuit-json | lib.rs:traces (2000) | `for p in route {` | unbounded until reviewed |
| tscircuit-json | loss.rs:notes (9) | `for e in elements {` | unbounded until reviewed |
| tscircuit-json | loss.rs:notes (23) | `for key in fields.keys().filter(&#124;key&#124; {` | unbounded until reviewed |
| tscircuit-json | mapping.rs:apply (13) | `for layer in &mut sources {` | unbounded until reviewed |
| tscircuit-json | mapping.rs:apply (20) | `for row in listed {` | unbounded until reviewed |
| tscircuit-json | mapping.rs:apply (42) | `for (name, role) in &mut canonical.0 {` | unbounded until reviewed |
| tscircuit-json | mapping.rs:apply (60) | `for (index, target) in resolved {` | unbounded until reviewed |
| tscircuit-json | mapping.rs:apply (66) | `for opening in std::mem::take(&mut board.mask_openings) {` | unbounded until reviewed |
| tscircuit-json | mapping.rs:apply (91) | `for item in std::mem::take(&mut board.copper) {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (251) | `for element in &self.elements {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (261) | `for (count, message) in [` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (297) | `for (net, a) in self.wires {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (369) | `for (id, count) in omitted {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (381) | `for (net, a) in self.vias {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (487) | `for (count, severity, message) in [` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (529) | `for a in self.holes {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (547) | `for el in self.elements {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (569) | `for field in el.keys().filter(&#124;k&#124; {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (619) | `for (tag, a, vertices) in pads {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (763) | `for layer in layers {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (782) | `for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)).take(8) {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (842) | `for (what, count) in dropped {` | unbounded until reviewed |
| eagle-brd | copper.rs:draw (853) | `for (count, place) in [(bad_holes, "board"), (bad_package_holes, "package")] {` | unbounded until reviewed |
| eagle-brd | copper.rs:shape (1012) | `for (p, q) in points.iter().zip(points.iter().cycle().skip(1)).take(4) {` | unbounded until reviewed |
| eagle-brd | copper.rs:shape (1019) | `for v in vertices {` | unbounded until reviewed |
| eagle-brd | copper.rs:shape (1027) | `while kept.len() > 1` | unbounded until reviewed |
| eagle-brd | copper.rs:shape (1038) | `for (p, q) in kept` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (56) | `for id in self.declared.keys() {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (61) | `for id in order.iter().skip(ids.len()) {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (93) | `for e in &self.elements {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (103) | `for (tag, a, package) in &self.objects {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (109) | `for mirror in mirrors {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (142) | `for id in targets {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (158) | `for (i, id) in order.iter().enumerate() {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (166) | `for id in self.declared.keys() {` | unbounded until reviewed |
| eagle-brd | layers.rs:prepare (188) | `for (i, target) in mapping.resolve(&out.board.layers, &mut out.notes)? {` | unbounded until reviewed |
| eagle-brd | lib.rs:detect (36) | `for _ in 0..20_000 {` | unbounded until reviewed |
| eagle-brd | lib.rs:inside (194) | `for e in edges {` | unbounded until reviewed |
| eagle-brd | lib.rs:inside (213) | `for angle in [a, 180.0 - a] {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (277) | `loop {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (291) | `for attr in e.attributes() {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (533) | `for (name, n) in dropped {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (537) | `while let Some(first) = edges.pop() {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (540) | `let mut chain = vec![first];` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (541) | `while !near(start, end) {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (570) | `for c in contours {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (581) | `for (c, r) in &circles {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (656) | `for (i, id) in ids.iter().enumerate() {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (679) | `for (i, id) in ids.iter().enumerate() {` | unbounded until reviewed |
| eagle-brd | lib.rs:read_with_map (715) | `for n in &out.notes {` | unbounded until reviewed |
| eagle-brd | mapping.rs:apply (15) | `for item in std::mem::take(&mut board.copper) {` | unbounded until reviewed |
| eagle-brd | pour.rs:points (46) | `for s in &c.segments {` | unbounded until reviewed |
| eagle-brd | pour.rs:points (86) | `for i in 0..=count {` | unbounded until reviewed |
| eagle-brd | pour.rs:ring (110) | `while line.0.len() > 1` | unbounded until reviewed |
| eagle-brd | pour.rs:stadium (156) | `for (at, start) in [` | unbounded until reviewed |
| eagle-brd | pour.rs:stadium (168) | `for i in 0..=half {` | unbounded until reviewed |
| eagle-brd | pour.rs:contour_bounds (196) | `for segment in &c.segments {` | unbounded until reviewed |
| eagle-brd | pour.rs:stroke (327) | `for pair in line.0.windows(2) {` | unbounded until reviewed |
| eagle-brd | pour.rs:expanded (346) | `for polygon in &shape.0 {` | unbounded until reviewed |
| eagle-brd | pour.rs:expanded (347) | `for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {` | unbounded until reviewed |
| eagle-brd | pour.rs:append (363) | `for p in &shape.0 {` | unbounded until reviewed |
| eagle-brd | pour.rs:append (364) | `for ring in std::iter::once(p.exterior()).chain(p.interiors()) {` | unbounded until reviewed |
| eagle-brd | pour.rs:geometry (451) | `for (x, y) in [` | unbounded until reviewed |
| eagle-brd | pour.rs:geometry (474) | `let shape = MultiPolygon(vec![Polygon::new(LineString::new(coords), vec![])]);` | unbounded until reviewed |
| eagle-brd | pour.rs:geometry (493) | `for c in shapes {` | unbounded until reviewed |
| eagle-brd | pour.rs:fill (525) | `for key in [` | unbounded until reviewed |
| eagle-brd | pour.rs:fill (579) | `for (pour_index, (net, a, vertices)) in saved.into_iter().enumerate() {` | unbounded until reviewed |
| eagle-brd | pour.rs:fill (665) | `for (graphic, cached) in out.board.graphics.iter().zip(&graphic_bounds) {` | unbounded until reviewed |
| eagle-brd | pour.rs:fill (697) | `for (item, cached) in out.board.copper.iter().zip(&copper_bounds) {` | unbounded until reviewed |
| eagle-brd | pour.rs:fill (724) | `for (l, n, r, shape) in &previous {` | unbounded until reviewed |
| eagle-brd | pour.rs:fill (794) | `for p in &result.0 {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw_one (192) | `for g in &mut graphics {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw_one (211) | `for graphic in graphics {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw_one (219) | `for segment in contour.segments {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw (281) | `for (tag, a, v) in plain {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw (291) | `for (index, el) in elements.iter().enumerate() {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw (311) | `for (tag, a, v) in shapes {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw (357) | `for a in attrs {` | unbounded until reviewed |
| eagle-brd | silk.rs:draw (394) | `for (kind, n) in dropped {` | unbounded until reviewed |
| odbpp | copper.rs:ring (187) | `let mut out: Vec<Point> = Vec::with_capacity(points.len());` | unbounded until reviewed |
| odbpp | copper.rs:ring (188) | `for p in points {` | unbounded until reviewed |
| odbpp | copper.rs:inside (203) | `for pair in ring.windows(2) {` | unbounded until reviewed |
| odbpp | copper.rs:parse_as (257) | `for line in all {` | unbounded until reviewed |
| odbpp | copper.rs:parse_as (272) | `let rest: Vec<&str> = words.collect();` | unbounded until reviewed |
| odbpp | copper.rs:finish_surface (510) | `for (island, pts) in &s.done {` | unbounded until reviewed |
| odbpp | copper.rs:finish_surface (524) | `for hole in holes {` | unbounded until reviewed |
| odbpp | copper.rs:finish_surface (535) | `for (outer, holes) in islands {` | unbounded until reviewed |
| odbpp | copper.rs:parse_nets (562) | `for line in all {` | unbounded until reviewed |
| odbpp | copper.rs:read (659) | `for signal in job.signals() {` | unbounded until reviewed |
| odbpp | copper.rs:read (679) | `for (feature, shape) in layer.found {` | unbounded until reviewed |
| odbpp | copper.rs:read (741) | `for (why, n) in layer.lost {` | unbounded until reviewed |
| odbpp | copper.rs:read (747) | `for (feature, at, d) in layer.via_pads {` | unbounded until reviewed |
| odbpp | copper.rs:read (763) | `for (why, n) in lost {` | unbounded until reviewed |
| odbpp | drills.rs:near (37) | `for dx in [-1i64, 0, 1] {` | unbounded until reviewed |
| odbpp | drills.rs:near (38) | `for dy in [-1i64, 0, 1] {` | unbounded until reviewed |
| odbpp | drills.rs:tools (81) | `for line in text_lines(bytes, MAX_FEATURE_BYTES, "drill tools")? {` | unbounded until reviewed |
| odbpp | drills.rs:read (182) | `for layer in matrix.layers.iter().filter(&#124;l&#124; l.kind == "DRILL") {` | unbounded until reviewed |
| odbpp | drills.rs:read (211) | `for line in text_lines(&bytes, MAX_FEATURE_BYTES, "drill features")? {` | unbounded until reviewed |
| odbpp | drills.rs:read (305) | `for (id, (_, at, _, _)) in vias.round.iter().enumerate() {` | unbounded until reviewed |
| odbpp | drills.rs:read (308) | `let mut used = vec![false; vias.round.len()];` | unbounded until reviewed |
| odbpp | drills.rs:read (310) | `for hit in via_hits {` | unbounded until reviewed |
| odbpp | drills.rs:read (326) | `for i in found {` | unbounded until reviewed |
| odbpp | drills.rs:read (362) | `for (id, item) in board.copper.iter().enumerate() {` | unbounded until reviewed |
| odbpp | drills.rs:read (368) | `for hit in hole_hits {` | unbounded until reviewed |
| odbpp | drills.rs:read (370) | `for id in grid.near(hit.at) {` | unbounded until reviewed |
| odbpp | info.rs:parse (46) | `for line in &all {` | unbounded until reviewed |
| odbpp | lib.rs:text_lines (83) | `for line in text.split('\n') {` | unbounded until reviewed |
| odbpp | lib.rs:lines (109) | `for line in text.split('\n') {` | unbounded until reviewed |
| odbpp | lib.rs:find_root (137) | `for name in &names {` | unbounded until reviewed |
| odbpp | lib.rs:layer_listing_counted (279) | `for (l, m) in listing.iter_mut().zip(&self.matrix.layers) {` | unbounded until reviewed |
| odbpp | lib.rs:not_read (459) | `for l in &self.matrix.layers {` | unbounded until reviewed |
| odbpp | mask.rs:near (79) | `for dx in [-1i64, 0, 1] {` | unbounded until reviewed |
| odbpp | mask.rs:near (80) | `for dy in [-1i64, 0, 1] {` | unbounded until reviewed |
| odbpp | mask.rs:pad_outline (108) | `for (cx, cy, start) in [` | unbounded until reviewed |
| odbpp | mask.rs:read (198) | `for layer in job.matrix.layers.iter().filter(&#124;l&#124; l.kind == "SOLDER_MASK") {` | unbounded until reviewed |
| odbpp | mask.rs:read (215) | `for (_, shape) in read.found {` | unbounded until reviewed |
| odbpp | mask.rs:read (242) | `for (why, n) in read.lost {` | unbounded until reviewed |
| odbpp | mask.rs:read (250) | `for (id, o) in openings.iter().enumerate() {` | unbounded until reviewed |
| odbpp | mask.rs:read (263) | `for item in &mut board.copper {` | unbounded until reviewed |
| odbpp | mask.rs:read (265) | `for (k, state) in tented.iter_mut().enumerate() {` | unbounded until reviewed |
| odbpp | mask.rs:read (289) | `for item in &board.copper {` | unbounded until reviewed |
| odbpp | mask.rs:read (324) | `for o in &openings {` | unbounded until reviewed |
| odbpp | mask.rs:read (379) | `for (why, n) in lost {` | unbounded until reviewed |
| odbpp | matrix.rs:parse (79) | `for line in &all {` | unbounded until reviewed |
| odbpp | matrix.rs:parse (112) | `for l in &matrix.layers {` | unbounded until reviewed |
| odbpp | outline.rs:parse_profile (79) | `for line in all {` | unbounded until reviewed |
| odbpp | outline.rs:parse_profile (89) | `let rest: Vec<&str> = words.collect();` | unbounded until reviewed |
| odbpp | outline.rs:parse_profile (119) | `current = Some((island, vec![start]));` | unbounded until reviewed |
| odbpp | outline.rs:parse_edges (200) | `for line in all {` | unbounded until reviewed |
| odbpp | outline.rs:parse_edges (210) | `let rest: Vec<&str> = words.collect();` | unbounded until reviewed |
| odbpp | outline.rs:build (366) | `let mut exact = vec![false; contours.len()];` | unbounded until reviewed |
| odbpp | outline.rs:build (371) | `while !pending.is_empty() {` | unbounded until reviewed |
| odbpp | outline.rs:build (373) | `let mut chain = vec![s];` | unbounded until reviewed |
| odbpp | outline.rs:build (375) | `while !closed {` | unbounded until reviewed |
| odbpp | outline.rs:build (411) | `for (center, radius) in edges.circles {` | unbounded until reviewed |
| odbpp | outline.rs:build (443) | `cutouts: contours.collect(),` | unbounded until reviewed |
| odbpp | parts.rs:read (34) | `for layer in job.matrix.layers.iter().filter(&#124;l&#124; l.kind == "COMPONENT") {` | unbounded until reviewed |
| odbpp | parts.rs:read (51) | `for line in text_lines(&bytes, MAX_FEATURE_BYTES, "components")? {` | unbounded until reviewed |
| odbpp | parts.rs:read (131) | `for line in text_lines(&bytes, MAX_FEATURE_BYTES, "eda/data")? {` | unbounded until reviewed |
| odbpp | parts.rs:read (173) | `for (n, what) in [` | unbounded until reviewed |
| odbpp | parts.rs:read (197) | `for package in packages {` | unbounded until reviewed |
| odbpp | paste.rs:read (35) | `for matrix_layer in layers(job) {` | unbounded until reviewed |
| odbpp | paste.rs:read (60) | `for (_, shape) in parsed.found {` | unbounded until reviewed |
| odbpp | paste.rs:read (84) | `for (why, n) in parsed.lost {` | unbounded until reviewed |
| odbpp | protection.rs:read (31) | `for (id, item) in board.copper.iter().enumerate() {` | unbounded until reviewed |
| odbpp | protection.rs:read (37) | `for layer in job.matrix.layers.iter().filter(&#124;l&#124; recognized(l)) {` | unbounded until reviewed |
| odbpp | protection.rs:read (59) | `for (_, shape) in parsed.found {` | unbounded until reviewed |
| odbpp | protection.rs:read (66) | `for dx in [-1i64, 0, 1] {` | unbounded until reviewed |
| odbpp | protection.rs:read (67) | `for dy in [-1i64, 0, 1] {` | unbounded until reviewed |
| odbpp | protection.rs:read (71) | `for id in ids {` | unbounded until reviewed |
| odbpp | silk.rs:outline (65) | `for (k, (cx, cy, start)) in corners.iter().enumerate() {` | unbounded until reviewed |
| odbpp | silk.rs:read (118) | `for matrix_layer in layers(job) {` | unbounded until reviewed |
| odbpp | silk.rs:read (144) | `for (record, shape) in &parsed.found {` | unbounded until reviewed |
| odbpp | silk.rs:read (162) | `for (why, n) in parsed.lost {` | unbounded until reviewed |
| odbpp | silk.rs:notes (272) | `for (why, n) in left.lost {` | unbounded until reviewed |
| odbpp | stack.rs:read_thickness (36) | `for line in all {` | unbounded until reviewed |
| odbpp | stack.rs:thicknesses (75) | `let mut out = Vec::with_capacity(rows.len());` | unbounded until reviewed |
| odbpp | stack.rs:thicknesses (77) | `for l in rows {` | unbounded until reviewed |
| odbpp | stack.rs:measured_stack (142) | `for (i, l) in rows.iter().enumerate() {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (63) | `loop {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (424) | `for (layer, p) in pads {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (562) | `for ((stack, x, y), (d, status, _)) in holes {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (595) | `for (kind, count) in losses {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (602) | `for g in std::mem::take(&mut out.board.graphics) {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (639) | `for item in &mut out.board.copper {` | unbounded until reviewed |
| ipc2581 | copper.rs:read (641) | `for (state, (bottom, present)) in tented.iter_mut().zip(mask_sides) {` | unbounded until reviewed |
| ipc2581 | copper.rs:validate_references (682) | `loop {` | unbounded until reviewed |
| ipc2581 | copper.rs:validate_references (705) | `for (attr, space) in [` | unbounded until reviewed |
| ipc2581 | copper.rs:validate_references (738) | `for (target, source) in uses {` | unbounded until reviewed |
| ipc2581 | copper.rs:validate_references (751) | `while let Some(key) = ready.pop() {` | unbounded until reviewed |
| ipc2581 | copper.rs:validate_references (753) | `for child in children {` | unbounded until reviewed |
| ipc2581 | copper.rs:pad_outline (851) | `for (cx, cy, start) in [` | unbounded until reviewed |
| ipc2581 | copper.rs:measure_expansion (895) | `for item in &out.board.copper {` | unbounded until reviewed |
| ipc2581 | copper.rs:measure_expansion (925) | `for side in sides {` | unbounded until reviewed |
| ipc2581 | copper.rs:measure_expansion (935) | `for &(side, at, shape, ox, oy, turn) in drawn {` | unbounded until reviewed |
| ipc2581 | copper.rs:measure_expansion (938) | `'cells: for dx in -1..=1 {` | unbounded until reviewed |
| ipc2581 | copper.rs:measure_expansion (939) | `for dy in -1..=1 {` | unbounded until reviewed |
| ipc2581 | copper.rs:measure_expansion (945) | `for &(uat, ushape, ux, uy, uturn) in unders.get(&key).into_iter().flatten() {` | unbounded until reviewed |
| ipc2581 | copper.rs:move_contour (988) | `for segment in &mut contour.segments {` | unbounded until reviewed |
| ipc2581 | layers.rs:inventory (18) | `loop {` | unbounded until reviewed |
| ipc2581 | layers.rs:inventory (130) | `for l in &out.board.layers {` | unbounded until reviewed |
| ipc2581 | layers.rs:inventory (145) | `for name in declarations {` | unbounded until reviewed |
| ipc2581 | lib.rs:attrs (42) | `for item in e.attributes() {` | unbounded until reviewed |
| ipc2581 | lib.rs:detect (78) | `for _ in 0..100 {` | unbounded until reviewed |
| ipc2581 | lib.rs:contains (128) | `for segment in &contour.segments {` | unbounded until reviewed |
| ipc2581 | lib.rs:winding (164) | `for s in &mut c.segments {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (206) | `loop {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (433) | `for key in ["plusTol", "minusTol"] {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (620) | `while !edges.is_empty() {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (623) | `let mut segments = vec![s];` | unbounded until reviewed |
| ipc2581 | lib.rs:read (624) | `while !near(first, end) {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (656) | `for (center, radius) in circles {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (658) | `c.segments=vec![Segment::Arc{center,radius,start_deg:0.0,end_deg:0.0,clockwise:false}];` | unbounded until reviewed |
| ipc2581 | lib.rs:read (668) | `for (seq, name, t) in &stack {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (677) | `for (_, name, t) in stack.iter().rev() {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (711) | `for (i, name) in names.into_iter().rev().enumerate() {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (749) | `for (name, (role, side)) in declared {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (792) | `for c in &mut out.board.outline.cutouts {` | unbounded until reviewed |
| ipc2581 | lib.rs:read (800) | `for (kind, count) in dropped {` | unbounded until reviewed |
| ipc2581 | parts.rs:read (28) | `loop {` | unbounded until reviewed |
| ipc2581 | parts.rs:read (128) | `for (id, fitted) in refs.drain(..) {` | unbounded until reviewed |
| ipc2581 | parts.rs:read (154) | `for (id, (a, at, rotation, located)) in components {` | unbounded until reviewed |
| ipc2581 | parts.rs:read (172) | `for pin in numbers {` | unbounded until reviewed |
| ipc2581 | parts.rs:read (197) | `for kind in kinds {` | unbounded until reviewed |
| ipc2581 | parts.rs:read (203) | `for (count, label) in [` | unbounded until reviewed |
| board-step | lib.rs:samples (267) | `for k in 1..steps {` | unbounded until reviewed |
| board-step | lib.rs:polygon (276) | `for e in edges {` | unbounded until reviewed |
| board-step | lib.rs:simple (303) | `for i in 0..n {` | unbounded until reviewed |
| board-step | lib.rs:simple (308) | `for j in i.saturating_add(2)..n {` | unbounded until reviewed |
| board-step | lib.rs:inside (337) | `for (a, b) in points.iter().zip(next) {` | unbounded until reviewed |
| board-step | lib.rs:reverse (385) | `for e in edges.iter_mut() {` | unbounded until reviewed |
| board-step | lib.rs:contour_edges (400) | `for segment in &contour.segments {` | unbounded until reviewed |
| board-step | lib.rs:contour_edges (432) | `for k in 0..pieces {` | unbounded until reviewed |
| board-step | lib.rs:contour_edges (455) | `for i in 0..count {` | unbounded until reviewed |
| board-step | lib.rs:bounds (545) | `for p in points {` | unbounded until reviewed |
| board-step | lib.rs:drills (615) | `for item in &board.copper {` | unbounded until reviewed |
| board-step | lib.rs:dense (705) | `for e in edges {` | unbounded until reviewed |
| board-step | lib.rs:dense (712) | `for k in 0..steps {` | unbounded until reviewed |
| board-step | lib.rs:root (845) | `while let Some(&p) = parent.get(i) {` | unbounded until reviewed |
| board-step | lib.rs:root (857) | `for (i, a) in kept.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:root (858) | `for (j, b) in kept` | unbounded until reviewed |
| board-step | lib.rs:root (877) | `let mut slot_of: Vec<Option<usize>> = vec![None; n];` | unbounded until reviewed |
| board-step | lib.rs:root (878) | `for (i, hole) in kept.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:root (898) | `for group in groups {` | unbounded until reviewed |
| board-step | lib.rs:root (912) | `for &candidate in &indexed {` | unbounded until reviewed |
| board-step | lib.rs:keep_clear (1013) | `for hole in group {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1048) | `let mut crossings: Vec<Vec<(f64, Point)>> = vec![Vec::new(); circles.len()];` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1049) | `for (i, &(ci, ri)) in circles.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1050) | `for (j, &(cj, rj)) in circles.iter().enumerate().skip(i.saturating_add(1)) {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1067) | `for p in [` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1095) | `for (i, &(c, r)) in circles.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1101) | `for (k, &(from, start)) in list.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1131) | `let mut order = vec![0usize];` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1132) | `let mut used = vec![false; arcs.len()];` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1134) | `loop {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1158) | `for &index in &order {` | unbounded until reviewed |
| board-step | lib.rs:union_outline (1168) | `for (start, end) in [(arc.start, mid), (mid, arc.end)] {` | unbounded until reviewed |
| board-step | lib.rs:inset_outline (1208) | `for (k, &(edge, circle)) in outline.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:profile (1285) | `for &other in neighbors {` | unbounded until reviewed |
| board-step | lib.rs:profile_with_filter (1317) | `for (index, cutout) in board.outline.cutouts.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:profile_with_filter (1381) | `for mut hole in holes {` | unbounded until reviewed |
| board-step | lib.rs:profile_with_filter (1486) | `for (count, why) in [` | unbounded until reviewed |
| board-step | lib.rs:profile_with_filter (1527) | `for item in cuts {` | unbounded until reviewed |
| board-step | lib.rs:real (1630) | `while s.ends_with('0') {` | unbounded until reviewed |
| board-step | lib.rs:text (1639) | `for c in s.chars() {` | unbounded until reviewed |
| board-step | lib.rs:ring (1752) | `for e in &edges {` | unbounded until reviewed |
| board-step | lib.rs:ring (1763) | `for (i, e) in edges.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:ring (1770) | `for (z, v0, v1, list) in [(z0, b0, b1, &mut bottom), (z1, t0, t1, &mut top)] {` | unbounded until reviewed |
| board-step | lib.rs:side_faces (1802) | `for (i, e) in ring.edges.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:body (1847) | `let mut rings = vec![ring(w, outer, (z0, z1), stats)];` | unbounded until reviewed |
| board-step | lib.rs:body (1848) | `for opening in openings {` | unbounded until reviewed |
| board-step | lib.rs:body (1852) | `for r in &rings {` | unbounded until reviewed |
| board-step | lib.rs:body (1859) | `for (k, r) in rings.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:body (1879) | `for pocket in pockets {` | unbounded until reviewed |
| board-step | lib.rs:body (1898) | `let mut end_bounds = vec![bound];` | unbounded until reviewed |
| board-step | lib.rs:body (1899) | `for mut island in pocket.islands {` | unbounded until reviewed |
| board-step | lib.rs:finish (2012) | `for (i, line) in w.lines.iter().enumerate() {` | unbounded until reviewed |
| board-step | lib.rs:write (2082) | `for mut island in profile.islands {` | unbounded until reviewed |
| board-step | lib.rs:tubes_unions_and_edges (2284) | `for t in list {` | unbounded until reviewed |
| board-step | lib.rs:tubes_unions_and_edges (2327) | `for u in unions {` | unbounded until reviewed |
| board-step | lib.rs:tubes_unions_and_edges (2369) | `for island in &u.islands {` | unbounded until reviewed |
| board-step | lib.rs:tubes_unions_and_edges (2388) | `for edge in edges.iter().filter(&#124;h&#124; h.plated) {` | unbounded until reviewed |
| board-step | lib.rs:sphere (2444) | `for (from, to) in [(va, vb), (vb, va)] {` | unbounded until reviewed |
| board-step | lib.rs:sphere (2456) | `for edges in [north_edges, south_edges] {` | unbounded until reviewed |
| board-step | lib.rs:solids (2545) | `for s in list {` | unbounded until reviewed |
| board-step | lib.rs:extrusion (2574) | `for o in &s.openings {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (30) | `for (index, face) in faces.iter().enumerate() {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (37) | `for p in &face.corners {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (58) | `for (i, a) in ids.iter().enumerate() {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (142) | `let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];` | unbounded until reviewed |
| board-step | mesh.rs:mesh (144) | `for uses in edges.values() {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (151) | `for (i, _) in uses {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (165) | `for start in 0..faces.len() {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (169) | `let mut pending = vec![start];` | unbounded until reviewed |
| board-step | mesh.rs:mesh (172) | `while let Some(i) = pending.pop() {` | unbounded until reviewed |
| board-step | mesh.rs:mesh (178) | `for j in n {` | unbounded until reviewed |
| board-step | notch.rs:intersections (50) | `let mut out = vec![a.start, a.end, b.start, b.end];` | unbounded until reviewed |
| board-step | notch.rs:intersections (70) | `for t in [` | unbounded until reviewed |
| board-step | notch.rs:intersections (95) | `for sign in [-1.0, 1.0] {` | unbounded until reviewed |
| board-step | notch.rs:contains (111) | `for e in edges {` | unbounded until reviewed |
| board-step | notch.rs:contains (112) | `let mut ts = vec![0.0, 1.0];` | unbounded until reviewed |
| board-step | notch.rs:contains (114) | `for angle in [PI / 2.0, 3.0 * PI / 2.0] {` | unbounded until reviewed |
| board-step | notch.rs:contains (121) | `for pair in ts.windows(2) {` | unbounded until reviewed |
| board-step | notch.rs:subtract (165) | `for (source, other, invert) in [` | unbounded until reviewed |
| board-step | notch.rs:subtract (169) | `for e in source {` | unbounded until reviewed |
| board-step | notch.rs:subtract (170) | `let mut ts = vec![0.0, 1.0];` | unbounded until reviewed |
| board-step | notch.rs:subtract (171) | `for o in other {` | unbounded until reviewed |
| board-step | notch.rs:subtract (172) | `for p in intersections(e, o) {` | unbounded until reviewed |
| board-step | notch.rs:subtract (178) | `for pair in ts.windows(2) {` | unbounded until reviewed |
| board-step | notch.rs:subtract (214) | `for e in pieces {` | unbounded until reviewed |
| board-step | notch.rs:subtract (223) | `let mut ordered = vec![unique.first().copied()?];` | unbounded until reviewed |
| board-step | notch.rs:subtract (225) | `while !unique.is_empty() {` | unbounded until reviewed |
| board-step | notch.rs:lining (265) | `for pair in arcs.windows(2) {` | unbounded until reviewed |
| board-step | polyhedron.rs:shapes (64) | `for shape in list {` | unbounded until reviewed |
| board-step | polyhedron.rs:normal (107) | `for (i, a) in corners.iter().enumerate() {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (141) | `for face in &p.faces {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (149) | `for c in face {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (167) | `while ids.len() > 1 && ids.first() == ids.last() {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (177) | `for c in &corners {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (184) | `for face in &faces {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (185) | `for (i, &a) in face.iter().enumerate() {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (228) | `for face in &faces {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (230) | `for (i, &a) in face.iter().enumerate() {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (262) | `bounds_of.push(vec![bound]);` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (265) | `for pit in &p.pits {` | unbounded until reviewed |
| board-step | polyhedron.rs:polyhedron (321) | `for (bounds, plane) in bounds_of.iter().zip(&planes) {` | unbounded until reviewed |
| board-step | union.rs:intersections (83) | `for t in [` | unbounded until reviewed |
| board-step | union.rs:intersections (121) | `for sign in [-1.0, 1.0] {` | unbounded until reviewed |
| board-step | union.rs:overlaps (174) | `for (h, other) in [(a, b), (b, a)] {` | unbounded until reviewed |
| board-step | union.rs:overlaps (175) | `for edge in hole_edges(h) {` | unbounded until reviewed |
| board-step | union.rs:overlaps (176) | `let mut cuts = vec![0.0, 1.0];` | unbounded until reviewed |
| board-step | union.rs:overlaps (177) | `for e in hole_edges(other) {` | unbounded until reviewed |
| board-step | union.rs:boundaries (202) | `for (i, edges) in walls.iter().enumerate() {` | unbounded until reviewed |
| board-step | union.rs:boundaries (203) | `for &edge in edges {` | unbounded until reviewed |
| board-step | union.rs:boundaries (204) | `let mut cuts = vec![0.0, 1.0];` | unbounded until reviewed |
| board-step | union.rs:boundaries (205) | `for other in &walls {` | unbounded until reviewed |
| board-step | union.rs:boundaries (206) | `for &e in other {` | unbounded until reviewed |
| board-step | union.rs:boundaries (216) | `for pair in cuts.windows(2) {` | unbounded until reviewed |
| board-step | union.rs:boundaries (257) | `while let Some(first) = pieces.pop() {` | unbounded until reviewed |
| board-step | union.rs:boundaries (258) | `let mut ordered = vec![first];` | unbounded until reviewed |
| board-step | union.rs:boundaries (259) | `while distance(ordered.last()?.end, first.start) >= 1e-8 {` | unbounded until reviewed |
| board-step | union.rs:boundaries (264) | `for (i, e) in ordered.iter().enumerate() {` | unbounded until reviewed |
| board-step | union.rs:inset (318) | `for &e in edges {` | unbounded until reviewed |
| board-step | union.rs:inset (365) | `for i in 0..shifted.len() {` | unbounded until reviewed |
| board-step | union.rs:inset (382) | `for (i, &e) in shifted.iter().enumerate() {` | unbounded until reviewed |
| board-step | union.rs:inset (413) | `for (i, &a) in out.iter().enumerate() {` | unbounded until reviewed |
| board-step | union.rs:inset (414) | `for (j, &b) in out.iter().enumerate().skip(i.saturating_add(2)) {` | unbounded until reviewed |
