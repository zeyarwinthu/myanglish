# Third-party notices

The Myanglish IME dictionary (`data/dict.tsv`, `data/pairs.tsv`, `data/ends.tsv` and every
dictionary file built from them) is derived from the word lists of myWord. No myWord file is
stored in this repository; the dictionary is built locally (see `tools/README.md`).

## myWord

- Source: https://github.com/ye-kyaw-thu/myWord
- Commit: `cae7aa9d38c6283356dc2afc599c62416e8107d1`
- Files used: `dict_ver1/unigram-word.txt` (words and counts) and `dict_ver1/bigram-word.txt`
  (word pairs and sentence ends, from its parts `bigram-word.txt.small.aa` to `.ac`). The
  optional `:kwic` command of `engine-cli` also reads `dict_ver1/bigram-phrase.txt`; nothing
  from it is shipped.
- License: MIT License. myWord's README: "myWord is MIT-licensed. The license applies to the
  pre-built unigram, bigram dictionaries as well."

```
MIT License

Copyright (c) 2021 Ye Kyaw Thu

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Website fonts

The website in `site/` serves these fonts from `site/fonts/`. They are not part of the keyboard
or its installer. Both are under the SIL Open Font License, Version 1.1; the full license text
is next to the font files.

### Gabarito

- Source: https://github.com/naipefoundry/gabarito
- File: `site/fonts/gabarito.woff2`
- Copyright 2023 The Gabarito Project Authors (https://github.com/naipefoundry/gabarito)
- License: SIL Open Font License 1.1, in `site/fonts/OFL-Gabarito.txt`

### Noto Sans Myanmar

- Source: https://github.com/notofonts/myanmar
- Files: `site/fonts/noto-sans-myanmar-400.woff2` and `site/fonts/noto-sans-myanmar-700.woff2`
- Copyright 2022 The Noto Project Authors (https://github.com/notofonts/myanmar)
- License: SIL Open Font License 1.1, in `site/fonts/OFL-NotoSansMyanmar.txt`

## Rust dependencies

Direct dependencies, with the licenses their crates declare. All are compatible with MIT.
They are downloaded by Cargo and not stored in this repository. `THIRD_PARTY_LICENSES.txt`
has the license texts of everything inside the Windows DLLs, and the installer includes it.

| Crate | Used by | License |
| --- | --- | --- |
| `fst` 0.4 | engine | Unlicense OR MIT |
| `memmap2` 0.9 | engine | MIT OR Apache-2.0 |
| `serde` 1 | engine, windows-tsf | MIT OR Apache-2.0 |
| `toml` 1.2 | engine, windows-tsf | MIT OR Apache-2.0 |
| `windows` 0.101 | windows-tsf | MIT OR Apache-2.0 |
| `windows-core` 0.101 | windows-tsf | MIT OR Apache-2.0 |
| `proptest` 1 | engine tests only | MIT OR Apache-2.0 |
| `arbitrary` 1.5 | fuzz targets only | MIT OR Apache-2.0 |
| `libfuzzer-sys` 0.4 | fuzz targets only | (MIT OR Apache-2.0) AND NCSA |

Their own dependencies (see `Cargo.lock` and `fuzz/Cargo.lock`) are under MIT, Apache-2.0,
Unlicense, NCSA or Unicode-3.0 terms, or offer one of them as a choice.
