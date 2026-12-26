# GenCAD reader plan

We plan a reader for GenCAD 1.4 (`.cad`, ASCII), which many layout tools can export, so it reaches boards from tools we cannot read directly. The crate is `crates/gencad`, which depends only on `board-model`.

**Status, December 24, 2026:** steps 0 to 5 are written. Every point marked **to confirm** below was then settled with exports of our own boards, or is listed as unsourced: [format-notes.md](format-notes.md) has the answers and their proof, and goes before this page where the two differ. Step 6 is open. [What we read](../support/gencad.md) is the summary for users.

## Sources and rules

- No usable published specification was found ([sources.md](sources.md)). Every claim below comes from the two openly licensed files recorded there and is marked **observed**. A claim we cannot back with a file is marked **to confirm**, and a reader step does not rely on it until a paired export confirms it ([test-boards.md](test-boards.md)).
- Never read GenCAD importer or exporter source, KiCad's included. Reader rules from AGENTS.md apply: no panics, bounded input, a `Note` for everything dropped, millimeters and degrees in the model.

## What the file holds

Text lines; the first token of a line is a keyword. Sections open with `$NAME` and close with `$ENDNAME` (**observed**). In file order:

| Section | Holds (observed) | Roadmap step |
|---|---|---|
| `$HEADER` | `GENCAD 1.4`, `USER`, `DRAWING`, `REVISION`, `UNITS`, `ORIGIN`, `INTERTRACK` | 0 |
| `$BOARD` | `LINE x1 y1 x2 y2` and `ARC` records for the outline; may be empty | 1 |
| `$PADS` | `PAD name shape drill`, then one geometry line: `CIRCLE x y r` or `RECTANGLE x y w h` (`ROUND`, `RECTANGULAR`) | 2 |
| `$PADSTACKS` | `PADSTACK name drill`, then `PAD padname LAYER dx dy` lines (layer names such as `TOP`, `BOTTOM`) | 2 |
| `$ARTWORKS` | Empty in both files | later |
| `$DEVICES` | `DEVICE`, `PART`, `PACKAGE`, `TYPE` (`SMD`, `TH`) | 4 |
| `$SHAPES` | `SHAPE name`, `INSERT`, outline `LINE`/`ARC` records, `PIN name padstack x y side rotation flip` records | 4 |
| `$COMPONENTS` | `COMPONENT ref`, `DEVICE`, `PLACE x y`, `LAYER`, `ROTATION`, `SHAPE name [MIRRORX FLIP]`, `TEXT`, `SHEET` | 4 |
| `$SIGNALS` | `SIGNAL name`, then `NODE ref pin` lines | 5 |
| `$TRACKS` | `TRACK name width` | 3 |
| `$ROUTES` | `ROUTE signal`, `TRACK name`, `LAYER`, then `LINE`/`ARC` segments, and `VIA padstack x y layer drill name` | 3, 4 |

Field meanings beyond the names (the order and the sign of rotations, the meaning of the `PIN` side and flip fields, and what an `ARC`'s ends and center mean) are **to confirm** from paired exports. Sections the files do not show (for example mechanical layers, test pins, or layer definitions) are not planned; if a file has one, the reader adds a `Note` and skips it.

## Units

`UNITS` in the header names the unit; both published files say `INCH` (**observed**) and write decimal numbers such as `0.0393701`. Other unit words and a scale on `UNITS` are **to confirm**; the reader accepts only the words an export has shown and returns `ReadError` (not a guess) for the rest. Convert to millimeters at the edge, rounding nothing early. `ORIGIN 0 0` is read and applied; a non-zero origin is **to confirm**.

## Coordinate conventions

- Y direction: the files place boards at negative Y (for example a component at `PLACE 4 -6.3`), which suggests Y up with the page origin at the top left of the layout tool (**observed**, direction to confirm by a paired export against the known KiCad coordinates). The model is Y up in millimeters.
- Rotation: degrees, `ROTATION n` on the component (**observed**); the turn direction is **to confirm**.
- Bottom-side parts: `LAYER BOTTOM` with `MIRRORX FLIP` on the shape line and mirrored text (**observed**). The reader maps this to the model's bottom side; the exact mirror axis is **to confirm**.
- Pad and via positions are relative to the shape or padstack origin (**observed**: `PAD … TOP 0 0`).

## Roadmap

One step per pull request, each tested against a paired KiCad and GenCAD export from our own CC0 boards, with the 0.001 mm tolerance.

0. **Crate, header, sections.** Tokenize lines, find sections, check bounds, read the header and units, `Note` unknown sections. Test: header and section list of one export.
1. **Outline.** `$BOARD` lines and arcs into a closed board outline; an empty `$BOARD` gives a `Note` and no outline. Test: `k10-outline-shapes`.
2. **Pads and padstacks.** Shapes, sizes, drills, and per-layer entries. Test: `k10-pad-shapes`, `k10-oval-drills`, `k10-padstack`.
3. **Tracks and vias.** Track widths, route segments, and arcs per layer; vias with drill. Test: `k10-one-track-arc-via`.
4. **Parts.** Devices, shapes, placement, rotation, bottom side, pin to padstack mapping. Test: `k10-one-resistor`, `k10-one-bottom-resistor`, `k10-pad-shapes-turned`.
5. **Nets.** `$SIGNALS` nodes to pad nets, and route signals to track nets. Test: nets of `k10-one-track-arc-via`.
6. **Real files.** Run the two published files in [sources.md](sources.md) (downloaded, never committed) and fix what other writers do differently; every skipped item is a `Note`.

## Dropped, and said so

Text (`TEXT` records, whose layer KiCad writes wrong), `SHEET` lines that KiCad did not write, artworks, and any record the reader does not model become `Note`s with the section name and a count. Copper pours are not in the sections observed; if an export shows them (**to confirm**), that is a new step.
