#!/usr/bin/env python3
"""Builds crates/infrastructure/data/oui.tsv from the IEEE registries.

Usage: scripts/update-oui.py FOLDER

FOLDER holds oui.csv, mam.csv and oui36.csv, downloaded from
https://standards-oui.ieee.org/ (oui/oui.csv, oui28/mam.csv, oui36/oui36.csv).
"""

import csv
import pathlib
import sys

folder = pathlib.Path(sys.argv[1])
output = pathlib.Path(__file__).parent.parent / "crates/infrastructure/data/oui.tsv"
expected = {"oui.csv": (6, 35_000), "mam.csv": (7, 4_000), "oui36.csv": (9, 4_000)}

vendors = {}
for name, (digits, at_least) in expected.items():
    rows = list(csv.DictReader((folder / name).open(encoding="utf-8", newline="")))
    if len(rows) < at_least:
        sys.exit(f"{name} has only {len(rows)} entries; the download is probably incomplete")
    for row in rows:
        prefix, vendor = row["Assignment"].upper(), " ".join(row["Organization Name"].split())
        # Blocks that the IEEE split up again, and owners who chose to stay private, name no vendor.
        if len(prefix) == digits and vendor and vendor not in ("IEEE Registration Authority", "Private"):
            vendors[prefix] = vendor

output.write_text("".join(f"{p}\t{v}\n" for p, v in sorted(vendors.items())), encoding="utf-8", newline="\n")
print(f"{len(vendors)} prefixes written")
