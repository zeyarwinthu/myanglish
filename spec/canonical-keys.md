# Canonical Myanglish keys (draft)

Every row below was reviewed by a native speaker on 2026-12-18 and marked **OK**.
A new or changed row gets the Status **NEEDS REVIEW** until it is checked again; such rows
are listed in `review-list.md`.

## How keys work

- Each Myanmar syllable has one canonical key: lowercase `a`–`z`, spelled the way people type
  on Facebook and Messenger, not formal transcription.
- Tones are not written: မ is `ma`, မာ and မား are both `mar`.
- Keys follow the written consonant, not voicing in speech: ပါ is `par` even when said "ba".
  Voiced and other typed spellings are handled by `variant-rules.toml`.
- A syllable key is its onset key plus its rime key: ကျော = `ky` + `aw` = `kyaw`.
- A word key is its syllable keys joined with nothing between them:
  မင်္ဂလာပါ = `min` + `ga` + `lar` + `par` = `mingalarpar`.
- Three or more of the same letter in a row count as two: the engine reads typed `lrrr` as
  `lrr`, and `tools/build_dict.py` writes the key of ကယ်လ်လိုရီ as `kalloyi`, not `kallloyi`.
- Priority: Word exceptions, then Syllables, then Consonants/Medials + Rimes.
- When several Myanmar spellings share a key, the first row is the default spelling
  used by the syllable fallback.

## How the tables are read

The engine (`engine/src/spec.rs`) and the Python tools (`tools/myanglish_spec.py`) both read
this file. Only the tables under the headings below are read. The first row of each table is
its header. `◌` is a placeholder and is ignored. `-` in a key column means "no onset".
Tones (◌့ and ◌း) are removed before a rime is looked up. ◌ွ (wa-hswe) is not listed with
the medials: it adds `w` to any onset (ကွ = `kw`, သွ = `thw`, ရွှ = `shw`), except in the
◌ွ rimes listed under Rimes.
A stacked consonant (◌္) closes the syllable before it, and the consonant under it starts the
next one; ဿ is read as သ္သ (ပြဿနာ = `pyat` + `tha` + `nar`). An independent vowel (ဥ ဦ ဧ ဩ ဣ ဤ)
is a syllable with no consonant; its forms with a final are listed under Syllables. A rime is
looked up as written first, then with its final read through Final consonant classes, then as
a rime plus one of the Loanword finals (Python romanizer only).

## Consonants

| Myanmar | Key | Status | Note |
| --- | --- | --- | --- |
| က | k | OK | |
| ခ | kh | OK | |
| ဂ | g | OK | |
| င | ng | OK | |
| စ | s | OK | |
| ဆ | s | OK | Formal "hs"; most people type "s". Variant rule s/hs. |
| ဇ | z | OK | |
| ည | ny | OK | |
| တ | t | OK | |
| ထ | ht | OK | |
| ဒ | d | OK | |
| ဓ | d | OK | |
| န | n | OK | |
| ပ | p | OK | |
| ဖ | ph | OK | |
| ဘ | b | OK | Listed before ဗ so `b` defaults to ဘ. |
| ဗ | b | OK | |
| မ | m | OK | |
| ရ | y | OK | Listed before ယ so `y` defaults to ရ. Some people type "r". |
| ယ | y | OK | |
| လ | l | OK | |
| ဝ | w | OK | |
| သ | th | OK | |
| ဟ | h | OK | |
| အ | - | OK | Vowel carrier: no onset. |
| ဃ | g | OK | Rare (Pali). |
| ဈ | z | OK | Rare. |
| ဋ | t | OK | Rare (Pali). |
| ဌ | ht | OK | Rare (Pali). |
| ဍ | d | OK | Rare (Pali). |
| ဎ | d | OK | Rare (Pali). |
| ဏ | n | OK | Rare (Pali). |
| ဠ | l | OK | Rare (Pali). |
| ဉ | ny | OK | Unsure: other form of ည (ဉာဏ်). |

## Medials

| Myanmar | Key | Status | Note |
| --- | --- | --- | --- |
| ကျ | ky | OK | |
| ကြ | ky | OK | |
| ချ | ch | OK | |
| ခြ | ch | OK | |
| ဂျ | gy | OK | |
| ဂြ | gy | OK | |
| ငြ | ny | OK | Unsure (ငြိမ်း). |
| ပျ | py | OK | |
| ပြ | py | OK | |
| ဖျ | phy | OK | |
| ဖြ | phy | OK | |
| ဗျ | by | OK | |
| ဗြ | by | OK | |
| မျ | my | OK | |
| မြ | my | OK | |
| လျ | ly | OK | Unsure: often said "y" or "sh". |
| ရှ | sh | OK | |
| ယှ | sh | OK | |
| လျှ | sh | OK | |
| သျှ | sh | OK | Rare (Pali). |
| မှ | hm | OK | |
| နှ | hn | OK | |
| လှ | hl | OK | |
| ညှ | hny | OK | |
| ငှ | hng | OK | |
| ဝှ | hw | OK | |
| မျှ | hmy | OK | |
| မြှ | hmy | OK | |
| စျ | z | OK | Unsure: old spelling of ဈ (စျေး). |
| ယျ | y | OK | Unsure (ဥယျာဉ်). |
| ဒြ | dy | OK | Burmese and Pali (ဒြပ် = dyat); typed j or dr (ဒြာဝိဒိယန်) are variants. |
| တြ | tr | OK | Loanwords (ဩစတြေးလျ); typed ty is a variant. |

## Rimes

| Myanmar | Key | Status | Note |
| --- | --- | --- | --- |
| ◌ | a | OK | Inherent vowel, no vowel sign. |
| ◌ာ | ar | OK | |
| ◌ါ | ar | OK | Tall AA, after the consonants under Tall AA consonants. |
| ◌ိ | i | OK | |
| ◌ီ | i | OK | |
| ◌ည် | i | OK | Unsure: also said "ay" (ရှည်) or "al" (လည်). |
| ◌ု | u | OK | |
| ◌ူ | u | OK | |
| ◌ေ | ay | OK | |
| ◌ဲ | al | OK | Unsure: "tal", "bal", "lal"; also typed "ae", "e". |
| ◌ယ် | al | OK | |
| ◌ော | aw | OK | |
| ◌ော် | aw | OK | |
| ◌ေါ | aw | OK | |
| ◌ေါ် | aw | OK | |
| ◌ို | o | OK | |
| ◌ိုလ် | o | OK | Unsure (ဗိုလ်). |
| ◌က် | et | OK | |
| ◌င် | in | OK | Also kinzi (◌င်္). |
| ◌စ် | it | OK | |
| ◌ဉ် | in | OK | Unsure, rare. |
| ◌တ် | at | OK | |
| ◌ပ် | at | OK | |
| ◌န် | an | OK | |
| ◌မ် | an | OK | |
| ◌ံ | an | OK | |
| ◌ိတ် | eik | OK | |
| ◌ိပ် | eik | OK | |
| ◌ိန် | ein | OK | |
| ◌ိမ် | ein | OK | Facebook often "eain" (အိမ်). |
| ◌ုတ် | ote | OK | Unsure: "lote", "hote"; also typed "oke". |
| ◌ုပ် | ote | OK | |
| ◌ုန် | one | OK | |
| ◌ုမ် | one | OK | |
| ◌ုံ | one | OK | |
| ◌ောက် | auk | OK | |
| ◌ေါက် | auk | OK | |
| ◌ောင် | aung | OK | |
| ◌ေါင် | aung | OK | |
| ◌ိုက် | ite | OK | Unsure: "lite", "pite"; also typed "aik", "ike". |
| ◌ိုင် | aing | OK | Unsure: "naing", "saing"; also typed "ine", "ai". |
| ◌ွတ် | ut | OK | |
| ◌ွပ် | ut | OK | |
| ◌ွန် | un | OK | |
| ◌ွမ် | un | OK | |
| ◌ိုယ် | o | OK | ကိုယ်. |
| ◌ိုဟ် | o | OK | Unsure (ဂြိုဟ်). |
| ◌ာတ် | at | OK | ဇာတ်, ဓာတ်. |
| ◌ါတ် | at | OK | နံပါတ်. |
| ◌ာန် | an | OK | Unsure (ပြဋ္ဌာန်း). |
| ◌ါန် | an | OK | Unsure (လှူဒါန်း). |
| ◌ာဉ် | in | OK | Unsure (ယာဉ်). |
| ◌ာယ် | al | OK | Unsure (အန္တရာယ်). |
| ◌ေတ် | it | OK | Unsure (ခေတ်). |
| ◌ိစ် | eik | OK | Unsure (ကိစ္စ). |
| ◌ိက် | eik | OK | Unsure, Pali. |
| ◌ုက် | ote | OK | Unsure (ပုဂ္ဂိုလ်). |
| ◌ိုတ် | ite | OK | Unsure (အပိုဒ်). |
| ◌ိင် | ein | OK | Same sound as ◌ိန် (လိင်). |
| ◌ိုဝ် | o | OK | (ပအိုဝ်း = Pa-O). |
| ◌ဝ် | aw | OK | (စဝ် = Saw / Sao); typed ao is a variant. |
| ◌ါယ် | al | NEEDS REVIEW | Same as ◌ယ် (အဓိပ္ပါယ်). |
| ◌ိုဏ် | aing | NEEDS REVIEW | Same as ◌ိုင် (ဂိုဏ်း). |
| ◌ောက်ျာ | aukkyar | NEEDS REVIEW | Contraction (ယောက်ျား). |
| ◌ွန်ုပ် | unote | NEEDS REVIEW | Contraction (ကျွန်ုပ်). |

## Final consonant classes

A final consonant (with ◌် or stacked with ◌္) is read as the final in the second column.

| Final | Read as | Status | Note |
| --- | --- | --- | --- |
| ◌ခ် | ◌က် | OK | |
| ◌ဂ် | ◌က် | OK | |
| ◌ဃ် | ◌က် | OK | |
| ◌ဆ် | ◌စ် | OK | |
| ◌ဇ် | ◌စ် | OK | |
| ◌ဈ် | ◌စ် | OK | |
| ◌ဋ် | ◌တ် | OK | |
| ◌ဌ် | ◌တ် | OK | |
| ◌ဍ် | ◌တ် | OK | |
| ◌ဎ် | ◌တ် | OK | |
| ◌ထ် | ◌တ် | OK | |
| ◌ဒ် | ◌တ် | OK | |
| ◌ဓ် | ◌တ် | OK | |
| ◌ဖ် | ◌ပ် | OK | |
| ◌ဗ် | ◌ပ် | OK | |
| ◌ဘ် | ◌ပ် | OK | |
| ◌ဏ် | ◌န် | OK | |
| ◌သ် | ◌တ် | NEEDS REVIEW | From ဿ = သ္သ (ပြဿနာ, ပိဿာ). |

## Loanword finals

A consonant with ◌် after a complete syllable is an English final: its key is added to the
syllable's key (ဘတ်စ် = `bat` + `s`). Used only when the syllable has no rime as written.

| Final | Key | Status | Note |
| --- | --- | --- | --- |
| ◌စ် | s | NEEDS REVIEW | (ဗိုင်းရပ်စ်, ဘတ်စ်ကား). |
| ◌လ် | l | NEEDS REVIEW | (ချယ်လ်ဆီး, ပလ္လင်). |
| ◌ရှ် | sh | NEEDS REVIEW | (ဘင်္ဂလားဒေ့ရှ်). |
| ◌ဇ် | z | NEEDS REVIEW | (မိန့်ဇ်). Pali ရာဇ် is a syllable row. |
| ◌မ် | m | NEEDS REVIEW | (အစ္စလာမ်). |
| ◌ဘ် | t | NEEDS REVIEW | (လာဘ်). |

## Tall AA consonants

After these consonants, when there is no medial, ◌ာ is written ◌ါ (ပါ, ခေါ်, ဒေါ်).

| Consonant | Status | Note |
| --- | --- | --- |
| ခ | OK | |
| ဂ | OK | |
| င | OK | |
| ဒ | OK | |
| ပ | OK | |
| ဝ | OK | |

## Syllables

Common whole syllables. A row here wins over the parts tables. Within one key, the first row
is the fallback default.

| Myanmar | Key | Status | Note |
| --- | --- | --- | --- |
| က | ka | OK | |
| ကာ | kar | OK | |
| ကား | kar | OK | |
| ကူ | ku | OK | |
| ကဲ | kal | OK | |
| ကော | kaw | OK | |
| ကော် | kaw | OK | |
| ကို | ko | OK | |
| ကိုး | ko | OK | |
| ကင်း | kin | OK | |
| ကတ် | kat | OK | |
| ကန် | kan | OK | |
| ကံ | kan | OK | |
| ကမ်း | kan | OK | |
| ကုန် | kone | OK | |
| ကုန်း | kone | OK | |
| ကောက် | kauk | OK | |
| ကောင်း | kaung | OK | |
| ကောင် | kaung | OK | |
| ကိုက် | kite | OK | |
| ကိုင် | kaing | OK | |
| ကွာ | kwar | OK | |
| ကွဲ | kwal | OK | |
| ကွက် | kwet | OK | |
| ကွင်း | kwin | OK | |
| ကျ | kya | OK | |
| ကျော် | kyaw | OK | |
| ကျော | kyaw | OK | |
| ကျေး | kyay | OK | |
| ကျောင်း | kyaung | OK | |
| ကျွန် | kyun | OK | |
| ကျွန်း | kyun | OK | |
| ကျန် | kyan | OK | |
| ကျပ် | kyat | OK | |
| ကျိုး | kyo | OK | |
| ကြီး | kyi | OK | Often typed "gyi". |
| ကြည့် | kyi | OK | |
| ကြား | kyar | OK | |
| ကြိုး | kyo | OK | |
| ကြို | kyo | OK | |
| ကြက် | kyet | OK | |
| ကြောက် | kyauk | OK | |
| ကြိုက် | kyite | OK | |
| ကြမ်း | kyan | OK | |
| ခ | kha | OK | |
| ခါ | khar | OK | |
| ခါး | khar | OK | |
| ခု | khu | OK | |
| ခေါ် | khaw | OK | |
| ခဲ | khal | OK | |
| ခင် | khin | OK | |
| ခန်း | khan | OK | |
| ခံ | khan | OK | |
| ခိုင် | khaing | OK | |
| ခုံ | khone | OK | |
| ခေါင်း | khaung | OK | |
| ခွေး | khway | OK | |
| ခွင့် | khwin | OK | |
| ချ | cha | OK | |
| ချစ် | chit | OK | |
| ချင် | chin | OK | |
| ချင်း | chin | OK | |
| ချိန် | chein | OK | |
| ချို | cho | OK | |
| ချက် | chet | OK | |
| ချော | chaw | OK | |
| ချမ်း | chan | OK | |
| ခြေ | chay | OK | |
| ခြင်း | chin | OK | |
| ဂ | ga | OK | |
| ဂီ | gi | OK | |
| ငါ | ngar | OK | |
| ငါး | ngar | OK | |
| ငယ် | ngal | OK | |
| ငွေ | ngway | OK | |
| ငို | ngo | OK | |
| ငြိမ်း | nyein | OK | |
| ငှား | hngar | OK | |
| စ | sa | OK | |
| စာ | sar | OK | |
| စား | sar | OK | |
| စီ | si | OK | |
| စု | su | OK | |
| စေ | say | OK | |
| စော | saw | OK | |
| စို | so | OK | |
| စက် | set | OK | |
| စင် | sin | OK | |
| စစ် | sit | OK | |
| စမ်း | san | OK | |
| စိတ် | seik | OK | |
| စိမ်း | sein | OK | |
| စုံ | sone | OK | |
| စောင့် | saung | OK | |
| စိုက် | site | OK | |
| စွာ | swar | OK | |
| ဆ | sa | OK | |
| ဆာ | sar | OK | |
| ဆီ | si | OK | |
| ဆု | su | OK | |
| ဆေး | say | OK | |
| ဆဲ | sal | OK | |
| ဆယ် | sal | OK | |
| ဆို | so | OK | |
| ဆက် | set | OK | |
| ဆင် | sin | OK | |
| ဆန် | san | OK | |
| ဆံ | san | OK | |
| ဆိုင် | saing | OK | |
| ဆုံ | sone | OK | |
| ဆောင် | saung | OK | |
| ဆွေ | sway | OK | |
| ဇာ | zar | OK | |
| ဇူး | zu | OK | |
| ည | nya | OK | |
| ညီ | nyi | OK | |
| ညာ | nyar | OK | |
| ညံ့ | nyan | OK | |
| တ | ta | OK | |
| တာ | tar | OK | |
| တား | tar | OK | |
| တီ | ti | OK | |
| တူ | tu | OK | |
| တယ် | tal | OK | |
| တဲ့ | tal | OK | |
| တော် | taw | OK | |
| တော | taw | OK | |
| တို | to | OK | |
| တိုး | to | OK | |
| တက် | tet | OK | |
| တင် | tin | OK | |
| တစ် | tit | OK | |
| တတ် | tat | OK | |
| တန် | tan | OK | |
| တမ်း | tan | OK | |
| တံ | tan | OK | |
| တိတ် | teik | OK | |
| တိမ် | tein | OK | |
| တုန်း | tone | OK | |
| တောင် | taung | OK | |
| တိုက် | tite | OK | |
| တိုင် | taing | OK | |
| တွေ | tway | OK | |
| တွေ့ | tway | OK | |
| တွက် | twet | OK | |
| တွင် | twin | OK | |
| ထ | hta | OK | |
| ထား | htar | OK | |
| ထီ | hti | OK | |
| ထူး | htu | OK | |
| ထဲ | htal | OK | |
| ထို | hto | OK | |
| ထက် | htet | OK | |
| ထင် | htin | OK | |
| ထုတ် | htote | OK | |
| ထောင် | htaung | OK | |
| ထိုင် | htaing | OK | |
| ထွက် | htwet | OK | |
| ဒါ | dar | OK | |
| ဒီ | di | OK | |
| ဒူး | du | OK | |
| ဒေါ် | daw | OK | |
| ဓာတ် | dat | OK | |
| န | na | OK | |
| နာ | nar | OK | |
| နား | nar | OK | |
| နီ | ni | OK | |
| နု | nu | OK | |
| နေ | nay | OK | |
| နေ့ | nay | OK | |
| နဲ့ | nal | OK | |
| နော် | naw | OK | |
| နို့ | no | OK | |
| နက် | net | OK | |
| နင် | nin | OK | |
| နတ် | nat | OK | |
| နန်း | nan | OK | |
| နိုင် | naing | OK | |
| နောက် | nauk | OK | |
| နိမ့် | nein | OK | |
| နွား | nwar | OK | |
| ပ | pa | OK | |
| ပါ | par | OK | |
| ပီ | pi | OK | |
| ပူ | pu | OK | |
| ပေး | pay | OK | |
| ပဲ | pal | OK | |
| ပေါ့ | paw | OK | |
| ပို | po | OK | |
| ပင် | pin | OK | |
| ပစ် | pit | OK | |
| ပတ် | pat | OK | |
| ပန်း | pan | OK | |
| ပိတ် | peik | OK | |
| ပိုက် | pite | OK | |
| ပေါက် | pauk | OK | |
| ပေါင်း | paung | OK | |
| ပုံ | pone | OK | |
| ပြော | pyaw | OK | |
| ပြီ | pyi | OK | |
| ပြီး | pyi | OK | |
| ပြည် | pyi | OK | |
| ပြင် | pyin | OK | |
| ပြန် | pyan | OK | |
| ပြု | pyu | OK | |
| ပြေး | pyay | OK | |
| ပျော် | pyaw | OK | |
| ပျက် | pyet | OK | |
| ပြတ် | pyat | OK | |
| ဖ | pha | OK | |
| ဖူး | phu | OK | |
| ဖေ | phay | OK | |
| ဖော် | phaw | OK | |
| ဖို | pho | OK | |
| ဖိုး | pho | OK | |
| ဖက် | phet | OK | |
| ဖတ် | phat | OK | |
| ဖုန်း | phone | OK | |
| ဖြစ် | phyit | OK | |
| ဖြင့် | phyin | OK | |
| ဖြူ | phyu | OK | |
| ဖြေ | phyay | OK | |
| ဖြတ် | phyat | OK | |
| ဘ | ba | OK | |
| ဘာ | bar | OK | |
| ဘူး | bu | OK | |
| ဘေး | bay | OK | |
| ဘယ် | bal | OK | |
| ဘဲ | bal | OK | |
| ဘော | baw | OK | |
| ဘို | bo | OK | |
| ဘက် | bet | OK | |
| ဘုန်း | bone | OK | |
| ဗိုလ် | bo | OK | |
| မ | ma | OK | |
| မာ | mar | OK | |
| မီ | mi | OK | |
| မီး | mi | OK | |
| မိ | mi | OK | |
| မူ | mu | OK | |
| မေ | may | OK | |
| မေး | may | OK | |
| မယ် | mal | OK | |
| မဲ | mal | OK | |
| မော | maw | OK | |
| မိုး | mo | OK | |
| မက် | met | OK | |
| မင်း | min | OK | |
| မတ် | mat | OK | |
| မိတ် | meik | OK | |
| မုန့် | mone | OK | |
| မောင် | maung | OK | |
| မိုက် | mite | OK | |
| မိုင် | maing | OK | |
| မြ | mya | OK | |
| မြင် | myin | OK | |
| မြို့ | myo | OK | |
| မြန် | myan | OK | |
| မျက် | myet | OK | |
| မှာ | hmar | OK | |
| မှ | hma | OK | |
| မှု | hmu | OK | |
| မှတ် | hmat | OK | |
| မှန် | hman | OK | |
| ရ | ya | OK | |
| ရာ | yar | OK | |
| ရား | yar | OK | |
| ရီ | yi | OK | |
| ရူး | yu | OK | |
| ရေ | yay | OK | |
| ရေး | yay | OK | |
| ရဲ | yal | OK | |
| ရော | yaw | OK | |
| ရို | yo | OK | |
| ရိုး | yo | OK | |
| ရက် | yet | OK | |
| ရင် | yin | OK | |
| ရန် | yan | OK | |
| ရုံ | yone | OK | |
| ရောက် | yauk | OK | |
| ရောင်း | yaung | OK | |
| ရိုက် | yite | OK | |
| ရွာ | ywar | OK | |
| ရွေး | yway | OK | |
| ရှိ | shi | OK | |
| ရှင် | shin | OK | |
| ရှာ | shar | OK | |
| ရှေ့ | shay | OK | |
| ရှည် | shay | OK | Override: ◌ည် said "ay" here (the parts give "shi"). |
| ရှက် | shet | OK | |
| ရွှေ | shway | OK | |
| ယ | ya | OK | |
| ယူ | yu | OK | |
| ယောက် | yauk | OK | |
| ယုံ | yone | OK | |
| လ | la | OK | |
| လာ | lar | OK | |
| လား | lar | OK | |
| လု | lu | OK | |
| လူ | lu | OK | |
| လေ | lay | OK | |
| လေး | lay | OK | |
| လဲ | lal | OK | |
| လည် | lal | OK | Override: ◌ည် said "al" here (the parts give "li"). |
| လို | lo | OK | |
| လက် | let | OK | |
| လင်း | lin | OK | |
| လတ် | lat | OK | |
| လန့် | lan | OK | |
| လမ်း | lan | OK | |
| လုပ် | lote | OK | |
| လုံး | lone | OK | |
| လောက် | lauk | OK | |
| လောင်း | laung | OK | |
| လိုက် | lite | OK | |
| လိုင်း | laing | OK | |
| လွန် | lun | OK | |
| လွတ် | lut | OK | |
| လှ | hla | OK | |
| ဝ | wa | OK | |
| ဝါ | war | OK | |
| ဝေ | way | OK | |
| ဝယ် | wal | OK | |
| ဝင် | win | OK | |
| ဝမ်း | wan | OK | |
| ဝတ် | wat | OK | |
| ဝိုင်း | waing | OK | |
| သ | tha | OK | |
| သာ | thar | OK | |
| သား | thar | OK | |
| သိ | thi | OK | |
| သီ | thi | OK | |
| သူ | thu | OK | |
| သေ | thay | OK | |
| သေး | thay | OK | |
| သဲ | thal | OK | |
| သော | thaw | OK | |
| သို | tho | OK | |
| သက် | thet | OK | |
| သင် | thin | OK | |
| သစ် | thit | OK | |
| သတ် | that | OK | |
| သန့် | than | OK | |
| သိမ်း | thein | OK | |
| သုံး | thone | OK | |
| သောက် | thauk | OK | |
| သွား | thwar | OK | |
| သွင်း | thwin | OK | |
| ဟ | ha | OK | |
| ဟာ | har | OK | |
| ဟို | ho | OK | |
| ဟုတ် | hote | OK | |
| ဟင်း | hin | OK | |
| ဟန် | han | OK | |
| ဟောင်း | haung | OK | |
| အ | a | OK | |
| အာ | ar | OK | |
| အူ | u | OK | |
| အေး | ay | OK | |
| အဲ | al | OK | |
| အော် | aw | OK | |
| အို | o | OK | |
| အင်း | in | OK | |
| အစ် | it | OK | |
| အိတ် | eik | OK | |
| အိပ် | eik | OK | |
| အိမ် | ein | OK | |
| အုပ် | ote | OK | |
| အောက် | auk | OK | |
| အောင် | aung | OK | |
| ဥ | u | OK | Independent vowel. |
| ဦး | u | OK | Independent vowel. |
| ဦ | u | NEEDS REVIEW | Independent vowel (အဆောက်အဦ). |
| ဣ | i | NEEDS REVIEW | Independent vowel. |
| ဥက် | oak | NEEDS REVIEW | (ဥက္ကဋ္ဌ, ဥက္ကာ). |
| ဥစ် | oat | NEEDS REVIEW | (ဥစ္စာ). |
| ဥမ် | ohn | OK | (ဥမ္မာ = Ohnmar). |
| ဧည့် | al | OK | Same vowel as ◌ဲ and ◌ယ် (ဧည့်သည်); typed ae, eh, e are variants. |
| ရာဇ် | yit | NEEDS REVIEW | Pali final, not a loanword (သက္ကရာဇ်). |
| ဧ | ay | OK | Independent vowel. |
| ဤ | i | OK | Independent vowel. |
| ဩ | aw | OK | Independent vowel. |
| ၏ | i | OK | Unsure: formal possessive. |
| ဪ | aw | OK | Independent vowel. |
| ၍ | yway | OK | Unsure: symbol, said "ywe". |
| ၌ | hnite | OK | Unsure: symbol, said "hnaik". |

## Word exceptions

Whole words whose key does not follow the tables above. Used by the Python romanizer.

| Myanmar | Key | Status | Note |
| --- | --- | --- | --- |
| ဘုရား | phayar | OK | Unsure: Facebook spelling; the tables would give "buyar". |
| အစ်ကို | ako | OK | Unsure: said "a ko"; the tables would give "itko". |
| အစ်မ | ama | OK | Unsure: said "a ma"; the tables would give "itma". |
| ၎င်း | lagaung | OK | Unsure: symbol ၎, said "la gaung". |
| ကျွန်ုပ် | kyunote | OK | Unsure: contraction (န် also starts the next syllable). |
| ယောက်ျား | yaukkyar | OK | Unsure: contraction (က် also starts the next syllable). |
