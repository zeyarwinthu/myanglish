# Install Myanglish on Windows

[မြန်မာဘာသာ](#burmese)

Myanglish is a Windows keyboard. You type Burmese in Latin letters, the way people do in
chats, and it writes Myanmar Unicode text.

This is a test version (alpha) for friends. It can have bugs, so please report what goes
wrong.

## What you need

- Windows 10 or 11, 64-bit. It does not install on PCs with an ARM processor (such as
  Snapdragon).
- Permission to install programs (administrator).

## 1. Install

1. Open the [Releases page](https://github.com/zeyarwinthu/myanglish/releases) and download
   `Myanglish-Setup-<version>.exe`. Download it only from there. If the browser warns that
   the file is not commonly downloaded, choose **Keep**.
2. Open the file. If **Windows protected your PC** appears, choose **More info**, then
   **Run anyway**.
3. When Windows asks for permission, choose **Yes**. It says **Unknown publisher**.
4. Click through the installer. On the last page, leave **Open the Windows language settings
   to add the keyboard** ticked.

Windows shows these warnings because this test version is not signed yet. See the
[Code signing policy](../CODE_SIGNING_POLICY.md).

## 2. Add the keyboard

1. In **Settings > Time & language > Language & region**, look for **Burmese**. If it is not
   there, choose **Add a language**, search for `Burmese` and install it. You do not need
   the optional features.
2. Next to **Burmese**, choose **⋯ > Language options**.
3. If **Myanglish** is not listed under **Keyboards**, choose **Add a keyboard >
   Myanglish**.
4. Restart the apps you want to type in.

On Windows 10 the names are a little different: **Settings > Time & Language > Language**,
then **Burmese > Options > Add a keyboard**.

## 3. Type

Press **Win+Space** until Myanglish is selected. Type a word or a whole phrase, with or
without spaces, and press **Enter**.

| Type | Enter gives |
| --- | --- |
| `mingalarpar` | မင်္ဂလာပါ |
| `nay kaung lar` | နေကောင်းလား |
| `htamin sar pyi pyi lar` | ထမင်းစားပြီးပြီလား |
| `kyay zu tin par tal` | ကျေးဇူးတင်ပါတယ် |

If the first word in the list is not the one you want, press **Tab** and pick another.
Myanglish remembers your picks and moves them up.

| Key | What it does |
| --- | --- |
| Enter | Inserts the first word, or the highlighted one |
| Tab, ↓, ↑ | Move into the list and through it |
| 1–9 | Insert that word (after Tab or ↓) |
| `.` and `,` | Insert the word with ။ or ၊ |
| Shift+Enter | Keeps the Latin letters (after Tab or ↓, it inserts the word) |
| Esc | Clears what you typed (after Tab or ↓, goes back to the letters) |
| Shift (tap it alone) | Switches between Myanmar and English |

## If something goes wrong

- **It types plain letters.** Tap **Shift** once: you may be in English mode. If that does not
  help, open **Turn Myanglish on** in the Start menu and restart the app.
- **Myanglish is not in Win+Space.** Do part 2 again.
- **You see boxes instead of letters.** The font of that app has no Myanmar letters. The text
  itself is fine: copy it to Notepad to check.
- **An app misbehaves.** Open **Turn Myanglish off** in the Start menu and restart the app.
  Then please report it.

## Report a wrong word or a problem

Open **Report a Myanglish problem** in the Start menu, or go to
[the report page](https://github.com/zeyarwinthu/myanglish/issues/new/choose). Tell us what
you typed, what you got and what you wanted.

Reports on GitHub are public, so do not put private messages, names or phone numbers in them.
You need a free GitHub account. If you do not have one, email the same three things to
[hello@zeyoapp.com](mailto:hello@zeyoapp.com?subject=Myanglish).

## Uninstall

1. Open **Settings > Apps > Installed apps**, find **Myanglish** and choose **⋯ >
   Uninstall**.
2. It asks whether to keep the words Myanglish learned from you. Choose **Yes** if you plan
   to install it again.
3. If it asks you to restart Windows, do that before you install Myanglish again.

## Privacy

- What you type stays on your PC. Myanglish has no internet code, no accounts and no
  tracking.
- To rank your words higher next time, it counts the words you pick in one file on your PC:
  `%APPDATA%\Myanglish\user.tsv`. You can delete it at any time.
- Its log (`%LOCALAPPDATA%\Myanglish\logs`) records events and errors, never what you type.
- Nothing is sent when you open **Report a Myanglish problem**. It only opens the web page.

<a id="burmese"></a>

# Windows မှာ Myanglish ထည့်သွင်းနည်း

> Draft: this Burmese text still needs a review.

Myanglish ဆိုတာ Windows အတွက် ကီးဘုတ်တစ်ခုပါ။ ချက်တင်မှာ ရိုက်သလို မြန်မာစကားကို
အင်္ဂလိပ်အက္ခရာနဲ့ ရိုက်လိုက်ရင် မြန်မာယူနီကုဒ်စာ ပြောင်းပေးပါတယ်။

ဒါက သူငယ်ချင်းတွေအတွက် စမ်းသပ်ဗားရှင်း (alpha) ပါ။ အမှားတွေ ရှိနိုင်သေးတာကြောင့် အမှားတွေ့ရင်
ပြောပြပေးပါ။

## ဘာတွေလိုလဲ

- Windows 10 ဒါမှမဟုတ် Windows 11 (64-bit)။ ARM ပရိုဆက်ဆာသုံးတဲ့ ကွန်ပျူတာ (ဥပမာ
  Snapdragon) မှာ ထည့်သွင်းလို့ မရသေးပါ။
- ပရိုဂရမ် ထည့်သွင်းခွင့် (administrator)။

## ၁။ ထည့်သွင်းပါ

1. [Releases စာမျက်နှာ](https://github.com/zeyarwinthu/myanglish/releases) ကို ဖွင့်ပြီး
   `Myanglish-Setup-<version>.exe` ကို ဒေါင်းလုဒ်လုပ်ပါ။ အဲဒီစာမျက်နှာကပဲ ဒေါင်းလုဒ်လုပ်ပါ။
   ဘရောက်ဇာက သတိပေးရင် **Keep** ကို ရွေးပါ။
2. ဖိုင်ကို ဖွင့်ပါ။ **Windows protected your PC** လို့ ပေါ်လာရင် **More info** ကို နှိပ်ပြီး
   **Run anyway** ကို ရွေးပါ။
3. Windows က ခွင့်ပြုချက်တောင်းရင် **Yes** ကို ရွေးပါ။ **Unknown publisher** လို့ ပြပါလိမ့်မယ်။
4. ညွှန်ပြတဲ့အတိုင်း ဆက်သွားပါ။ နောက်ဆုံးစာမျက်နှာမှာ **Open the Windows language settings to
   add the keyboard** ကို အမှန်ခြစ် မဖြုတ်ပါနဲ့။

ဒီစမ်းသပ်ဗားရှင်းကို ဒစ်ဂျစ်တယ်လက်မှတ် မထိုးရသေးလို့ Windows က သတိပေးတာပါ။
[Code signing policy](../CODE_SIGNING_POLICY.md) (အင်္ဂလိပ်လို) ကို ကြည့်ပါ။

## ၂။ ကီးဘုတ်ကို ထည့်ပါ

1. **Settings > Time & language > Language & region** မှာ **Burmese** ကို ရှာပါ။ မရှိသေးရင်
   **Add a language** ကို နှိပ်ပြီး `Burmese` လို့ ရှာကာ ထည့်သွင်းပါ။ အပိုဆောင်း feature တွေ
   မလိုပါ။
2. **Burmese** ဘေးက **⋯ > Language options** ကို ရွေးပါ။
3. **Keyboards** အောက်မှာ **Myanglish** မရှိရင် **Add a keyboard > Myanglish** ကို ရွေးပါ။
4. စာရိုက်မယ့် app တွေကို ပိတ်ပြီး ပြန်ဖွင့်ပါ။

Windows 10 မှာ နာမည်တွေ နည်းနည်း ကွာပါတယ်။ **Settings > Time & Language > Language** ကို
သွားပြီး **Burmese > Options > Add a keyboard** ကို ရွေးပါ။

## ၃။ စာရိုက်ပါ

Myanglish ကို ရောက်တဲ့အထိ **Win+Space** ကို နှိပ်ပါ။ စကားလုံး ဒါမှမဟုတ် စာကြောင်းတစ်ကြောင်းလုံးကို
ရိုက်ပြီး **Enter** ကို နှိပ်ပါ။ နေရာလွတ် ခြားလည်းရ၊ မခြားလည်း ရပါတယ်။

| ရိုက်ရန် | Enter နှိပ်ရင် ရတာ |
| --- | --- |
| `mingalarpar` | မင်္ဂလာပါ |
| `nay kaung lar` | နေကောင်းလား |
| `htamin sar pyi pyi lar` | ထမင်းစားပြီးပြီလား |
| `kyay zu tin par tal` | ကျေးဇူးတင်ပါတယ် |

စာရင်းထဲက ပထမဆုံးစကားလုံးက လိုချင်တာ မဟုတ်ရင် **Tab** ကို နှိပ်ပြီး တခြားတစ်ခုကို ရွေးပါ။
Myanglish က ရွေးခဲ့တာတွေကို မှတ်ထားပြီး နောက်တစ်ခါ အပေါ်မှာ ပြပေးပါတယ်။

| ခလုတ် | ဘာလုပ်လဲ |
| --- | --- |
| Enter | ပထမဆုံးစကားလုံး ဒါမှမဟုတ် ရွေးထားတဲ့ စကားလုံးကို ထည့်တယ် |
| Tab, ↓, ↑ | စာရင်းထဲကို ဝင်ပြီး ရွှေ့တယ် |
| 1–9 | အဲဒီနံပါတ်က စကားလုံးကို ထည့်တယ် (Tab ဒါမှမဟုတ် ↓ နှိပ်ပြီးမှ) |
| `.` နဲ့ `,` | စကားလုံးကို ။ ဒါမှမဟုတ် ၊ နဲ့အတူ ထည့်တယ် |
| Shift+Enter | အင်္ဂလိပ်အက္ခရာအတိုင်း ထားတယ် (Tab ဒါမှမဟုတ် ↓ နှိပ်ပြီးရင် စကားလုံးကို ထည့်တယ်) |
| Esc | ရိုက်ထားတာကို ဖျက်တယ် (Tab ဒါမှမဟုတ် ↓ နှိပ်ပြီးရင် အက္ခရာတွေကို ပြန်ပြတယ်) |
| Shift (တစ်ခုတည်း တစ်ချက်နှိပ်) | မြန်မာနဲ့ အင်္ဂလိပ် ပြောင်းတယ် |

## အဆင်မပြေရင်

- **အင်္ဂလိပ်အက္ခရာပဲ ထွက်နေရင်**: **Shift** ကို တစ်ချက်နှိပ်ပါ။ အင်္ဂလိပ်မုဒ် ဖြစ်နေနိုင်ပါတယ်။
  မရသေးရင် Start menu က **Turn Myanglish on** ကို ဖွင့်ပြီး app ကို ပိတ်ပြီး ပြန်ဖွင့်ပါ။
- **Win+Space မှာ Myanglish မပေါ်ရင်**: အပိုင်း ၂ ကို ပြန်လုပ်ပါ။
- **စာလုံးအစား လေးထောင့်ကွက်တွေ ပေါ်ရင်**: အဲဒီ app ရဲ့ ဖောင့်မှာ မြန်မာစာလုံး မပါလို့ပါ။
  စာက မမှားပါဘူး။ Notepad ထဲ ကူးထည့်ပြီး စစ်ကြည့်နိုင်ပါတယ်။
- **App တစ်ခုခု ပုံမှန်အလုပ်မလုပ်ရင်**: Start menu က **Turn Myanglish off** ကို ဖွင့်ပြီး app ကို
  ပိတ်ပြီး ပြန်ဖွင့်ပါ။ ပြီးရင် ပြောပြပေးပါ။

## စကားလုံးမှားတာ ဒါမှမဟုတ် ပြဿနာကို ပြောပြပါ

Start menu က **Report a Myanglish problem** ကို ဖွင့်ပါ၊ ဒါမှမဟုတ်
[ဒီစာမျက်နှာ](https://github.com/zeyarwinthu/myanglish/issues/new/choose) ကို သွားပါ။
ဘာရိုက်ခဲ့လဲ၊ ဘာထွက်လာလဲ၊ ဘာလိုချင်တာလဲ ရေးပေးပါ။

GitHub မှာ ရေးသမျှကို လူတိုင်း မြင်ရပါတယ်။ ကိုယ်ရေးကိုယ်တာစာ၊ နာမည်၊ ဖုန်းနံပါတ်တွေ မထည့်ပါနဲ့။
GitHub အကောင့် (အခမဲ့) လိုပါတယ်။ အကောင့် မရှိရင် အဲဒီသုံးချက်ကို
[hello@zeyoapp.com](mailto:hello@zeyoapp.com?subject=Myanglish) ကို အီးမေးလ် ပို့ပါ။

## ပြန်ဖြုတ်နည်း

1. **Settings > Apps > Installed apps** မှာ **Myanglish** ကို ရှာပြီး **⋯ > Uninstall** ကို
   ရွေးပါ။
2. Myanglish မှတ်ထားတဲ့ စကားလုံးတွေကို သိမ်းထားမလား မေးပါလိမ့်မယ်။ နောက်မှ ပြန်ထည့်သွင်းဖို့
   ရှိရင် **Yes** ကို ရွေးပါ။
3. Windows ကို restart လုပ်ခိုင်းရင် Myanglish ကို ပြန်မထည့်သွင်းခင် အရင် restart လုပ်ပါ။

## ကိုယ်ရေးအချက်အလက်

- ရိုက်သမျှက သင့်ကွန်ပျူတာထဲမှာပဲ ရှိပါတယ်။ Myanglish က အင်တာနက် မသုံးပါ၊ အကောင့် မလိုပါ၊
  ခြေရာမခံပါ။
- နောက်တစ်ခါ ပိုမှန်အောင် ရွေးခဲ့တဲ့ စကားလုံးတွေကို သင့်ကွန်ပျူတာထဲက ဖိုင်တစ်ခုမှာ မှတ်ထားပါတယ်:
  `%APPDATA%\Myanglish\user.tsv`။ အချိန်မရွေး ဖျက်နိုင်ပါတယ်။
- မှတ်တမ်းဖိုင် (`%LOCALAPPDATA%\Myanglish\logs`) မှာ အဖြစ်အပျက်နဲ့ အမှားတွေကိုပဲ မှတ်ပါတယ်။
  ရိုက်တဲ့စာကို ဘယ်တော့မှ မမှတ်ပါ။
- **Report a Myanglish problem** ကို ဖွင့်ရင် ဘာမှ မပို့ပါ။ ဝဘ်စာမျက်နှာကိုပဲ ဖွင့်ပေးပါတယ်။
