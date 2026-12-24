# Reader loss accounting

We report design information a user would otherwise miss. We do not report
that a source record was only partially copied: the neutral model is a physical
board, rather than an archive of the source file. Existing notes keep their wording.

## KiCad

| Design information | Notes |
|---|---|
| Net ties | Counted Info per pad group; touching copper remains modeled |
| Locked objects | Counted Info per object carrying a locked flag; geometry remains modeled |
| Fab, courtyard, and user-layer items | Existing counted unsupported-layer notes |
| Keepouts | Existing keep-out zone notes |
| Clearance, thermal, paste, teardrop, and unused-layer settings | Counted Info for unretained rule fields |
| Duplicate pad numbers used as jumpers | Counted Info for unretained electrical setting |
| Dimensions, tables, and unsupported records | Existing counted dispatch notes; geometry alone cannot preserve their semantics |
| Unknown footprint child records | Counted Dropped by record type |
| Geometry approximations and unavailable models | Existing geometry and model notes |

We deliberately omit notes for UUIDs, timestamps, generator/version records,
paper, general, and title records, descriptions, tags, sheet paths, and embedded
font settings. Layers, setup, and variants create no blanket note when their
modeled values are read. The footprint attribute `smd` creates no note; DNP is retained as
fitted state. The other marks, net ties, locks, and groups are kept by a conversion and counted
in notes by any other read.
Hidden properties keep their values for text resolution and are not drawn, as
saved; this is not a design loss. No generic partial-record note is emitted.

The CC0 feature sweep checks one net-tie group and four locks, and rejects
bookkeeping notes. The existing DNP/variant fixture checks fitted parts and the
LITE variant and rejects spurious variant diagnostics.

## Altium

We retain the established design-specific diagnostics: unsupported record kinds
and layers, keepouts, dimensions, and unread design streams, polygon pour settings,
scoped solder-mask rules, unsupported pad/via settings, and model/font/geometry
losses and approximations. We learn no new binary layouts in this change.

We remove the blanket accounting pass rather than guessing which unknown bytes
have design meaning. Headers, identifiers, file versions, lookup tables, caches,
and the fact that known records contain unmodeled fields do not warrant a note.
A stream's presence or byte count alone does not establish a design loss.

There are no new Altium notes in this revision. We restore the package manifest
hashes and reader test assertions from before the blanket accounting pass. No
asset hashes or geometry expectations change. The package identity test continues
to cover every fixture and all three selection modes. The PR description records
the hash derivation; no generated manifest derivation document is retained.

## Circuit JSON

| Design information | Notes |
|---|---|
| Ignored source/schematic elements | Counted Info by type, excluding lookup components and error diagnostics |
| Paste, courtyard, fabrication, and unknown PCB elements | Existing counted Dropped dispatch |
| Unknown non-PCB elements | Counted Dropped by type |
| Unnamed PCB placements | Counted Dropped; no named placement can be retained |
| Unretained placement, clearance, paste, and minimum-rule instructions | Counted Info by field name |
| Unsupported shapes, routes, layers, and models | Existing geometry/model diagnostics |

Lookup identifiers and links, supported element records, and arbitrary unknown
fields do not receive blanket loss notes. False flags and null fields create no note. Specific design fields are audited
explicitly, so new bookkeeping fields do not create a warning. The component
fixture checks ignored schematic elements and suppresses inactive placement flags;
synthetic active placement and clearance fields check the instruction notes. Unknown elements and unnamed placements
have separate counted regression tests.

## Gerber

The reader takes a set of layer files (Gerber X2 and X3), drill files and a job
file. Each kind of design information is retained, reported by a counted note,
or deliberately ignored as bookkeeping.

| Design information | Where | Status |
|---|---|---|
| Copper, legend, and mask images, the profile, holes, slots, plating, blind and buried spans | Layer and drill files | Retained |
| Parts (`ComponentMain`, `.C`, `.CRot`, `.CFtp`, `.CVal`, `.CHgt`) and their SMD pads | X3 component layers, copper `.P` | Retained; unread part attributes get one counted Info per name |
| Embedded-component layers | X3 component layers | Existing Dropped note |
| Thickness, stack-up thickness, solder mask, and legend colors, surface finish | Job file | Retained |
| Net names (`.N`) | Objects on copper layers | Counted Info: the number of distinct names. `N/C` and empty names are no net. Copper is kept as shapes, so pin and net pairing (`.P` outside parts) goes with it |
| Design rules (`DesignRules`) | Job file | Counted Info by entry |
| Impedance control, castellated, edge plating, and edge connector flags | Job file `GeneralSpecs`, when true | Counted Info naming each flag |
| Via protection (`ViaProtection`, IPC-4761 types) | Job file `GeneralSpecs` | Info naming the types: the file does not say which vias |
| Material, dielectric constant, and loss tangent | Job file `MaterialStackup` | Counted Info naming each property that some entry gives |
| Back drills and castellated drills | `TA.AperFunction` of a drill tool | Counted Info per file: the holes are read as ordinary holes, so the extra meaning is named |
| Paste, other roles, files of another board, files without a role | Layer files | Existing notes |
| Drill files of another board, or of a board that nothing names; drill files without their `M48` header | Drill files | Warning naming the files |
| Solder mask files that state no polarity | Layer files | Warning (Info for a mapped file) saying how the file was read |
| Unplated default, plating from a name or comment, tools of a mixed file without plating | Drill files | Existing notes |
| Commands, attributes, or lines the specifications do not define; arcs, draws, and contours that cannot be read as written; attributes past our limits | All files | Existing counted notes |

We deliberately omit notes for `.CreationDate`, `.GenerationSoftware`, `.MD5`,
`.SameCoordinates`, `.Part`, `.FilePolarity` once read, comments, the job file's
`Header` and `Size` (the outline gives the size), `ProjectId` once used to tell
boards apart, `.AperFunction` classes on copper and mask apertures (the geometry is
kept; a class only labels it), drill header records (`FMAT`, `G90`, `F`, and `S`
values, format comments), and the job file's `FilesAttributes` once the roles are
taken. None of these says anything about the board that the neutral model could
hold, and a note for each would bury the real losses.

The CC0 KiCad set checks the net, design rule, and material notes (two net names
and two rule entries), and the oval-drills set checks that `N/C` marks alone give
no net note. The Altium set checks that a set with no nets, job file, or rules says
nothing of them. Hand-written snippets check that more names and flags are counted
once each, that back and castellated drills are named, and that bookkeeping
attributes, comments, and drill header records add no note.
