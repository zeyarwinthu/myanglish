"""Turn the myX corpus (DatarrX/myX-myanmar-to-myanglish-corpus, CC BY-SA 4.0) into a test
set for `engine-cli eval`: data/private/myx/myx.tsv (git-ignored, never committed).

Punctuation is removed, then each row is cleaned and checked as tools/import_testset.py does.
Rows with English words (Latin letters in the Myanmar column) or digits are left out. The
split is fixed: "dev" (about 50%) or "holdout" (about 50%), from a hash of the Myanmar text.
Look only at dev misses; report holdout totals only. myX is for reports, never for tuning.
"""

import argparse
import csv
import re
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from import_testset import import_rows, split_for, write_testset  # noqa: E402
from myanglish_spec import SpecError, load_token_fixes  # noqa: E402
from romanize import ROOT  # noqa: E402

DEFAULT_CSV = ROOT / "data" / "private" / "myx" / "data.csv"
DEFAULT_OUT = ROOT / "data" / "private" / "myx" / "myx.tsv"
HOLDOUT_PERCENT = 50
TOPIC = "myx"
PUNCTUATION = re.compile("[?!.,()\\-'\"\u104a\u104b]")
HEADER = (
    "# myanglish<TAB>myanmar<TAB>topic<TAB>split. Made by tools/import_myx.py from {source}\n"
    "# (myX corpus, CC BY-SA 4.0). Private: never commit. Look only at dev misses.\n"
)


def leave_out(latin, myanmar):
    if any("a" <= c.lower() <= "z" for c in myanmar):
        return "English words"
    if any(c.isdigit() for c in latin + myanmar):
        return "digits"
    return None


def convert(rows, fixes):
    prepared = []
    left = Counter()
    for line, row in rows:
        latin = row.get("myanglish", "")
        myanmar = row.get("myanmar", "")
        reason = leave_out(latin, myanmar)
        if reason:
            left[reason] += 1
            continue
        prepared.append((line, {
            "myanglish": PUNCTUATION.sub(" ", latin),
            "myanmar": PUNCTUATION.sub(" ", myanmar),
            "topic": TOPIC,
        }))
    kept, flagged, stats = import_rows(prepared, fixes)
    kept = [(latin, myanmar, topic, split_for(myanmar, HOLDOUT_PERCENT, "dev"))
            for latin, myanmar, topic, _ in kept]
    return kept, flagged, stats, left


def read_rows(path):
    with open(path, encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        return [(reader.line_num, row) for row in reader]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("csv", nargs="?", default=str(DEFAULT_CSV), help="myX data.csv")
    parser.add_argument("--spec", default=str(ROOT / "spec"), help="spec folder (for token-fixes.tsv)")
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="output test set")
    args = parser.parse_args(argv)
    try:
        fixes = load_token_fixes(args.spec)
        rows = read_rows(args.csv)
    except (OSError, UnicodeDecodeError, SpecError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    kept, flagged, stats, left = convert(rows, fixes)
    write_testset(args.out, kept, Path(args.csv).name, HEADER)
    splits = Counter(row[3] for row in kept)
    print(f"wrote {len(kept)} of {len(rows)} rows -> {args.out} (dev {splits['dev']}, holdout {splits['holdout']})")
    for name, count in list(left.items()) + list(stats.items()):
        if count:
            print(f"  {count:6}  {name}")
    if flagged:
        print(f"left out {len(flagged)} rows that need checking (CSV line and problem only):")
        for line, _, _, problem in flagged:
            print(f"  line {line}: {problem}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
