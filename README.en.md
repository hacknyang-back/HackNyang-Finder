# HackNyang Finder

Press a hotkey, type two or three letters, and the file is there. Press Enter to open it. A Windows app that never sends file names or contents anywhere. The app itself is in Korean. · [한국어](README.md)

![Results for "도커" matched by name and by text inside documents](docs/images/find.png)

## What it does

- **Find by name.** Korean initials (`ㄷㅋ`), initials mixed with words, and words typed with the wrong keyboard layout (`ehzj` for 도커) all work. Word order and spacing do not matter.
- **Find by what is written inside.** Reads PPTX, XLSX, DOCX, HWP, HWPX, PDF and plain text, and shows the slide number and surrounding text.
- **Open right away.** Enter opens the file. Drag a result into a mail or chat window.
- **Ready at launch.** The last list is remembered; only changes are checked again.
- **Tidy up, and undo it.** Clear exact duplicates, sort loose files by kind, pick out old installers. Every move is shown first and can be undone later.
- **Expert window.** Duplicate finding, document, image, music and video comparison, and the lesson drawer from earlier versions are all still there.

## Get it

1. Download `HackNyang-Finder-v…-Windows-x64.zip` from the [latest release](https://github.com/hacknyang-back/HackNyang-Finder/releases/latest).
2. Extract everything to a new folder and run `HackNyangFinder.exe`. No installer, no admin rights.
3. Pick the folders to search and press **시작** (Start). Nothing is read before that.

**Windows may show a warning.** The app is not code-signed, so "Windows protected your PC" can appear. That means Windows cannot confirm who made it. Compare the ZIP's SHA-256 with `SHA256SUMS.txt` in the release first, and do not run it if they differ. Do not turn off Windows security features.

```powershell
Get-FileHash .\HackNyang-Finder-v*-Windows-x64.zip
```

## Tidy

![A preview of what stays and what moves to the vault](docs/images/neat.png)

- **Exact duplicates.** Only files whose whole content is identical. One copy always stays, with the reason shown.
- **Sort by kind.** Moves loose files into `문서` (documents), `그림` (pictures), `영상` (videos) and `묶음과 설치 파일` (archives and installers). Names never change.
- **Old installers.** EXE, MSI and ISO files untouched for over 90 days. Nothing is ticked at first.
- **Large files.** Shows files over 1 GB. View only.

Cleared files are not deleted. They move to a `파인더 보관함` (Finder vault) folder on the same drive, so **disk space does not grow yet**. To free space, empty the vault from the app and then empty the Windows Recycle Bin. If the app is killed midway, the next launch offers to continue or undo.

## Keys

| Key | Action |
|---|---|
| Ctrl+Alt+F | Call the finder from anywhere (can be changed) |
| Enter / Ctrl+Enter | Open / show in folder |
| Ctrl+C / Ctrl+Shift+C | Copy file / copy path |
| Tab | More actions |
| Ctrl+1 – 5 | All, documents, pictures, videos, folders |
| F6 / F1 / Esc | Move focus / help / close |

## Safety

- Only the folders you pick are read, and the network is not used. The list is encrypted for your Windows account and stays on this PC. You can erase it in Settings.
- Documents are read one at a time in a separate restricted process. Macros and external links are never opened.
- Private keys, tokens, `.env` files and wallets are found by name only.
- Tidying never overwrites and never deletes permanently. Files that are open or have changed, and folders holding programs or `.git`, are left alone with a reason.
- OneDrive files that are not downloaded are listed by name and are not downloaded by searching.

## Limits

- Old DOC, PPT and XLS files are found by name only. PDFs are read only when they contain real text with usable font information.
- Text inside pictures is not searchable yet. Network drives are not supported. Tidying moves files only within one drive.
- Not tried: Windows 10, plugging external drives in and out, usability tests with several people. The 60-minute soak test and the 32,000-photo run were left out this time.

[Changes](CHANGELOG.md) · [Roadmap](ROADMAP.md) (Korean) · Apache-2.0
