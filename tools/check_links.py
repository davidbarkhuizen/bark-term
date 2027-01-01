#!/usr/bin/env python3
"""Checks that each link of a document to a file or heading of this repository leads somewhere."""

import re
import subprocess
import sys
import urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINK = re.compile(r"\]\(([^)\s]+)\)")


def lines(path):
    """Those outside of code blocks."""
    fenced = False
    for number, line in enumerate(path.read_text(encoding="utf-8").split("\n"), 1):
        if line.lstrip().startswith("```"):
            fenced = not fenced
        elif not fenced:
            yield number, line


def anchors(path):
    """The names that GitHub gives to the headings."""
    found = set()
    for _, line in lines(path):
        if heading := re.match(r"#{1,6} (.*)", line):
            text = re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", heading[1]).strip().lower()
            name = base = re.sub(r"[^\w\- ]", "", text).replace(" ", "-")
            times = 0
            while name in found:
                times += 1
                name = f"{base}-{times}"
            found.add(name)
    return found


def main():
    listed = ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z", "*.md", ":!*/testdata/*"]
    files = subprocess.run(listed, cwd=ROOT, check=True, capture_output=True, text=True).stdout
    wrong = count = 0
    for file in sorted(ROOT / name for name in files.split("\0") if name):
        for number, line in lines(file):
            for link in LINK.findall(re.sub(r"`[^`]*`", "", line)):
                if re.match(r"[a-z]+:", link):
                    continue
                count += 1
                path, _, anchor = urllib.parse.unquote(link).partition("#")
                target = (file.parent / path).resolve() if path else file
                good = target.exists() and target.is_relative_to(ROOT)
                if good and anchor and target.suffix == ".md":
                    good = anchor in anchors(target)
                if not good:
                    wrong += 1
                    print(f"{file.relative_to(ROOT)}:{number}: {link}")
    print(f"{count} links, {wrong} wrong")
    sys.exit(wrong > 0)


main()
