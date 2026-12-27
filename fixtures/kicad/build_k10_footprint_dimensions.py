"""Dimensions inside footprints: KiCad's scripting moves, turns, and flips the footprints.
    python3 build_k10_footprint_dimensions.py NAME.kicad_pcb     (KiCad 10's Python; the board text comes from here too)
"""
import sys

import pcbnew

import build_k10_own_cases as t

PATH = sys.argv[1]
FMT = '(format (prefix "") (suffix "") (units 2) (units_format 0) (precision 3))'
STYLE = "(style (thickness 0.2) (arrow_length 1) (text_position_mode 0) (extension_height 0.6) (extension_offset 0.5) (keep_text_aligned yes))"


def text(o, x, y):
    return (f'(gr_text "" (at {t.p(x, y)} 0) (layer "F.SilkS") {o.id()}'
            f' (effects (font (size 1 1) (thickness 0.15))))')


def dims(o, x, y):
    """The same four dimensions about (x, y), in board coordinates."""
    def d(kind, a, b, more, words=True):
        body = f'{FMT} {STYLE} {text(o, x, y)}' if words else "(style (thickness 0.2) (arrow_length 1) (text_position_mode 0) (extension_offset 0.5))"
        return (f'(dimension (type {kind}) (layer "F.SilkS") {o.id()}'
                f' (pts (xy {t.p(x + a[0], y + a[1])}) (xy {t.p(x + b[0], y + b[1])})) {more} {body})')
    return [d("aligned", (-4, 0), (4, 0), "(height -3)"),
            d("orthogonal", (-4, 2), (4, 5), "(height 5) (orientation 0)"),
            d("orthogonal", (4, 2), (2, 5), "(height 4) (orientation 1)"),
            d("center", (0, 0), (1, 0.5), "", False)]


o = t.Out("k10-footprint-dimensions", 90, 30)
for ref, x in (("U1", 15), ("U2", 15), ("U3", 15)):
    t.footprint(o, ref, x, 12, 0, "F", dims(o, x, 12))
o.save(PATH.rsplit("/", 1)[0])
board = pcbnew.LoadBoard(PATH)
mm = pcbnew.FromMM
for fp in board.GetFootprints():
    if fp.GetReference() == "U2":
        fp.SetPosition(pcbnew.VECTOR2I(mm(145), mm(115)))
        fp.SetOrientationDegrees(30)
    if fp.GetReference() == "U3":
        fp.SetPosition(pcbnew.VECTOR2I(mm(175), mm(115)))
        fp.SetOrientationDegrees(30)
        fp.Flip(fp.GetPosition(), False)
pcbnew.SaveBoard(PATH, board)
