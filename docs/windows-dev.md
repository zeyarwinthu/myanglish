# Windows development (TSF prototype)

Status: Phase 2, step 5 (gate open: Notepad and Chrome pass; Word is still to be tested).
The DLL registers a Myanmar keyboard profile. When an app turns it
on, it loads the dictionary named in `config.toml` and takes the keys: the Latin you type
stays in the document as a composition, with a prediction list of Myanmar words under it.
Space is a syllable break: the phrase stays open and converts as a whole, and Enter inserts
word 1 (Shift+Enter inserts the Latin). Tab, Down or Up enter the list, and 1–9 pick from it.
With `space = "convert"` Space works as in the Microsoft Japanese IME instead: the first
Space puts word 1 in the text and closes the list, the second Space opens the list on word
2, and further Spaces step through it; Enter or the next letter insert the word. While you
type, the Latin has a dotted underline; a word
from the list has a thick solid one (the app draws it, so the look can differ by app). If the
focus leaves the word, what is shown is inserted. Punctuation and digits can be set in
`config.toml`.

## What goes where

| Item | Where |
| --- | --- |
| Built DLL | `target\release\myanglish_tsf.dll` |
| Registered copy | `C:\Program Files\Myanglish\dev\myanglish_tsf-<date>-<time>.dll` |
| COM class | `HKLM\SOFTWARE\Classes\CLSID\{DC8BBF17-9153-489E-BEB5-D41A24934781}` |
| TSF profile | `HKLM\SOFTWARE\Microsoft\CTF\TIP\{DC8BBF17-9153-489E-BEB5-D41A24934781}`, language 0x0455 (Myanmar), profile `{25E17D4E-C0F5-4AD7-B3B2-5C72FC434D8D}`, substitute layout US (`04090409`) |
| Logs | `%LOCALAPPDATA%\Myanglish\logs\myanglish-<date>.log` |
| Safety switch | `%LOCALAPPDATA%\Myanglish\disabled` |
| Config | `%APPDATA%\Myanglish\config.toml` |
| Learned words | `%APPDATA%\Myanglish\user.tsv` |
| Dictionary | the folder `dict_path` names, e.g. `data\dict-9c2041bcd833` |

The registered copy loads into every app that uses TSF, elevated apps included, so it lives
in a folder that only an administrator can change.

The logs hold events and errors only (activate, deactivate, dictionary load, mode changes,
register, failures), never typed text. A panic is logged by entry point; its message is logged only when it is a fixed
string, because a formatted message could contain text. Each day's file stops at 1 MB.
Logs from `regsvr32` go to the folder of the user who ran it.

## Keyboard layout under the IME

The profile registers the US layout (`HKL 04090409`, layout `00000409`) as its substitute
layout. Without one, Windows puts Burmese's default layout, Myanmar (Visual order), under the
IME, so every key the IME passes through typed Myanmar letters: "hello test" in Notepad gave
ေနါ္ကာ. With the substitute, passed-through keys (and English mode later) type Latin letters.

The `activate` log line shows the keyboard layout of the app's thread at that moment. After
registering, `cargo test -p windows-tsf -- --ignored` checks that the registered profile
really has the US substitute.

## Config (no admin)

`%APPDATA%\Myanglish\config.toml` says which dictionary to load:

```
dict_path = 'C:\Project\Myanglish\data\dict-9c2041bcd833'
toggle = "shift"
predictions = true
punctuation = "myanmar"
digits = "latin"
space = "syllable"
```

- `dict_path`: the full path of a folder made by `engine-cli build-dict`, in single quotes
  (in double quotes a backslash starts an escape). Without it Myanglish passes every key
  through and the log says `no dictionary in config.toml or from the installer`, unless the
  installer saved a folder in `HKLM\SOFTWARE\Myanglish`, value `Dictionary` (64-bit view, also
  for the 32-bit DLL). `dict_path` wins over it.
- `toggle`: `"shift"` (default) switches Myanmar/English with a Shift tap; `"none"` turns
  that off.
- `predictions`: `true` (default) shows the prediction list while you type; `false` shows
  no list until you step to word 2 (Down, or the second Space with `space = "convert"`).
- `punctuation`: `"myanmar"` (default) turns `.` and `,` into ။ and ၊; `"latin"` types them
  as they are.
- `digits`: `"latin"` (default) types 0–9 as they are; `"myanmar"` types ၀–၉ (number pad
  too). In an open list, 1–9 still pick a word.
- `space`: `"syllable"` (default) makes Space a syllable break inside the phrase, and Enter
  inserts word 1; `"convert"` makes Space show word 1 and then step through the list, and
  Enter insert the Latin while typing (the Microsoft Japanese IME way).

Create it from PowerShell (a UTF-8 BOM is fine):

```
New-Item -ItemType Directory -Force "$env:APPDATA\Myanglish" | Out-Null
Set-Content -Encoding utf8 "$env:APPDATA\Myanglish\config.toml" "dict_path = 'C:\Project\Myanglish\data\dict-9c2041bcd833'"
```

The config is read when an app turns Myanglish on, so after a change switch away and back
(Win+Space) or restart the app. Every app with Myanglish on has the dictionary folder mapped:
never change files in it. Build a new folder, point `dict_path` at it and restart the apps.

On success the log has `dictionary loaded: <n> words in <ms> ms`.

## Keys

A word goes through up to three states:

- **Typing**: the text shows the Latin; the prediction list shows under it with nothing
  highlighted.
- **Word 1**: with `space = "convert"`, after the first Space, the text shows word 1 and the
  list is closed. (With `predictions = false`, Down and Up also lead here.)
- **List**: after Tab/Down/Up while typing (or the second Space with `space = "convert"`),
  the list is open and the text shows the highlighted word.

| Key | Typing | Word 1 | List | Not in a word |
| --- | --- | --- | --- | --- |
| a–z, `'` | go into the word (Shift+letter as lowercase) | insert the word, then start a new one | the same | a–z start a word; `'` is typed as it is |
| Space, Shift+Space | a syllable break: goes into the phrase, which stays open (`space = "convert"`: show word 1, the list closes) | open the list on word 2 | Space: next word; Shift+Space: previous word | typed as they are |
| Down | enters the list on word 1 | opens the list on word 2 | next word | typed as it is |
| Up | enters the list on word 1 | opens the list on the last word | previous word | typed as it is |
| Tab, Shift+Tab | enter the list on word 1 | insert the word, then do their usual job | Tab: next word; Shift+Tab: previous word | typed as they are |
| 1–9 | insert the Latin, then type the digit | insert the word, then type the digit | insert that word from the page | typed as they are |
| Enter | inserts word 1 (`space = "convert"`: inserts the Latin) | inserts the word | inserts the highlighted word | typed as it is |
| Shift+Enter | inserts the Latin | inserts the word | inserts the highlighted word | typed as it is |
| Esc | clears the word | back to the Latin | back to the Latin | typed as it is |
| Backspace | deletes the last letter | back to the Latin minus its last letter | the same | typed as it is |
| Left/Right, Home/End, PageUp/PageDown, Insert, Delete | ignored | ignored | ignored | typed as they are |
| `.` `,` | insert word 1 plus ။ / ၊ | insert the word plus ။ / ၊ | insert the highlighted word plus ။ / ၊ | ။ / ၊ after a Myanmar letter, else `.` `,` |
| Ctrl/Alt shortcuts, other keys | insert the Latin, then do their usual job | insert the word, then do their usual job | the same | typed as they are |
| Shift tap alone | inserts the Latin, switches to English | inserts the word, switches to English | the same | switches Myanmar/English |

Next and previous wrap around: after the last word comes word 1. With `predictions = false`
there is no list while typing, Down and Up show word 1 like Space, and Tab inserts the
Latin and then does its usual job.

With `punctuation = "latin"`, `.` and `,` work like the "other keys" row: inside a word they
insert what is shown, then type `.` or `,`. With `digits = "myanmar"`, 0–9 type ၀–၉: inside
a word they first insert what is shown (the Latin while typing, the word after Space). In an
open list 1–9 still pick, and 0 inserts the highlighted word and then types ၀.

A word that covers only part of the Latin is shown followed by the rest of the Latin; the
rest stays as input after it is inserted (a space right after the word goes with it).

In English mode every key is typed as it is. Password fields, and other fields an app marks
as keyboard-disabled (Chrome, Edge and Firefox do this for passwords), get every key as it
is.

## Candidate window

The list opens under the word, or above it when the word is near the bottom of the screen.
It shows 9 words per page with their numbers. While you type it is the prediction list, with
no row highlighted; after Tab, Down, Up or the second Space a row is highlighted (with a bar
on its left) and that word is the one in the text. The prediction list and the conversion
list hold the same words: the engine gives one ranked list. Dots on the right show the page
when there are more than 9 words. It follows the Windows light/dark mode and accent colour,
and the scaling of the screen the word is on. It never takes the focus and does not react
to the mouse yet. It closes at the first Space, when the word is inserted or cleared, and
when you switch keyboards.

If an app does not say where the word is, the list goes where it was last, or under the
text cursor. If the window cannot be created, the log has `create the candidate window` and
typing works without a list.

If the focus leaves the word (another app, or another box or tab in the same app), what is
shown is inserted and the list closes, as when you switch keyboards. The log then has
`focus left the app: word inserted` or `focus moved to another document: word inserted`.

## Build and test (no admin)

From the repo root:

```
cargo build --release -p windows-tsf
cargo test -p windows-tsf
```

The tests create the COM objects in-process and never touch the registry or the real log
folder.

## Register (admin)

From an Administrator PowerShell in the repo root:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\win\register.ps1
```

It prints `Registered C:\Program Files\Myanglish\dev\myanglish_tsf-<date>-<time>.dll` and
the CLSID. Then, without admin, add the keyboard:

1. Settings > Time & language > Language & region. If Myanmar (Burmese) is not listed, add
   it (Add a language; the optional features are not needed).
2. Myanmar > ... > Language options > Keyboards > Add a keyboard > Myanglish.
3. Switch keyboards with Win+Space.

Check: open Notepad, pick Myanglish with Win+Space, and a line ending in
`activate (version V, client N, keyboard layout ...)` appears in today's log.

## Step 3 test list

The step 3, 4 and 5 lists were written before Space became a syllable break: run them with
`space = "convert"` in `config.toml`. The word lists below are from `data\dict-9c2041bcd833` with no learned picks; words you
pick move up, so the order can change as you test.

In a Notepad window opened after registering, with Myanglish on:

- [ ] `mingalarpar`: the prediction list opens just under the word with no row highlighted
  (မင်္ဂလာပါ is row 1). The text still shows the Latin.
- [ ] Then Space: the text shows မင်္ဂလာပါ and the list closes. Then Enter: it is inserted.
- [ ] `nay` Space: the text shows နေ, no list. Space again: the list opens with row 2 (နေ့)
  highlighted, and the text shows နေ့. Space again: row 3 (နေရာ). Up: back to နေ့. Enter
  inserts it.
- [ ] `nay` Space, then Up: the list opens on the last word, on page 3.
- [ ] `nay` then Space 10 times: the list is on page 2 (word 10 highlighted) and the middle
  one of the three dots on the right is the big one.
- [ ] `nay` Tab: row 1 is highlighted and the text shows နေ. Then 2: နေ့ is inserted and the
  list closes.
- [ ] `nay` then 2 (no Tab): the text gets `nay2`.
- [ ] `nay` Space Space, then Esc: the text shows `nay` and the list is back with no row
  highlighted. Esc again: nothing is left and the list closes.
- [ ] `nay` Space Space, then Backspace: the text shows `na`.
- [ ] `nay` Space, then `par` Space Enter: gives နေပါ.
- [ ] Click on the list while it is open: Notepad keeps the focus and typing goes on.
- [ ] Move Notepad so the line you type on is near the bottom of the screen: the list opens
  above the word.
- [ ] Settings > Personalization > Colors > Choose your mode: switch Light/Dark; the next
  list follows it.
- [ ] `lar`, then Win+Space to another keyboard: `lar` stays in the text and the list closes.
- [ ] Add the line `predictions = false` to `config.toml` and restart Notepad: `nay` shows
  no list; Space shows နေ; Space again opens the list on နေ့. Then remove the line (or set it
  to `true`) and restart Notepad.

Still working from step 2:

- [ ] `tal.` gives တယ်။ and `tin` then Enter gives `tin` (no new line).
- [ ] `kaung` then Ctrl+S leaves `kaung` in the text and opens Save.
- [ ] A Shift tap, then `hello`, gives `hello`; another Shift tap and `par` Space Enter gives
  ပါ. The log has `mode: English` and `mode: Myanmar`.

In Chrome, paste this into the address bar:
`data:text/html,<input type=password oninput="o.value=this.value"> <input id=o>`

- [ ] In the password box, `Ab1` appears as `Ab1` in the second box: no list, no Myanmar.
- [ ] In the second box, `mingalarpar` opens the prediction list under the word; Space Enter
  gives မင်္ဂလာပါ.

## Step 4 test list

In a Notepad window opened after registering, with Myanglish on:

Underline:

- [ ] `mingalarpar`: the Latin has a dotted underline. Space: မင်္ဂလာပါ has a thick solid
  underline. Enter: it is inserted with no underline.
- [ ] `naypar` Space Space: row 2 is highlighted and the text shows နေpar, with နေ solid and
  `par` dotted. Enter: နေ is inserted with no underline, and `par` stays, dotted, with ပါ in
  the list. Space Enter: the line ends in နေပါ.

Focus:

- [ ] `nay` Space, then click on the desktop or another app: နေ stays in Notepad with no
  underline and the list closes. The log has `focus left the app: word inserted`.
- [ ] Open a second Notepad tab (Ctrl+T) and type `nay` Space in it, then click the first
  tab: the list closes. Back in the second tab, နေ is there with no underline. The log has
  `focus moved to another document: word inserted`, unless Notepad ended the word itself
  (then there is no line, which is fine).
- [ ] `nay`, then click somewhere else in the text: `nay` stays where it was with no
  underline, and the list closes.

Settings (with the default config):

- [ ] `tal.` gives တယ်။ and `123` gives `123`.

Then switch to English (Shift tap), add these two lines to `config.toml`, save, and restart
Notepad:

```
punctuation = "latin"
digits = "myanmar"
```

- [ ] `tal` Space `.` gives `တယ်.`, and `tal,` gives `tal,`.
- [ ] `123` gives ၁၂၃, and so does the number pad (Num Lock on). Shift+1 gives `!`.
- [ ] `nay` then 2 gives `nay၂`; `nay` Space 2 gives `နေ၂`.
- [ ] `nay` Tab 2 inserts နေ့ (in the list 1–9 still pick); `nay` Tab 0 gives `နေ၀`.
- [ ] Remove the two lines and restart Notepad: `tal.` gives တယ်။ again.

Still working from step 3:

- [ ] `nay` Space Space Space Up Enter gives နေ့.
- [ ] A Shift tap, then `hello`, gives `hello`; another Shift tap switches back.

In Chrome, paste this into the address bar: `data:text/html,<input> <input>`

- [ ] In the first box, `nay` Space, then click the second box: နေ stays in the first box with
  no underline and the list closes.

## Step 5 test list (Phase 2 gate)

The Phase 2 gate: Myanglish works in Notepad, Word and Chrome without crashes. Run checks 1–11
in each of the three, with only `dict_path` and `space = "convert"` set. In Chrome use a box on
`data:text/html,<input> <input>`. Check 11 needs a line near the bottom of the screen (move
the window down).

1. `mingalarpar`: the prediction list opens just under the word. Space Enter gives
   မင်္ဂလာပါ.
2. `mingalarpar`: the Latin has a dotted underline; after Space the word has a solid one; after
   Enter there is no underline.
3. `nay` Space Space Up Enter gives နေ့.
4. `naypar` Space Space Enter, then Space Enter, gives နေပါ.
5. `kyayzutinpartal.` gives ကျေးဇူးတင်ပါတယ်။.
6. `nay` Backspace gives `na` (still a word); Esc clears it.
7. Ctrl+Z right after inserting a word: the word goes away and the text before it is
   unchanged. Note how many Ctrl+Z it takes.
8. `nay` Space, then Ctrl+A: နေ is inserted, then everything is selected.
9. `nay` Space, then click somewhere else in the text: နေ stays, with no list and no
   underline.
10. A Shift tap, `hello`, another Shift tap, then `par` Space Enter, gives `helloပါ`.
11. On a line near the bottom of the screen, `nay`: the list opens above the word.

Word only:

- W1. Insert > Table, then in a cell `mingalarpar` Space Enter: the word goes into the cell
  and the list opens under it.
- W2. View > Zoom 200%: `nay` opens the list just under the word.

Chrome only:

- C1. Rich text box: paste
  `data:text/html,<div contenteditable style="border:1px solid;min-height:5em"></div>`
  into the address bar, click in the box, `mingalarpar` Space Enter gives မင်္ဂလာပါ.
- C2. Address bar: `mingalarpar` Space Enter puts မင်္ဂလာပါ in the address bar and does not
  search yet; a second Enter searches.
- C3. Password box (`data:text/html,<input type=password oninput="o.value=this.value"> <input id=o>`):
  `Ab1` appears as `Ab1` in the second box, with no list.

Results (✓ = as expected; otherwise a short note):

| Check | Notepad | Word | Chrome |
| --- | --- | --- | --- |
| 1 Prediction list, Space Enter | ✓ | | ✓ |
| 2 Underlines | ✓ | | ✓ |
| 3 List: Space Space Up Enter | ✓ | | ✓ |
| 4 Part word | ✓ | | ✓ |
| 5 Sentence with ။ | ✓ | | ✓ |
| 6 Backspace, Esc | ✓ | | ✓ |
| 7 Ctrl+Z | ✓ | | ✓ |
| 8 Ctrl+A mid-word | ✓ | | ✓ |
| 9 Click elsewhere mid-word | ✓ | | ✓ |
| 10 Shift tap | ✓ | | ✓ |
| 11 List above the word | ✓ | | ✓ |
| W1 Table cell | - | | - |
| W2 Zoom 200% | - | | - |
| C1 Rich text box | - | - | ✓ |
| C2 Address bar | - | - | ✓ |
| C3 Password box | - | - | ✓ |
| No crash; no `panic` in the log | ✓ | | ✓ |

Gate result: open. Notepad and Chrome pass every check (2026-12-19, build
`myanglish_tsf-20261219-152855.dll`; the log has no panic or error). Word is still to be
tested: desktop Word is not installed on the dev laptop yet.

Before testing in an app that was open when a new build was registered, quit it fully: a
running app keeps the DLL copy it loaded first. Chrome keeps running after its windows close
(use ⋮ > Exit, and check that `Get-Process chrome` lists nothing). A first try of C2 in a
Chrome that still had the step 2 build searched at the first Enter; after a full restart it
passed.

## Alpha test list (installer)

For a tester's PC, best one that never had Myanglish, on Windows 10 and on Windows 11. Follow
`docs/install.md` and note where it does not match the screen.

Install:

- [ ] Download the installer in a browser. Write down each warning. **More info > Run anyway**
  starts it.
- [ ] The installer shows no error and does not ask for a restart.
- [ ] Add Burmese in Settings. Is Myanglish already under Keyboards, or did it need **Add a
  keyboard**?

Type (`mingalarpar` Enter gives မင်္ဂလာပါ, `nay kaung lar` Enter gives နေကောင်းလား):

- [ ] Notepad. Today's log has `activate (version 0.1.0-alpha, ...)`, `dictionary loaded` and no
  error.
- [ ] A 32-bit app: `C:\Windows\SysWOW64\charmap.exe`, in **Characters to copy**. It can show
  boxes (its font); copy the text to Notepad to check it.
- [ ] Word, Chrome, Messenger, Viber and Telegram, those the tester has.
- [ ] A password box gets plain letters and shows no list.
- [ ] A Shift tap switches to English, another one switches back.
- [ ] **Turn Myanglish off** in the Start menu, restart the app: plain letters. **Turn Myanglish
  on**, restart the app: Myanmar again.

Uninstall and install again:

- [ ] Uninstall and answer **Yes** (keep). Restart if it asks. `C:\Program Files\Myanglish` is
  gone and `%APPDATA%\Myanglish\user.tsv` is still there.
- [ ] Install again: a word picked before is still higher in the list.
- [ ] Uninstall and answer **No**: `user.tsv` and `config.toml` are gone too.
- [ ] Update (from the second version on): install the newer version over the older one. No
  restart, the log shows the new version, and the old DLLs and dictionary folder are gone.

After an uninstall that asked for a restart, restart before installing again: Windows deletes
the files that were in use at the restart, the newly installed ones included.

Results: on the dev PC (Windows 11, 2026-12-23) everything passed except what was not tested:
the browser download, Word, Messenger, Viber, Telegram, the answer **No** and the update.

## Dev loop

1. `cargo build --release -p windows-tsf`
2. Run `register.ps1` again (admin). Windows will not overwrite a DLL that an app has
   loaded, so each run copies the DLL under a new name and points the registration at it.
3. Restart the test apps. Apps that are still running keep the old copy; the script deletes
   old copies that no app has loaded and lists the rest.

## Unregister (admin)

This is for the dev copy; uninstall an installed version in Settings > Apps. Remove Myanglish
from Settings > Keyboards first if you can (Remove can be grey; then skip it). From an
Administrator PowerShell in the repo root:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\win\unregister.ps1
```

It prints `Unregistered <path>` and deletes the copies no app has loaded. If the DLL is
missing or `regsvr32 /u` fails, it says so; run it again with `-Force` to remove both
registry keys from the table above directly.

## Recovery

If typing breaks or an app misbehaves while Myanglish is on, go down this list and stop at
the first step that works.

1. **Safety switch (no admin).** Create the file below. The next time an app turns
   Myanglish on (switch away and back, or restart the app), it loads but does nothing.
   Delete the file to turn it back on.
   ```
   New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Myanglish" | Out-Null
   New-Item -ItemType File "$env:LOCALAPPDATA\Myanglish\disabled"
   ```
   To undo: `Remove-Item "$env:LOCALAPPDATA\Myanglish\disabled"`
2. **Another keyboard.** Win+Space (or the language button on the taskbar) to your usual
   keyboard. If Myanglish keeps coming back, remove it in Settings > Keyboards. If Remove is
   grey there, remove Burmese from the language list and add it again.
3. **Unregister (admin).** As above. If the taskbar or Settings will not open, press
   Ctrl+Alt+Del > Task Manager > Run new task, type `powershell`, tick "Create this task
   with administrative privileges", then `cd C:\Project\Myanglish` and run the command.
4. **Sign out and back in** (Ctrl+Alt+Del > Sign out). This unloads the DLL from every app,
   Explorer and the taskbar included.
5. **Safe Mode.** Settings > System > Recovery > Advanced startup > Restart now, then
   Troubleshoot > Advanced options > Startup Settings > Restart, and press 4. Delete the
   folder `C:\Program Files\Myanglish\dev` and restart normally: Windows skips a text
   service whose DLL is missing. Then run `unregister.ps1 -Force` (admin) to remove the
   registry keys. If Settings will not open, hold Shift while you click Restart on the
   sign-in screen to reach the same menu.
