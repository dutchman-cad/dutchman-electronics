#!/usr/bin/env python3
"""Build our CC0 outline-font sweep from our embedded-font fixture.

No font or board from another project is downloaded. Run with ordinary Python,
then load/save with the KiCad 10.0.8 measurement script to resolve font faces.
"""
from pathlib import Path
import sys
import re
import uuid

SIZES = [0.5, 0.75, 1, 1.333333, 2, 5, 10]
GLYPHS = 'lHox.'
STYLES = ['', 'bold', 'italic']
CC0 = ('Original test board made for Dutchman Electronics. Released under CC0 1.0 '
       '(public domain): https://creativecommons.org/publicdomain/zero/1.0/')

def remove_forms(source, name):
    # Balanced forms, including quoted strings; the embedded base64 has no parentheses.
    while (match := re.search(r'\(' + re.escape(name) + r'(?=\s|\))', source)) is not None:
        start = match.start()
        depth, quoted, escape = 0, False, False
        for end in range(start, len(source)):
            char = source[end]
            if escape:
                escape = False
            elif char == '\\' and quoted:
                escape = True
            elif char == '"':
                quoted = not quoted
            elif not quoted:
                depth += (char == '(') - (char == ')')
                if depth == 0:
                    source = source[:start] + source[end + 1:]
                    break
        else:
            raise ValueError('Unclosed form')
    return source

if __name__ == '__main__':
    boards = Path(__file__).resolve().parents[2] / 'crates/kicad-pcb/tests/boards'
    destination = Path(sys.argv[1]) if len(sys.argv) > 1 else boards
    destination.mkdir(parents=True, exist_ok=True)
    source = (boards / 'embedded-font.kicad_pcb').read_text()
    source = remove_forms(remove_forms(source, 'gr_text'), 'gr_rect')
    forms = ['(gr_rect (start 100 100) (end 220 420) '
             '(stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts"))']
    rows = [CC0, '', 'embedded-font-probe: our controlled DejaVu Sans Mono sweep.',
            'Regular/bold fonts are embedded from embedded-font.',
            'Italic requests the same family; KiCad applies a synthetic 12 degree oblique to regular.',
            'Fonts retain LICENSE-DejaVu.txt, not CC0.',
            'All coordinates in mm, Y down. Outline (100,100)-(220,420); thickness 1.6.',
            'Each glyph is left aligned, vertically centered, unrotated on F.SilkS.',
            'Font face DejaVu Sans Mono; pen 0.25 mm. No render cache is supplied.']
    for si, style in enumerate(STYLES):
        for hi, height in enumerate(SIZES):
            for gi, glyph in enumerate(GLYPHS):
                x, y = 110 + gi * 20, 110 + (si * len(SIZES) + hi) * 14
                ident = uuid.uuid5(uuid.NAMESPACE_URL, f'embedded-font-probe/{style}/{height}/{glyph}')
                forms.append(f'(gr_text "{glyph}" (at {x} {y}) (layer "F.SilkS") '
                             f'(uuid "{ident}") (effects (font (face "DejaVu Sans Mono") '
                             f'(size {height} {height}) (thickness 0.25) {style}) (justify left)))')
                rows.append(f'- {style or "regular"} {glyph!r}: size {height}, at ({x},{y}).')
    output = source.rstrip()[:-1] + '\n' + '\n'.join(forms) + '\n)\n'
    (destination / 'embedded-font-probe.kicad_pcb').write_text(output)
    (destination / 'embedded-font-probe.README.txt').write_text('\n'.join(rows) + '\n')
