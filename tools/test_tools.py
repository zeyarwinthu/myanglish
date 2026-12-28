import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import tomllib  # noqa: E402

from build_dict import (  # noqa: E402
    add_english_words, build, codepoints, collapse_repeats, combine_parts, count_syllables, pair_rows, parse_pairs,
    parse_unigrams, split_pair, with_english_keys,
)
from myanglish_spec import (  # noqa: E402
    CANONICAL_KEYS_FILE, SpecError, load_english_keys, load_junk_tokens, load_keep_latin, load_overrides, load_spec,
    load_token_fixes, parse_keep_latin, parse_overrides, parse_token_fixes, read_tables,
)
from import_myx import convert as convert_myx  # noqa: E402
from import_testset import import_rows, latin_problem, myanmar_problem, read_csv, split_for  # noqa: E402
from review_report import (  # noqa: E402
    BEGIN, END, TODO, alias_rows, render, replace_generated, spec_rows, usage_by_row,
)
from romanize import (  # noqa: E402
    check_word, romanize, romanize_syllable, split_syllables, syllable_table_overrides,
)
from tune import choices, coordinate_search, describe, find_slots, parse_eval, with_values  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent


class RomanizeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.spec = load_spec(ROOT / "spec")

    def test_splits_kinzi_and_stacked_consonants(self):
        self.assertEqual(split_syllables("မင်္ဂလာပါ"), ["မင်္", "ဂ", "လာ", "ပါ"])
        self.assertEqual(split_syllables("ဗုဒ္ဓ"), ["ဗုဒ္", "ဓ"])
        self.assertEqual(split_syllables("ကျွန်တော်"), ["ကျွန်", "တော်"])
        self.assertEqual(split_syllables("ကြည့်ပါ"), ["ကြည့်", "ပါ"])

    def test_normalizes_asat_before_dot_below(self):
        self.assertEqual(romanize("\u1014\u103e\u1004\u103a\u1037", self.spec)[0], "hnin")
        self.assertEqual(romanize("\u1025\u102e\u1038", self.spec)[0], "u")

    def test_contractions_are_word_exceptions(self):
        self.assertEqual(romanize("ကျွန်ုပ်", self.spec)[0], "kyunote")
        self.assertEqual(romanize("ယောက်ျား", self.spec)[0], "yaukkyar")

    def test_sample_dictionary_keys_match_the_spec(self):
        path = ROOT / "engine" / "tests" / "data" / "sample_dict.tsv"
        overrides = load_overrides(ROOT / "spec")
        with open(path, encoding="utf-8") as f:
            for line in f:
                if line.startswith("#") or not line.strip():
                    continue
                key, word, _ = line.rstrip("\r\n").split("\t")
                if word in overrides:
                    self.assertIn(key, overrides[word], word)
                    continue
                got, problem = romanize(word, self.spec)
                self.assertEqual(got, key, f"{word}: {problem}")

    def test_records_the_spec_rows_used(self):
        used = []
        self.assertEqual(romanize_syllable("သွား", self.spec, use_table=False, used=used)[0], "thwar")
        self.assertEqual(used, [("onset", "သ"), ("wa", "\u103d"), ("rime", "\u102c")])
        used = []
        self.assertEqual(romanize_syllable("ပါ", self.spec, use_table=False, used=used)[0], "par")
        self.assertEqual(used, [("onset", "ပ"), ("rime", "\u102b"), ("tall_aa", "ပ")])
        used = []
        romanize_syllable("ကဏ်", self.spec, use_table=False, used=used)
        self.assertIn(("final", "ဏ"), used)
        used = []
        self.assertEqual(romanize("ဘတ်စ်", self.spec, used)[0], "bats")
        self.assertIn(("loanword", "စ\u103a"), used)
        used = []
        self.assertEqual(romanize("ပါ", self.spec, used)[0], "par")
        self.assertEqual(used, [("syllable", "ပါ")])
        used = []
        romanize("ဘုရား", self.spec, used)
        self.assertEqual(used, [("exception", "ဘုရား")])

    def test_stacks_great_sa_and_independent_vowels(self):
        cases = {
            "ပြဿနာ": "pyatthanar",
            "ပိဿာ": "peikthar",
            "ဥစ္စာ": "oatsar",
            "ပလ္လင်": "pallin",
            "ဥက္ကဋ္ဌ": "oakkathta",
            "အဆောက်အဦ": "asaukau",
            "ဧည့်သည်": "althi",
        }
        for word, key in cases.items():
            self.assertEqual(romanize(word, self.spec), (key, None), word)

    def test_loanword_finals(self):
        cases = {
            "ဗိုင်းရပ်စ်": "baingyats",
            "ချယ်လ်ဆီး": "challsi",
            "ဘင်္ဂလားဒေ့ရှ်": "bingalardaysh",
            "မိန့်ဇ်": "meinz",
            "အစ္စလာမ်": "itsalarm",
            "လာဘ်": "lart",
            "သက္ကရာဇ်": "thetkayit",
        }
        for word, key in cases.items():
            self.assertEqual(romanize(word, self.spec), (key, None), word)
        self.assertEqual(split_syllables("ဒေ့ရှ်"), ["ဒေ့ရှ်"])

    def test_new_rimes_and_onsets(self):
        cases = {
            "ဂိုဏ်း": "gaing",
            "လိင်": "lein",
            "ပအိုဝ်း": "pao",
            "စဝ်": "saw",
            "အဓိပ္ပါယ်": "adeikpal",
            "ယောက်ျားလေး": "yaukkyarlay",
            "အကျွန်ုပ်": "akyunote",
            "ဒြပ်ထု": "dyathtu",
            "ဩစတြေးလျ": "awsatraylya",
        }
        for word, key in cases.items():
            self.assertEqual(romanize(word, self.spec), (key, None), word)

    def test_composed_syllables(self):
        cases = {
            "ကျေ": "kyay",
            "ရွှေ": "shway",
            "ဗုဒ္ဓ": "boteda",
            "ခေါ်": "khaw",
            "သွင်း": "thwin",
            "မြှ": "hmya",
        }
        for word, key in cases.items():
            self.assertEqual(romanize(word, self.spec)[0], key, word)

    def test_word_exceptions_win(self):
        self.assertEqual(romanize("ဘုရား", self.spec)[0], "phayar")

    def test_zero_width_characters_are_removed(self):
        self.assertEqual(romanize("\u200bလာ\u200c", self.spec)[0], "lar")

    def test_bad_text_is_reported(self):
        for word in ["\u1031\u1000", "abc", "၁၂", "\u1000\u102c\u1031", ""]:
            key, problem = romanize(word, self.spec)
            self.assertIsNone(key, word)
            self.assertTrue(problem)

    def test_order_problems_have_specific_reasons(self):
        cases = {
            "\u1031\u1000\u102c": "\u1031 before its consonant (Zawgyi?)",
            "\u103b\u1019\u1014\u1039": "medial before its consonant (Zawgyi?)",
            "\u1019\u103e\u103b": "medials out of order",
            "\u1000\u102c\u1031": "marks out of order",
            "\u102c": "mark with no base",
            "\u1004\u1039\u1038": "\u1039 not followed by a consonant (Zawgyi?)",
            "\u1000\u103a\u1037": "asat before dot below",
            "\u1000\u106a": "Zawgyi-style character: U+106A",
        }
        for text, reason in cases.items():
            self.assertEqual(check_word(text), reason, codepoints(text))
        for text in ["မင်္ဂလာပါ", "ကျွန်ုပ်", "ယောက်ျား", "ကြည့်"]:
            self.assertIsNone(check_word(text), text)

    def test_syllable_table_overrides_are_known(self):
        overrides = {s for s, _, _ in syllable_table_overrides(self.spec)}
        self.assertEqual(overrides, {"ရှည်", "လည်", "ရာဇ်"})


class BuildTests(unittest.TestCase):
    def test_tidies_tokens(self):
        lines = [
            "များ၊\t10\n", "များ\t5\n", "ပါ။\t4\n", "(၁)\t7\n", "(က)\t3\n", "😍\t9\n", "COVID\t4\n",
            "...\t2\n", "၁ဝ\t6\n", "၁ဝရက်\t2\n", "၂ဝဝ၁ခု\t1\n", "ဝင်\t8\n", "၅ဝင်\t1\n",
            "၄င်း၊\t3\n", "၎င်း\t5\n", "ကကျွန်ုပ်\t9\n", "ဒုန်း.ဒုန်း\t4\n", "ဒုန်းဒုန်း\t1\n",
            "ok.ok\t2\n", "၏\t6\n", "၍\t3\n", "၌။\t2\n",
        ]
        fixes = {"၄င်း": "၎င်း"}
        junk = {"ကကျွန်ုပ်"}
        counts, stats, _ = parse_unigrams(lines, fixes, junk)
        self.assertEqual(counts, Counter({
            "များ": 15, "ဝင်": 8, "၎င်း": 8, "ပါ": 4, "၁၀ရက်": 2, "၂၀၀၁ခု": 1, "၅ဝင်": 1,
            "ဒုန်းဒုန်း": 5, "၏": 6, "၍": 3, "၌": 2,
        }))
        self.assertEqual(stats["'.' removed between Myanmar letters"], 1)
        self.assertEqual(stats["trailing punctuation removed"], 4)
        self.assertEqual(stats["bracketed tokens skipped"], 2)
        self.assertEqual(stats["tokens with no Myanmar letters skipped"], 5)
        self.assertEqual(stats["\u101d changed to \u1040 next to digits"], 3)
        self.assertEqual(stats["fixed by token-fixes.tsv"], 1)
        self.assertEqual(stats["dropped by junk-tokens.txt"], 1)

    def test_cleanup_files_load(self):
        self.assertEqual(load_token_fixes(ROOT / "spec")["\u1044\u1004\u103a\u1038"], "\u104e\u1004\u103a\u1038")
        self.assertIn("ခ်ခ်", load_junk_tokens(ROOT / "spec"))
        with self.assertRaises(SpecError):
            parse_token_fixes(["ပါ\n"])

    def test_parse_reports_normalization(self):
        lines = [
            "\u1014\u103e\u1004\u103a\u1037\t10\n",
            "\u1014\u103e\u1004\u1037\u103a\t5\n",
            "\u200bလာ\t3\n",
            "bad line\n",
        ]
        counts, stats, examples = parse_unigrams(lines)
        self.assertEqual(counts["\u1014\u103e\u1004\u1037\u103a"], 15)
        self.assertEqual(counts["လာ"], 3)
        self.assertEqual(stats["normalized to NFC"], 1)
        self.assertEqual(stats["zero-width characters removed"], 1)
        self.assertEqual(stats["bad lines"], 1)
        self.assertEqual(len(examples), 1)

    def test_parses_word_pairs(self):
        lines = [
            "('ဘယ်', 'မှာ')\t7\n",
            "('ဘယ်', 'မှာ။')\t2\n",
            "('\u200bဘယ်', 'လို')\t3\n",
            "(\"ဘယ်\", 'မှာ')\t1\n",
            "('ဘယ်', 'xyz')\t4\n",
            "('၄င်း', 'မှာ')\t5\n",
            "not a pair\t3\n",
            "('ဘယ်', 'မှာ')\tmany\n",
            "('ဘယ်', 'မှာ')\t0\n",
        ]
        words = {"ဘယ်", "မှာ", "လို", "၎င်း"}
        counts, stats = parse_pairs(lines, words, {"၄င်း": "၎င်း"})
        self.assertEqual(counts, Counter({("ဘယ်", "မှာ"): 10, ("ဘယ်", "လို"): 3, ("၎င်း", "မှာ"): 5}))
        self.assertEqual(stats["bad lines"], 3)
        self.assertEqual(stats["pairs with a word not in the dictionary"], 1)
        self.assertEqual(split_pair("('a', 'b')\t12"), ("a", "b", 12))
        self.assertIsNone(split_pair("('a',)\t1"))
        self.assertIsNone(split_pair("__import__('os')\t1"))

    def test_counts_how_often_a_word_ends_a_sentence(self):
        lines = [
            "('လား', '။')\t7\n",
            "('လား', '?')\t2\n",
            "('လား', '။။')\t1\n",
            "('လား', 'xyz')\t5\n",
            "('xyz', '။')\t4\n",
            "('လာ', '၊')\t3\n",
            "('လာ', 'လား')\t6\n",
        ]
        ends = Counter()
        counts, stats = parse_pairs(lines, {"လား", "လာ"}, ends=ends)
        self.assertEqual(ends, Counter({"လား": 10, "လာ": 3}))
        self.assertEqual(counts, Counter({("လာ", "လား"): 6}))
        self.assertEqual(stats["pairs with a word not in the dictionary"], 6)

    def test_counts_syllable_keys_per_word(self):
        spec = load_spec(ROOT / "spec")
        words = ["မင်္ဂလာပါ", "မင်း", "ပါ", "abc"]
        self.assertEqual(count_syllables(words, spec), [("min", 2, 0), ("par", 1, 1), ("ga", 0, 1), ("lar", 0, 1)])

    def test_keeps_pairs_above_the_minimum_count(self):
        counts = Counter({("ဘယ်", "မှာ"): 10, ("ဒီ", "နေ့"): 2, ("ဘယ်", "လို"): 1})
        self.assertEqual(pair_rows(counts, 2), [("ဒီ", "နေ့", 2), ("ဘယ်", "မှာ", 10)])

    def test_joins_split_parts_in_name_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "bigram-word.txt"
            (Path(tmp) / "bigram-word.txt.small.ab").write_bytes(b"second\n")
            (Path(tmp) / "bigram-word.txt.small.aa").write_bytes(b"first\n")
            joined = combine_parts(target)
            self.assertEqual([p.name for p in joined], ["bigram-word.txt.small.aa", "bigram-word.txt.small.ab"])
            self.assertEqual(target.read_bytes(), b"first\nsecond\n")
            self.assertEqual(combine_parts(target), [])
            self.assertEqual(combine_parts(Path(tmp) / "missing.txt"), [])

    def test_keeps_top_words_and_reports_failures(self):
        spec = load_spec(ROOT / "spec")
        counts = Counter({"ပါ": 90, "တယ်": 80, "abc": 70, "လာ": 10})
        rows, failures, notes = build(counts, spec, top=3)
        self.assertEqual(rows, [("par", "ပါ", 90), ("tal", "တယ်", 80)])
        self.assertEqual([word for word, _, _ in failures], ["abc"])
        self.assertEqual(notes, [])

    def test_applies_key_overrides(self):
        spec = load_spec(ROOT / "spec")
        counts = Counter({"ကျွန်တော်": 90, "ရီးယဲယ်": 80, "ပါ": 70, "လာ": 10, "abc": 60})
        overrides = {
            "ကျွန်တော်": ["kyuntaw", "kyanaw"],
            "ရီးယဲယ်": ["riyal"],
            "ပါ": ["pa"],
            "လာ": ["lar", "la"],
            "abc": ["abc"],
            "မရှိ": ["mashi"],
        }
        rows, failures, notes = build(counts, spec, top=4, overrides=overrides)
        self.assertEqual(
            rows,
            [
                ("kyanaw", "ကျွန်တော်", 90),
                ("kyuntaw", "ကျွန်တော်", 90),
                ("la", "လာ", 10),
                ("lar", "လာ", 10),
                ("pa", "ပါ", 70),
                ("riyal", "ရီးယဲယ်", 80),
            ],
        )
        self.assertEqual([word for word, _, _ in failures], ["abc"])
        joined = "\n".join(notes)
        self.assertIn("ပါ: override drops the generated key par", joined)
        self.assertIn("ရီးယဲယ်: override replaces a failed romanization", joined)
        self.assertIn("abc: override not applied, non-Myanmar character", joined)
        self.assertIn("လာ: added from outside the top 4", joined)
        self.assertIn("မရှိ: not in myWord", joined)

    def test_parses_override_file(self):
        good = ["# comment\n", "\u1025\u102e\u1038\tu oo\n", "ပါ\tpar par\n"]
        self.assertEqual(parse_overrides(good), {"\u1026\u1038": ["u", "oo"], "ပါ": ["par"]})
        for bad in (["ပါ par\n"], ["ပါ\tPar\n"], ["ပါ\t\n"], ["ပါ\tpar\n", "ပါ\tpa\n"]):
            with self.assertRaises(SpecError):
                parse_overrides(bad)

    def test_override_file_loads(self):
        overrides = load_overrides(ROOT / "spec")
        self.assertEqual(overrides["ကျွန်တော်"], ["kyuntaw", "kyanaw"])

    def test_chat_aliases_load(self):
        overrides = load_overrides(ROOT / "spec")
        self.assertEqual(overrides["လား"], ["lar", "lr", "lrr"])
        self.assertEqual(overrides["တယ်"], ["tal", "tl", "dl"])

    def test_adds_english_keys_after_the_own_keys(self):
        spec = load_spec(ROOT / "spec")
        overrides = {"ဆဲလ်": ["sall"], "ပါ": ["par", "pr"]}
        english = {"ကုမ္ပဏီ": ["company"], "ဆဲလ်": ["cell", "sall"], "abc": ["abc"]}
        merged, notes = with_english_keys(overrides, english, spec)
        self.assertEqual(merged["ကုမ္ပဏီ"], ["konepani", "company"])
        self.assertEqual(merged["ဆဲလ်"], ["sall", "cell"])
        self.assertEqual(merged["ပါ"], ["par", "pr"])
        self.assertNotIn("abc", merged)
        self.assertIn("abc: English keys not applied", "\n".join(notes))
        self.assertEqual(overrides, {"ဆဲလ်": ["sall"], "ပါ": ["par", "pr"]})
        rows, _, _ = build(Counter({"ကုမ္ပဏီ": 90}), spec, top=1, overrides=merged)
        self.assertEqual(rows, [("company", "ကုမ္ပဏီ", 90), ("konepani", "ကုမ္ပဏီ", 90)])

    def test_adds_english_words_that_are_not_in_myword(self):
        spec = load_spec(ROOT / "spec")
        counts = Counter({"ကုမ္ပဏီ": 90})
        english = {"ကုမ္ပဏီ": ["company"], "မြန်းဂလိဂ်": ["myanglish"]}
        notes = add_english_words(counts, english)
        self.assertEqual(notes, ["မြန်းဂလိဂ်: not in myWord, added with a count of 1"])
        self.assertEqual(counts, Counter({"ကုမ္ပဏီ": 90, "မြန်းဂလိဂ်": 1}))
        merged, _ = with_english_keys({}, english, spec)
        rows, failures, _ = build(counts, spec, top=1, overrides=merged)
        self.assertIn(("myanglish", "မြန်းဂလိဂ်", 1), rows)
        self.assertIn(("myangaleik", "မြန်းဂလိဂ်", 1), rows)
        self.assertEqual(failures, [])

    def test_english_key_files_load(self):
        english = load_english_keys(ROOT / "spec")
        self.assertEqual(english["ကုမ္ပဏီ"], ["company"])
        self.assertEqual(english["ကီလိုမီတာ"], ["kilometer", "kilometre", "km"])
        overrides = load_overrides(ROOT / "spec")
        self.assertEqual(overrides["နယူးယောက်"], ["nayuyauk", "newyork"])
        self.assertNotIn("ကုမ္ပဏီ", overrides)

    def test_keep_latin_keys_are_english_keys(self):
        known = {key for keys in load_english_keys(ROOT / "spec").values() for key in keys}
        keep = load_keep_latin(ROOT / "spec")
        self.assertIn((4, "tv"), keep)
        for line_no, key in keep:
            self.assertIn(key, known, f"keep-latin.txt line {line_no}: {key} is not in english-keys.tsv")

    def test_parses_keep_latin_file(self):
        self.assertEqual(parse_keep_latin(["# comment\n", "tv\n", "\n", " km \n"]), [(2, "tv"), (4, "km")])
        for bad in (["TV\n"], ["tv km\n"], ["e-mail\n"]):
            with self.assertRaises(SpecError):
                parse_keep_latin(bad)

    def test_drops_one_syllable_repeated_three_or_more_times(self):
        spec = load_spec(ROOT / "spec")
        counts = Counter({"အအအအအ": 90, "အိုအိုအို": 80, "အိုအို": 70, "ဟဟဟ": 60, "ပါပါပါ": 50, "ကလေးလေး": 40})
        dropped = []
        rows, _, _ = build(counts, spec, top=6, overrides={"ပါပါပါ": ["parparpar"]}, dropped=dropped)
        self.assertEqual(dropped, [("အအအအအ", 90), ("အိုအိုအို", 80), ("ဟဟဟ", 60)])
        self.assertEqual({word for _, word, _ in rows}, {"အိုအို", "ပါပါပါ", "ကလေးလေး"})
        rows, _, _ = build(Counter({"အအအ": 5}), spec, top=1)
        self.assertEqual(rows, [])

    def test_collapses_three_or_more_repeated_letters_in_keys(self):
        spec = load_spec(ROOT / "spec")
        word = "ကယ်လ်လိုရီ"
        rows, _, _ = build(Counter({word: 50}), spec, top=1)
        self.assertEqual(rows, [("kalloyi", word, 50)])
        rows, _, _ = build(Counter({word: 50}), spec, top=1, overrides={word: ["kallloyi", "kalloyi"]})
        self.assertEqual(rows, [("kalloyi", word, 50)])
        self.assertEqual(collapse_repeats("aaaaa"), "aa")
        self.assertEqual(collapse_repeats("kalloyi"), "kalloyi")


class ReviewReportTests(unittest.TestCase):
    def test_rows_are_sorted_by_impact(self):
        spec = load_spec(ROOT / "spec")
        rows = spec_rows(read_tables(ROOT / "spec" / CANONICAL_KEYS_FILE))
        for row in rows.values():
            row["status"] = TODO
        counts = Counter({"မာ": 50, "သွား": 40, "ရီးယဲယ်": 30, "abc": 20, "လာ": 10, "လည်": 5})
        usage = usage_by_row(counts, spec, top=6)
        self.assertEqual([word for word, _, _ in usage[("rime", "\u102c")]], ["မာ", "သွား", "လာ"])
        self.assertEqual([word for word, _, _ in usage[("syllable", "လည်")]], ["လည်"])
        self.assertNotIn(("rime", "ည်"), usage)
        _, failures, _ = build(counts, spec, 6)
        ranks = {"ရီးယဲယ်": 3, "abc": 4}
        text = render(rows, usage, failures, ranks, 6)
        lines = text.splitlines()
        self.assertEqual(lines[0], BEGIN)
        self.assertEqual(lines[-1], END)
        table = [line for line in lines if line.startswith("| ") and line[2].isdigit()]
        self.assertTrue(table[0].startswith("| 3 | Rimes | \u25cc\u102c | `ar` |"), table[0])
        self.assertIn("| 3 | ရီးယဲယ် | 30 | no rime: \u25cc\u1032\u101a\u103a in ယဲယ် |", lines)
        self.assertIn("Not listed: 1 with non-Myanmar character (see `data/dict-review.tsv`).", lines)
        self.assertIn("## Words that could not be romanized (1)", lines)
        for row in rows.values():
            row["status"] = "OK"
        lines = render(rows, usage, failures, ranks, 6).splitlines()
        self.assertIn("All spec rows have been reviewed: no row in `canonical-keys.md` is NEEDS REVIEW.", lines)
        self.assertFalse([line for line in lines if line.startswith("| ") and line[2].isdigit()
                          and "Rimes" in line])

    def test_lists_loanwords_and_aliases(self):
        spec = load_spec(ROOT / "spec")
        counts = Counter({"ချယ်လ်ဆီး": 50, "ဘေလ်": 40, "မာ": 30})
        usage = usage_by_row(counts, spec, top=3)
        keys, _ = with_english_keys({}, {"ချယ်လ်ဆီး": ["chelsea"]}, spec)
        aliases = alias_rows(counts, spec, usage, keys)
        self.assertEqual(aliases, [
            (50, "ချယ်လ်ဆီး", "challsi", ["challsi", "chelsea"]),
            (40, "ဘေလ်", "bayl", None),
        ])
        rows = spec_rows(read_tables(ROOT / "spec" / CANONICAL_KEYS_FILE))
        lines = render(rows, usage, [], {}, 3, aliases).splitlines()
        self.assertIn("| 50 | ချယ်လ်ဆီး | `challsi` | `challsi` `chelsea` |", lines)
        self.assertIn("| 40 | ဘေလ် | `bayl` | no alias yet |", lines)
        self.assertIn("| Count | Word | Spelling key | Keys in `key-overrides.tsv` and `english-keys.tsv` |", lines)

    def test_replaces_only_the_generated_part(self):
        body = f"{BEGIN}\nnew\n{END}"
        self.assertEqual(replace_generated("# Notes\n", body), f"# Notes\n\n{body}\n")
        text = f"# Notes\n\n{BEGIN}\nold\n{END}\n"
        self.assertEqual(replace_generated(text, body), f"# Notes\n\n{body}\n")
        for broken in (f"{BEGIN}\n", f"{END}\n{BEGIN}\n", f"{BEGIN}\n{END}\n{END}\n"):
            with self.assertRaises(ValueError):
                replace_generated(broken, body)


class ImportTestsetTests(unittest.TestCase):
    def rows(self, *rows):
        return [(n + 2, dict(zip(("myanglish", "myanmar", "topic"), row))) for n, row in enumerate(rows)]

    def test_split_is_fixed_and_about_eighty_percent_tune(self):
        self.assertEqual(split_for("မင်္ဂလာပါ"), split_for("မင်္ဂလာ ပါ"))
        splits = [split_for(f"စာ{i}") for i in range(2000)]
        self.assertEqual(splits, [split_for(f"စာ{i}") for i in range(2000)])
        self.assertTrue(0.75 < splits.count("tune") / len(splits) < 0.85, splits.count("tune"))

    def test_cleans_dedups_and_flags_rows(self):
        rows = self.rows(
            ("mingalarpar", "မင်္ဂလာပါ", "greeting"),
            ("Mingalar par", "မင်္ဂလာ\u200bပါ", "greeting"),
            ("hnin", "\u1014\u103e\u1004\u103a\u1037", ""),
            ("kyaung", "\u1031\u1000\u102c\u1004\u1039\u1038", "daily"),
            ("chelsea", "ချဲလ်ဆီး FC", "sport"),
            ("sar", "စား", "food"),
            ("sar", "စာ", "school"),
            ("", "", ""),
        )
        kept, flagged, stats = import_rows(rows, {"ချဲလ်ဆီး": "ချယ်လ်ဆီး"})
        self.assertEqual([row[:3] for row in kept], [
            ("mingalarpar", "မင်္ဂလာပါ", "greeting"),
            ("hnin", "\u1014\u103e\u1004\u1037\u103a", "other"),
            ("sar", "စား", "food"),
            ("sar", "စာ", "school"),
        ])
        self.assertEqual([(line, problem.split(" in ")[0]) for line, _, _, problem in flagged], [
            (5, "\u1031 before its consonant (Zawgyi?)"),
            (6, "non-Myanmar character U+0046"),
        ])
        self.assertEqual(stats["duplicates dropped"], 1)
        self.assertEqual(stats["empty rows skipped"], 1)
        self.assertEqual(stats["inputs with more than one expected phrase"], 1)

    def test_checks_each_column(self):
        self.assertIsNone(myanmar_problem("ကျေးဇူး တင်ပါတယ်။"))
        self.assertTrue(myanmar_problem("\u1000\u1060\u1000").startswith("Zawgyi-style"))
        self.assertTrue(myanmar_problem("\u1000\u1039\u1038").startswith("\u1039 not followed"))
        self.assertIsNone(latin_problem("jay zu tin ba de."))
        self.assertIsNotNone(latin_problem("it\u2019s"))
        self.assertIsNotNone(latin_problem("123"))

    def test_reads_csv_with_a_bom_and_any_header_case(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "set.csv"
            path.write_text("\ufeffMyanglish,Myanmar,Topic\nsar,စား,food\n", encoding="utf-8")
            self.assertEqual(read_csv(path), [(2, {"myanglish": "sar", "myanmar": "စား", "topic": "food"})])
            path.write_text("myanglish,myanmar\nsar,စား\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                read_csv(path)


class ImportMyxTests(unittest.TestCase):
    def test_removes_punctuation_and_leaves_out_english_and_digits(self):
        rows = [(n + 2, {"myanmar": myanmar, "myanglish": latin}) for n, (myanmar, latin) in enumerate([
            ("ထမင်းစားပြီးပြီလား?", "Htamin sar pyi p lar?"),
            ("ဟုတ်ကဲ့၊ သွားမယ်။", "Hote kae, thwar mal."),
            ("Facebook သုံးလား", "Facebook thone lar"),
            ("၅ နာရီ", "5 nar yi"),
            ("ငါး နာရီ", "5 nar yi"),
        ])]
        kept, flagged, stats, left = convert_myx(rows, {})
        self.assertEqual([row[:3] for row in kept], [
            ("Htamin sar pyi p lar", "ထမင်းစားပြီးပြီလား", "myx"),
            ("Hote kae thwar mal", "ဟုတ်ကဲ့ သွားမယ်", "myx"),
        ])
        self.assertEqual(left, Counter({"English words": 1, "digits": 2}))
        self.assertEqual(flagged, [])
        self.assertEqual([row[3] for row in kept], [split_for(row[1], 50, "dev") for row in kept])

    def test_split_is_fixed_and_about_half_dev(self):
        splits = [split_for(f"စာ{i}", 50, "dev") for i in range(2000)]
        self.assertEqual(set(splits), {"dev", "holdout"})
        self.assertTrue(0.45 < splits.count("dev") / len(splits) < 0.55, splits.count("dev"))


class TuneTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.text = (ROOT / "spec" / "variant-rules.toml").read_text(encoding="utf-8")

    def test_finds_and_changes_only_the_numbers(self):
        _, slots = find_slots(self.text)
        self.assertEqual(slots["fallback_penalty"][1], tomllib.loads(self.text)["scoring"]["fallback_penalty"])
        rules = tomllib.loads(self.text)["rule"]
        self.assertEqual(len([n for n in slots if n.startswith("rule ")]), len(rules))
        self.assertEqual(slots["rule 1"][1], rules[0]["penalty"])
        self.assertEqual(with_values(self.text, {n: v for n, (_, v) in slots.items()}), self.text)
        changed = with_values(self.text, {"pair_weight": 0.65, "rule 1": 0.25})
        parsed = tomllib.loads(changed)
        self.assertEqual(parsed["scoring"]["pair_weight"], 0.65)
        self.assertEqual(parsed["rule"][0]["penalty"], 0.25)
        self.assertEqual(parsed["rule"][1:], rules[1:])
        self.assertEqual(len(changed.splitlines()), len(self.text.splitlines()))
        self.assertTrue(describe(self.text, "rule 1").startswith("rule 1 (onset: "))

    def test_choices_stay_valid(self):
        self.assertNotIn(0.5, choices("pair_weight", 0.5))
        self.assertTrue(all(0 < v < 1 for v in choices("pair_weight", 0.5)))
        self.assertEqual(choices("prefix_penalty", 0.0), [0.5, 1.0, 2.0])
        self.assertEqual(choices("lambda", 2.0), [1.0, 1.5, 2.5, 3.0, 4.0])

    def test_reads_eval_totals_not_topic_lines(self):
        output = "Split: tune (8 of 10 rows)\n8 phrases\ntop-1: 6/8 (75.0%)\ntop-5: 7/8 (87.5%)\n" \
                 "  food: 3 phrases, top-1 66.7%, top-5 100.0%\n"
        self.assertEqual(parse_eval(output), (6, 7, 8))
        with self.assertRaises(ValueError):
            parse_eval("error: no test lines")

    def test_coordinate_search_keeps_only_improvements(self):
        def evaluate(values):
            hits = 10 - abs(values["lambda"] - 2.0) * 4 - abs(values["prefix_penalty"] - 1.0) * 2
            return int(hits), int(hits), 10

        best, score = coordinate_search({"lambda": 1.0, "prefix_penalty": 2.0, "user_weight": 1.0},
                                        ["lambda", "prefix_penalty"], evaluate, rounds=3, log=lambda _: None)
        self.assertEqual(best, {"lambda": 2.0, "prefix_penalty": 1.0, "user_weight": 1.0})
        self.assertEqual(score, (10, 10, 10))


if __name__ == "__main__":
    unittest.main()
