# Plan: reading an IPC-D-356 netlist beside a Gerber set

Status: plan only. No reader code changes with this document.

## Where we stand

The `gerber` crate reads Gerber X2 layer files, XNC drill files, the job file, and X3 component
layers. It does not read an IPC-D-356 file: no code or document in the repository mentions the
format, and a `.ipc` file in a set is not claimed by any reader. A set's copper is read as filled
areas ([`CopperItem::Region`]), so those items carry no net name (`net: None`). We found no open
branch or pull request for this topic; the IPC-2581 branches deal with a different format.

## What the file gives us

An IPC-D-356 file is a text netlist that fabricators use for bare-board electrical test. For each
test point it gives the net name, the part and pin, the position, and which sides can be probed.
That is exactly what a Gerber set lacks: with X2 attributes switched off (as in several of our
exports) the layers carry no nets, and even with them on, vias and plain copper often have none.

## Sources and how we learn the layout

The standard (IPC-D-356, revision A) is a paid IPC document. We do not copy it, and we write down
no column layout we cannot source. The layout comes from two places only:

1. Public descriptions with no restrictive license (to be found and listed, with a checksum or
   revision, in `docs/gerber-sources.md` before any code is written).
2. Files we export ourselves from our own CC0 boards, compared by changing one thing at a time
   (one net renamed, one pad moved by a known amount, one via added).

Anything here marked "to confirm" must be settled by a hand check of such an export before it
reaches code. KiCad's source tree is never consulted (see `LEGAL.md`).

## Records and where they would land

Record codes are the first three characters of a line. Our expectations, each to confirm against
an export:

| Record | Meaning (to confirm) | Neutral model |
|---|---|---|
| 317 | Through-hole test point: net, part, pin, hole size, position, sides | The net of the matching pad or via: set `net` on the [`CopperItem::Via`] or pad at that position; a part-and-pin pair names a pad of a [`Placement`] |
| 327 | Surface-mount test point: net, part, pin, position, side | The net of the SMD pad at that position on that side |
| 367 | Other test point (to confirm: board-edge or non-component points) | Same, when it names a pad or via; otherwise a Note |
| 999 | End of file | Stops reading; a file without it gets a Degraded note |
| 3 characters `P01` | Parameter and comment lines (units, job name) | Units convert to millimeters at the edge; the rest is read only if an export shows we need it |

Mapping rules, all in the `gerber` crate (the format stays out of `board-model`):

- **Position match.** A record's X and Y (converted to millimeters, Y up) is matched to the pad,
  via, or hole in the set within the coarser of the two files' coordinate steps. Because the
  Gerber copper is areas, the match is to a flash center where the layer has one, and to a
  drilled hole center otherwise.
- **Nets.** The record's net name is the neutral model's `net` string, unchanged.
- **Part and pin.** Used to cross-check against X3 component placements when the set has them: a
  disagreement is a Note, not a silent overwrite.
- **Test access.** Which sides can be probed has no field in the model today; it is a Note (Info)
  until a model field is justified by a second format.
- **Conflict and loss.** A record that matches nothing, two records at one spot with different
  nets, an unknown record code, or a line that does not parse becomes a Note with the line number.
  Nothing is dropped silently.

Limits for hostile input: a cap on file size and on lines, every number parsed with checked
arithmetic, every slice taken with `get`, and no field width trusted.

## Where it plugs in

`read_set` gets the file by content first (the header lines), then by the `.ipc` and `.d356`
extensions as a fallback with a Degraded note. The result is applied after copper is assembled and
before the component step, so part cross-checks see the nets. A set with no netlist reads as
today.

## Test boards we could export

The `kicad-cli` of the KiCad version we use for our boards may offer an IPC-D-356 export; check
`kicad-cli pcb export --help` on the machine that makes the files, and if it does not, the board
is exported from KiCad's graphical export instead. Only the k10 boards with nets are useful:

| Board | Why |
|---|---|
| `k10-all-features` | 13 named nets, 8 vias, and both through-hole and SMD pads: covers all of 317 and 327, and several parts for the part-and-pin check. Its Gerber sets already exist in `crates/gerber/tests/boards` (`kicad-all-features`, `-plain`, `-separate-drills`) |
| `k10-via-fill` | 9 nets and 5 vias with different protection: vias carrying nets with no pads, the pure via case |
| A new small board (to make) | One net renamed, one pad moved by a known amount, one via added, so each field's column is found by comparison |

Boards with no nets (`k10-one-thru-hole-pads`, `k10-feature-sweep`, `k10-four-layer`) are not
useful, except as the "no netlist, no nets" negative.

## Test files we need

Each is exported by us from our own board, carries a CC0 line in its README, and sits beside the
existing Gerber set it belongs to:

1. `k10-all-features.ipc`, beside `kicad-all-features`. Expected: each net on the pads and vias
   the board's maker wrote down, to 0.001 mm.
2. `k10-via-fill.ipc`, beside `k10-via-fill`. Expected: the nets on the five vias.
3. Two small derivation boards with their `.ipc` files, differing in one thing each (net name,
   pad position, via added), to fix the layout without outside help.
4. Hand-made broken files for the Note paths, written as plain test strings: missing 999, unknown
   record, unmatched position, two nets at one spot, truncated line, oversized number.
5. A set with the `.ipc` file removed, to show the unchanged read.

No existing README.txt is edited; new boards get their own.

## Order of work

1. Add the public source and its checksum to `docs/gerber-sources.md`.
2. Export files 1 to 3 and write down the layout from them in the same document.
3. Reader: parse into records, with tests on the strings in file 4.
4. Apply to a set, with tests on files 1 and 2.
5. Cross-check against X3 parts, if a board exported with component layers has an `.ipc` file.
