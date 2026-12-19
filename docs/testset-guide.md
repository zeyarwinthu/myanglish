# Test set guide

For friends who help collect Myanglish sentences. Send them this page and
`data/testset-template.csv`. To import what comes back, see "Test set" in `tools/README.md`.

**Maintainers:** the sentences people send back are private and are NOT in the public
repository. Keep the files in `data/private/` and import them from there: `data/private/`
and `data/testset.tsv` are git-ignored. Never commit real sentences, and never copy them into
tests, docs or issues.

## English

Thank you for helping. We are building a keyboard that turns Myanglish (Burmese typed in
English letters) into Myanmar script. To test it, we need sentences typed the way people
really type.

1. Open `testset-template.csv` in Excel or Google Sheets. It has three columns: `myanglish`,
   `myanmar` and `topic`. Delete the five example rows first.
2. Write one sentence per row.
3. `myanglish`: type the sentence the way you type on Messenger. Don't fix your spelling:
   there is no right spelling, and your own way is what we need.
4. `myanmar`: the same sentence in Myanmar script, in Unicode (not Zawgyi). If you are not
   sure which one your keyboard uses, send a few rows and we will check.
5. `topic`: `chat`, `work`, `news`, `names` (people and places) or `other`. Please mix
   topics.
6. About 20 sentences is a great start; more are welcome.
7. Don't include passwords, phone numbers or other people's private messages.
8. Save the file as CSV UTF-8 (Excel: File > Save As > CSV UTF-8; Google Sheets: File >
   Download > CSV) and send it back.

**Permission:** may we use your sentences to test and improve the Myanglish keyboard? We
keep them private and don't publish them. The keyboard's code is public on GitHub, but your
sentences are not part of it. Please say yes when you send the file.

## မြန်မာလို

> **NEEDS REVIEW:** this Burmese text is a draft and has not been checked yet.

ကူညီပေးတဲ့အတွက် ကျေးဇူးတင်ပါတယ်။ Myanglish (အင်္ဂလိပ်စာလုံးနဲ့ ရိုက်တဲ့ မြန်မာစာ) ကို
မြန်မာစာအဖြစ် ပြောင်းပေးတဲ့ ကီးဘုတ်တစ်ခု လုပ်နေပါတယ်။ စမ်းသပ်ဖို့အတွက် လူတွေ တကယ်ရိုက်တဲ့အတိုင်း
ရိုက်ထားတဲ့ ဝါကျတွေ လိုအပ်ပါတယ်။

1. `testset-template.csv` ကို Excel ဒါမှမဟုတ် Google Sheets နဲ့ ဖွင့်ပါ။ ကော်လံ သုံးခု ရှိပါတယ်။
   `myanglish`၊ `myanmar` နဲ့ `topic` ပါ။ နမူနာ ငါးကြောင်းကို အရင်ဖျက်ပါ။
2. တစ်ကြောင်းမှာ ဝါကျ တစ်ကြောင်းစီ ရေးပါ။
3. `myanglish`: Messenger မှာ ရိုက်သလို ရိုက်ပါ။ စာလုံးပေါင်းကို မပြင်ပါနဲ့။ မှန်တဲ့ စာလုံးပေါင်းဆိုတာ
   မရှိပါဘူး၊ ကိုယ်ရိုက်နေကျ ပုံစံအတိုင်းပဲ လိုချင်ပါတယ်။
4. `myanmar`: အဲဒီဝါကျကိုပဲ မြန်မာစာနဲ့ ရေးပါ။ ယူနီကုဒ် (Unicode) နဲ့ ရေးပါ၊ ဇော်ဂျီ (Zawgyi)
   မဟုတ်ရပါ။ ကိုယ့်ကီးဘုတ်က ဘယ်ဟာလဲ မသေချာရင် နည်းနည်း ရေးပြီး ပို့ကြည့်ပါ၊ စစ်ပေးပါမယ်။
5. `topic`: `chat`၊ `work`၊ `news`၊ `names` (လူနာမည်၊ နေရာနာမည်) ဒါမှမဟုတ် `other`။ အကြောင်းအရာ
   မျိုးစုံ ရောရေးပေးပါ။
6. ဝါကျ ၂၀ လောက်ဆိုရင် အရမ်းကောင်းပါပြီ၊ ပိုရေးရင်လည်း ပိုကောင်းပါတယ်။
7. စကားဝှက်၊ ဖုန်းနံပါတ်နဲ့ တခြားသူတွေရဲ့ ကိုယ်ပိုင်စာတွေ မထည့်ပါနဲ့။
8. ဖိုင်ကို CSV UTF-8 အဖြစ် သိမ်းပြီး ပြန်ပို့ပေးပါ။ (Excel: File > Save As > CSV UTF-8၊
   Google Sheets: File > Download > CSV)

**ခွင့်ပြုချက်:** ဒီဝါကျတွေကို Myanglish ကီးဘုတ် စမ်းသပ်ဖို့နဲ့ ပိုကောင်းအောင် လုပ်ဖို့ သုံးခွင့်
ပြုပါသလား။ ဝါကျတွေကို လျှို့ဝှက်ထားပြီး အများကို မထုတ်ပြန်ပါဘူး။ ကီးဘုတ်ရဲ့ ကုဒ်ကို GitHub မှာ
အများကြည့်နိုင်အောင် တင်ထားပေမယ့် ဝါကျတွေကို အဲဒီမှာ မထည့်ပါဘူး။ ဖိုင်ပို့တဲ့အခါ ခွင့်ပြုကြောင်း
ပြောပေးပါ။
