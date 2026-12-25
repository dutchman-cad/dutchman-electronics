# DipTrace sources

We read DipTrace boards saved as XML (`.dipxml`). This page records what we learned the format from. See the [reader plan](plan.md) and [what we read](../support/diptrace.md).

## Verification status: December 25, 2026

### The published specification

DipTrace's maker publishes the format on its own site, in two documents:

| Document | Address | SHA-256 of our copy |
|---|---|---|
| DipTrace PCB Layout — XML Format Specification | `https://diptrace.com/books/xml_specs/DipTrace_PCB_XML_Specification.md` | `ec70cb9ecc5766c500cad4ed7c99e1d712d6e02b9e4075a59bd02ede965916b9` |
| DipTrace Pattern Editor Library — XML Format Specification ("pattern specification") | `https://diptrace.com/books/xml_specs/DipTrace_PattEdit_XML_Specification.md` | `b000a248bdbf7a2f17d24a12b9453928c8a4c1a2b96388800b085aa52838bdf3` |

Neither document states a license or a restriction on use, and the site's terms do not mention them. We found no sentence that allows or forbids anything. So we use them as [LEGAL.md](../../LEGAL.md) allows for public vendor documentation: we learn facts from it, quote single lines beside the fact they prove, and do not commit or copy the documents.

What we took from them, in their own words:

| Subject | Quoted words | Used for |
|---|---|---|
| Units | "there is no per‑object override" | Lengths |
| Numbers | "The reader is tolerant (it normalises both dot and comma), but the dot is canonical" | Reading numbers |
| Angles | "Angles are in **radians, counter‑clockwise**, unless an attribute is explicitly a discrete orientation enum" | Turns |
| Patterns | "coordinates are relative to the part/footprint origin and are not affected by where an instance is placed" | Pads and drawings of parts |
| Lists | "a `ViaStyle` value indexes the in‑order `<ViaStyles>` list and a `NetClass` value indexes the in‑order `<NetClasses>` list" | Vias and net classes |
| Traces | "Per-segment properties (layer, width, via, jumper, arc, meander) live on the segment's **second** point" | Tracks |
| Vias | "Start/end copper layers for a blind/buried via. Emitted only when the style does not span the full stack" | Layers of a via |
| Joins | `Connected1`: "End-1 connection kind", one of Pad, Trace, Segment, Separate Trace, Free | Which traces are joined |
| Nets of pads | "Owning net's `Id` (`-1` = unconnected). Authoritative" | Nets |
| Shapes | "Line/Rectangle/Obround = 2 pts, Arc = 3, Polyline/Polygon = n" | Drawings and cutouts |
| Text pens | "negative = ratio to size, positive = absolute" | Pen of a text |
| Mask and paste | `CustomSwell`: "Mask swell override (absent = inherit)" | Solder mask of a pad |
| Mask and paste words | "Mask sides use `Common`/`Open`/`Tented`/`By Paste`; paste sides use `Common`/`Solder`/`No Solder`/`Segments`" (pattern specification) | Solder mask and paste of a pad |
| Silkscreen pens | `LineWidth`: "present only when the object overrides the layer's common width" (pattern specification), and `Silk`: "Default line widths per class" | Drawings without a width |
| Unfilled pours | "absent means unpoured" (`Poured`) | Pours without copper |

### Our own boards

We made the boards in `crates/diptrace/tests/boards` in DipTrace Freeware 5.3.5.1. Each folder has a CC0 `README.txt` with the numbers that DipTrace saved. We compared each with the Gerber X2 and drill files that DipTrace exported from the same board. They show what the specification leaves out, and where it differs from the program ([plan](plan.md)).

The copper of pours is one such gap: the specification does not name the element that holds it. It is Base64 text ([RFC 4648](https://www.rfc-editor.org/rfc/rfc4648), section 4) of a deflate stream ([RFC 1951](https://www.rfc-editor.org/rfc/rfc1951)). We found that by looking at our own boards.

### What we never read

- Any program that reads or writes DipTrace files, whatever its license, KiCad included.
- The files of the DipTrace installation: libraries, help, and program files. We ran the program and read the files it saved.
- The older binary `.dip` format. DipTrace opens such a file and saves it as XML.
