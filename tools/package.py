#!/usr/bin/env python3
"""Builds a release archive in target/package.

It holds the program, the README and the documents, our licence and those of every library in the program.
"""

import json
import os
import subprocess
import tarfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = "x86_64-unknown-linux-gnu"
PACKAGE = "yoke-interface"
NAMES = ("licen", "copying", "notice", "unlicense")


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def licences():
    """The licence files of the libraries that are part of the program."""
    data = json.loads(run("cargo", "metadata", "--locked", "--format-version=1", f"--filter-platform={TARGET}"))
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    waiting = [p["id"] for p in data["packages"] if p["name"] == PACKAGE]
    used = set()
    while waiting:
        package = waiting.pop()
        if package in used:
            continue
        used.add(package)
        for dep in nodes[package]["deps"]:
            # Not those used only to build or test.
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                waiting.append(dep["pkg"])
    parts, missing = [], []
    for package in sorted((packages[p] for p in used), key=lambda p: (p["name"], p["version"])):
        if package["source"] is None:
            continue
        folder = os.path.dirname(package["manifest_path"])
        title = f"{package['name']} {package['version']} ({package['license']})"
        files = sorted(f for f in os.listdir(folder) if f.lower().startswith(NAMES))
        files = [os.path.join(folder, f) for f in files if os.path.isfile(os.path.join(folder, f))]
        if not files:
            missing.append(title)
        text = "\n\n".join(open(f, encoding="utf-8", errors="replace").read().strip() for f in files)
        source = package["repository"] or package["homepage"] or ""
        parts.append(f"{'=' * 78}\n{title}\n{source}\n{'=' * 78}\n\n{text or 'No licence file is included in this library.'}\n")
    return "\n".join(parts), missing


def owned_by_root(entry):
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = "root"
    entry.mode = 0o755 if entry.mode & 0o100 else 0o644
    return entry


def main():
    version = json.loads(run("cargo", "metadata", "--locked", "--no-deps", "--format-version=1"))
    version = next(p["version"] for p in version["packages"] if p["name"] == PACKAGE)
    subprocess.run(["cargo", "build", "--release", "--locked", f"--package={PACKAGE}"], cwd=ROOT, check=True)
    folder = os.path.join(ROOT, "target/package")
    os.makedirs(folder, exist_ok=True)
    text, missing = licences()
    third = os.path.join(folder, "THIRD-PARTY-LICENCES")
    with open(third, "w", encoding="utf-8") as f:
        f.write(text)
    name = f"yoke-{version}-{TARGET.split('-')[0]}-linux"
    archive = os.path.join(folder, name + ".tar.gz")
    with tarfile.open(archive, "w:gz") as tar:
        # The README leads to the documents.
        for path in ["target/release/yoke", "README.md", "docs", "LICENSE", third]:
            tar.add(os.path.join(ROOT, path), f"{name}/{os.path.basename(path)}", filter=owned_by_root)
    print(f"{archive}: {os.path.getsize(archive) / 1e6:.1f} MB")
    for title in missing:
        print(f"no licence file: {title}")


main()
