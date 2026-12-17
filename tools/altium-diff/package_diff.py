#!/usr/bin/env python3
"""Explain frozen package byte changes using only saved package dumps."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import sys

MAX_BYTES = 256 << 20
MAX_FILES = 100000
MISSING = object()
# Quoted strings (including doubled quotes), comments and binary literals stay atomic.
TOKEN = re.compile(r"\s+|/\*.*?\*/|'(?:[^']|'')*'|\"[^\"]*\"|[^\s'\"(),;=/]+|[(),;=/]", re.S)


def read(path):
    with path.open('rb') as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError(f'{path}: exceeds {MAX_BYTES} bytes')
    return data


def digest(data):
    return hashlib.sha256(data).hexdigest() if data is not None else None


def changes(old, new, path=''):
    """JSON Pointer paths; presence flags distinguish an absent field from null."""
    if not isinstance(old, (dict, list)) and type(old) is type(new) and old == new:
        return []
    if isinstance(old, dict) and isinstance(new, dict):
        result = []
        for key in sorted(old.keys() | new.keys()):
            escaped = key.replace('~', '~0').replace('/', '~1')
            result.extend(changes(old.get(key, MISSING), new.get(key, MISSING),
                                  path + '/' + escaped))
        return result
    if isinstance(old, list) and isinstance(new, list):
        result = []
        for i in range(max(len(old), len(new))):
            result.extend(changes(old[i] if i < len(old) else MISSING,
                                  new[i] if i < len(new) else MISSING,
                                  path + '/' + str(i)))
        return result
    return [dict(path=path, old_present=old is not MISSING,
                 new_present=new is not MISSING,
                 old=None if old is MISSING else old,
                 new=None if new is MISSING else new)]


def manifest_kind(path):
    keys = path.lower().split('/')
    if 'notes' in keys:
        return 'notes'
    if 'transform' in keys:
        return 'transforms'
    if any('color' in key or key == 'opacity' for key in keys):
        return 'colors'
    if any(key in ('outer_arcs', 'holes_arcs') for key in keys):
        return 'overlay arcs'
    if 'overlays' in keys and any(key in ('outer', 'holes') for key in keys):
        return 'overlay ring points'
    if 'overlays' in keys:
        return 'overlay metadata'
    return 'manifest metadata'


def tokens(text):
    result = []
    end = 0
    for match in TOKEN.finditer(text):
        if match.start() != end:
            raise ValueError('unrecognized STEP token')
        end = match.end()
        word = match.group()
        if word == '/' and text.startswith('/*', match.start()):
            raise ValueError('unterminated STEP comment')
        if not word.isspace() and not word.startswith('/*'):
            result.append(word)
    if end != len(text):
        raise ValueError('unterminated STEP string or comment')
    return result


def step_records(data):
    """Split at lexical semicolons, preserving complex entities as token sequences."""
    entities, other, record = {}, [], []
    for word in tokens(data.decode('utf-8-sig')):
        if word != ';':
            record.append(word)
            continue
        if record and re.fullmatch(r'#[0-9]+', record[0]):
            if len(record) < 3 or record[1] != '=':
                raise ValueError('invalid STEP entity assignment')
            entity_id = record[0]
            if entity_id in entities:
                raise ValueError(f'duplicate STEP entity {entity_id}')
            entities[entity_id] = record[2:]
        else:
            other.append(record)
        record = []
    if record:
        raise ValueError('unterminated STEP record')
    return entities, other


def entity_fields(record):
    """Expose top-level parameters; nested aggregates retain their exact tokens."""
    if record is None:
        return MISSING
    if len(record) < 3 or record[0] == '(' or record[1] != '(' or record[-1] != ')':
        return {'type': 'complex', 'tokens': record}
    params, current, depth = [], [], 0
    for word in record[2:-1]:
        if word == ',' and depth == 0:
            params.append(''.join(current))
            current = []
            continue
        if word == '(':
            depth += 1
        elif word == ')':
            depth -= 1
            if depth < 0:
                raise ValueError('unbalanced STEP parameter')
        current.append(word)
    if depth:
        raise ValueError('unbalanced STEP parameter')
    if current:
        params.append(''.join(current))
    return {'type': record[0], 'parameters': params}


def step_kind(entity_type):
    if 'COLOUR' in entity_type or 'STYLE' in entity_type:
        return 'colors'
    if any(word in entity_type for word in ('PLACEMENT', 'TRANSFORMATION', 'DIRECTION')):
        return 'transforms'
    if entity_type == 'CARTESIAN_POINT':
        return 'STEP points'
    return 'STEP geometry and metadata'


def step_diff(old, new):
    a, a_other = step_records(old) if old is not None else ({}, [])
    b, b_other = step_records(new) if new is not None else ({}, [])
    details, counts = [], Counter()
    for entity_id in sorted(a.keys() | b.keys(), key=lambda key: int(key[1:])):
        left, right = entity_fields(a.get(entity_id)), entity_fields(b.get(entity_id))
        if left == right:
            continue
        status = 'added' if left is MISSING else 'removed' if right is MISSING else 'changed'
        entity_type = right['type'] if right is not MISSING else left['type']
        counts[status + ':' + entity_type] += 1
        details.append(dict(entity=entity_id, type=entity_type, status=status,
                            kind=step_kind(entity_type), fields=changes(left, right)))
    return dict(old_entity_count=len(a), new_entity_count=len(b),
                counts=dict(sorted(counts.items())), entities=details,
                non_entity_records=changes(a_other, b_other))


def inventory(root):
    """New dumps contain fixture/mode/manifest.json; legacy flat manifests also work."""
    if not root.is_dir():
        raise ValueError(f'{root}: not a dump directory')
    files = {}
    for path in root.rglob('*'):
        if path.is_symlink():
            raise ValueError(f'{path}: symbolic links are not supported')
        if path.is_file():
            if len(files) >= MAX_FILES:
                raise ValueError('too many dump files')
            files[path.relative_to(root).as_posix()] = path
    packages = {}
    for name, path in sorted(files.items()):
        if path.name == 'manifest.json':
            prefix = path.relative_to(root).parent.as_posix()
            packages[prefix] = {
                key[len(prefix) + 1:] if prefix != '.' else key: value
                for key, value in files.items()
                if (key.startswith(prefix + '/') if prefix != '.' else True)
            }
    # Full packages supersede their backward-compatible flat manifest copies.
    if not packages:
        for name, path in sorted(files.items()):
            if path.suffix == '.json':
                packages[path.stem] = {'manifest.json': path}
    if not packages:
        raise ValueError(f'{root}: no manifests found')
    return packages


def compare(old_root, new_root):
    old, new = inventory(old_root), inventory(new_root)
    fixtures = {}
    for fixture in sorted(old.keys() | new.keys()):
        a, b = old.get(fixture, {}), new.get(fixture, {})
        files, kinds = {}, Counter()
        for name in sorted(a.keys() | b.keys()):
            left = read(a[name]) if name in a else None
            right = read(b[name]) if name in b else None
            if left == right:
                continue
            entry = dict(old_sha256=digest(left), new_sha256=digest(right),
                         status='added' if left is None else 'removed' if right is None else 'changed')
            if name == 'manifest.json':
                fields = changes(json.loads(left) if left is not None else MISSING,
                                 json.loads(right) if right is not None else MISSING)
                groups = {}
                for field in fields:
                    kind = manifest_kind(field['path'])
                    groups.setdefault(kind, []).append(field)
                    kinds[kind] += 1
                entry['by_kind'] = groups
                if not fields:
                    entry['byte_only'] = True
                    kinds['manifest serialization'] += 1
            elif Path(name).suffix.lower() in ('.step', '.stp'):
                entry.update(step_diff(left, right))
                for entity in entry['entities']:
                    kinds[entity['kind']] += 1
                if entry['non_entity_records']:
                    kinds['STEP header and section records'] += len(entry['non_entity_records'])
                if not entry['entities'] and not entry['non_entity_records']:
                    entry['byte_only'] = True
                    kinds['STEP serialization'] += 1
            else:
                kinds['other file bytes'] += 1
            files[name] = entry
        if files:
            fixtures[fixture] = dict(by_kind=dict(sorted(kinds.items())), files=files)
    def coverage(packages):
        return ('full packages' if all(files['manifest.json'].name == 'manifest.json'
                                       for files in packages.values())
                else 'legacy manifests only; STEP unmeasured')
    return dict(schema='altium-package-diff/1', coverage=dict(old=coverage(old), new=coverage(new)),
                changed_fixtures=len(fixtures), fixtures=fixtures)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('old', type=Path)
    parser.add_argument('new', type=Path)
    args = parser.parse_args()
    try:
        report = compare(args.old, args.new)
        print(json.dumps(report, indent=2, ensure_ascii=False, allow_nan=False))
        return 1 if report['changed_fixtures'] else 0
    except (OSError, ValueError, RecursionError) as error:
        print(f'package diff: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
