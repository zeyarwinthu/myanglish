# Rime variants review

Made on 2026-12-19 from the Rimes table in `canonical-keys.md`, the rime rules in
`variant-rules.toml` and `data/dict.tsv` (92,860 words). Fill in the **Add** column; the
spellings are then turned into rules in `variant-rules.toml` in one batch.

How to read it:

- One row per rime key. **Rimes** lists every Myanmar rime in the spec with that key, and how
  many dictionary words use it (a word counts once per rime). **Words** is how many words use
  any of them; rows are sorted by it. **Example** is the most frequent word with that key.
- **Current variants** are the typed spellings the engine already accepts for the key, with
  their penalty. `a`/`ar`/`ah` is one symmetric rule.
- Syllables that start with an independent vowel (ဥ ဦ ဧ ဤ ၍) have no rime and are not
  counted. Onset rules and whole-syllable rules (`tal`, `mal`, `par`, `nal`) are not listed.

How to fill in **Add**:

- The spellings people type for that rime, separated by commas, e.g. `out, owk`.
- A penalty after a spelling is optional (`owk 0.5`); without one a penalty is suggested when
  the rules are written.
- A spelling that is already a key or a variant of another key (e.g. `ok`, `oke` for `ote`)
  would clash; clashes are listed for you to decide before any rule is added.
| Key | Rimes (words using each) | Words | Example | Current variants (penalty) | Add |
| --- | --- | --- | --- | --- | --- |
| `a` | ◌ (32,995) | 32,995 | က | `ar` (0.5), `ah` (0.5) | |
| `ar` | ◌ာ (21,925), ◌ါ (3,880) | 24,989 | ပါ | `a` (0.5), `ah` (0.5) | |
| `i` | ◌ိ (4,381), ◌ီ (13,117), ◌ည် (4,679) | 21,369 | သည် | `ee` (0.3) | |
| `an` | ◌န် (9,184), ◌မ် (3,183), ◌ံ (5,153), ◌ာန် (413), ◌ါန် (29) | 17,260 | မြန်မာ | `am` (0.3) | |
| `ay` | ◌ေ (17,110) | 17,110 | နေ | `ae` (0.5), `e` (0.5), `ei` (0.5) | |
| `in` | ◌င် (15,810), ◌ဉ် (898), ◌ာဉ် (137) | 16,741 | နှင့် | `ing` (0.3) | |
| `o` | ◌ို (11,567), ◌ိုလ် (328), ◌ိုယ် (360), ◌ိုဟ် (49), ◌ိုဝ် (16) | 12,261 | ကို | `oe` (0.3), `oh` (0.3) | |
| `u` | ◌ု (4,704), ◌ူ (7,831) | 12,235 | သူ | `oo` (0.3) | |
| `aw` | ◌ော (4,129), ◌ော် (4,244), ◌ေါ (521), ◌ေါ် (1,443), ◌ဝ် (33) | 10,108 | တော့ | `or` (0.7), `ao` (0.5) | |
| `al` | ◌ဲ (5,705), ◌ယ် (4,255), ◌ာယ် (47), ◌ါယ် (40) | 9,888 | တယ် | `ae` (0.5), `e` (0.5), `eh` (0.5), `el` (0.5) | |
| `aung` | ◌ောင် (7,783), ◌ေါင် (909) | 8,629 | ကောင်း | `aun` (0.3) | |
| `et` | ◌က် (8,477) | 8,477 | အတွက် | `ek` (0.3) | |
| `at` | ◌တ် (4,235), ◌ပ် (2,797), ◌ာတ် (360), ◌ါတ် (122) | 7,372 | တတ် | `ap` (0.5) | |
| `one` | ◌ုန် (2,069), ◌ုမ် (66), ◌ုံ (4,690) | 6,761 | သုံး | `on` (0.3), `oun` (0.3) | |
| `it` | ◌စ် (5,568), ◌ေတ် (220) | 5,773 | ဖြစ် | - | |
| `aing` | ◌ိုင် (4,951), ◌ိုဏ် (64) | 5,015 | နိုင် | `ine` (0.5), `ai` (0.5) | |
| `ote` | ◌ုတ် (2,047), ◌ုပ် (1,883), ◌ုက် (209) | 4,105 | လုပ် | `oke` (0.3), `ok` (0.3), `ot` (0.3) | |
| `ein` | ◌ိန် (1,998), ◌ိမ် (1,679), ◌ိင် (63) | 3,717 | အချိန် | `ain` (0.3), `eain` (0.3) | |
| `auk` | ◌ောက် (3,120), ◌ေါက် (615) | 3,702 | ယောက် | `out` (0.3), `ouk` (0.4), `aut` (0.4), `owk` (0.5) | |
| `un` | ◌ွန် (3,015), ◌ွမ် (642) | 3,651 | ကျွန်တော် | - | |
| `eik` | ◌ိတ် (1,763), ◌ိပ် (895), ◌ိစ် (117), ◌ိက် (153) | 2,917 | စိတ် | `ate` (0.5), `eit` (0.5) | |
| `ite` | ◌ိုက် (2,070), ◌ိုတ် (83) | 2,152 | လိုက် | `ike` (0.3), `aik` (0.3) | |
| `ut` | ◌ွတ် (969), ◌ွပ် (164) | 1,129 | လွှတ်တော် | - | |
| `aukkyar` | ◌ောက်ျာ (18) | 18 | ယောက်ျား | - | |
| `unote` | ◌ွန်ုပ် (4) | 4 | ကျွန်ုပ် | - | |
