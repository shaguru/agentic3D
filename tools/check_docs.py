"""Check repository-relative inline Markdown links, images and reference definitions.

This checks the syntax used by the project manuals, including Markdown heading
fragments and explicit HTML anchors. Network links and unversioned local
acceptance artifacts are outside the checkout contract.
"""
from __future__ import annotations

from collections import Counter
from functools import lru_cache
from pathlib import Path
import re
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
LINK = re.compile(r"!?\[[^\]\n]*\]\(\s*(?:<([^>]+)>|([^\s)]+))(?:\s+\"[^\"]*\")?\s*\)")
REFERENCE = re.compile(r"^ {0,3}\[[^]]+\]:\s*(?:<([^>]+)>|([^\s]+))")
HEADING = re.compile(r"^ {0,3}#{1,6}\s+(.+?)(?:\s+#+)?\s*$")
ANCHOR = re.compile(r"<a\s+(?:name|id)=[\"']([^\"']+)[\"']", re.I)
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")


@lru_cache(maxsize=None)
def prose(path: Path) -> list[tuple[int, str]]:
    result = []
    fence = ""
    data = path.read_bytes()
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        if path != ROOT / "CHANGELOG.md":
            raise
        # The historical Windows changelog contains mixed UTF-8/CP1252.
        # Keep valid UTF-8 sequences, mapping only isolated legacy bytes.
        text = "".join(chr(ord(c) - 0xDC00).encode("latin1").decode("cp1252")
                       if 0xDC80 <= ord(c) <= 0xDCFF else c
                       for c in data.decode("utf-8", errors="surrogateescape"))
    for number, line in enumerate(text.splitlines(), 1):
        marker = FENCE.match(line)
        if fence:
            if marker and marker[1].startswith(fence) and not marker[2].strip():
                fence = ""
        elif marker:
            fence = marker[1]
        else:
            result.append((number, line))
    return result


@lru_cache(maxsize=None)
def anchors(path: Path) -> set[str]:
    found = set()
    headings = set()
    for _, line in prose(path):
        found.update(ANCHOR.findall(line))
        match = HEADING.match(line)
        if match:
            text = LINK.sub(lambda link: link[0].split("](", 1)[0].lstrip("!["), match[1])
            stem = "".join(c for c in text.lower() if c.isalnum() or c in "- _").replace(" ", "-")
            slug = stem
            i = 0
            while slug in headings:
                i += 1
                slug = f"{stem}-{i}"
            headings.add(slug)
    return found | headings


def documents(root: Path):
    yield from sorted(root.glob("*.md"))
    for folder in ("docs", "benchmarks", "assets", "examples"):
        yield from sorted((root / folder).rglob("*.md"))


def check(root: Path) -> tuple[Counter, list[str]]:
    counts: Counter = Counter()
    errors = []
    for path in documents(root):
        counts["documents"] += 1
        for number, line in prose(path):
            links = list(LINK.finditer(line))
            definition = REFERENCE.match(line)
            if definition:
                links.append(definition)
            for link in links:
                raw = link[1] or link[2]
                uri = urlsplit(raw)
                if uri.scheme or uri.netloc:
                    continue
                relative = unquote(uri.path)
                target = (path.parent / relative).resolve() if relative else path
                prefix = f"{path.relative_to(root)}:{number}: {raw}"
                if not target.is_relative_to(root) or relative.startswith("/"):
                    errors.append(f"{prefix}: target must be relative to the checkout")
                    continue
                if target.is_relative_to(root / "artifacts"):
                    counts["local evidence references"] += 1
                    continue
                counts["links"] += 1
                if not target.exists():
                    errors.append(f"{prefix}: missing path")
                elif uri.fragment and target.suffix.lower() == ".md":
                    counts["fragments"] += 1
                    if unquote(uri.fragment) not in anchors(target):
                        errors.append(f"{prefix}: missing heading or anchor")
    return counts, errors


if __name__ == "__main__":
    counts, errors = check(ROOT)
    print(", ".join(f"{count} {name}" for name, count in sorted(counts.items())))
    for error in errors:
        print(error, file=sys.stderr)
    sys.exit(int(bool(errors)))
