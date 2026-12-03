#!/usr/bin/env python3
"""Independent expected body boxes in mm, from the fixture READMEs and stack-ups.

XY follows each README's outer outline. Z is dielectric plus inner copper:
1.51 mm for 1.6 mm boards, 1.11 mm for the 1.2 mm four-layer boards.
See docs/kicad-stackup.md. Unknown boards fail instead of assuming 50 x 30 mm.
"""
import json
from pathlib import Path
import sys


def size(stem):
    sizes = json.loads(Path(__file__).with_name('kicad-step-sizes.json').read_text())
    if stem not in sizes:
        raise ValueError(f'no expected STEP size for {stem}; add its README dimensions to kicad-step-sizes.json')
    return sizes[stem]


if __name__ == '__main__':
    try:
        print(*size(sys.argv[1]))
    except ValueError as error:
        sys.exit(str(error))
