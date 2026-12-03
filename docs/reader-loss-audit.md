# Reader loss accounting

We report design information a user would otherwise miss. We do not report
that a source record was only partially copied: the neutral model is a physical
board, rather than an archive of the source file. Existing notes keep their wording.

## KiCad

| Design information | Notes |
|---|---|
| Net ties | Counted Info per pad group; touching copper remains modeled |
| Locked objects | Counted Info per object carrying a locked flag; geometry remains modeled |
| Fab, courtyard and user-layer items | Existing counted unsupported-layer notes |
| Keepouts | Existing keep-out zone notes |
| Clearance, thermal, paste, teardrop and unused-layer settings | Counted Info for unretained rule fields |
| Duplicate pad numbers used as jumpers | Counted Info for unretained electrical setting |
| Dimensions, tables and unsupported records | Existing counted dispatch notes; geometry alone cannot preserve their semantics |
| Unknown footprint child records | Counted Dropped by record type |
| Geometry approximations and unavailable models | Existing geometry and model notes |

We deliberately omit notes for UUIDs, timestamps, generator/version records,
paper, general and title records, descriptions, tags, sheet paths, and embedded
font settings. Layers, setup and variants create no blanket note when their
modeled values are read. Footprint attributes `smd`, `board_only` and
`exclude_from_*` create no note; the DNP consequence is retained as fitted state.
Hidden properties keep their values for text resolution and are not drawn, as
saved; this is not a design loss. No generic partial-record note is emitted.

The CC0 feature sweep checks one net-tie group and four locks, and rejects
bookkeeping notes. The existing DNP/variant fixture checks fitted parts and the
LITE variant and rejects spurious variant diagnostics.

## Altium

We retain the established design-specific diagnostics: unsupported record kinds
and layers, keepouts, dimensions and unread design streams, polygon pour settings,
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
| Paste, courtyard, fabrication and unknown PCB elements | Existing counted Dropped dispatch |
| Unknown non-PCB elements | Counted Dropped by type |
| Unnamed PCB placements | Counted Dropped; no named placement can be retained |
| Unretained placement, clearance, paste and minimum-rule instructions | Counted Info by field name |
| Unsupported shapes, routes, layers and models | Existing geometry/model diagnostics |

Lookup identifiers and links, supported element records, and arbitrary unknown
fields do not receive blanket loss notes. False flags and null fields create no note. Specific design fields are audited
explicitly, so new bookkeeping fields do not create a warning. The component
fixture checks ignored schematic elements and suppresses inactive placement flags;
synthetic active placement and clearance fields check the instruction notes. Unknown elements and unnamed placements
have separate counted regression tests.
