#!/usr/bin/env python3
"""Check English lists in Markdown and Rust strings using only the standard library.

This is a conservative prose heuristic, not a grammar parser. We reject short
parallel items and ignore clauses, coordinates, fenced code, and fixture data.
Exceptions are exact path/text pairs with reasons in check-serial-comma-allowlist.json.
"""
import argparse
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
SKIP = {'.git', '.lane', 'target', 'node_modules', 'vendor', 'boards',
        'fixtures', 'open-hardware', 'testdata', 'data', 'corpus', 'artifacts'}
# Released history is immutable; future release notes are checked.
LAST_RELEASE = (0, 4, 0)
PATTERN = re.compile(r"\b[\w'-]+[ \t]*,[ \t]+([\w' -]{1,65}?)\s+(and|or)\s+([\w'-]+)")
CLAUSE_WORDS = set('''a an as at before behind between by during each else for from
    if in including into is it its lies no not of on only per plus same so than
    that the then there these this those to under up using we when where which
    while whose with within without you your are was were has have had can cannot
    could must will would should does do did and or keeps keep gets gives shown
    given found read written saved drawn retain retained follows follow becomes
    means matches match counts count checked checking comparing compare
    ignoring including excluding covering retaining using requiring disable because
    any two especially particularly versus never become deletes decoded spanning
    counting kept'''.split())


def excluded(path):
    if any(part in SKIP for part in path.parts):
        return True
    if path.parent.as_posix() == 'docs/release-notes':
        version = re.fullmatch(r'(\d+)\.(\d+)\.(\d+)', path.stem)
        return bool(version and tuple(map(int, version.groups())) <= LAST_RELEASE)
    return False


def rust_strings(text):
    """Yield (offset, content), skipping comments and character literals.

    Raw delimiters and escaped quotes are consumed as one token. Block comments
    may nest. Byte strings are fixture/protocol bytes rather than English prose.
    """
    token = re.compile(r'//[^\n]*|/\*|(?:br|r)(\#*)"|b?"|\'(?:\\.|[^\'\\\n])\'')
    pos = 0
    while m := token.search(text, pos):
        start = m.start()
        head = m.group()
        pos = m.end()
        if head.startswith('//') or head.startswith("'"):
            continue
        if head == '/*':
            depth = 1
            while depth:
                sub = re.search(r'/\*|\*/', text[pos:])
                if not sub:
                    return
                pos += sub.end()
                depth += 1 if sub.group() == '/*' else -1
            continue
        if head.startswith(('r', 'br')):
            end = text.find('"' + m.group(1), pos)
            if end < 0:
                return
            content = text[pos:end]
            pos = end + 1 + len(m.group(1))
        else:
            end = re.search(r'(?:[^"\\]|\\.)*"', text[pos:], re.S)
            if not end:
                return
            content = text[pos:pos + end.end() - 1]
            pos += end.end()
        if not head.startswith('b'):
            yield start, content.replace('\\\n', ' \n').replace('\\n', '  ')


def markdown(text):
    # Preserve offsets while removing fenced code and link targets.
    text = re.sub(r'(?ms)^\s*(```|~~~).*?^\s*\1[^\n]*',
                  lambda m: re.sub(r'[^\n]', ' ', m.group()), text)
    text = re.sub(r'\]\([^\n)]*\)', lambda m: ']' + ' ' * (len(m.group()) - 1), text)
    # Inline code names can be English list items; strip their markup only.
    return text.replace('`', ' ').replace('*', ' ')


def missing(text):
    # Join soft line breaks, keeping paragraph, table-cell, and sentence boundaries.
    text = re.sub(r'(?<!\n)\n(?!\n)', ' ', text)
    for m in PATTERN.finditer(text):
        middle = m.group(1).split()
        if not middle:
            continue
        words = middle[1:] if middle[0].lower() in {"a", "an"} else middle
        if any(word.lower() in CLAUSE_WORDS for word in words):
            continue
        if len(middle) > 5:
            continue
        # A preceding comma may introduce a clause rather than a list.
        prefix = re.split(r'[.!?;:|()\n]', text[:m.start()])[-1]
        if re.search(r'\b(?:in|for|on|at|when|if|as|with)\s+[^,]*$', prefix, re.I):
            continue
        yield m.start(), m.group()


def check(root, allowlist):
    errors = []
    for path in sorted(root.rglob('*')):
        relative = path.relative_to(root)
        if excluded(relative) or path.suffix not in {'.md', '.rs'} or not path.is_file():
            continue
        text = path.read_text(encoding='utf-8')
        chunks = [(0, markdown(text))] if path.suffix == '.md' else rust_strings(text)
        for offset, content in chunks:
            # Allowlist text may be wrapped across lines; compare with whitespace collapsed.
            flat = ' '.join(content.split())
            for at, phrase in missing(content):
                if any(entry['path'] == relative.as_posix()
                       and ' '.join(entry['text'].split()) in flat
                       and ' '.join(phrase.split()) in ' '.join(entry['text'].split())
                       for entry in allowlist):
                    continue
                line = text.count('\n', 0, offset + at) + 1
                errors.append(f'{relative}:{line}: missing serial comma: {phrase}')
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path, nargs='?', default=ROOT)
    args = parser.parse_args()
    allowlist = json.loads((ROOT / 'scripts/check-serial-comma-allowlist.json').read_text())
    errors = check(args.root, allowlist)
    for error in errors:
        print(error, file=sys.stderr)
    if not errors:
        print('Serial comma check passed.')
    return bool(errors)


if __name__ == '__main__':
    sys.exit(main())
