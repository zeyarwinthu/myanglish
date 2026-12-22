# Myanglish keyboard build plan

Dec 18, 2026 · @Zeyar

## Goal and scope

Build an input method where people type Myanglish and get Myanmar Unicode text, picking words from a live candidate list. Ship Windows 1.0 first, then macOS, then Android, all on one shared engine.

**In v1**

- Works in any Windows app: desktop apps, browsers, Office and Store apps.
- A live candidate list while typing. Space commits the top candidate, 1–9 pick others, Enter keeps the Latin text as typed.
- Myanmar Unicode output only.
- A built-in dictionary of common words, plus learning from each user’s picks.
- A key to toggle between Myanmar and English input.
- A syllable fallback, so any word can be typed even when it is not in the dictionary.

**Not in v1**

- Zawgyi output.
- Mobile keyboards (planned after macOS).
- Cloud sync, online prediction or AI suggestions.
- Key-by-key Myanmar layouts. The built-in Windows Myanmar keyboard and KeyMagic already cover those.

## Key decisions

The engine is written once in Rust and wrapped by a thin native shell on each OS. Python is used only on the developer’s machine to build the dictionary.

| Decision | Choice | Why |
| --- | --- | --- |
| Engine language | Rust | One codebase for every OS. Memory-safe while running inside other apps’ processes, with no runtime or garbage collector. |
| Windows shell | Rust + Microsoft’s `windows` crate, on TSF | Windows blocks IMEs built on the old IMM32 API ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editor-requirements)). [ime-rs](https://github.com/saschanaz/ime-rs) is a Rust port of Microsoft’s sample IME to learn from. |
| macOS shell | Swift + InputMethodKit | Apple’s framework for input methods ([Apple](https://developer.apple.com/documentation/inputmethodkit)). Swift calls the engine through UniFFI bindings. |
| Dictionary tools | Python | The Myanmar NLP tools, such as [myWord](https://github.com/ye-kyaw-thu/myWord), are Python. The scripts never ship to users. |
| Typing style | Pinyin-style live candidates | Myanglish has no in-between script like Japanese kana, so the Latin text itself is never the goal. |
| Output encoding | Myanmar Unicode only | Unicode is the standard. Zawgyi is legacy. |
| Dictionary model | One canonical key per word, plus spelling-variant rules applied at lookup | Keeps the file small and accepts the many ways people spell the same word. |
| Process model | Single DLL first. Move the engine into its own process when learning must be shared across apps. | Mozc, Google’s open-source Japanese IME, uses separate converter and renderer processes ([Mozc IPC design](https://code.googlesource.com/mozc/+/HEAD/doc/design_doc/mozc_ipc.md)). |

## Architecture

*Diagram: One Rust engine runs behind a thin native shell on each OS (architecture · 1 shared engine, 3 OS shells)*

Keys go from the app into its OS shell, the shell asks the shared engine for candidates, and the chosen word goes back to the app. Only the shells differ per OS; the Python builder runs offline and produces the dictionary file.

## Engine design

The engine is a pure Rust library with no OS code. It turns the letters typed so far into ranked Myanmar candidates, and every shell talks to it through one small API.

```rust
pub struct State {
    pub preedit: String,          // underlined Latin text, e.g. "mingalarpar"
    pub candidates: Vec<String>,  // ranked Myanmar options
    pub selected: usize,          // highlighted row
}

impl Engine {
    pub fn new(dict_path: &Path, user_path: &Path) -> Result<Engine>;
    pub fn key(&mut self, ch: char) -> State;        // a letter was typed
    pub fn backspace(&mut self) -> State;
    pub fn move_selection(&mut self, delta: i32) -> State;
    pub fn commit(&mut self, index: usize) -> Commit; // text to insert + what is left
    pub fn commit_raw(&mut self) -> String;           // Enter: keep the Latin text
    pub fn reset(&mut self);
    pub fn forget(&mut self, word: &str);             // remove a learned word
}
```

**Pipeline for each keystroke**

1. **Normalize** the input: lowercase it and split off digits and punctuation, which pass through unchanged.
2. **Split into syllables.** Find every way the letters can break into Myanglish syllables (onset + vowel + final), for example `min|ga|lar|par`. Keep all splits in a lattice, not just one.
3. **Expand spelling variants.** Rules map each typed syllable to canonical keys with a small penalty for each rule used: `ky`/`ch`/`gy`, `ar`/`a`/`ah`, `ay`/`ae`/`e`, `tal`/`tae`/`de`, `p`/`b` voicing and so on.
4. **Look up words.** Match runs of canonical keys against the dictionary. One match can cover several syllables, so `min ga lar par` finds မင်္ဂလာပါ with its kinzi, which a syllable-by-syllable mapping would get wrong.
5. **Rank paths** through the lattice with the Viterbi algorithm, using word frequency, word-pair frequency and the variant penalties (formula below).
6. **Build the candidate list:** the best full phrase first, then the best alternatives for the first word only, so users can commit a phrase one word at a time, then the syllable fallback.

```latex
\text{score}(path) = \sum_i \big[ \log P(w_i \mid w_{i-1}) + \log P_{user}(w_i) \big] - \lambda \cdot \text{penalty}(variants)
```

**Fallback.** Every Myanglish syllable also has a fixed default Myanmar spelling, so names and new words can always be built syllable by syllable. A prefix key (for example a backtick) lets advanced users type an exact character.

**Learning.** Each pick raises that word’s personal weight, and each committed word pair is counted. The data is a small append-only file in the user’s app-data folder, compacted now and then. Users can remove a learned word.

**Performance and safety budget**

- Under 5 ms per keystroke for a 20-letter input on a normal laptop.
- The dictionary is memory-mapped and read-only, so every app shares one copy in RAM.
- The engine never panics: no `unwrap` in library code, fuzz tested (see Testing).

## Dictionary and data pipeline

Start from myWord’s MIT-licensed word frequencies, add a canonical Myanglish key to each word, and export one memory-mappable dictionary of under 10 MB.

| Source | What it gives | License | Use |
| --- | --- | --- | --- |
| [myWord](https://github.com/ye-kyaw-thu/myWord) | Unigram and bigram word dictionaries built from a manually segmented corpus of about 12 million words, plus a segmenter | MIT, which the README says covers the n-gram dictionaries | Main word list and frequencies; segmenting other text |
| [Myanmar Wikipedia dumps](https://dumps.wikimedia.org/mywiki/) | Raw text for extra words and names | CC BY-SA (keep attribution) | Extra vocabulary and frequency counts |
| [myG2P](https://github.com/ye-kyaw-thu/myG2P) | Word, syllable split, romanized pronunciation and IPA per entry | CC BY-NC-SA 4.0 (no commercial use) | Prototype and research only. Do not ship it in the product. |
| [google/myanmar-tools](https://github.com/google/myanmar-tools) | Zawgyi vs Unicode detection, Zawgyi-to-Unicode conversion | Confirm in the repo’s LICENSE file | Cleaning text that is still in Zawgyi |
| Your own collection | Real Myanglish typed by real people, paired with correct Myanmar | Yours, with contributors’ consent | Spelling-variant rules and the test set |

**Build steps (Python, run on your machine)**

1. Load myWord’s unigram and bigram lists. Add extra text from Wikipedia and other sources you have rights to.
2. Detect Zawgyi text and convert it to Unicode with myanmar-tools or ICU’s Zawgyi transform.
3. Normalize Unicode: canonical character order, remove zero-width characters, merge look-alike sequences.
4. Segment the extra text with myWord and merge the word and word-pair counts.
5. Romanize every word into its canonical Myanglish key with a syllable table plus an exception list for kinzi, stacked consonants, Pali loans and irregular pronunciations.
6. Hand-review the keys of the 20,000 most frequent words.
7. Prune to about 100,000 words and the word pairs above a minimum count.
8. Export `keys.fst` (canonical key to word ids, using Rust’s `fst` format), `words.bin` (Myanmar text and log-probabilities) and `pairs.bin` (word-pair scores), with a version header and checksum.
9. Run the evaluation from the Testing section on every build.

**The canonical key spec** is a Phase 0 deliverable: a short document that fixes one Latin spelling for each Myanmar syllable, based on how people actually type on Facebook and Messenger, not on formal transcription. The spelling-variant rules are defined against it.

## Windows shell

The Windows shell is a Rust DLL (`cdylib`) that Windows loads into every app as a TSF text service. Its only job is to pass keys to the engine, show the underlined text and candidate window, and insert the chosen word.

**Crate setup**

- `windows` crate features: `Win32_UI_TextServices`, `Win32_System_Com`, `Win32_Graphics_Direct2D`, `Win32_Graphics_DirectWrite`, `Win32_UI_WindowsAndMessaging`.
- DLL exports: `DllGetClassObject`, `DllCanUnloadNow`, `DllRegisterServer`, `DllUnregisterServer`.
- Use [ime-rs](https://github.com/saschanaz/ime-rs) and Microsoft’s C++ [SampleIME](https://github.com/microsoft/Windows-classic-samples/tree/main/Samples/IME) side by side as the map.

**Registration**

- Register the COM class, then call `ITfInputProcessorProfileMgr::RegisterProfile` under the Myanmar language (LANGID `0x0455`), so the IME appears when users add Myanmar in Settings.
- Register categories with `ITfCategoryMgr`: `GUID_TFCAT_TIP_KEYBOARD`, `GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT`, `GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT`, `GUID_TFCAT_TIPCAP_UIELEMENTENABLED`, `GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER`.

**Interfaces to implement**

| Interface | Job |
| --- | --- |
| `ITfTextInputProcessorEx` | Activate and deactivate the IME |
| `ITfKeyEventSink` | Receive keys; `OnTestKeyDown` decides whether to take a key |
| `ITfThreadMgrEventSink` | Track focus moving between text fields |
| `ITfCompositionSink` | Clean up when an app ends the composition |
| `ITfEditSession` (your own objects) | Read and write the document text |
| `ITfDisplayAttributeProvider` | Draw the underline under the typed text |
| `ITfCandidateListUIElement` | Let full-screen apps and games draw the candidates themselves (UI-less mode) |
| `ITfLangBarItemButton` | Show the Myanmar/English mode icon in the taskbar |

**Candidate window**

- A Win32 popup window that never takes focus (`WS_POPUP`, `WS_EX_NOACTIVATE`, `WS_EX_TOPMOST`, `WS_EX_TOOLWINDOW`).
- Drawn with Direct2D and DirectWrite using the Myanmar Text font, so stacking and kinzi render correctly.
- Positioned under the text with `ITfContextView::GetTextExt`, and DPI-aware on each monitor.

**Safety rules**

- Wrap every COM entry point in `catch_unwind`. A Rust panic must never cross into the host app.
- No `unwrap` in the shell. Log errors to a file and stay quiet.
- Check `TF_TMF_IMMERSIVEMODE` for Store apps, where the IME runs under the app’s sandbox ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editor-requirements)).
- Turn off conversion in password fields (input scope `IS_PASSWORD`).

**Builds and installer**

- Build x64, x86 (for 32-bit apps on 64-bit Windows) and ARM64, and register each one. [PIME’s notes](https://github.com/EasyIME/PIME) confirm that 64-bit systems need both 32-bit and 64-bit DLLs registered.
- Installer: WiX (MSI) or Inno Setup. It installs DLLs to Program Files and the dictionary to ProgramData, registers everything and removes it cleanly on uninstall.
- Sign the DLLs and installer. Third-party IMEs must be digitally signed ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/w8cookbook/third-party-input-method-editors)).

**App test checklist**

- [ ] Notepad
- [ ] Word and Excel (including typing in cells)
- [ ] Chrome, Edge and Firefox (Gmail, Facebook, Messenger)
- [ ] VS Code and other Electron apps
- [ ] Windows Terminal
- [ ] Store apps such as Calculator and the Start menu search box
- [ ] A full-screen game (UI-less mode)
- [ ] An app run as administrator
- [ ] A password field (must stay plain Latin)

## macOS shell

The macOS shell is a small Swift app built on InputMethodKit that calls the same Rust engine. It starts after Windows 1.0, so the engine API is stable by then.

**Structure**

- An `IMKServer` created in `main` makes one `IMKInputController` subclass per typing session; that controller forwards keys to the engine and sets the marked (underlined) text ([Apple](https://developer.apple.com/documentation/inputmethodkit)).
- Candidates use `IMKCandidates` first. Switch to a custom `NSPanel` only if it can’t show Myanmar well.
- Info.plist sets the connection name, the controller class, the intended language (`my`) and the Myanmar script. Verify the exact keys against Apple’s docs and a working sample such as [macOS\_IMKitSample\_2021](https://github.com/ensan-hcl/macOS_IMKitSample_2021).
- Optional: [IMKSwift](https://gitee.com/vChewing/IMKSwift) wraps the old Objective-C framework in a modern Swift API.

**Calling the engine**

- Add an `engine-ffi` crate that exposes the engine API with [UniFFI](https://github.com/mozilla/uniffi-rs), which generates Swift (and later Kotlin) bindings. Mozilla uses it in Firefox.
- Package it with `cargo swift` as a Swift Package with a universal binary (arm64 + x86\_64).

**Install and release**

- The `.app` goes in `~/Library/Input Methods` (no admin password) or `/Library/Input Methods` (all users). Users log out and back in before macOS lists it ([EnputPlus README](https://github.com/c0rychu/enput-plus)).
- Sign with Developer ID certificates and notarize with `notarytool`, then ship a `.pkg` from your website.
- Plan for no Mac App Store release: input methods must live in `/Library/Input Methods`, which one developer on [Apple’s forums](https://developer.apple.com/forums/thread/134115) believes App Store apps can’t do.
- You need a Mac with Xcode for building and testing. If your main machine runs Windows, budget for a Mac mini or a rented cloud Mac.

**App test checklist**

- [ ] TextEdit and Notes
- [ ] Safari and Chrome
- [ ] Pages and Microsoft Word
- [ ] VS Code
- [ ] Terminal
- [ ] Spotlight

## Testing and quality targets

Accuracy is measured on a test set of real Myanglish, and every dictionary or engine change is checked against it before release. The targets below are proposals to adjust once the first measurements are in.

**Test set**

- Collect 2,000 Myanglish phrases typed by at least 20 different people, each paired with the correct Myanmar text.
- Mix chat, social posts, names and formal sentences.
- Hold back 20% that is never used to tune rules, so the score stays honest.

| Metric | Prototype target | 1.0 target |
| --- | --- | --- |
| Correct word ranked first (top-1) | 70% | 85% |
| Correct word in the first five (top-5) | 90% | 97% |
| Engine time per keystroke (99th percentile) | 10 ms | 5 ms |
| Candidate window redraw | 33 ms | 16 ms |
| Extra memory per app (dictionary shared) | 30 MB | 15 MB |
| Crashes in a 24-hour fuzz run | 0 | 0 |

**Kinds of tests**

- Engine unit tests and property tests (`proptest`) on Linux CI.
- Fuzzing with `cargo-fuzz`: random input must never panic or hang.
- An evaluation script that prints top-1 and top-5 accuracy for each dictionary build.
- Manual runs through the app checklists in the Windows and macOS sections before each release.
- A beta of 20–50 testers with a simple feedback form.

**Privacy rule:** a keyboard sees everything people type, including passwords and messages. The IME never sends keystrokes anywhere, and the privacy policy says so plainly.

## Roadmap

*Diagram: Windows 1.0 in about 23 weeks, macOS about 6 weeks later (roadmap · 7 phases, 6 gates)*

Each phase ends at a gate (the diamond), and the next phase starts only when that gate’s condition is met. The week counts are planning estimates for part-time work; re-plan after Phase 1, once the engine’s real pace is known.

| Phase | Weeks (estimate) | Gate to finish |
| --- | --- | --- |
| 0 Spec and data | 1–3 | Top of review list reviewed; data/testset.tsv has 1,000 real pairs |
| 1 Engine MVP | 4–9 | CLI top-5 accuracy ≥ 90% on the held-out 20% of the real test set |
| 2 Windows prototype | 10–15 | Types Myanmar in Notepad, Word and Chrome |
| 3 Windows beta | 16–21 | Signed installer; 20+ testers; no crashes |
| 4 Windows 1.0 | 22–23 | Public release |
| 5 macOS | 24–29 | Notarized .pkg; macOS 1.0 |
| 6 Android | later | — |

Test set sizes: 200 pairs to start tuning, 1,000 for the Phase 0 gate, 2,000 by the beta.
Phase 3 starts only after the Phase 2 gate AND the Phase 1 gate pass.

v0.1.0-alpha is a test release for friends, before the Phase 1 and 2 gates. The public beta
(Phase 3) still needs both gates plus code signing.

Phase 3 backlog:

- Tone hint as a syllable-level mark that boosts း/့ on that syllable WITHOUT ending the word
  (`:` for း, `'` for ့). Deferred on 2026-12-20: a hint that ends the word (kyay:zu → ကျေး +
  ဇူ…) is worse than no hint. Until then `'` stays a literal apostrophe and `:` is passed to
  the app.
- Remember Latin picks: when someone picks the Latin candidate of an English key (company →
  "company"), offer the Latin first next time. Needs a new kind of user-file line (version
  3). Deferred on 2026-12-21.
- Latin words inside a phrase (e.g. `email poh`): today a phrase gets no Latin candidate, so
  the English word must be picked before the rest is typed. Deferred on 2026-12-21.

## Repo layout and tooling

One repository holds a Cargo workspace for all Rust code, the Xcode project and the Python tools, so the engine and both shells always change together.

```
myanglish/
  Cargo.toml          workspace
  engine/             Rust library: syllables, variants, lattice, ranking, learning
  engine-ffi/         UniFFI bindings for Swift and Kotlin
  engine-cli/         REPL for typing Myanglish and seeing candidates
  windows-tsf/        Rust cdylib: TSF text service and candidate window
  installer/windows/  WiX or Inno Setup scripts
  macos/              Xcode project: Swift IMK app
  tools/              Python: corpus cleaning, romanizer, dictionary export
  spec/               canonical key spec, spelling-variant rules
  data/               test set (private), built dictionary files
  docs/               notes and privacy policy
```

**Tooling**

- Rust stable via rustup, with `clippy` and `rustfmt` on every commit.
- Python 3 with `myword` and a pinned `requirements.txt` for the tools.
- GitHub Actions: engine tests on Ubuntu, the DLL build on `windows-latest`, the macOS app build on `macos-latest`. Signing runs only on tagged releases.
- Version the dictionary separately from the code, so a word-list update can ship without a new DLL.
- Keep the test set private, so it never leaks into rule tuning or public repos.

## Costs

The software tools are free. The money goes to code signing on both platforms and, for macOS, a Mac to build and test on.

| Item | Cost | When | Note |
| --- | --- | --- | --- |
| Rust, Python, WiX or Inno Setup, Visual Studio Build Tools | Free | Now |  |
| Windows code signing | Monthly fee (check current price) | Windows beta | [Microsoft Artifact Signing](https://azure.microsoft.com/en-us/products/artifact-signing), formerly Trusted Signing; its [Basic plan](https://azure.microsoft.com/en-us/pricing/details/artifact-signing/) includes 5,000 signatures a month. Check that it accepts individual developers in your country; a standard code-signing certificate is the fallback. |
| Apple Developer Program | 99 USD a year | macOS phase | Needed for Developer ID signing and notarization ([Apple](https://developer.apple.com/programs/enroll/)). |
| Mac for building and testing | One-time purchase or monthly rental | macOS phase | A base Mac mini, or a rented cloud Mac. |
| Website and domain for downloads | Low yearly cost | Windows beta | Hosts the installer, privacy policy and help pages. |

## Risks and mitigations

The biggest risk is accuracy, because Myanglish has no standard spelling. Real typing data and user learning matter more than clever code.

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Myanglish spelling varies too much | Wrong top candidates; users give up | Collect real samples early, keep variant rules data-driven, learn from each user’s picks |
| Dictionary licensing | Can’t ship the product legally | Build on MIT-licensed myWord and your own data; keep myG2P out of releases |
| TSF in Rust is hard and has few examples | Slow Windows progress | Follow ime-rs and SampleIME side by side; keep `unsafe` in a thin layer; get Notepad working before anything else |
| A panic or crash inside a host app | Users lose work in Word or Chrome; trust gone | `catch_unwind` at every COM boundary, no `unwrap`, fuzzing, a beta before 1.0 |
| App quirks (Chrome, Office, games, Store apps) | IME broken in popular apps | Work through the app checklist every release; support UI-less mode |
| SmartScreen warnings and code-signing setup | Users scared off by the installer | Sign from the first beta; build download reputation through the beta |
| No Mac available | macOS phase blocked | Budget for a Mac mini or rented cloud Mac before Phase 5 |
| Privacy fears | Users won’t install a keyboard | Fully offline, no telemetry by default, a clear privacy policy, publish the source if possible |
| Solo developer time | Phases slip | Keep the scope fixed, release Windows 1.0 before starting macOS |

## First two weeks

The first two weeks set up Rust, the data and the spec, with no Windows code yet.

**Week 1**

- [ ] Install Rust with rustup and finish the first chapters of The Rust Programming Language book.
- [ ] Create the repo and Cargo workspace with empty `engine` and `engine-cli` crates.
- [ ] Download myWord, combine its split files and load the unigram list in Python.
- [ ] Ask 10 friends to type 20 Myanglish sentences each, with the Myanmar version, to start the test set.

**Week 2**

- [ ] Draft the canonical key spec for the 300 most common syllables.
- [ ] Write the first 30 spelling-variant rules from the collected samples.
- [ ] Python: romanize the top 5,000 words and export a plain-text `key → word → frequency` list.
- [ ] Rust: load that list into a `HashMap` and print candidates for one typed syllable in `engine-cli`.
- [ ] Write the first top-5 accuracy script and record the baseline score.

## Sources

- [Custom IME requirements — Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/input/input-method-editor-requirements)
- [Third-party input method editors — Microsoft](https://learn.microsoft.com/en-us/windows/win32/w8cookbook/third-party-input-method-editors)
- [ime-rs: Microsoft’s sample IME ported to Rust](https://github.com/saschanaz/ime-rs)
- [PIME](https://github.com/EasyIME/PIME)
- [Mozc IPC design](https://code.googlesource.com/mozc/+/HEAD/doc/design_doc/mozc_ipc.md)
- [InputMethodKit — Apple](https://developer.apple.com/documentation/inputmethodkit)
- [EnputPlus README (macOS install and notarization)](https://github.com/c0rychu/enput-plus)
- [How to distribute an Input Method Engine — Apple Developer Forums](https://developer.apple.com/forums/thread/134115)
- [UniFFI](https://github.com/mozilla/uniffi-rs)
- [myWord](https://github.com/ye-kyaw-thu/myWord)
- [myG2P](https://github.com/ye-kyaw-thu/myG2P)
- [google/myanmar-tools](https://github.com/google/myanmar-tools)
- [Apple Developer Program enrollment](https://developer.apple.com/programs/enroll/)
- [Microsoft Artifact Signing pricing](https://azure.microsoft.com/en-us/pricing/details/artifact-signing/)
