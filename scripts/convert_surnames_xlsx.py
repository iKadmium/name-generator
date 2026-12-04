#!/usr/bin/env python3
"""One-off conversion of the ONS baby surnames workbook to CSV.

Source: https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/livebirths/adhocs/3674babysurnamesbirthsregisteredineachyearenglandandwales1996to2025

Usage: python3 scripts/convert_surnames_xlsx.py surnames1996to2025.xlsx > data/surnames.csv

The workbook gives, for each year 1996-2025, the count of babies registered
with each surname (exact spelling, upper case, counts of 2 or less redacted).
This sums the counts over all years and keeps the TOP most common surnames,
converted to title case (MCDONALD -> McDonald, O'NEILL -> O'Neill).

Output columns: name,count (most common first)
"""
import collections
import csv
import re
import sys

import openpyxl

TOP = 5000

# Apostrophes appear as ` or as ? (a lost curly quote) in some years.
APOSTROPHE = re.compile(r"(?<=^O)[`?]|`")
VALID = re.compile(r"[A-Z]+(?:['\- ][A-Z]+)*")


def normalise(raw: str) -> str | None:
    name = APOSTROPHE.sub("'", raw.strip())
    name = re.sub(r"^ST\.\s*", "ST ", name)
    name = re.sub(r"\s+", " ", name)
    return name if VALID.fullmatch(name) else None


def title_case(name: str) -> str:
    def word(w: str) -> str:
        w = w.capitalize()
        if w.startswith("Mc") and len(w) > 2:
            w = "Mc" + w[2:].capitalize()
        return w

    return re.sub(r"[A-Z]+", lambda m: word(m.group()), name)


def main(path: str) -> None:
    wb = openpyxl.load_workbook(path, read_only=True, data_only=True)
    rows = list(wb["Table 1"].iter_rows(values_only=True))
    header_idx = next(i for i, r in enumerate(rows) if r[0] == "Rank")
    header = rows[header_idx]
    # Each year is a block of (Rank, Surname, <year>, blank) columns.
    starts = [i for i, h in enumerate(header) if h == "Rank"]

    totals: collections.Counter[str] = collections.Counter()
    for row in rows[header_idx + 1 :]:
        for c in starts:
            raw, count = row[c + 1], row[c + 2]
            if isinstance(raw, str) and isinstance(count, int):
                name = normalise(raw)
                if name:
                    totals[name] += count

    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["name", "count"])
    # Ties are broken alphabetically so the output is reproducible.
    ranked = sorted(totals.items(), key=lambda kv: (-kv[1], kv[0]))
    for name, count in ranked[:TOP]:
        out.writerow([title_case(name), count])


if __name__ == "__main__":
    main(sys.argv[1])
