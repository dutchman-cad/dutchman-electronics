#!/usr/bin/env python3
"""Show what differs between the pour settings of two Altium .PcbDoc files.

For two saves of one board that differ in one setting. It prints the properties of the polygon
records that differ (or the bytes, when the properties do not), the properties of the design
rules that differ (the clearance and the pad connection live there), and the names of the other
streams that differ.

The framing of the two streams is the reader's: /Polygons6/Data is a run of records, each a u32
length and `|KEY=VALUE` text; /Rules6/Data has a u16 before each length.
"""
import argparse
from pathlib import Path
import struct
import sys

MAX_BYTES = 256 << 20
MAX_ENTRIES = 100000
MAX_RECORDS = 100000
END = 0xFFFFFFFA
NONE = 0xFFFFFFFF
MAGIC = b'\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1'
POLYGONS = 'Polygons6/Data'
RULES = 'Rules6/Data'


class Unreadable(ValueError):
    pass


def streams(data):
    """Every stream of a compound file, by its path."""
    if len(data) < 512 or data[:8] != MAGIC:
        raise Unreadable('not a compound file')
    shift = struct.unpack_from('<H', data, 30)[0]
    if shift not in (9, 12):
        raise Unreadable('unknown sector size')
    size = 1 << shift
    fat_count, first_directory = struct.unpack_from('<II', data, 44)
    mini_limit, first_mini_fat, _, first_difat, difat_count = struct.unpack_from('<IIIII', data, 56)
    total = len(data) // size

    def sector(number):
        block = data[(number + 1) * size:(number + 2) * size]
        if len(block) != size:
            raise Unreadable('a sector is past the end of the file')
        return block

    def words(block):
        return struct.unpack(f'<{len(block) // 4}I', block)

    difat = list(struct.unpack_from('<109I', data, 76))
    following = first_difat
    for _ in range(min(difat_count, total)):
        if following >= END:
            break
        block = words(sector(following))
        difat.extend(block[:-1])
        following = block[-1]
    if fat_count > min(total, len(difat)):
        raise Unreadable('the sector table is larger than the file')
    fat = []
    for number in difat[:fat_count]:
        fat.extend(words(sector(number)))

    def chain(start, table, read, limit):
        parts, seen = [], set()
        while start < END:
            if start >= len(table) or start in seen or len(seen) >= limit:
                raise Unreadable('a sector chain is broken')
            seen.add(start)
            parts.append(read(start))
            start = table[start]
        return b''.join(parts)

    directory = chain(first_directory, fat, sector, total)
    entries = []
    for at in range(0, min(len(directory), MAX_ENTRIES * 128), 128):
        entry = directory[at:at + 128]
        length = min(struct.unpack_from('<H', entry, 64)[0], 64)
        name = entry[:max(length - 2, 0)].decode('utf-16le', 'replace')
        left, right, child = struct.unpack_from('<III', entry, 68)
        start, bytes_in_stream = struct.unpack_from('<II', entry, 116)
        entries.append((name, entry[66], left, right, child, start, bytes_in_stream))
    if not entries:
        raise Unreadable('no directory')
    root = entries[0]
    mini = chain(root[5], fat, sector, total)
    mini_fat = words(chain(first_mini_fat, fat, sector, total))

    def mini_sector(number):
        return mini[number * 64:number * 64 + 64]

    found, seen, copied = {}, set(), 0
    stack = [(root[4], '')]
    while stack:
        number, prefix = stack.pop()
        if number == NONE:
            continue
        if number >= len(entries) or number in seen:
            raise Unreadable('the directory is broken')
        seen.add(number)
        name, kind, left, right, child, start, length = entries[number]
        stack.extend([(left, prefix), (right, prefix)])
        if kind == 1:
            stack.append((child, prefix + name + '/'))
        elif kind == 2:
            if length < mini_limit:
                body = chain(start, mini_fat, mini_sector, len(mini) // 64)
            else:
                body = chain(start, fat, sector, total)
            copied += len(body)
            if len(body) < length or copied > MAX_BYTES:
                raise Unreadable('a stream is cut short or the streams are too large')
            found[prefix + name] = body[:length]
    return found


def records(data, skip):
    """The record bodies of a stream; `skip` bytes come before each length."""
    found, at = [], 0
    while at < len(data):
        if len(found) >= MAX_RECORDS or at + skip + 4 > len(data):
            raise Unreadable('a record is cut short, or there are too many')
        length = struct.unpack_from('<I', data, at + skip)[0]
        start = at + skip + 4
        if length > len(data) - start:
            raise Unreadable('a record is longer than its stream')
        found.append(data[start:start + length])
        at = start + length
    return found


def properties(body):
    found = {}
    for field in body.split(b'\0', 1)[0].decode('latin-1').split('|'):
        key, equals, value = field.partition('=')
        if equals:
            found.setdefault(key, value)
    return found


def byte_changes(old, new):
    """The runs of bytes that differ, as (offset, old bytes, new bytes)."""
    runs, at = [], 0
    length = max(len(old), len(new))
    while at < length:
        if old[at:at + 1] == new[at:at + 1]:
            at += 1
            continue
        end = at + 1
        while end < length and old[end:end + 1] != new[end:end + 1]:
            end += 1
        runs.append((at, old[at:end], new[at:end]))
        at = end
    return runs


def record_changes(label, old, new):
    if old == new:
        return []
    if old is None or new is None:
        side = 'second' if old is None else 'first'
        return [f'{label}: only in the {side} file']
    before, after = properties(old), properties(new)
    lines = []
    for key in sorted(before.keys() | after.keys()):
        a, b = before.get(key), after.get(key)
        if a != b:
            show = ['(absent)' if value is None else ascii(value) for value in (a, b)]
            lines.append(f'{label}: {ascii(key)[1:-1]}: {show[0]} -> {show[1]}')
    if not lines:
        lines = [f'{label}: byte {at}: {a.hex() or "(none)"} -> {b.hex() or "(none)"}'
                 for at, a, b in byte_changes(old, new)]
    return lines


def by_name(data):
    """The rule records by kind and name, with a count for a repeated pair."""
    found = {}
    for body in records(data, 2):
        fields = properties(body)
        key = (fields.get('RULEKIND', ''), fields.get('NAME', ''), 0)
        while key in found:
            key = (key[0], key[1], key[2] + 1)
        found[key] = body
    return found


def compare(old, new):
    """The report lines for two files' bytes."""
    before, after = streams(old), streams(new)
    lines = []
    a, b = (records(side.get(POLYGONS, b''), 0) for side in (before, after))
    for i in range(max(len(a), len(b))):
        lines.extend(record_changes(f'polygon {i}', a[i] if i < len(a) else None,
                                    b[i] if i < len(b) else None))
    a, b = (by_name(side.get(RULES, b'')) for side in (before, after))
    for key in sorted(a.keys() | b.keys()):
        label = f'rule {ascii(key[0])[1:-1]} {ascii(key[1])}'
        lines.extend(record_changes(label, a.get(key), b.get(key)))
    if not lines:
        lines.append('polygon and rule records: no difference')
    for path in sorted(before.keys() | after.keys()):
        x, y = before.get(path), after.get(path)
        if path not in (POLYGONS, RULES) and x != y:
            sizes = ['(absent)' if v is None else str(len(v)) for v in (x, y)]
            lines.append(f'other stream {ascii(path)[1:-1]}: {sizes[0]} -> {sizes[1]} bytes')
    return lines


def read(path):
    with path.open('rb') as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise Unreadable(f'{path}: exceeds {MAX_BYTES} bytes')
    return data


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('first', type=Path)
    parser.add_argument('second', type=Path)
    args = parser.parse_args(argv)
    try:
        lines = compare(read(args.first), read(args.second))
    except (OSError, Unreadable) as error:
        print(f'error: {error}', file=sys.stderr)
        return 2
    print('\n'.join(lines))
    return 0


if __name__ == '__main__':
    sys.exit(main())
