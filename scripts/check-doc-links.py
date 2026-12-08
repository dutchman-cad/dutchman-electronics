#!/usr/bin/env python3
"""We check that relative links in the Markdown docs point at real files and headings.

Usage: check-doc-links.py [ROOT]

ROOT defaults to the repository root. We read README.md, AGENTS.md,
CONTRIBUTING.md, LEGAL.md, docs/**/*.md and crates/*/README.md, and check
inline links `[text](path)` and reference definitions `[x]: path`. External
links (any URL scheme, including http, https and mailto) are skipped. A
`#fragment` into a Markdown file must match a heading's GitHub-style anchor.
We print `file:line: message` for every broken link and exit 1 if any exist.
"""

from pathlib import Path
import re
import sys
from urllib.parse import unquote

INLINE = re.compile(r"!?\[(?:[^\[\]]|\[[^\]]*\])*\]\(\s*(<[^>]*>|[^\s)]*)")
REFERENCE = re.compile(r"^ {0,3}\[[^\]]+\]:\s*(<[^>]*>|\S+)")
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")
HEADING = re.compile(r"^ {0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$")
CODE_SPAN = re.compile(r"(`+)(.+?)\1")


def doc_files(root):
    """The Markdown files we check, sorted."""
    found = {root / name for name in ("README.md", "AGENTS.md", "CONTRIBUTING.md", "LEGAL.md")}
    found.update((root / "docs").glob("**/*.md"))
    found.update((root / "crates").glob("*/README.md"))
    return sorted(path for path in found if path.is_file())


def prose_lines(text):
    """Yield (line number, line) outside fenced code blocks."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        match = FENCE.match(line)
        if fence is None and match:
            fence = match.group(1)[0] * len(match.group(1))
            continue
        if fence is not None:
            if match and line.strip().startswith(fence[0] * len(fence)):
                fence = None
            continue
        yield number, line


def slug(heading):
    """The GitHub anchor for heading text, before duplicate numbering."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    text = CODE_SPAN.sub(r"\2", text)
    text = re.sub(r"[*_~]+(?=\S)|(?<=\S)[*_~]+", "", text) if "`" not in heading else text
    text = re.sub(r"<[^>]+>", "", text)
    text = text.strip().lower()
    text = re.sub(r"[^\w\- ]", "", text)
    return text.replace(" ", "-")


def anchors(text):
    """Every anchor the headings of a Markdown file produce."""
    seen = {}
    result = set()
    for _, line in prose_lines(text):
        match = HEADING.match(line)
        if not match:
            continue
        base = slug(match.group(1))
        count = seen.get(base, 0)
        seen[base] = count + 1
        result.add(base if count == 0 else f"{base}-{count}")
    return result


def targets(text):
    """Yield (line number, link target) for each link outside code.

    Link text may wrap across lines, so inline links are matched over the
    whole prose with code blocks and code spans blanked out.
    """
    lines = text.splitlines()
    kept = {number for number, _ in prose_lines(text)}
    blanked = [
        CODE_SPAN.sub(lambda m: " " * len(m.group(0)), line) if number in kept else ""
        for number, line in enumerate(lines, 1)
    ]
    found = []
    for number, line in enumerate(blanked, 1):
        match = REFERENCE.match(line)
        if match:
            found.append((number, match.group(1)))
    joined = "\n".join(blanked)
    for match in INLINE.finditer(joined):
        found.append((joined.count("\n", 0, match.start(1)) + 1, match.group(1)))
    for number, target in sorted(found):
        if target.startswith("<") and target.endswith(">"):
            target = target[1:-1]
        if target:
            yield number, target


def check(root):
    """Return a list of (path, line, message) for broken links under root."""
    root = Path(root).resolve()
    problems = []
    cache = {}

    def anchors_of(path):
        if path not in cache:
            cache[path] = anchors(path.read_text(encoding="utf-8", errors="replace"))
        return cache[path]

    for path in doc_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        for number, target in targets(text):
            if SCHEME.match(target) or target.startswith("//"):
                continue
            name, _, fragment = target.partition("#")
            fragment = unquote(fragment)
            dest = path if not name else (path.parent / unquote(name.split("?")[0])).resolve()
            if not dest.exists():
                problems.append((path, number, f"missing target {target}"))
            elif fragment and dest.suffix == ".md" and dest.is_file():
                if fragment.lower() not in anchors_of(dest):
                    problems.append((path, number, f"no heading for #{fragment} in {target}"))
    return [(p.relative_to(root), n, m) for p, n, m in problems]


def main(argv):
    root = Path(argv[1]) if len(argv) > 1 else Path(__file__).resolve().parents[1]
    problems = check(root)
    for path, number, message in problems:
        print(f"{path}:{number}: {message}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
