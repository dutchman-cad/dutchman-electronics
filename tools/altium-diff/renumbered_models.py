#!/usr/bin/env python3
"""Tells renumbered model files from changed ones, by checksum.

A part whose body gets another shape can add a model file, and the files after it then move to
other numbers. `package_diff.py` compares files by name, so it reports each of them as changed.
This check follows the parts instead: for every part it compares the file it pointed to before
with the one it points to now, by SHA-256. A model file that we write carries its own number as a
quoted name, in the header and on its product and solid; those names alone are taken out before the
checksum. Any other file, such as a model embedded in the board, is compared byte for byte.

    python3 tools/altium-diff/renumbered_models.py OLD NEW [--changed NAME ...]

OLD and NEW are dump directories as `package_diff.py` reads them. `--changed` names the parts
that are meant to get another shape. Exit codes: 0 = exactly those parts have another shape,
1 = any other result, 2 = invalid input.
"""
import argparse
import hashlib
import json
from pathlib import Path
import sys


def digest(data, model):
    """The checksum of a model file without its own name, where it carries one."""
    return hashlib.sha256(data.replace(b"'" + model.encode('utf-8') + b"'", b"''")).hexdigest()


def package(folder):
    """The parts of a package in order: (name, model id, checksum of the model file)."""
    manifest = json.loads((folder / 'manifest.json').read_text(encoding='utf-8'))
    files = {m['id']: m['file'] for m in manifest['models']}
    sums = {}
    for model, name in files.items():
        if Path(name).name != name:
            raise ValueError(f'{name}: not a plain file name')
        sums[model] = digest((folder / name).read_bytes(), model)
    return [(p['name'], p['model'], sums[p['model']]) for p in manifest['parts']]


def compare(old, new):
    """What happened to the parts of one package, or None when each has the same file."""
    before, after = package(old), package(new)
    if [p[0] for p in before] != [p[0] for p in after]:
        raise ValueError(f'{new}: the parts are not the same ones in the same order')
    renumbered, changed = [], []
    for (name, a, x), (_, b, y) in zip(before, after):
        entry = {'part': name, 'old': a, 'new': b}
        if x != y:
            changed.append({**entry, 'old_sha256': x, 'new_sha256': y})
        elif a != b:
            renumbered.append({**entry, 'sha256': x})
    return {'renumbered': renumbered, 'changed': changed} if renumbered or changed else None


def packages(root):
    found = {str(m.parent.relative_to(root)): m.parent for m in root.rglob('manifest.json')}
    if not found:
        raise ValueError(f'{root}: no packages')
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('old', type=Path)
    parser.add_argument('new', type=Path)
    parser.add_argument('--changed', action='append', default=[], metavar='NAME')
    args = parser.parse_args()
    try:
        old, new = packages(args.old), packages(args.new)
        if old.keys() != new.keys():
            raise ValueError('the two dumps hold different packages')
        found = {name: compare(old[name], new[name]) for name in sorted(old)}
    except (OSError, KeyError, TypeError, ValueError) as error:
        print(f'renumbered models: {error}', file=sys.stderr)
        return 2
    report = {name: entry for name, entry in found.items() if entry}
    print(json.dumps({'packages': len(found), 'different': report}, indent=1))
    changed = {part['part'] for entry in report.values() for part in entry['changed']}
    return 0 if changed == set(args.changed) else 1


if __name__ == '__main__':
    sys.exit(main())
