# Dictionary tools

Python 3.10 or later, standard library only. These scripts run on the developer's machine
and are never shipped.

## Source data (pinned)

| Item | Value |
| --- | --- |
| Source | myWord by Ye Kyaw Thu, https://github.com/ye-kyaw-thu/myWord |
| License | MIT (see `THIRD_PARTY_NOTICES.md`) |
| Commit | `cae7aa9d38c6283356dc2afc599c62416e8107d1` (2021-10-25) |
| File | `dict_ver1/unigram-word.txt` (word, tab, count; 3,423,802 bytes) |
| SHA-256 | `924e7ce189c161d8ab67e25085e6c7c38b0cccff50eadbfb756f3bcf118a2e8b` |
| Local path | `data/raw/myword/unigram-word.txt` (git-ignored) |

Download it from the repo root in PowerShell:

```
New-Item -ItemType Directory -Force data\raw\myword | Out-Null
Invoke-WebRequest -Uri https://raw.githubusercontent.com/ye-kyaw-thu/myWord/cae7aa9d38c6283356dc2afc599c62416e8107d1/dict_ver1/unigram-word.txt -OutFile data\raw\myword\unigram-word.txt
(Get-FileHash data\raw\myword\unigram-word.txt -Algorithm SHA256).Hash
```

The last line must print the SHA-256 above. `build_dict.py` checks it too and warns if it
differs. Use only myWord's `.txt` files: the `.bin` files are Python pickles, and loading a
pickle can run code.

### Word pairs (`data/pairs.tsv`)

`dict_ver1/bigram-word.txt` from the same commit: word pairs with counts, one per line as
`('word1', 'word2')<TAB>count`. myWord splits it into 3 parts. Keep the parts in
`data/raw/myword/`; `build_dict.py` joins them in name order into `bigram-word.txt` (the way
myWord's `combine-all-splitted-files.sh` does) and checks the joined file's SHA-256.

| Part | Bytes | SHA-256 |
| --- | ---: | --- |
| `bigram-word.txt.small.aa` | 25,165,824 | `bc9a5110aff6250252e252ba3206ff0084c4d281e438abdbb5e223377a0103c2` |
| `bigram-word.txt.small.ab` | 25,165,824 | `a48cd988f6d56fd173c3ff0b51144746c14df7ec2d424bf44614d5399b029bca` |
| `bigram-word.txt.small.ac` | 33,221 | `77ad184de0557eb0d8dfee060cdb4e9beefaa7e410ec6757da12a4ad9475fdd1` |
| `bigram-word.txt` (joined) | 50,364,869 | `2d0a3f3500f1d7950522682e8b3d376ee91880328af3318b857f986ec4e225ca` |

```
foreach ($p in "aa","ab","ac") { Invoke-WebRequest -Uri "https://raw.githubusercontent.com/ye-kyaw-thu/myWord/cae7aa9d38c6283356dc2afc599c62416e8107d1/dict_ver1/bigram-word.txt.small.$p" -OutFile "data\raw\myword\bigram-word.txt.small.$p" }
Get-FileHash data\raw\myword\bigram-word.txt.small.* -Algorithm SHA256
```

### Context lines for `:kwic` (optional, never shipped)

The CLI command `:kwic WORD` shows the most frequent contexts of a word. myWord has no
sentence corpus, so it reads `dict_ver1/bigram-phrase.txt` from the same commit: pairs of
word-segmented phrases with counts, split by myWord into 5 parts. Keep the parts as they are
in `data/raw/myword/`; the CLI joins them in name order.

| Part | Bytes | SHA-256 |
| --- | ---: | --- |
| `bigram-phrase.txt.small.aa` | 25,165,824 | `2aec754cf9bf42cd00ff59a6dd73f7e4c3fd20c4b05cabfd3c2c373cceec17bb` |
| `bigram-phrase.txt.small.ab` | 25,165,824 | `cb79bad3fc141c9518816b834a97f1137652253c9b74bb7beee0bd91c8f0643d` |
| `bigram-phrase.txt.small.ac` | 25,165,824 | `b282835946702644a047c3888905a314914ced942dc99fcdaf6fab6909a461fb` |
| `bigram-phrase.txt.small.ad` | 25,165,824 | `5432ece363f6be4f1b8f3c52ebd3183768ba318fd6fd585667a819bad27691ad` |
| `bigram-phrase.txt.small.ae` | 20,030,781 | `95a42a96654c3f6b7c3ef1d8e89f38c7908efef15bc0713ae16abca198f618e7` |

```
foreach ($p in "aa","ab","ac","ad","ae") { Invoke-WebRequest -Uri "https://raw.githubusercontent.com/ye-kyaw-thu/myWord/cae7aa9d38c6283356dc2afc599c62416e8107d1/dict_ver1/bigram-phrase.txt.small.$p" -OutFile "data\raw\myword\bigram-phrase.txt.small.$p" }
Get-FileHash data\raw\myword\bigram-phrase.txt.small.* -Algorithm SHA256
```

## Build

```
python -I tools/build_dict.py --top 5000
```

Writes `data/dict.tsv` (`key<TAB>word<TAB>frequency`, one line per key) and
`data/dict-review.tsv` (words that could not be romanized, with the reason). Both are
git-ignored. Before romanizing, each token is cleaned: trailing punctuation (။ ၊ etc.) is
removed and counts are merged; tokens with no Myanmar letter (digits, punctuation, emoji,
Latin) and bracketed tokens like (၁) are skipped; ဝ next to a Myanmar digit becomes ၀; known
errors in `spec/token-fixes.tsv` are fixed; tokens in `spec/junk-tokens.txt` are dropped.
Keys come from `spec/canonical-keys.md`; then `spec/key-overrides.tsv`
(`word<TAB>key [key ...]`, the word's complete key set) is applied on top. The build report
lists every override that drops a generated key, rescues a failed word, adds a word from
outside the top N, or cannot be applied. A word in `spec/english-keys.tsv` that myWord does not
have is added with a count of 1, and the report lists it.

It also writes, both git-ignored and read by the engine from the dictionary's folder:
- `data/syllables.tsv` (`key<TAB>initial<TAB>later`): how many dictionary words use each
  syllable key as their first syllable and later in the word. The fallback uses it to choose
  syllable splits (min|ga, not mi|nga).
- `data/pairs.tsv` (`word1<TAB>word2<TAB>count`): myWord's word pairs where both words are
  in `dict.tsv`, cleaned like the words, seen at least `--pair-min-count` times (default 2).
  If `bigram-word.txt` and its parts are missing, `pairs.tsv` is not rebuilt (a warning says
  so).
- `data/ends.tsv` (`word<TAB>count`): how often each word comes right before ။ ၊ ? or !, from
  the same file as `pairs.tsv`. The engine reads it only together with `pairs.tsv`.

For the full dictionary, build about 100,000 words and turn the TSV files into a binary
folder `data/dict-<version>/` (git-ignored; see CLAUDE.md for the rule never to change one
in place):

```
python -I tools/build_dict.py --top 100000
cargo run --release -p engine-cli -- build-dict --dict data/dict.tsv
cargo run --release -p engine-cli -- bench --dict data/dict-<version>
```

## Review list

```
python -I tools/review_report.py
```

Rewrites the generated part of `spec/review-list.md` (between the BEGIN/END GENERATED
markers; the hand-written questions above it are kept). It lists every spec row still marked
NEEDS REVIEW by how many of the top 5,000 words use it, highest first, then the Myanmar words
that could not be romanized. Rerun it after changing the spec or `key-overrides.tsv`.

## Test set

```
python -I tools/import_testset.py PATH/TO/testset.csv
```

Reads the collected test set, a UTF-8 CSV with the header `myanglish,myanmar,topic`, and
writes `data/testset.tsv` (`myanglish<TAB>myanmar<TAB>topic<TAB>split`). Both are
private: keep the CSV files in `data/private/`; that folder and `data/testset.tsv` are
git-ignored and never published (see `docs/testset-guide.md`). The
Myanmar text gets the same cleanup as dictionary words (zero-width characters removed, NFC,
`spec/token-fixes.tsv` applied to each word). Duplicates are dropped. Rows that look like
Zawgyi, are not in Unicode storage order, or have non-Latin characters in the myanglish
column are listed with their CSV line and left out, never converted. `split` is `tune`
(about 80%) or `holdout` (about 20%), from a hash of the Myanmar text, so it never changes
and every romanization of a phrase lands in the same split.

```
cargo build --release -p engine-cli
python -I tools/tune.py [--rule-penalties] [--out FILE]
cargo run --release -p engine-cli -- eval --gate
```

`tune.py` searches the `[scoring]` weights (and with `--rule-penalties` each rule's penalty)
on the tune split only, with the TSV dictionary and a temporary copy of the spec, and prints
the changes that raise top-1 + top-5 hits. It never writes to `spec/`: copy the values in by
hand, then check the holdout split with `eval --gate` (PASS needs top-5 >= 90% on the holdout
rows and at least 1,000 pairs). Without `data/testset.tsv` both print "waiting on data".

## Test

```
python -X utf8 -m unittest discover -s tools
```

## Files

- `myanglish_spec.py`: reads the tables in `spec/canonical-keys.md`.
- `romanize.py`: Myanmar word to canonical key. `python -I tools/romanize.py WORD...`
  prints keys; `--check-spec` lists syllable rows that differ from the parts tables.
- `build_dict.py`: builds `data/dict.tsv`, `data/syllables.tsv`, `data/pairs.tsv` and
  `data/ends.tsv` from the pinned myWord files.
- `review_report.py`: writes the impact-sorted part of `spec/review-list.md`.
- `import_testset.py`: the collected CSV to `data/testset.tsv` with a fixed tune/holdout split.
- `tune.py`: proposes `[scoring]` weights and rule penalties from the tune split.
- `test_tools.py`: unit tests.
