"""Turn the collected test set (a CSV with columns myanglish, myanmar, topic) into
data/testset.tsv for `engine-cli eval`.

Each row is cleaned (zero-width characters removed, NFC, spec/token-fixes.tsv applied to
each word), checked, de-duplicated and given a fixed split: "tune" (about 80%) or
"holdout" (about 20%), from a hash of the Myanmar text, so a row never changes split and
every romanization of one phrase lands in the same split. Rows that look like Zawgyi or
are not in Unicode storage order are listed and left out, never converted.
"""

import argparse
import csv
import hashlib
import os
import re
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from myanglish_spec import SpecError, load_token_fixes  # noqa: E402
from romanize import ROOT, clean, order_problem  # noqa: E402

COLUMNS = ("myanglish", "myanmar", "topic")
DEFAULT_OUT = ROOT / "data" / "testset.tsv"
DEFAULT_TOPIC = "other"
HOLDOUT_PERCENT = 20
HEADER = (
    "# myanglish<TAB>myanmar<TAB>topic<TAB>split. Made by tools/import_testset.py from {source}:\n"
    "# edit the CSV and import again, not this file.\n"
)
SPACES = re.compile(r"\s+")


def split_for(myanmar, holdout_percent=HOLDOUT_PERCENT, rest="tune"):
    digest = hashlib.sha256(myanmar.replace(" ", "").encode("utf-8")).digest()
    return "holdout" if int.from_bytes(digest[:4], "big") % 100 < holdout_percent else rest


def myanmar_problem(text):
    zawgyi = next((c for c in text if "\u1050" <= c <= "\u109f"), None)
    if zawgyi:
        return f"Zawgyi-style character U+{ord(zawgyi):04X}"
    other = next((c for c in text if c != " " and not "\u1000" <= c <= "\u104f"), None)
    if other:
        return f"non-Myanmar character U+{ord(other):04X}"
    for word in text.split(" "):
        problem = order_problem(word)
        if problem:
            return f"{problem} in {word}"
    return None


def latin_problem(text):
    other = next((c for c in text if not (" " <= c <= "~")), None)
    if other:
        return f"myanglish has a non-Latin character U+{ord(other):04X}"
    if not any(c.isalpha() for c in text):
        return "myanglish has no letters"
    return None


def clean_myanmar(text, fixes):
    words = [clean(word) for word in SPACES.split(text.strip()) if word]
    return " ".join(fixes.get(word, word) for word in words)


def import_rows(rows, fixes):
    kept = []
    flagged = []
    stats = Counter()
    seen = set()
    targets = {}
    for line, row in rows:
        latin = SPACES.sub(" ", row.get("myanglish", "").strip())
        raw = row.get("myanmar", "").strip()
        topic = SPACES.sub(" ", row.get("topic", "").strip()) or DEFAULT_TOPIC
        if not latin and not raw:
            stats["empty rows skipped"] += 1
            continue
        myanmar = clean_myanmar(raw, fixes)
        if myanmar != SPACES.sub(" ", raw):
            stats["Myanmar text cleaned (zero-width, NFC or token fix)"] += 1
        problem = latin_problem(latin) or (myanmar_problem(myanmar) if myanmar else "no Myanmar text")
        if problem:
            flagged.append((line, latin, raw, problem))
            continue
        key = (latin.replace(" ", "").lower(), myanmar.replace(" ", ""))
        if key in seen:
            stats["duplicates dropped"] += 1
            continue
        seen.add(key)
        targets.setdefault(key[0], set()).add(key[1])
        kept.append((latin, myanmar, topic, split_for(myanmar)))
    stats["inputs with more than one expected phrase"] = sum(1 for t in targets.values() if len(t) > 1)
    return kept, flagged, stats


def read_csv(path):
    with open(path, encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        names = {name.strip().lower(): name for name in reader.fieldnames or []}
        missing = [c for c in COLUMNS if c not in names]
        if missing:
            raise ValueError(f"{path}: missing column(s) {', '.join(missing)}; the header must be "
                             f"{','.join(COLUMNS)}")
        rows = []
        for row in reader:
            values = {c: row.get(names[c]) or "" for c in COLUMNS}
            rows.append((reader.line_num, values))
        return rows


def write_testset(path, rows, source, header=HEADER):
    path = Path(path)
    tmp = path.with_name(path.name + ".tmp")
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write(header.format(source=source))
        for row in rows:
            f.write("\t".join(row) + "\n")
    os.replace(tmp, path)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("csv", help="the collected test set: a CSV with columns myanglish,myanmar,topic")
    parser.add_argument("--spec", default=str(ROOT / "spec"), help="spec folder (for token-fixes.tsv)")
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="output test set")
    args = parser.parse_args(argv)
    try:
        fixes = load_token_fixes(args.spec)
        rows = read_csv(args.csv)
    except UnicodeDecodeError:
        print(f"error: {args.csv} is not UTF-8 text; save the CSV as UTF-8 and try again", file=sys.stderr)
        return 1
    except (OSError, ValueError, SpecError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    kept, flagged, stats = import_rows(rows, fixes)
    write_testset(args.out, kept, Path(args.csv).name)
    splits = Counter(row[3] for row in kept)
    topics = Counter(row[2] for row in kept)
    print(f"wrote {len(kept)} rows -> {args.out} (tune {splits['tune']}, holdout {splits['holdout']})")
    for topic, count in sorted(topics.items(), key=lambda t: (-t[1], t[0])):
        print(f"  {count:6}  topic {topic}")
    for name, count in stats.items():
        if count:
            print(f"  {count:6}  {name}")
    if flagged:
        print(f"left out {len(flagged)} rows that need checking (CSV line, myanglish, myanmar, problem):")
        for line, latin, raw, problem in flagged:
            print(f"  line {line}: {latin} | {raw} | {problem}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
