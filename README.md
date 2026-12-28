# Myanglish IME

Type Myanglish (Burmese written in Latin letters, the way people type in chats) and get
Myanmar Unicode text. It works like a Japanese input method: as you type, a list shows
Myanmar words and phrases for what you typed, Space converts, and you pick from the list.

For example, `mingalarpar` gives မင်္ဂလာပါ and `kyayzutinpartal` gives ကျေးဇူးတင်ပါတယ်.
Spelling varies from person to person, so the engine also accepts common variants
(`jayzutinbade` gives the same phrase).

## Status

**Early prototype. Not ready for everyday use.**

- The conversion engine (a Rust library with a command-line REPL) works: syllable
  splitting, spelling variants, a ~93,000-word dictionary, word-pair ranking and learning
  from your picks.
- The Windows input method types Myanmar in Notepad and Chrome. Microsoft Word is not
  tested yet.
- `v0.1.0-alpha` is a test version for friends, with an installer that is not signed yet:
  [docs/install.md](docs/install.md) (English and Burmese).
- Accuracy has only been measured on small hand-made samples. A real test set is being
  collected.
- macOS and Android are not started.

Output is always Myanmar Unicode, never Zawgyi.

## Privacy

- Runs fully offline: no network code, no telemetry, no accounts.
- The Windows log (`%LOCALAPPDATA%\Myanglish\logs`) records events and errors only, never
  what you type.
- To rank your words higher next time, the words you pick are counted in a local file
  (`%APPDATA%\Myanglish\user.tsv` on Windows, `target/user.tsv` for the REPL). It never
  leaves your computer, and you can delete it at any time.

## Code signing policy

Releases are not signed yet. [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) says how they will
be built, approved and signed.

## Build

You need a recent stable Rust (edition 2024; developed with Rust 1.100) and, for the
dictionary tools, Python 3.10 or later (standard library only).

```
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
python -X utf8 -m unittest discover -s tools
```

Try the engine in the REPL. Without a built dictionary it uses the small sample
dictionary in `engine/tests/data/`:

```
cargo run -p engine-cli
```

Type Myanglish and press Enter, then pick a candidate with 1–9 or press Enter on an empty
line to take the highlighted one. `:help` lists the other commands.

## Dictionary

The dictionary is not in this repository. It is built from the word lists of
[myWord](https://github.com/ye-kyaw-thu/myWord) (MIT) at a pinned commit. From the repo
root in PowerShell:

1. Download the word list and the three parts of the word-pair list:

   ```
   New-Item -ItemType Directory -Force data\raw\myword | Out-Null
   $base = "https://raw.githubusercontent.com/ye-kyaw-thu/myWord/cae7aa9d38c6283356dc2afc599c62416e8107d1/dict_ver1"
   Invoke-WebRequest -Uri "$base/unigram-word.txt" -OutFile data\raw\myword\unigram-word.txt
   foreach ($p in "aa","ab","ac") { Invoke-WebRequest -Uri "$base/bigram-word.txt.small.$p" -OutFile "data\raw\myword\bigram-word.txt.small.$p" }
   ```

   `tools/README.md` lists the SHA-256 of every file. `build_dict.py` checks the word list
   and the joined word-pair file and warns if they differ. Use only myWord's `.txt` files:
   its `.bin` files are Python pickles.
2. Build the TSV dictionary (`data/dict.tsv`, plus `pairs.tsv`, `ends.tsv` and `syllables.tsv`):

   ```
   python -I tools/build_dict.py --top 100000
   ```

3. Build the binary dictionary folder `data/dict-<version>/` (about 9 MB):

   ```
   cargo run --release -p engine-cli -- build-dict --dict data/dict.tsv
   ```

4. Use it: `cargo run --release -p engine-cli -- --dict data/dict-<version>`.

Dictionary folders are memory-mapped while in use: never edit one, build a new folder
instead. Details are in `tools/README.md`.

## Windows input method (developers only)

> **Warning:** the DLL is loaded into every app that uses the Windows text framework
> (TSF), elevated apps included. A bug can disturb typing in any app. Register it only on
> a machine you can recover, and read
> [Recovery](docs/windows-dev.md#recovery) before you start.

[docs/windows-dev.md](docs/windows-dev.md) covers building the DLL, registering it (admin),
adding the keyboard in Settings, the `config.toml` that names the dictionary folder, the
keys, the test lists and how to unregister.

## Project layout

| Folder | What is in it |
| --- | --- |
| `engine/` | Rust library: syllable lattice, spelling variants, lookup, ranking, learning. No OS code. |
| `engine-cli/` | REPL, plus the `eval`, `build-dict` and `bench` commands. |
| `windows-tsf/` | The Windows TSF text service (`myanglish_tsf.dll`). |
| `spec/` | Canonical key table, spelling-variant rules and review lists, read by both the engine and the tools. |
| `tools/` | Python dictionary and test-set tools (never shipped), and the Windows register scripts. |
| `fuzz/` | cargo-fuzz targets (nightly, run on Linux in CI). |
| `data/` | The test-set template. Downloads and built dictionaries go here too (git-ignored). The real test set is private and not in this repository. |
| `docs/` | Build plan and roadmap, Windows developer guide, test-set guide. |

## Roadmap

See the [roadmap in docs/BUILD_PLAN.md](docs/BUILD_PLAN.md#roadmap): phases from the spec
and engine through a Windows prototype, beta and 1.0, then macOS and Android.

## License

MIT. See [LICENSE](LICENSE).

The dictionary is derived from myWord (MIT). See
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for its notice and the licenses of the
Rust dependencies.

## Credits

The dictionary and word-pair data come from myWord by Ye Kyaw Thu. Citation, as myWord
asks:

```
myWord: Syllable, Word and Phrase Segmenter for Burmese, Ye Kyaw Thu, Sept 2021,
https://github.com/ye-kyaw-thu/myWord
```
