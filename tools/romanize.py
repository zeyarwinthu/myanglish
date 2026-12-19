import argparse
import sys
import unicodedata
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from myanglish_spec import PLACEHOLDER, load_spec  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
ASAT = "\u103a"
DOT_BELOW = "\u1037"
VIRAMA = "\u1039"
WA = "\u103d"
KINZI = "\u1004\u103a\u1039"
GREAT_SA = "\u103f"
TONES = "\u1037\u1038"
ZERO_WIDTH = "\u200b\u200c\u200d\ufeff"

RANK = {
    "\u103b": 1, "\u103c": 2, "\u103d": 3, "\u103e": 4, "\u1031": 5,
    "\u102d": 6, "\u102e": 6, "\u1032": 6, "\u102f": 7, "\u1030": 7,
    "\u102b": 8, "\u102c": 8, "\u1036": 9, "\u1037": 10, "\u103a": 11,
    "\u1039": 11, "\u1038": 12,
}


def is_consonant(c):
    return "\u1000" <= c <= "\u1021"


def is_independent(c):
    return "\u1023" <= c <= "\u102a" or "\u104c" <= c <= "\u104f"


def is_medial(c):
    return "\u103b" <= c <= "\u103e"


def strip_zero_width(word):
    return "".join(c for c in word.strip() if c not in ZERO_WIDTH)


def clean(word):
    return unicodedata.normalize("NFC", strip_zero_width(word))


def is_base(c):
    return is_consonant(c) or "\u1022" <= c <= "\u102a" or c == "\u103f" or "\u1040" <= c <= "\u104f"


def order_problem(text):
    last = None
    prev = ""
    for i, c in enumerate(text):
        nxt = text[i + 1] if i + 1 < len(text) else ""
        if is_base(c) or (c == ASAT and is_consonant(prev)):
            last = 0
        elif c == VIRAMA and not is_consonant(nxt):
            return "\u1039 not followed by a consonant (Zawgyi?)"
        elif c == DOT_BELOW and prev == ASAT:
            return "asat before dot below"
        else:
            rank = RANK.get(c)
            if rank is None:
                return f"unexpected character: U+{ord(c):04X}"
            if last is None:
                if c == "\u1031":
                    return "\u1031 before its consonant (Zawgyi?)"
                if is_medial(c):
                    return "medial before its consonant (Zawgyi?)"
                return "mark with no base"
            if rank < last:
                if is_medial(c) and last <= RANK["\u103e"]:
                    return "medials out of order"
                return "marks out of order"
            last = rank
        prev = c
    return None


def storage_order_ok(text):
    return order_problem(text) is None


def check_word(word):
    if not word:
        return "empty"
    zawgyi = next((c for c in word if "\u1050" <= c <= "\u109f"), None)
    if zawgyi:
        return f"Zawgyi-style character: U+{ord(zawgyi):04X}"
    if any(not ("\u1000" <= c <= "\u104f") for c in word):
        return "non-Myanmar character"
    if any("\u1040" <= c <= "\u104b" for c in word):
        return "digit or punctuation"
    problem = order_problem(word)
    if problem:
        return problem
    if unicodedata.normalize("NFC", word) != word:
        return "not NFC"
    return None


def split_syllables(word):
    out = []
    for i, c in enumerate(word):
        j = i + 1
        while j < len(word) and (word[j] == DOT_BELOW or is_medial(word[j])):
            j += 1
        nxt = word[j] if j < len(word) else ""
        starts = (is_consonant(c) and nxt not in (ASAT, VIRAMA)) or is_independent(c)
        if starts or not out:
            out.append(c)
        else:
            out[-1] += c
    return out


def note(used, kind, item):
    if used is not None:
        used.append((kind, item))


def fold_final(rest, spec):
    if len(rest) >= 2 and rest[-1] == ASAT and rest[-2] in spec.finals:
        return rest[:-2] + spec.finals[rest[-2]] + ASAT
    return None


def match_rime(rest, has_wa, spec):
    forms = [(rest, None)]
    folded = fold_final(rest, spec)
    if folded:
        forms.append((folded, rest[-2]))
    for form, final in forms:
        notes = [("final", final)] if final else []
        if has_wa and WA + form in spec.rimes:
            return spec.rimes[WA + form], notes + [("rime", WA + form)]
        if form in spec.rimes:
            if has_wa:
                return "w" + spec.rimes[form], notes + [("wa", WA), ("rime", form)]
            return spec.rimes[form], notes + [("rime", form)]
    return None, []


def find_rime(rest, has_wa, spec):
    key, notes = match_rime(rest, has_wa, spec)
    if key is not None:
        return key, notes
    for final in sorted(spec.loanword_finals, key=len, reverse=True):
        if rest.endswith(final):
            key, notes = match_rime(rest[:-len(final)], has_wa, spec)
            if key is not None:
                return key + spec.loanword_finals[final], notes + [("loanword", final)]
    return None, []


def romanize_syllable(syllable, spec, use_table=True, used=None):
    if use_table and syllable in spec.syllables:
        note(used, "syllable", syllable)
        return spec.syllables[syllable], None
    s = syllable
    if s.endswith(KINZI):
        s = s[:-1]
    elif s.endswith(VIRAMA):
        s = s[:-1] + ASAT
    s = "".join(c for c in s if c not in TONES)
    if use_table and s in spec.syllables:
        note(used, "syllable", s)
        return spec.syllables[s], None
    base = s[0]
    if not is_consonant(base):
        return None, f"no rule: {syllable}"
    i = 1
    while i < len(s) and is_medial(s[i]):
        i += 1
    medials, rest = s[1:i], s[i:]
    tall_aa = base in spec.tall_aa and not medials and rest.startswith("\u102b")
    has_wa = WA in medials
    medials = medials.replace(WA, "")
    onset = spec.onsets.get(base + medials)
    if onset is None:
        return None, f"no onset: {base + medials} in {syllable}"
    rime, notes = find_rime(rest, has_wa, spec)
    if rime is None:
        return None, f"no rime: {PLACEHOLDER + rest if rest else '(none)'} in {syllable}"
    note(used, "onset", base + medials)
    for kind, item in notes:
        note(used, kind, item)
    if tall_aa:
        note(used, "tall_aa", base)
    return onset + rime, None


def romanize(word, spec, used=None):
    word = clean(word)
    if word in spec.exceptions:
        note(used, "exception", word)
        return spec.exceptions[word], None
    keys, problem = syllable_keys(word, spec, used)
    if keys is None:
        return None, problem
    return "".join(keys), None


def syllable_keys(word, spec, used=None):
    word = clean(word)
    problem = check_word(word)
    if problem:
        return None, problem
    keys = []
    for syllable in split_syllables(word.replace(GREAT_SA, "\u101e" + VIRAMA + "\u101e")):
        key, problem = romanize_syllable(syllable, spec, used=used)
        if key is None:
            return None, problem
        keys.append(key)
    return keys, None


def syllable_table_overrides(spec):
    out = []
    for syllable, key in spec.syllables.items():
        if not is_consonant(syllable[0]):
            continue
        composed, _ = romanize_syllable(syllable, spec, use_table=False)
        if composed != key:
            out.append((syllable, key, composed))
    return out


def main(argv=None):
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Romanize Myanmar words into canonical Myanglish keys.")
    parser.add_argument("words", nargs="*", help="Myanmar words")
    parser.add_argument("--spec", default=str(ROOT / "spec"), help="spec folder")
    parser.add_argument("--check-spec", action="store_true",
                        help="list Syllables rows whose key differs from the onset and rime tables")
    args = parser.parse_args(argv)
    spec = load_spec(args.spec)
    if args.check_spec:
        for syllable, key, composed in syllable_table_overrides(spec):
            print(f"{syllable}\ttable {key}\tparts {composed or '(none)'}")
    for word in args.words:
        key, problem = romanize(word, spec)
        print(f"{word}\t{key}" if key else f"{word}\t? {problem}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
