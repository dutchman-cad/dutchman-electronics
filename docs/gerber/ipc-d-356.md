# The test netlist beside a Gerber set (IPC-D-356)

A Gerber set often has a text file for the bare-board test beside it. It lists every pad, via, and
hole with its net. Our `gerber` crate reads it (`crates/gerber/src/netlist.rs`), so a set whose
Gerber files state no net gets the real net names instead of made-up ones.

## Sources

The standard (IPC-D-356) is a paid document. We did not use it. Everything below comes from
files that KiCad 10.0.9 wrote for our own CC0 boards with `kicad-cli pcb export ipcd356`:

- `k10-fab-set` (`crates/gerber/tests/fab-set`), written by
  `fixtures/kicad/build_k10_fab_set.py`. The script can change one thing at a time: a net renamed,
  a pad moved, one more via, short net names, a long designator, a long pin name. Comparing two
  files then shows which columns hold it.
- `k10-all-features`, for blind and buried vias
  (`crates/gerber/tests/fab-set/netlists/k10-all-features.d356`).
- `k10-oval-drills`, for slots and turned pads.

A file from another program is read only where it is laid out the same way.

## What the file holds

Columns are counted from 0. All lines are 80 characters long, filled up with spaces.

| Columns | What | The pair that shows it |
|---|---|---|
| 0 to 2 | The kind of record, below | Pads, vias, and holes of the two boards |
| 3 to 16 | The net, or its stand-in | `renamed`: `SIG` becomes `ALERT` in three lines, and nothing else changes |
| 20 to 25 | The part. A longer designator is cut | `long-ref`: `R1_LONGNAME` is `R1_LON` |
| 26 to 30 | `-` and the pin. A longer pin name is cut to 4 characters | `long-pin`: `ANODE1` is `ANOD` |
| 31 | `M` on vias and on unplated holes; not used | Both boards |
| 32 to 37 | `D`, the hole in 0.0001 inch (a slot's width), and `P` for plated or `U` for unplated | A via hole of 0.4 mm is `D0157P`, the hole of 3.2 mm `D1260U`, the slot of 1 x 2 mm `D0394P` |
| 38 to 40 | `A` and the copper layer that is probed, counted from the top; `00` is both faces | Bottom parts are `A02` on two copper layers and `A04` on four |
| 41 to 48, 49 to 56 | `X` and `Y`, each a sign and six digits, in 0.0001 inch, Y up | `moved`: 1 mm to the left changes `X+003622` to `X+003228` |
| 57 to 70 | The size and turn of the pad; not used, the Gerber files have the shape | |
| 72, 73 | `S` and the sides the mask covers; not used, the mask files say it | |
| 74 to 79 | The layers a blind or buried via joins; not used, the drill files say it | `L01L02` |

| Record | What it is |
|---|---|
| `317` | A plated through hole: a pad of a part, or a via (`VIA`, without `-`) |
| `327` | A surface pad |
| `367` | An unplated hole |
| `307` | The hole of a blind or buried via; `A` has its first layer |
| `027` | The ring of such a via on a face |
| `999` | The end |
| `P  UNITS CUST 0` | The unit, 0.0001 inch |
| `P  NNAME` | A stand-in (`M0000`) and the net name it stands for |
| Other `P` lines | The job, the version, and the image; not used |

Three things a reader has to know:

- **Names change.** KiCad writes a net name of up to 14 characters in capitals (`a,b*c%d` is
  `A,B*C%D`), and `?` for a space or a character that is not ASCII. A longer name, a net named
  `N/C`, and two names that differ only in case get a stand-in; there the case is kept. Of a name of
  more than 58 characters the end is kept. `N/C` in the net columns is no net.
- **The origin differs.** KiCad measures this file from the board's drill and place origin, and the
  Gerber and drill files from the page's corner, unless told otherwise.
- **Rounding.** A place is up to 0.0013 mm off in each direction.

## How we use it

1. The file is known by its content: a first `P  ` line, and a `P  VER   IPC-D-356` or `P  UNITS
   CUST` line. Its name does not matter. The command finds it in the folder, ZIP, or tar archive of
   the set.
2. When fewer than half of its holes are holes of the drill files, we look for one shift that lays
   all its holes on all of ours, of the same width, with none left over (three or more). If there is
   one, the points are moved, and a note gives the shift. If there is none, the file is omitted.
   A file without any hole is taken as it lies, and omitted when most of its points are on no copper.
3. Each point belongs to the pad, via, or hole whose middle is within 0.003 mm on that side, else to
   the copper it lies on.
4. Which copper is one net comes from the copper alone: areas that touch, joined through plated
   holes. Each area takes the name of its points. An area whose points all say `N/C` gets no net.
   One without any point gets a made-up name (`Net-1` and on), with a note.
5. When the set states no parts (no component layer, no `.P`), the part and pin of a point make the
   pad there that part's pad. All pins of a part must fit, or none is taken.

The Gerber files' own net names win. The netlist then only names areas that state none.

| What does not fit | What happens |
|---|---|
| Two net names on one connected area | The area is not split. It takes the name with the most points, and a note gives all names with their lines |
| A point on no copper, an unknown record, a damaged line | Omitted, with a count and the line numbers |
| A pad or via without a point | A count |
| Names of up to 14 characters, whose small letters are lost | A count |
| Another net than the Gerber files state | Theirs stays; a count with the line numbers |
| Several netlists | Copies count once, and files that do not fit are omitted. If more than one is left, none is used |
| A designator of 6 characters with one pin in two places | It may be two parts that were cut to one name, so it gets no pads |

Limits: 1,000,000 points, and 50,000,000 comparisons of points with copper.

## Unsourced

Not read, because none of our files shows it: units other than `CUST 0` (the whole file is omitted
with a note), other record kinds, and continued lines. We made no file with another program.
