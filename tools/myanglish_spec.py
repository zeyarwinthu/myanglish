import unicodedata
from pathlib import Path

CANONICAL_KEYS_FILE = "canonical-keys.md"
KEY_OVERRIDES_FILE = "key-overrides.tsv"
ENGLISH_KEYS_FILE = "english-keys.tsv"
KEEP_LATIN_FILE = "keep-latin.txt"
TOKEN_FIXES_FILE = "token-fixes.tsv"
JUNK_TOKENS_FILE = "junk-tokens.txt"
PLACEHOLDER = "\u25cc"
ASAT = "\u103a"


class SpecError(Exception):
    pass


def read_tables(path):
    tables = {}
    section = None
    header_seen = False
    with open(path, encoding="utf-8") as f:
        for line_no, raw in enumerate(f, 1):
            line = raw.strip()
            if line.startswith("## "):
                section = line[3:].strip()
                header_seen = False
                continue
            if section is None or not line.startswith("|"):
                continue
            inner = line[1:]
            if inner.endswith("|"):
                inner = inner[:-1]
            cells = [c.strip() for c in inner.split("|")]
            if all(c and set(c) <= set("-:") for c in cells):
                continue
            if not header_seen:
                header_seen = True
                continue
            cells = [c.replace(PLACEHOLDER, "").replace("`", "") for c in cells]
            tables.setdefault(section, []).append((line_no, cells))
    return tables


def _pair(line_no, cells, allow_empty=False):
    if len(cells) < 2:
        raise SpecError(f"line {line_no}: expected at least two columns")
    myanmar, key = cells[0], cells[1]
    if allow_empty and key == "-":
        return myanmar, ""
    if not (key and key.isascii() and key.isalpha() and key.islower()):
        raise SpecError(f"line {line_no}: key {key!r} must be lowercase a-z")
    return myanmar, key


class Spec:
    def __init__(self, tables):
        for name in ("Consonants", "Medials", "Rimes"):
            if name not in tables:
                raise SpecError(f'missing table "## {name}"')
        self.onsets = {}
        self.rimes = {}
        self.finals = {}
        self.tall_aa = set()
        self.syllables = {}
        self.exceptions = {}
        for name in ("Consonants", "Medials"):
            for line_no, cells in tables[name]:
                myanmar, key = _pair(line_no, cells, allow_empty=True)
                self.onsets.setdefault(myanmar, key)
        for line_no, cells in tables["Rimes"]:
            myanmar, key = _pair(line_no, cells)
            self.rimes.setdefault(myanmar, key)
        for line_no, cells in tables.get("Final consonant classes", []):
            if len(cells) < 2:
                raise SpecError(f"line {line_no}: expected at least two columns")
            final, same_as = cells[0].replace(ASAT, ""), cells[1].replace(ASAT, "")
            if len(final) != 1 or len(same_as) != 1:
                raise SpecError(f"line {line_no}: expected one final consonant per cell")
            self.finals[final] = same_as
        self.loanword_finals = {}
        for line_no, cells in tables.get("Loanword finals", []):
            final, key = _pair(line_no, cells)
            if not final.endswith(ASAT):
                raise SpecError(f"line {line_no}: a loanword final ends with \u103a")
            self.loanword_finals.setdefault(final, key)
        for line_no, cells in tables.get("Tall AA consonants", []):
            if len(cells[0]) != 1:
                raise SpecError(f"line {line_no}: expected one consonant")
            self.tall_aa.add(cells[0])
        for line_no, cells in tables.get("Syllables", []):
            myanmar, key = _pair(line_no, cells)
            self.syllables.setdefault(myanmar, key)
        for line_no, cells in tables.get("Word exceptions", []):
            myanmar, key = _pair(line_no, cells)
            self.exceptions.setdefault(myanmar, key)


def load_spec(spec_dir):
    return Spec(read_tables(Path(spec_dir) / CANONICAL_KEYS_FILE))


def _is_key(key):
    return bool(key) and key.isascii() and key.isalpha() and key.islower()


def parse_overrides(lines):
    overrides = {}
    for line_no, raw in enumerate(lines, 1):
        line = raw.rstrip("\r\n")
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) != 2:
            raise SpecError(f"line {line_no}: expected word<TAB>keys")
        word = unicodedata.normalize("NFC", parts[0].strip())
        keys = parts[1].split()
        if not word or not keys:
            raise SpecError(f"line {line_no}: expected a word and at least one key")
        for key in keys:
            if not _is_key(key):
                raise SpecError(f"line {line_no}: key {key!r} must be lowercase a-z")
        if word in overrides:
            raise SpecError(f"line {line_no}: {word} is listed twice")
        overrides[word] = list(dict.fromkeys(keys))
    return overrides


def load_overrides(spec_dir):
    return _load(Path(spec_dir) / KEY_OVERRIDES_FILE, parse_overrides, {})


def load_english_keys(spec_dir):
    return _load(Path(spec_dir) / ENGLISH_KEYS_FILE, parse_overrides, {})


def parse_keep_latin(lines):
    keys = []
    for line_no, line in _data_lines(lines):
        key = line.strip()
        if not _is_key(key):
            raise SpecError(f"line {line_no}: key {key!r} must be lowercase a-z")
        keys.append((line_no, key))
    return keys


def load_keep_latin(spec_dir):
    return _load(Path(spec_dir) / KEEP_LATIN_FILE, parse_keep_latin, [])


def _data_lines(lines):
    for line_no, raw in enumerate(lines, 1):
        line = raw.rstrip("\r\n")
        if line.strip() and not line.startswith("#"):
            yield line_no, line


def parse_token_fixes(lines):
    fixes = {}
    for line_no, line in _data_lines(lines):
        parts = [unicodedata.normalize("NFC", p.strip()) for p in line.split("\t")]
        if len(parts) != 2 or not all(parts):
            raise SpecError(f"line {line_no}: expected wrong<TAB>right")
        if parts[0] in fixes:
            raise SpecError(f"line {line_no}: {parts[0]} is listed twice")
        fixes[parts[0]] = parts[1]
    return fixes


def parse_junk_tokens(lines):
    return {unicodedata.normalize("NFC", line.strip()) for _, line in _data_lines(lines)}


def load_token_fixes(spec_dir):
    return _load(Path(spec_dir) / TOKEN_FIXES_FILE, parse_token_fixes, {})


def load_junk_tokens(spec_dir):
    return _load(Path(spec_dir) / JUNK_TOKENS_FILE, parse_junk_tokens, set())


def _load(path, parse, empty):
    if not path.exists():
        return empty
    with open(path, encoding="utf-8-sig") as f:
        try:
            return parse(f)
        except SpecError as e:
            raise SpecError(f"{path}: {e}") from None
