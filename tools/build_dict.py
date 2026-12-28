import argparse
import ast
import hashlib
import re
import sys
import unicodedata
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from myanglish_spec import (  # noqa: E402
    ENGLISH_KEYS_FILE, JUNK_TOKENS_FILE, KEY_OVERRIDES_FILE, TOKEN_FIXES_FILE, load_english_keys, load_junk_tokens,
    load_overrides, load_spec, load_token_fixes,
)
from romanize import check_word, clean, romanize, split_syllables, strip_zero_width, syllable_keys  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_INPUT = ROOT / "data" / "raw" / "myword" / "unigram-word.txt"
DEFAULT_OUT = ROOT / "data" / "dict.tsv"
DEFAULT_REVIEW = ROOT / "data" / "dict-review.tsv"
DEFAULT_PAIRS_INPUT = ROOT / "data" / "raw" / "myword" / "bigram-word.txt"
DEFAULT_PAIRS_OUT = ROOT / "data" / "pairs.tsv"
DEFAULT_ENDS_OUT = ROOT / "data" / "ends.tsv"
DEFAULT_SYLLABLES_OUT = ROOT / "data" / "syllables.tsv"
PINNED_SHA256 = "924e7ce189c161d8ab67e25085e6c7c38b0cccff50eadbfb756f3bcf118a2e8b"
PINNED_PAIRS_SHA256 = "2d0a3f3500f1d7950522682e8b3d376ee91880328af3318b857f986ec4e225ca"
PAIR_LINE = re.compile(r"^\('(.*)', '(.*)'\)\t(\d+)$")
REPEATS = re.compile(r"([a-z])\1{2,}")
MIN_SYLLABLE_REPEATS = 3
END_MARKS = "\u104a\u104b?!"


def sha256_of(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


STAT_NAMES = (
    "bad lines",
    "zero-width characters removed",
    "normalized to NFC",
    "bracketed tokens skipped",
    "trailing punctuation removed",
    "'.' removed between Myanmar letters",
    "\u101d changed to \u1040 next to digits",
    f"fixed by {TOKEN_FIXES_FILE}",
    f"dropped by {JUNK_TOKENS_FILE}",
    "tokens with no Myanmar letters skipped",
)
INNER_DOT = re.compile("(?<=[\u1000-\u103f])\\.(?=[\u1000-\u103f])")
DIGIT_WA = re.compile(
    "(?<=[\u1040-\u1049])\u101d(?![\u102b-\u103e]|[\u1000-\u1021]\u1037?\u103a)|\u101d(?=[\u1040-\u1049])"
)


MYANMAR_SYMBOL_WORDS = "\u104c\u104d\u104e\u104f"


def is_punctuation(c):
    return unicodedata.category(c).startswith("P") and c not in MYANMAR_SYMBOL_WORDS


def has_myanmar_letter(word):
    return any("\u1000" <= c <= "\u103f" or "\u104c" <= c <= "\u109f" for c in word)


def fix_digit_wa(word):
    while True:
        fixed = DIGIT_WA.sub("\u1040", word)
        if fixed == word:
            return word
        word = fixed


def tidy_token(word, fixes, junk, stats):
    if word[0] in "([{" and word[-1] in ")]}":
        stats["bracketed tokens skipped"] += 1
        return None
    bare = word
    while bare and is_punctuation(bare[-1]):
        bare = bare[:-1]
    if bare and bare != word:
        stats["trailing punctuation removed"] += 1
    word = bare
    joined = INNER_DOT.sub("", word)
    if joined != word:
        stats["'.' removed between Myanmar letters"] += 1
    word = joined
    fixed = fix_digit_wa(word)
    if fixed != word:
        stats["\u101d changed to \u1040 next to digits"] += 1
    word = fixed
    if word in fixes:
        stats[f"fixed by {TOKEN_FIXES_FILE}"] += 1
        word = fixes[word]
    if word in junk:
        stats[f"dropped by {JUNK_TOKENS_FILE}"] += 1
        return None
    if not has_myanmar_letter(word):
        stats["tokens with no Myanmar letters skipped"] += 1
        return None
    return word


def parse_unigrams(lines, fixes=None, junk=None):
    fixes = fixes or {}
    junk = junk or set()
    counts = Counter()
    stats = Counter()
    nfc_examples = []
    for line in lines:
        line = line.rstrip("\r\n")
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != 2:
            stats["bad lines"] += 1
            continue
        raw = parts[0].strip()
        stripped = strip_zero_width(raw)
        word = clean(raw)
        try:
            count = int(parts[1].strip())
        except ValueError:
            stats["bad lines"] += 1
            continue
        if not word or count <= 0:
            stats["bad lines"] += 1
            continue
        if stripped != raw:
            stats["zero-width characters removed"] += 1
        if word != stripped:
            stats["normalized to NFC"] += 1
            if len(nfc_examples) < 5:
                nfc_examples.append((stripped, word))
        word = tidy_token(word, fixes, junk, stats)
        if word:
            counts[word] += count
    return counts, stats, nfc_examples


def read_unigrams(path, spec_dir=None):
    fixes = load_token_fixes(spec_dir) if spec_dir else {}
    junk = load_junk_tokens(spec_dir) if spec_dir else set()
    with open(path, encoding="utf-8-sig") as f:
        return parse_unigrams(f, fixes, junk)


def combine_parts(target):
    target = Path(target)
    if target.exists():
        return []
    parts = sorted(target.parent.glob(target.name + ".small.*"))
    if not parts:
        return []
    temp = target.with_name(target.name + ".tmp")
    with open(temp, "wb") as out:
        for part in parts:
            with open(part, "rb") as f:
                for chunk in iter(lambda: f.read(1 << 20), b""):
                    out.write(chunk)
    temp.replace(target)
    return parts


def split_pair(line):
    match = PAIR_LINE.match(line)
    if match:
        return match.group(1), match.group(2), int(match.group(3))
    head, sep, count = line.rpartition("\t")
    if not sep:
        return None
    try:
        pair = ast.literal_eval(head)
        count = int(count.strip())
    except (ValueError, TypeError, SyntaxError, RecursionError, MemoryError):
        return None
    if isinstance(pair, tuple) and len(pair) == 2 and all(isinstance(w, str) for w in pair):
        return pair[0], pair[1], count
    return None


def parse_pairs(lines, words, fixes=None, junk=None, ends=None):
    """Count the pairs of dictionary words. How often a word comes right before an end mark
    (END_MARKS) is added to `ends` if given."""
    fixes = fixes or {}
    junk = junk or set()
    ends = Counter() if ends is None else ends
    counts = Counter()
    stats = Counter()
    tidied = {}

    def tidy(raw):
        if raw not in tidied:
            word = clean(raw)
            tidied[raw] = tidy_token(word, fixes, junk, Counter()) if word else None
        return tidied[raw]

    for line in lines:
        line = line.rstrip("\r\n")
        if not line.strip():
            continue
        parsed = split_pair(line)
        if not parsed or parsed[2] <= 0:
            stats["bad lines"] += 1
            continue
        first, second = tidy(parsed[0]), tidy(parsed[1])
        if first in words and second in words:
            counts[(first, second)] += parsed[2]
        else:
            if first in words and parsed[1] and not parsed[1].strip(END_MARKS):
                ends[first] += parsed[2]
            stats["pairs with a word not in the dictionary"] += 1
    return counts, stats


def count_syllables(words, spec):
    initial, later = Counter(), Counter()
    for word in words:
        if word in spec.exceptions:
            continue
        keys, _ = syllable_keys(word, spec)
        for position, key in enumerate(keys or []):
            (later if position else initial)[key] += 1
    rows = [(key, initial[key], later[key]) for key in set(initial) | set(later)]
    return sorted(rows, key=lambda row: (-row[1] - row[2], row[0]))


def pair_rows(counts, min_count):
    return sorted((first, second, count) for (first, second), count in counts.items() if count >= min_count)


def codepoints(text):
    return " ".join(f"{ord(c):04X}" for c in text)


def top_words(counts, top):
    return sorted(counts.items(), key=lambda item: (-item[1], item[0]))[:top]


def collapse_repeats(key):
    return REPEATS.sub(r"\1\1", key)


def repeated_syllable(word):
    syllables = split_syllables(word)
    return len(syllables) >= MIN_SYLLABLE_REPEATS and len(set(syllables)) == 1


def with_english_keys(overrides, english, spec):
    """key-overrides.tsv plus english-keys.tsv: a word with English keys keeps its own keys (from
    key-overrides.tsv, or the generated key) and gets the English keys after them."""
    merged = dict(overrides)
    notes = []
    for word, keys in english.items():
        own = overrides.get(word)
        if own is None:
            key, problem = romanize(word, spec)
            if not key:
                notes.append(f"{word}: English keys not applied, {problem}")
                continue
            own = [key]
        merged[word] = list(dict.fromkeys(own + keys))
    return merged, notes


def add_english_words(counts, english):
    """Add the words of english-keys.tsv that are not in myWord to `counts`, with a count of 1."""
    notes = []
    for word in english:
        if word not in counts:
            counts[word] = 1
            notes.append(f"{word}: not in myWord, added with a count of 1")
    return notes


def build(counts, spec, top, overrides=None, dropped=None):
    """Romanize the top words. Words that are one syllable repeated 3 or more times are left
    out (added to `dropped` if given) unless key-overrides.tsv lists them."""
    overrides = overrides or {}
    dropped = [] if dropped is None else dropped
    ranked = top_words(counts, top)
    rows, failures, notes = [], [], []
    applied = set()
    for word, count in ranked:
        if word not in overrides and repeated_syllable(word):
            dropped.append((word, count))
            continue
        key, problem = romanize(word, spec)
        if word in overrides:
            text_problem = check_word(word)
            if text_problem:
                notes.append(f"{word}: override not applied, {text_problem}")
                failures.append((word, count, problem or text_problem))
                continue
            keys = overrides[word]
            if key and key not in keys:
                notes.append(f"{word}: override drops the generated key {key}")
            if not key:
                notes.append(f"{word}: override replaces a failed romanization ({problem})")
            rows.extend((k, word, count) for k in keys)
            applied.add(word)
        elif key:
            rows.append((key, word, count))
        else:
            failures.append((word, count, problem))
    for word, keys in overrides.items():
        if word in applied or any(word == w for w, _, _ in failures):
            continue
        if word not in counts:
            notes.append(f"{word}: not in myWord, override not applied")
            continue
        text_problem = check_word(word)
        if text_problem:
            notes.append(f"{word}: override not applied, {text_problem}")
            continue
        rows.extend((k, word, counts[word]) for k in keys)
        notes.append(f"{word}: added from outside the top {top}")
    rows = sorted({(collapse_repeats(k), w, c) for k, w, c in rows}, key=lambda row: (row[0], -row[2], row[1]))
    return rows, failures, notes


def write_tsv(path, header, rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(header)
        for row in rows:
            f.write("\t".join(str(value) for value in row) + "\n")


def main(argv=None):
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Build data/dict.tsv from myWord's unigram word list.")
    parser.add_argument("--input", default=str(DEFAULT_INPUT), help="myWord unigram-word.txt")
    parser.add_argument("--top", type=int, default=5000, help="number of most frequent words to romanize")
    parser.add_argument("--spec", default=str(ROOT / "spec"), help="spec folder")
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="output dictionary")
    parser.add_argument("--review-out", default=str(DEFAULT_REVIEW), help="words that could not be romanized")
    parser.add_argument("--pairs-input", default=str(DEFAULT_PAIRS_INPUT),
                        help="myWord bigram-word.txt (joined from its .small.* parts if missing)")
    parser.add_argument("--pairs-out", default=str(DEFAULT_PAIRS_OUT), help="output word pairs")
    parser.add_argument("--ends-out", default=str(DEFAULT_ENDS_OUT), help="output sentence-end counts")
    parser.add_argument("--pair-min-count", type=int, default=2, help="drop word pairs seen fewer times")
    parser.add_argument("--syllables-out", default=str(DEFAULT_SYLLABLES_OUT),
                        help="output syllable counts for the fallback")
    args = parser.parse_args(argv)

    input_path = Path(args.input)
    if not input_path.exists():
        print(f"error: {input_path} not found", file=sys.stderr)
        return 1
    digest = sha256_of(input_path)
    if digest == PINNED_SHA256:
        print("input matches the pinned myWord commit (see tools/README.md)")
    else:
        print(f"warning: {input_path} is not the pinned myWord file (SHA-256 {digest}); "
              "see tools/README.md", file=sys.stderr)
    spec = load_spec(args.spec)
    overrides = load_overrides(args.spec)
    english = load_english_keys(args.spec)
    merged, english_notes = with_english_keys(overrides, english, spec)
    counts, stats, nfc_examples = read_unigrams(input_path, args.spec)
    english_notes += add_english_words(counts, english)
    dropped = []
    rows, failures, notes = build(counts, spec, args.top, merged, dropped)

    write_tsv(
        Path(args.out),
        "# Built by tools/build_dict.py from myWord unigram-word.txt (MIT License).\n"
        "# key<TAB>word<TAB>frequency. A word with several keys has one line per key.\n",
        rows,
    )
    write_tsv(
        Path(args.review_out),
        "# Words from the top list that tools/build_dict.py could not romanize.\n"
        "# word<TAB>frequency<TAB>problem\n",
        failures,
    )

    print(f"read {len(counts)} words from {input_path}")
    for name in STAT_NAMES:
        print(f"  {stats[name]:6d}  {name}")
        if name == "normalized to NFC":
            for before, after in nfc_examples:
                print(f"          e.g. {after}: {codepoints(before)} -> {codepoints(after)}")
    text_problems = Counter()
    for word in counts:
        problem = check_word(word)
        if problem and problem not in ("non-Myanmar character", "digit or punctuation"):
            text_problems[problem.split(":")[0]] += 1
    print(f"order and Zawgyi problems in all {len(counts)} words (none are added to the dictionary):")
    for reason, count in text_problems.most_common():
        print(f"  {count:6d}  {reason}")
    if not text_problems:
        print("       0")
    words = len({word for _, word, _ in rows})
    print(f"wrote {words} words with {len(rows)} keys (top {min(args.top, len(counts))}) -> {args.out}")
    print(f"dropped {len(dropped)} words that are one syllable repeated {MIN_SYLLABLE_REPEATS} or more times")
    if dropped:
        print("  e.g. " + ", ".join(f"{word} ({count})" for word, count in dropped[:12]))
    print(f"could not romanize {len(failures)} -> {args.review_out}")
    reasons = Counter(problem.split(":")[0] for _, _, problem in failures)
    for reason, count in reasons.most_common():
        print(f"  {count:6d}  {reason}")
    print(f"key overrides: {len(overrides)} in {KEY_OVERRIDES_FILE}")
    print(f"English keys: {len(english)} words in {ENGLISH_KEYS_FILE}")
    for note in english_notes + notes:
        print(f"  {note}")
    words = {word for _, word, _ in rows}
    syllables = count_syllables(sorted(words), spec)
    write_tsv(
        Path(args.syllables_out),
        "# Built by tools/build_dict.py: how many dictionary words use each syllable key, as the\n"
        "# first syllable and later in the word. key<TAB>initial<TAB>later.\n"
        "# Words with a whole-word exception key are not counted.\n",
        syllables,
    )
    print(f"wrote {len(syllables)} syllable keys -> {args.syllables_out}")
    build_pairs(args, words)
    return 0


def build_pairs(args, words):
    pairs_path = Path(args.pairs_input)
    joined = combine_parts(pairs_path)
    if joined:
        print(f"joined {len(joined)} parts ({', '.join(p.name for p in joined)}) -> {pairs_path}")
    if not pairs_path.exists():
        print(f"warning: {pairs_path} not found, so {args.pairs_out} was not rebuilt; "
              "see tools/README.md", file=sys.stderr)
        return
    digest = sha256_of(pairs_path)
    if digest == PINNED_PAIRS_SHA256:
        print("word pairs match the pinned myWord commit (see tools/README.md)")
    else:
        print(f"warning: {pairs_path} is not the pinned myWord file (SHA-256 {digest}); "
              "see tools/README.md", file=sys.stderr)
    fixes = load_token_fixes(args.spec)
    junk = load_junk_tokens(args.spec)
    ends = Counter()
    with open(pairs_path, encoding="utf-8-sig", errors="replace") as f:
        counts, stats = parse_pairs(f, words, fixes, junk, ends)
    rows = pair_rows(counts, args.pair_min_count)
    write_tsv(
        Path(args.pairs_out),
        "# Built by tools/build_dict.py from myWord bigram-word.txt (MIT License).\n"
        "# word1<TAB>word2<TAB>count. Both words are in dict.tsv.\n",
        rows,
    )
    write_tsv(
        Path(args.ends_out),
        "# Built by tools/build_dict.py from myWord bigram-word.txt (MIT License).\n"
        "# word<TAB>how often it comes right before \u104b \u104a ? or !\n",
        sorted(ends.items(), key=lambda item: (-item[1], item[0])),
    )
    print(f"read {len(counts)} word pairs between dictionary words from {pairs_path}")
    for name in ("bad lines", "pairs with a word not in the dictionary"):
        print(f"  {stats[name]:8d}  {name}")
    print(f"wrote {len(rows)} word pairs seen at least {args.pair_min_count} times -> {args.pairs_out}")
    print(f"wrote {len(ends)} words that end a sentence or clause -> {args.ends_out}")


if __name__ == "__main__":
    sys.exit(main())
