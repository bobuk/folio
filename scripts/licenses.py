#!/usr/bin/env python3
"""The licences of everything built into the folio binary, for the release archives.

    scripts/licenses.py [--target TRIPLE] > THIRD_PARTY_LICENSES.txt

Reads `cargo tree` (what is linked) and `cargo metadata` (where the sources are) and prints
each crate with its licence texts, equal texts once. Exits 1 when a crate names no licence.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

NAMES = re.compile(r"^(licen[cs]e|copying|notice|unlicense)|licen[cs]e.*\.txt$|^THIRD_PARTY", re.I)


def cargo(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


def texts(package):
    """The licence files of a crate; of a git dependency, also those at its repository's root
    and beside the fonts it carries."""
    crate = Path(package["manifest_path"]).parent
    found = [p for p in crate.iterdir() if p.is_file() and NAMES.search(p.name)]
    found += [p for p in crate.glob("assets/**/*") if p.is_file() and NAMES.search(p.name)]
    if (package["source"] or "").startswith("git+"):
        root = crate
        while root.parent != root and not (root / ".git").exists() and not (root / "Cargo.lock").exists():
            root = root.parent
        found += [p for p in root.iterdir() if p.is_file() and NAMES.search(p.name)]
    return sorted(set(found))


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target")
    target = parser.parse_args().target
    where = ["--target", target] if target else []
    tree = cargo("tree", "--locked", "-p", "folio", "-e", "normal", "--prefix", "none", "--format", "{p}", *where)
    linked = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    packages = json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]

    by_text, bare, unknown = {}, [], []
    for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if (p["name"], "v" + p["version"]) not in linked or p["source"] is None:
            continue
        label = f"{p['name']} {p['version']} ({p['license'] or 'see its licence file'})"
        files = texts(p)
        if not files and not p["license"]:
            unknown.append(label)
        if not files:
            bare.append(f"{label} {p['repository'] or ''}".rstrip())
        for f in files:
            by_text.setdefault(f.read_text(errors="replace").strip(), []).append(label)
    if unknown:
        sys.exit("licenses: no licence for " + ", ".join(unknown))

    line = "=" * 80
    print("folio is MIT licensed (LICENSE). Its binary contains the software and fonts below.")
    for text, users in by_text.items():
        print(f"\n{line}\n" + "\n".join(dict.fromkeys(users)) + f"\n{line}\n\n{text}")
    if bare:
        print(f"\n{line}\nCrates that ship no licence text, with the licence they declare\n{line}\n")
        print("\n".join(bare))


main()
