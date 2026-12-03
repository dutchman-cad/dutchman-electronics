#!/usr/bin/env python3
"""Re-save only our hand-written older-version probes with KiCad's command line.

CC0 1.0: https://creativecommons.org/publicdomain/zero/1.0/
This builder is separate from the reader; no KiCad source is used.
"""
import pathlib
import sys
import shutil
import subprocess

source, output = map(pathlib.Path, sys.argv[1:])
output.mkdir(parents=True, exist_ok=True)
subprocess.run(['kicad-cli', 'version'], check=True)
for path in sorted(source.glob('older-k[6789]-*.kicad_pcb')):
    if path.stem.endswith('-upgraded'):
        continue
    target = output / (path.stem + '-upgraded.kicad_pcb')
    shutil.copyfile(path, target)
    subprocess.run(['kicad-cli', 'pcb', 'upgrade', '--force', str(target)], check=True)
    print(path.name, '->', target.name, flush=True)
