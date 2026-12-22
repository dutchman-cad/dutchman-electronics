# Altium design rules and differential pairs

We list here which design rules our own CC0 test boards prove, which of them we read, and
which test board each missing one needs. Source: the boards in
`crates/altium-pcbdoc/tests/boards/` and that folder's `README.txt`. We used no external
format sources.

## Records

`/Rules6/Data` is a run of records: a `u16`, a `u32` length, and text of `|KEY=VALUE` pairs.
Every rule has `RULEKIND`, `NAME`, `ENABLED`, `PRIORITY`, `SCOPE1EXPRESSION`, and
`SCOPE2EXPRESSION`, and then the fields of its kind. Lengths are in mil, with four decimals.

`/Rules6/Header` is a `u32`, the number of records in `Data`. The same holds for the headers of
`Nets6`, `Classes6`, `Polygons6`, and `Components6` on all of our boards.

## Values a README.txt states

| `RULEKIND` | Fields | Board and recorded value | Neutral rule |
|---|---|---|---|
| `Width` | `MINLIMIT`, `PREFEREDWIDTH`, `MAXLIMIT` | `dense-board`: 0.150, 0.200, and 0.500 on both copper layers. `one-track`: at most 0.254 | `track_width` |
| `Clearance` | `GAP`, `GENERICCLEARANCE` | `dense-board`: 0.254. Both fields hold it, and no board tells them apart | `clearance` |
| `HoleSize` | `MAXLIMIT` | `dense-board`: holes up to 3.500 | None: the model has no constraint for a hole's size |
| `SolderMaskExpansion` | `EXPANSION`, `ISTENTINGTOP` | `mask-expansion-*`: 0, 0.050, 0.150, and 0.200. `vias-tented-rule`: tented | None: the mask reader applies the expansion |
| `PasteMaskExpansion` | `EXPANSION` | `paste`: -0.050 | None |
| `PlaneClearance` | `CLEARANCE` | `four-layer-planes`: 0.300 | None: the plane reader applies it |
| `PlaneConnect` | `PLANECONNECTSTYLE`, `RELIEFEXPANSION`, `RELIEFAIRGAP`, `RELIEFCONDUCTORWIDTH`, `RELIEFENTRIES` | `four-layer-planes`: relief, 0.508, 0.254, 0.254, and 4 | None: the plane reader applies it |
| `PolygonConnect` | `CONNECTSTYLE`, `AIRGAPWIDTH`, `RELIEFCONDUCTORWIDTH`, `RELIEFENTRIES`, `POLYGONRELIEFANGLE` | `plane-polygon-connect`: relief, 10mil, 10mil, 4, and 90 Angle | None: the poured copper already has it |

`plane-polygon-connect` also proves names, scopes, and priorities: its rules
`PlaneConnect_N` and `PlaneConnect_D` have the scope `IsPad And (Name = 'Free-N')` (and
`'Free-D'`) and the priorities 1 and 2, before the board's own rule at 3. The lowest number wins.

## What we read

The reader hands over every rule in `Board::design_rules`, with its name, kind, scopes, and all
fields as written. It reads the values of `Width` and `Clearance`. The
[adapter](neutral-format/adapters.md) makes a neutral rule only when all of this holds:

- `ENABLED` is `TRUE`.
- Both scopes are exactly `All`. A missing scope is unknown, not every object.
- The values were read, and nothing in the record changes them in a way no board shows.

A `Width` rule is not read when it holds values for single layers that matter: any for an outer
layer, or `MIDLAYERn_...` values on a board with inner signal layers. `dense-board` stores
10mil in those fields for inner layers it does not have, beside the recorded 0.150 to 0.500, so
the main fields do not speak for inner layers there. It also stores `MINIMP`, `FAVIMP`, and
`MAXIMP`, which no README explains; they stay in the record.

A `Clearance` rule is not read when `GAP` and `GENERICCLEARANCE` differ, when
`OBJECTCLEARANCES` is not empty, or when it is for anything but different nets on the same layer
with `IGNOREPADTOPADCLEARANCEINFOOTPRINT=FALSE`.

The neutral priority is the negative of Altium's, because the higher one wins there.

Every rule, read or not, keeps its record in the document extension
`board_neutral.source_rules`. A `rule.opaque_retained` note counts and names those without a
neutral rule. It is `Degraded` when the same kind also has a neutral board-wide rule, because
the board-wide values may not hold where the other rule applies.

The board reader itself adds no note about rules, so package manifests do not change.

## Differential pairs

`/DifferentialPairs6/Data` is empty on every test board, and its header counts 0. We do not know
its records. When a board has some, the reader adds a `Dropped` note with the count from the
header.

## Test boards needed

Each is a copy of `empty-outline` with one change, and its numbers go in `README.txt`:

| Board | Set | It would prove |
|---|---|---|
| `rule-routing-vias` | Routing Via Style: diameter 0.500, 0.600, and 0.800, hole 0.200, 0.300, and 0.400 (minimum, preferred, and maximum) | `RoutingVias`: `MINWIDTH`, `WIDTH`, `MAXWIDTH`, `MINHOLEWIDTH`, `HOLEWIDTH`, and `MAXHOLEWIDTH` |
| `rule-diff-pairs` | Differential Pairs Routing: width 0.110, 0.120, and 0.130, gap 0.140, 0.150, and 0.160 (minimum, preferred, and maximum), uncoupled length 5.000 | `DiffPairsRouting` |
| `one-diff-pair` | Nets `USB_P`, `USB_N`, and `GND`; one pair `USB` with `USB_P` positive and `USB_N` negative | `DifferentialPairs6`: the pair's name and its two nets |
| `rule-clearance-split` | Clearance 0.200 for all objects, then 0.300 for track to via only | `GAP`, `GENERICCLEARANCE`, and `OBJECTCLEARANCES` |
| `rule-scopes` | Net `GND`; net class `POWER` holding it; clearance 0.300 for the net, 0.400 for the class, and 0.200 for all | The net and net class scopes, and the members in `Classes6` |
| `rule-width-layers` (from `four-layer`) | Width 0.150 on Top Layer, 0.200 on the first inner layer, 0.250 on the second, and 0.300 on Bottom Layer | The per-layer width fields |
| `rule-disabled` | A second width rule, 0.400 for all objects, switched off | `ENABLED=FALSE` |

The file already holds `RoutingVias` and `DiffPairsRouting` records with Altium's defaults, but
no README records those defaults, so we do not read them.
