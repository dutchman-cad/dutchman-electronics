# Altium design rules, net classes, and differential pairs

We list here which design rules our own CC0 test boards prove, which of them we read, and
which test board each missing one needs. Source: the boards in
`crates/altium-pcbdoc/tests/boards/` and that folder's `README.txt`. Where a README states no
value, we compared the rules of our boards, and of ten openly licensed boards, with the objects on
the same board. We used no external format sources.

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
| `HoleSize` | `MAXLIMIT` | `dense-board`: holes up to 3.500 | `hole_size` |
| `SolderMaskExpansion` | `EXPANSION`, `ISTENTINGTOP` | `mask-expansion-*`: 0, 0.050, 0.150, and 0.200. `vias-tented-rule`: tented | None: the mask reader applies the expansion |
| `PasteMaskExpansion` | `EXPANSION` | `paste`: -0.050 | None: the mask reader applies it to pads without a hole |
| `PlaneClearance` | `CLEARANCE` | `four-layer-planes`: 0.300 | None: the plane reader applies it |
| `PlaneConnect` | `PLANECONNECTSTYLE`, `RELIEFEXPANSION`, `RELIEFAIRGAP`, `RELIEFCONDUCTORWIDTH`, `RELIEFENTRIES` | `four-layer-planes`: relief, 0.508, 0.254, 0.254, and 4 | None: the plane reader applies it |
| `PolygonConnect` | `CONNECTSTYLE`, `AIRGAPWIDTH`, `RELIEFCONDUCTORWIDTH`, `RELIEFENTRIES`, `POLYGONRELIEFANGLE` | `plane-polygon-connect`: relief, 10mil, 10mil, 4, and 90 Angle | None: a [designed pour](altium-region-nets.md#pour-definitions) takes its pad connection |

A `PlaneConnect` rule may give pads and vias their own settings. Its keys then start with `PAD.` and
`VIA.`, as in `VIA.PLANECONNECTSTYLE=Direct`, and the plain keys are absent. We measured this on an
openly licensed board; the rules of all our own boards have the plain keys.

`plane-polygon-connect` also proves names, scopes, and priorities: its rules
`PlaneConnect_N` and `PlaneConnect_D` have the scope `IsPad And (Name = 'Free-N')` (and
`'Free-D'`) and the priorities 1 and 2, before the board's own rule at 3. The lowest number wins.

## Values the boards themselves show

These have no number in a README. We looked at whether the objects on each board keep the rule. A
rule that its own board breaks could still be a true rule, so we read a value only when every
board keeps it.

| `RULEKIND` | Fields | What the boards show | Read |
|---|---|---|---|
| `HoleSize` | `MINLIMIT` | No board has a smaller hole. Our own boards all have Altium's 1 mil there. On the openly licensed boards that have a larger value, the smallest hole is as large as that value or slightly larger | Yes, as the other end of `MAXLIMIT` |
| `Width` | `TOPLAYER_...`, `BOTTOMLAYER_...`, and `MIDLAYERn_...` with `MINWIDTH`, `PREFWIDTH`, and `MAXWIDTH` | Only layers that differ from the main fields have them, and also layers the board does not have. On an openly licensed board with inner layers, whose own layers have no `MINWIDTH`, the narrowest track is as wide as `MINLIMIT` | Not the values; they tell which main value holds on every layer |
| `RoutingVias` | `MINWIDTH`, `MINHOLEWIDTH` | `vias-sizes` has 1.270 and 0.7112 there, beside vias from 0.400 with a hole of 0.200. Two openly licensed boards also have smaller vias than the rule | No |
| `HoleToHoleClearance` | `GAP` | Our own boards all have 0.254, and none has holes closer. On nearly all openly licensed boards we measured, the smallest distance from hole edge to hole edge is `GAP` or more, often only a little more. A few boards break it. A distance from middle to middle would never bind | Yes, from hole edge to hole edge |
| `MinimumAnnularRing` | `MINIMUMRING` | None of our boards has the rule. On the openly licensed boards that have it switched on, the narrowest ring, from hole edge to copper edge, is that or more, and on one it is exactly that | Yes |
| `BoardOutlineClearance` | `GAP`, `GENERICCLEARANCE` | None of our boards has the rule. On the openly licensed boards that have it, no copper is closer to the edge than `GAP`, and on one the closest is exactly that far | Yes, when both fields agree |
| `BoardOutlineClearance` | `OBJECTCLEARANCES` | Pairs of object kinds with a whole number each, in a ten thousandth of a mil like other lengths in the file. Pairs that the list does not name appear to take `GAP` | A rule with a smaller number for a pair with an edge is not read |
| `Clearance` | `OBJECTCLEARANCES` | A list of pairs such as `ClearanceObj_Track-ClearanceObj_Via` with a whole number each. No README gives the unit, and to compare them we would have to measure the distance between objects | No, and a rule that has the list is not read at all |

## What we read

The reader hands over every rule in `Board::design_rules`, with its name, kind, scopes, and all
fields as written. It reads the values of `Width`, `Clearance`, `HoleSize`,
`HoleToHoleClearance`, `MinimumAnnularRing`, and `BoardOutlineClearance`. The
[adapter](neutral-format/adapters.md) makes a neutral rule only when all of this holds:

- `ENABLED` is `TRUE`.
- Both scopes are exactly `All`. A missing scope is unknown, not every object.
- The values were read, and nothing in the record changes them in a way no board shows.

A `Width` rule gives the smallest, preferred, and largest width of every copper layer, each on its
own. When a layer the board has holds a value of its own for one of them, that one is left out, and
a note names the rule. `MIDLAYERn` is Altium's Mid Layer n. `dense-board` stores 10mil in those
fields for inner layers it does not have, beside the recorded 0.150 to 0.500, and they change
nothing. A field for a layer we cannot place counts as one the board has. `dense-board` also stores
`MINIMP`, `FAVIMP`, and `MAXIMP`, which no README explains; they stay in the record.

A `HoleSize` rule is read only with `NETSCOPE=AnyNet`, `LAYERKIND=SameLayer`, and
`ABSOLUTEVALUES=TRUE`, which our boards all have. It also holds `MINPERCENT` and `MAXPERCENT`,
which no README explains.

A `HoleToHoleClearance` rule is read only with `NETSCOPE=AnyNet` and `LAYERKIND=SameLayer`. A
`BoardOutlineClearance` rule is read only with `LAYERKIND=SameLayer`, different or any nets,
`IGNOREPADTOPADCLEARANCEINFOOTPRINT=FALSE`, `GAP` equal to `GENERICCLEARANCE`, and no pair with
an edge in `OBJECTCLEARANCES` that asks for less. Of the rules for every object of one of these
three kinds, only the highest ranked one becomes a neutral rule, and a note names the others.

The neutral format has a constraint for the distance from the edge. It has none for the distance
between holes or for the ring, so those are rules in the language
[`board-minimum`](neutral-format/adapters.md#design-rules-that-state-a-smallest-size). The KiCad
writer puts them in the project file.

The kinds we do not read, and why:

| Kind | Why it stays unread | What would settle it |
|---|---|---|
| `RoutingVias` | Several boards, one of ours among them, have vias smaller than the rule, many of them with Altium's default. A minimum read from it would call a finished board wrong | `rule-routing-vias`, with a via outside the rule and Altium's own check report |
| `SilkToSilkClearance` | KiCad draws other letters, so the same number could report text that Altium passes | `rule-silk`: two texts and two lines at known distances, with Altium's check report |
| `SilkToSolderMaskClearance` | We saw no rule for every object, and KiCad has no distance for it | `rule-silk` |
| `ComponentClearance` | It is between part bodies, and KiCad compares courtyards | `rule-component-clearance`: two parts with bodies at known distances, with and without courtyards |
| `MinimumSolderMaskSliver` | KiCad's setting of this name changes the mask it plots, and checks nothing | None: a note is the right answer |
| Every other kind | No board shows a check of KiCad that means the same | A board for that kind, with numbers in `README.txt` |

The note about unread rules names the kinds in plain words.

A `Clearance` rule is not read when `GAP` and `GENERICCLEARANCE` differ, when
`OBJECTCLEARANCES` is not empty, or when it is for anything but different nets on the same layer
with `IGNOREPADTOPADCLEARANCEINFOOTPRINT=FALSE`.

Such a rule still states a number. The reader hands over the smaller of `GAP` and
`GENERICCLEARANCE` as the least clearance of every `Clearance` rule between different nets on
one layer, unless the rule has `IGNOREPADTOPADCLEARANCEINFOOTPRINT=TRUE`; then, or when the
number cannot be read or is zero, the least clearance is unknown. When no `Clearance` rule
becomes a neutral rule, and every one that is on states a least clearance, the adapter adds the
neutral rule `clearance-least` for every object with the smallest of them and a
`target.intent_flattened` note, which lists the records of those rules. A rule that asks for more is
then not held. We do not read the
entries of `OBJECTCLEARANCES`, so a pair of object types that the table names may need more or
less than this number. Without this rule, a program that checks the converted board uses a
number of its own, such as KiCad's 0.2 mm.

The neutral priority is the negative of Altium's, because the higher one wins there.

Of several `Clearance` rules for every object, only the first becomes a neutral rule, because the
later ones never apply (`pour-clearances-a`, `-b`, and `-c`). A note names those.

## Rules for one net or net class

We read one more scope: a first scope that is exactly `InNet('name')` or `InNetClass('name')`,
beside a second scope of `All`. A scope with `And`, `Or`, or `Not`, one in brackets, and one with
another function stays as it is, with its note.

`pour-clearances-a`, `-b`, and `-c` have a `Clearance` rule of each form, for the net `HV` and for
the class `POWER`. The gaps around their pours show that each holds for that net, or for the nets
of that class. For `Width` rules the form rests on openly licensed boards. Several of them have
`Width` rules with `InNetClass('name')` where the name is, letter for letter, a class of kind 0 in
`Classes6` of the same board. `InNet('name')` with the name of a net of the board is on several of
them too, mostly in rules of other kinds. A name that no class or net of the board has is not
guessed.

Such a `Width` or `Clearance` rule becomes a neutral rule for that net or class when its values
are read as for a rule for every object, and the neutral priorities then give the answer Altium
gives:

- It ranks above every rule of its kind for every object that is on. One that ranks below never
  applies in Altium.
- No rule of its kind that ranks higher, for one of the same nets or a class that holds one, is left
  behind, for example because its values are not read.
- No rule of its kind that ranks higher has a scope that we do not read, or a class that the board
  does not tell (none or two of that name): it may take any net.
- It is the highest ranked rule of its kind for that net or class.
- Two net classes of one name name neither.

A rule with values that are left out this way is named in a `Degraded` note. A higher ranked rule
with a scope we do not read is not compared: the note about such rules says that the board-wide or
class values may be wrong there. The class also gets the carried clearance, and the preferred
width as its track width. The [KiCad writer](neutral-format/kicad-writer.md#rules-for-one-net-or-net-class)
says what reaches KiCad.

Every rule, read or not, keeps its record in the document extension
`board_neutral.source_rules`. A `rule.opaque_retained` note counts those without a neutral rule and
lists the record of each, such as `/extensions/board_neutral.source_rules/value/rules/4`. It names
the first 64. It is `Degraded` when the same kind also has a neutral board-wide rule, because
the board-wide values may not hold where the other rule applies.

The board reader itself adds no note about rules, so package manifests do not change.

## Net and component classes

`/Classes6/Data` is a run of records, one for each class: a `u32` length, and text of `|KEY=VALUE`
pairs with a closing 0. We read the designer's net classes with their names and their nets, and the
designer's component classes with their names and their parts.

| Field | What the boards show | Evidence |
|---|---|---|
| `NAME` | The name of the class | `variants-board`: its README.txt gives the component class `variants` |
| `M0`, `M1`, and so on | The members, by name | `variants-board`: `variants` has `M0=R1` and `M1=R2`, the two parts of its README.txt. On openly licensed boards every member of a net class is the name of a net in `Nets6` |
| `KIND` | What the class holds: 0 nets, 1 components, 2 from-tos, 3 pads, 4 layers, 6 differential pairs, and 7 polygons | On all our boards, Altium's own classes are `All Nets` with 0, `All Components` with 1, and so on. An openly licensed board has classes of kind 5, and no board of ours says what they hold |
| `SUPERCLASS` | `TRUE` for a class that Altium makes itself and that holds everything of its kind | `empty-outline` has nothing on it, and has them all, without members. It is `FALSE` for `variants` |
| `AUTOGENERATEDCLASS` | `TRUE` for the four component classes Altium makes by board side and by the board edge | `empty-outline` has them too. `variants` does not have the field |

So a class is Altium's own when `SUPERCLASS` is `TRUE` and it has no members, or when it is a
component class with `AUTOGENERATEDCLASS=TRUE`. The name decides nothing. Those classes hold nothing
the designer chose, and we leave them out without a note.

A member of a component class is the designator of a part. When several parts share it, each of
them is in the class.

These get a counted `Dropped` note:

- Every other class that holds neither nets nor parts, by what it holds.
- A net or component class whose record has none of the forms above.
- A member that is not the name of a net in `Nets6`, or the designator of a part of the board.
- Net or component classes past 10,000, or past 200,000 members in all of one kind. A class is read
  whole or not at all.
- The whole stream, when its records cannot be told apart. The board is still read.

No board of ours has a net class of the designer's, so our tests build the records in the form of
`variants`.

The package for SolidCraft has no place for a class or a differential pair. Its report says how many
are left out, and a conversion to another board format takes that note out.

A KiCad board keeps the component classes: see
[KiCad](neutral-format/kicad-writer.md#component-classes). Circuit JSON has no place for them, and
gets one note that names them. We do not read a rule scope by component class either.

A class record holds no width and no clearance. Altium has those in the design rules, with a scope
such as `InNetClass('POWER')`; see [rules for one net or net class](#rules-for-one-net-or-net-class).
A class gets numbers from those rules only. When a rule that is on names a class in its scope and
has no neutral rule, a `Degraded` note says so, and the rule stays in the source records.

## Differential pairs

`/DifferentialPairs6/Data` is a run of records in the form of the classes, one for each pair: a
`u32` length, and text of `|KEY=VALUE` pairs with a closing 0. Its header counts the records. It is
empty on every test board, so the evidence is from openly licensed boards.

| Field | What the boards show |
|---|---|
| `NAME` | The name of the pair. No two pairs of a board have one name |
| `POSITIVENETNAME` and `NEGATIVENETNAME` | The names of its two nets. On every record both are nets in `Nets6`, they differ, and no net is in two pairs. Where the names end in `P` and `N`, the positive one has the `P` |

The other fields (`SELECTION`, `LAYER`, `LOCKED`, `POLYGONOUTLINE`, `USERROUTED`, `KEEPOUT`,
`UNIONINDEX`, `GATHERCONTROL`, and `UNIQUEID`) do not describe the pair, and we do not read them.
A record without a name or two different nets of the board is counted in a `Dropped` note, as are
records that the header counts and the stream does not hold. The classes of differential pairs
(`KIND` 6) are still left out, with their note.

The neutral document holds each pair with its name. KiCad has no list of pairs: it finds them by the
net names. KiCad 10.0.9, run as a program, took two nets as a pair when their names differ only by
`P` and `N`, or `+` and `-`, before any digits and underscores at the end, and not for `p` and `n`.
The KiCad writer adds a note for each pair whose names are not of this form.

## Test boards needed

Each is a copy of `empty-outline` with one change, and its numbers go in `README.txt`:

| Board | Set | It would prove |
|---|---|---|
| `rule-routing-vias` | Routing Via Style: diameter 0.500, 0.600, and 0.800, hole 0.200, 0.300, and 0.400 (minimum, preferred, and maximum) | `RoutingVias`: `MINWIDTH`, `WIDTH`, `MAXWIDTH`, `MINHOLEWIDTH`, `HOLEWIDTH`, and `MAXHOLEWIDTH` |
| `rule-diff-pairs` | Differential Pairs Routing: width 0.110, 0.120, and 0.130, gap 0.140, 0.150, and 0.160 (minimum, preferred, and maximum), uncoupled length 5.000 | `DiffPairsRouting` |
| `one-diff-pair` | Nets `USB_P`, `USB_N`, and `GND`; one pair `USB` with `USB_P` positive and `USB_N` negative | `DifferentialPairs6` on a board of our own: the pair's name and its two nets |
| `rule-clearance-split` | Clearance 0.200 for all objects, then 0.300 for track to via only | `GAP`, `GENERICCLEARANCE`, and `OBJECTCLEARANCES` |
| `rule-scopes` | Net `GND`; net class `POWER` holding it; clearance 0.300 for the net, 0.400 for the class, and 0.200 for all | The net and net class scopes, `Clearance` with them, and the members in `Classes6` |
| `net-classes` | Nets `GND`, `VCC`, `SIG`, and `SPARE`; tracks 0.400 wide on `GND`, 0.500 on `VCC`, and 0.250 on `SIG`; net class `POWER` with `GND`, `VCC`, and `SPARE`; net class `FAST` with `SIG` and `GND`; net class `EMPTY` without nets; width 0.300, 0.500, and 0.700 (minimum, preferred, and maximum) for `POWER`, and 0.150, 0.250, and 0.900 for all | A net class of the designer's with its kind and members, a net in two classes, and a net without copper. Also the scope of a width rule by net class |
| `rule-hole-size` | Hole Size: 0.250 to 3.000 | `HoleSize`: `MINLIMIT` with a number of its own |
| `rule-hole-to-hole` | Hole To Hole Clearance: 0.300, with two vias 0.350 apart from hole to hole | `HoleToHoleClearance`: `GAP` |
| `rule-annular-ring` | Minimum Annular Ring: 0.120 | `MinimumAnnularRing`: `MINIMUMRING` on a board of our own |
| `rule-board-outline` | Board Outline Clearance: 0.300, with a track 0.350 from the edge, and 0.100 for fills | `BoardOutlineClearance`: `GAP` and `OBJECTCLEARANCES` |
| `rule-silk` | Silk To Silk Clearance 0.150 and Silk To Solder Mask 0.120, with texts and lines just inside and outside | The silkscreen distances |
| `rule-component-clearance` | Component Clearance 0.250, with two parts with bodies 0.200 apart | `ComponentClearance`: `GAP` |
| `rule-width-layers` (from `four-layer`) | Width 0.150 on Top Layer, 0.200 on the first inner layer, 0.250 on the second, and 0.300 on Bottom Layer | The per-layer width fields |
| `rule-disabled` | A second width rule, 0.400 for all objects, switched off | `ENABLED=FALSE` |
| `paste-rule-scope` | Two surface pads; paste mask expansion -0.050 for all, with a second rule of 0.100 for one pad only; export the Top Paste Gerber | What a pad stores when a narrower paste rule holds for it |
| `paste-two-face` | A round 2.000 pad on Multi-Layer with a hole size of 0; export both paste Gerbers | Whether such a pad gets paste, and on which faces |
| `paste-through-hole` | Two plated round 2.000 pads with a 1.000 hole, one of them with a manual paste expansion of 0.100; export both paste Gerbers | Whether a pad with a hole can get paste |

The files already hold `RoutingVias`, `HoleToHoleClearance`, and `DiffPairsRouting` records with
Altium's defaults. No README records those defaults.
