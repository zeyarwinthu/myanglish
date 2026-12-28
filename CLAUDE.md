# Myanglish IME

People type Myanglish (Latin) and pick Myanmar Unicode words from a live candidate list,
like a pinyin IME. The full plan is `docs/BUILD_PLAN.md`; read it before larger changes.

## Layout
- `engine/`: pure Rust library (syllable lattice, variants, lookup, ranking, learning). No OS code.
- `engine-cli/`: REPL, `eval`, `build-dict` and `bench` commands for the engine.
- `spec/`: canonical key table (`canonical-keys.md`), variant rules (`variant-rules.toml`),
  review list (`review-list.md`), and review decisions in `key-overrides.tsv`
  (word → its complete key set; extra keys are pronunciation aliases such as kyanaw).
  `english-keys.tsv`: English keys for loanwords (word → English keys, added to its own
  keys); typed as the whole input they put the word first and also offer the Latin as typed,
  second, or first for the keys in `keep-latin.txt` (one per line; a line that is not an
  English key fails `build-dict` but is skipped by `Engine::new`). Joined keys such as
  newyork stay in `key-overrides.tsv` with no Latin. `spoken-keys.tsv`: how formal words
  are said (သည် typed tal), at a cost and never first alone.
  This is the single source of truth: the engine and the Python tools read the same files.
- `tools/`: Python dictionary builder (standard library only for now). Never ships.
  `tools/README.md` pins the myWord commit and file hash.
- `data/`: `testset.tsv` (git-ignored, never published; made by `tools/import_testset.py`
  from the friends' CSV files, which are kept in the git-ignored `data/private/`, with a
  fixed tune/holdout split: tune weights only on `tune`, report the gate with
  `engine-cli eval --gate` on `holdout`). `testset-template.csv` is the committed template
  for friends (made-up rows only). The built `dict.tsv`,
  `pairs.tsv`, `ends.tsv`, `syllables.tsv` and `dict-review.tsv` are git-ignored. `data/raw/` holds
  downloaded sources (myWord etc.) and is git-ignored.
  Build: `python -I tools/build_dict.py --top 5000` reads `data/raw/myword/unigram-word.txt`
  and writes `data/dict.tsv` plus `data/dict-review.tsv` (words it could not romanize),
  `data/syllables.tsv` (syllable key counts for the fallback), `data/pairs.tsv` (word-pair
  counts from `bigram-word.txt`, which it joins from myWord's `.small.*` parts if needed) and
  `data/ends.tsv` (how often each word comes right before ။ ၊ ? or !, from the same file).
  The engine reads `pairs.tsv`, `ends.tsv` (only with `pairs.tsv`) and `syllables.tsv` from the
  dictionary's folder if present. `ends.tsv` and `scoring.end_weight` favor a last word that
  often ends a sentence (shi lar → ရှိလား), only after an earlier word in the input.
  Input text is normalized to NFC (◌့ before ◌်) before romanizing; any other order or
  Zawgyi problem is reported and the word is left out.
  `dict.tsv` has one line per key; a word with aliases has several lines, and the engine
  counts its frequency once.
  Binary: `cargo run -p engine-cli -- build-dict --dict data/dict.tsv` writes a new folder
  `data/dict-<version>/` (git-ignored) with `keys.fst`, `words.bin` and `pairs.bin`, which
  bundle the spec, variant rules and syllable counts. A `dict_path` that is a folder is
  binary mode (memory-mapped, `spec_dir` not used); a `.tsv` path is TSV mode (tests).
  An older DLL cannot load a folder whose rules have a new `[scoring]` field: register the
  new DLL first, then switch `dict_path`.
- `THIRD_PARTY_NOTICES.md`: myWord's MIT notice (the dictionary is derived from it) and the
  licenses of the direct Rust dependencies; update it when a dependency is added.
- `experiments/`: myG2P and other non-shippable experiments, git-ignored.
- `fuzz/`: cargo-fuzz targets `keys` and `ops` (own workspace and `Cargo.lock`). They need
  nightly and run on Ubuntu in CI: `cargo +nightly fuzz run ops`. They do not link on Windows
  stable; `engine/tests/properties.rs` (proptest) covers the same checks locally.
- `.github/workflows/ci.yml`: on every push, fmt + clippy + tests (Ubuntu), Python tests, a
  Windows build (plus clippy and tests for `windows-tsf`) and a 60 s fuzz run per target; a
  20 min fuzz run per target every Sunday.
- `windows-tsf/`: the Windows TSF text service, a cdylib `myanglish_tsf.dll` (Phase 2). Empty
  off Windows (`#![cfg(windows)]`). All `unsafe` is in `src/com/`, one SAFETY comment per
  block; every COM entry point runs inside `guard()` (catch_unwind). Logs go to
  `%LOCALAPPDATA%\Myanglish\logs` and never contain typed text. The file
  `%LOCALAPPDATA%\Myanglish\disabled` makes it load but do nothing.
  `build.rs` puts `windows-tsf/myanglish.ico` (Zeyo: face only up to 40 px, typing picture from
  48 px) in the DLL; the installer uses the same icon, and `site/icon.svg` is the face.
  `tools/win/register.ps1` and `unregister.ps1` (admin) register a copy in
  `C:\Program Files\Myanglish\dev`. Dev loop and recovery: `docs/windows-dev.md`.
  Never register or unregister it yourself: give the user the command.
- The macOS shell is not started yet.

## Rules
- The repository is public (MIT, `LICENSE`). Never put the real test set (or any sentence
  from it), personal data (names, emails, phone numbers, user names or `C:\Users\...` paths)
  or myG2P content in tracked files. `docs/commit-log.md` is a local working log and
  git-ignored.
- Rust stable. No `unwrap`/`expect`/`panic` in library code; return `Result`.
- Must pass `cargo test`, `cargo clippy -- -D warnings` and `cargo fmt --check`.
- Python tools: `python -X utf8 -m unittest discover -s tools`. Run scripts that read
  downloaded data with `python -I`. myWord is read from its plain-text files, never its pickles.
- Output is Myanmar Unicode only (never Zawgyi), in correct Unicode storage order.
- myG2P is CC BY-NC-SA: never put its data in shipped files or in `data/`. Use `experiments/`.
- Never guess Myanmar spellings silently. Mark anything unsure and add it to `spec/review-list.md`.
- Spelling-variant rules and their penalties are data in `spec/`, not code.
- API: `Engine::new(EngineConfig { dict_path, spec_dir, user_path })`. Learning and ranking
  sit behind their own types (`learning::UserModel`, `learning::UserLog`, `pairs::Pairs`).
- `user_path` is an append-only log (`# myanglish user 2`, then `pick`, `pair`, `word` and
  `forget` lines), compacted at startup through a temp file + rename; a torn last line is
  ignored. A version 1 file is read and upgraded; a file with any other header is never
  changed (so older DLLs leave a version 2 file alone). `word` lines (canonical key, text,
  count) are words learned from committed fallback syllables, at most 10,000 (the least
  recently used are dropped). A learned word is put first only when the whole input is its
  key typed as is; through a variant spelling or inside a phrase it is scored like a rare
  dictionary word plus its picks. `forget` removes it. Load and save errors never fail
  `new()` or a commit: `Engine::user_error()` returns the latest one so a shell can log it.
- `key(ch)` returns `KeyResult { commit: Option<String>, state: State }`: the text a key
  committed (e.g. "." commits the input plus ။) and always the full new state, so a shell
  gets both from one call. `commit(index)` returns `Commit { text, state }`.
  `State { preedit, candidates, consumed, selected }`: `consumed[i]` is how many typed letters
  `candidates[i]` covers (the rest stays as input after `commit(i)`). `consumed` was added in
  Phase 2 step 3 at the user's request, as the only engine API change of Phase 2 (additive). Options live in
  `Settings { myanmar_punctuation, always_myanmar_digits }`, read with `settings()` and
  changed with `set_settings()`, not in `EngineConfig`.
- Dictionary folders are memory-mapped read-only: never modify a file in a
  `data/dict-<version>/` folder, even when no IME seems to be running. Build a new folder
  and switch `dict_path` to it. The engine checks magic, format version and CRC32 before
  use and treats the mapped bytes as untrusted (every offset bounds-checked). `unsafe` is
  denied in the engine except the one documented `Mmap::map` call in `binary.rs`.

## Working style
- Show the plan and wait for an OK before starting work. Work in small steps; run
  `cargo test` after each step.
- The user handles all git work (add, commit, reset, branch, push). Never run a git command
  that changes the repo. Read-only git commands (status, diff, log, show) are fine. After
  each step, list the changed files so the user can commit them.
- When the user must install or run something, give one step at a time (exact command,
  where to run it, expected output) and wait.
