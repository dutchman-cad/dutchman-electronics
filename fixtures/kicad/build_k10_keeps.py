"""Writes the unsaved k10-keeps board. KiCad then loads and saves it:

    python3 build_k10_keeps.py k10-keeps.kicad_pcb
    kicad-cli pcb upgrade --force k10-keeps.kicad_pcb

The board holds what a design has besides its copper: a full title block, a picture, tables,
barcodes, an assembly variant with every setting, and locks inside a footprint.
"""

import base64
import struct
import sys
import zlib


def ident(number):
    return f'(uuid "6b656570-7300-4000-8000-{number:012d}")'


def xy(x, y):
    return f"{100 + x} {100 + y}"


def stroke(width, kind="solid"):
    return f"(stroke (width {width}) (type {kind}))"


def png(width, height, dots_per_meter=None):
    """A picture of ours: a red and blue checkerboard of 8 x 8 dots."""

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    rows = b"".join(
        b"\0"
        + b"".join(
            b"\xc8\x20\x20" if (x // 8 + y // 8) % 2 else b"\x20\x20\xc8" for x in range(width)
        )
        for y in range(height)
    )
    out = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    if dots_per_meter:
        out += chunk(b"pHYs", struct.pack(">IIB", dots_per_meter, dots_per_meter, 1))
    return out + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def picture(place, layer, identity, scale="", extra=""):
    text = base64.b64encode(png(64, 32)).decode("ascii")
    lines = " ".join(f'"{text[i:i + 76]}"' for i in range(0, len(text), 76))
    return f'(image (at {place}) (layer "{layer}") {scale}{extra}(data {lines}) {ident(identity)})\n'


def prop(name, value, layer, hidden, identity, y=-2, extra=""):
    hide = "(hide yes) " if hidden else ""
    return (
        f'(property "{name}" "{value}" (at 0 {y} 0) (layer "{layer}") {hide}{extra}'
        f"{ident(identity)} (effects (font (size 1 1) (thickness 0.15))))\n"
    )


def cell(text, x0, y0, x1, y1, span, identity, extra=""):
    return (
        f'(table_cell "{text}" {extra}(start {xy(x0, y0)}) (end {xy(x1, y1)})'
        f' (margins 0.4 0.3 0.4 0.3) (span {span}) (layer "Dwgs.User") {ident(identity)}'
        " (effects (font (size 1 1) (thickness 0.15)) (justify left top)))\n"
    )


def barcode(kind, place, text, identity, extra=""):
    return (
        f'(barcode (at {place}) (layer "F.SilkS") (size 6 6) (text "{text}") (text_height 1)'
        f" (type {kind}) {extra}{ident(identity)})\n"
    )


def main(path):
    out = [
        '(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")\n'
        '(general (thickness 1.6))\n(paper "A4")\n'
        '(title_block (title "Keeps") (date "2026-12-24") (rev "B2") (company "Dutchman Test")'
        + "".join(f' (comment {n} "Comment {n}")' for n in range(1, 10))
        + ")\n"
        '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user) (15 "B.Paste" user)'
        ' (5 "F.SilkS" user) (7 "B.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user)'
        ' (17 "Dwgs.User" user) (25 "Edge.Cuts" user) (31 "F.CrtYd" user) (35 "F.Fab" user))\n'
        '(variants (variant (name "LITE") (description "The cheap one")) (variant (name "FULL")))\n'
    ]
    # R1: everything in it is locked, but the footprint is not.
    out.append(
        f'(footprint "keeps:R1" (layer "F.Cu") {ident(100)} (at {xy(8, 8)} 90)\n'
        + prop("Reference", "R1", "F.SilkS", False, 101, extra="(locked yes) ")
        + prop("Value", "10k", "F.Fab", True, 102)
        + prop("MPN", "AB-1", "F.Fab", True, 103)
        + "(attr smd)\n"
        + f'(fp_line (start -2 1) (end 2 1) (locked yes) {stroke(0.12)} (layer "F.SilkS") {ident(110)})\n'
        + f'(fp_rect (start -2 -1) (end 2 1) (locked yes) {stroke(0.05)} (fill no) (layer "F.CrtYd") {ident(111)})\n'
        + f'(fp_circle (center 3 0) (end 3.2 0) (locked yes) {stroke(0.12)} (fill no) (layer "F.SilkS") {ident(112)})\n'
        + f'(fp_arc (start -3 0) (mid -3.2 0.2) (end -3.4 0) (locked yes) {stroke(0.12)} (layer "F.SilkS") {ident(113)})\n'
        + f'(fp_poly (pts (xy -0.2 2) (xy 0.2 2) (xy 0 2.4)) (locked yes) {stroke(0)} (fill yes) (layer "F.Cu") {ident(114)})\n'
        + f'(fp_text user "HERE" (locked yes) (at 0 3 0) (layer "F.SilkS") {ident(115)}'
        " (effects (font (size 1 1) (thickness 0.15))))\n"
        + f'(fp_line (start -2 -1.5) (end 2 -1.5) {stroke(0.12)} (layer "F.SilkS") {ident(116)})\n'
        + f'(pad "1" smd rect (at -1 0) (locked yes) (size 1 1.2) (layers "F.Cu" "F.Mask" "F.Paste") {ident(120)})\n'
        + f'(pad "2" smd rect (at 1 0) (size 1 1.2) (layers "F.Cu" "F.Mask" "F.Paste") {ident(121)})\n'
        + '(variant (name "LITE") (dnp yes) (exclude_from_bom yes) (exclude_from_pos_files yes)'
        ' (field (name "Value") (value "1k")) (field (name "MPN") (value "CD-2")))\n'
        '(variant (name "FULL") (field (name "MPN") (value "EF-3")))\n'
        + picture("0 6", "F.SilkS", 130)
        + ")\n"
    )
    # U1: pads on both outer faces, on all copper, and paste or mask alone with numbers.
    out.append(
        f'(footprint "keeps:U1" (layer "F.Cu") {ident(200)} (at {xy(24, 8)})\n'
        + prop("Reference", "U1", "F.SilkS", False, 201)
        + prop("Value", "", "F.Fab", True, 202)
        + "(attr through_hole exclude_from_bom exclude_from_pos_files)\n"
        + f'(pad "1" thru_hole circle (at -3 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu" "*.Mask") {ident(210)})\n'
        + f'(pad "2" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers "F&B.Cu" "*.Mask") {ident(211)})\n'
        + f'(pad "3" smd rect (at 3 0) (size 1 1) (layers "F.Paste") {ident(212)})\n'
        + f'(pad "4" smd rect (at 5 0) (size 1 1) (layers "F.Mask") {ident(213)})\n'
        + f'(pad "5" smd rect (at 7 0) (size 1 1) (layers "F.Mask" "F.Paste") {ident(214)})\n'
        + f'(pad "6" np_thru_hole circle (at -3 4) (size 1.6 1.6) (drill 0.8) (layers "F&B.Cu" "*.Mask") {ident(215)})\n'
        + '(variant (name "FULL") (exclude_from_bom no) (exclude_from_pos_files no))\n'
        + ")\n"
    )
    out.append(
        f'(gr_rect (start {xy(0, 0)}) (end {xy(60, 50)}) {stroke(0.1)} (fill no)'
        f' (layer "Edge.Cuts") {ident(300)})\n'
    )
    # One picture twice, on two layers, and once more in R1.
    out.append(picture(xy(48, 8), "F.SilkS", 400, "(scale 0.5) "))
    out.append(picture(xy(48, 20), "Dwgs.User", 401, extra="(locked yes) "))
    # A table of 3 columns and 3 rows with one cell over two columns and one over two rows.
    out.append(
        f'(table (column_count 3) {ident(500)} (locked yes) (layer "Dwgs.User")\n'
        f"(border (external yes) (header no) {stroke(0.2, 'dash')})\n"
        f"(separators (rows yes) (cols no) {stroke(0.1)})\n"
        "(column_widths 8 6 4) (row_heights 3 4 5)\n(cells\n"
        + cell("Wide", 4, 20, 18, 23, "2 1", 501)
        + cell("", 12, 20, 18, 23, "0 0", 502)
        + cell("Tall", 18, 20, 22, 27, "1 2", 503)
        + cell("a", 4, 23, 12, 27, "1 1", 504)
        + cell("b\\nc", 12, 23, 18, 27, "1 1", 505)
        + cell("", 18, 23, 22, 27, "0 0", 506)
        + cell("d", 4, 27, 12, 32, "1 1", 507)
        + cell("${REVISION}", 12, 27, 18, 32, "1 1", 508)
        + cell("f", 18, 27, 22, 32, "1 1", 509)
        + "))\n"
    )
    for index, kind in enumerate(["qr", "microqr", "datamatrix", "code39", "code128"]):
        extra = "(ecc_level M) " if "qr" in kind else ""
        out.append(barcode(kind, f"{xy(6 + 11 * index, 42)} 0", f"KEEP{index}", 600 + index, extra))
    out.append(barcode("code128", f"{xy(48, 32)} 90", "TURNED", 606, "(hide yes) (knockout yes) (margins 1 0.5) (locked yes) "))
    out.append(")\n")
    with open(path, "w", encoding="ascii", newline="\n") as file:
        file.write("".join(out))


if __name__ == "__main__":
    main(sys.argv[1])
