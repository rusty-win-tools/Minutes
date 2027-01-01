<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Minutes: Trace meeting decisions and actions to transcripts"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Minutes</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Minutes/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Minutes/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Minutes/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Minutes/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#from-transcript-to-reviewed-notes">How to use it</a> &middot; <a href="#privacy-and-shortcuts">Shortcuts</a> &middot; <a href="#build-and-test">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Minutes/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

Turn a local transcript into reviewed meeting minutes and editable follow-up drafts. Suggestions come from offline English rules, with the original wording and source location alongside each item. **Minutes never sends messages.**

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Minutes/releases/latest/download/Minutes-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Minutes/releases/latest/download/Minutes-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Minutes/releases/latest/download/Minutes-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Minutes/releases/latest/download/Minutes-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Minutes** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Minutes.exe`. Keep `rusty-minutes-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Minutes.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Minutes-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Minutes/releases/latest/download/SHA256SUMS.txt) from the same release.

## From transcript to reviewed notes

1. **Transcript:** paste dialogue and choose **Analyze text**, or open/drop one text, WebVTT or SRT file. Change the meeting title in the top field. Search for a speaker, timestamp or phrase. Select a turn to inspect its original lines, follow linked items or **Add for review** if the rules missed something.
2. **Review:** filter by state and type. Each suggestion starts pending. Check its cue and **View source** before editing the type, wording, owner or date. Choose a speaker with `…`, type a recipient or leave the owner blank. **Include & next** accepts an item; **Dismiss** excludes it. Use **All states** to revisit decisions. Editing an included item makes it pending again.
3. **Follow-ups:** only included items with an owner generate a draft, grouped by name ignoring case and repeated spaces. Use one person per owner field. Verify names and rewrite first-person quotations as needed. Edit a draft, then copy or export **that person's** text. If approved items change, compare the new draft with your edits and choose **Reset** or **Keep my edited draft** before exporting. An owner with no included items has no active draft.
4. **Export:** preview the included decisions, actions, open questions and date mentions. Optionally omit source excerpts. The minutes still include the source path or pasted-text label, line references and available speakers and timestamps. Unassigned actions stay in the minutes. Pending and dismissed items are omitted. Copy or export a new UTF-8 `.txt` file.
5. **Save workspace** to resume later. Open the new `.minutes` file with **Ctrl+O**. This is a separate, unencrypted JSON snapshot containing the entire normalized transcript, original source label, reviewed and dismissed items, pending suggestions and draft edits, including edits for currently inactive recipients. It does not need the original file. Choose a new name for each save; existing files are never replaced. Text exports do not save the workspace.

## What the rules recognize

- Text files (`.txt`, `.text`, `.md`, `.transcript`) and pasted lines can contain `Speaker: text`, `[00:15] Speaker: text`, `Speaker [00:15]: text`, or speaker/time headers above dialogue. Indented continuation lines are joined. Caption files (`.vtt`, `.srt`) retain cue times, voice tags or speaker labels and original line references. The app strips common caption markup for analysis; **Original lines** shows the source block. Empty or malformed caption blocks are flagged.
- Phrases like “we decided”, “approved” and “we agreed” suggest decisions. “I'll…” suggests the labeled speaker, “Sam will…” a possible named owner, and “we will…” no individual. Task labels, explicit owner markers and shorthand like “Sam to review” also produce candidates. Unknown owners remain blank.
- Questions, unresolved wording and `TBD` are **candidates**, not proof an issue is still open. A nearby explicit answer may be flagged. Check later dialogue and dismiss resolved questions. Literal dates, relative phrases and times are retained without guessing a calendar date, time zone or deadline. Date-only mentions can be reviewed separately.
- These patterns can miss informal speech, split captions, unusual names, other languages and ambiguous wording. They do not infer speaker identity, agreement, intent or whether work was done. Verify each item; use manual additions and corrections. There is no audio transcription, calendar integration, email client or model service.

Input must be UTF-8 or BOM-marked UTF-16. Limits: 8 MiB per transcript and decoded text, 250,000 lines, 100,000 turns, 64 KiB per turn, 50,000 automatic candidates and 64 MiB per saved workspace. Split larger meetings. Analysis and file I/O run in the background.

## Privacy and shortcuts

No accounts, uploads or automatic transcript saves. Appearance preferences, optional update settings and a session lock are stored under `%LOCALAPPDATA%\Rusty\Minutes.WinUI`. Work stays in memory unless you save, export or copy it. Save sensitive workspaces only to trusted storage; clipboard history and sync are controlled by Windows.

| Shortcut | Action |
| --- | --- |
| Ctrl+O | Open transcript or workspace |
| Ctrl+Enter | Analyze pasted text or include the selected review item |
| Ctrl+F | Find in the transcript |
| Ctrl+S | Save a new workspace |
| Ctrl+E | Preview the minutes |
| Ctrl+B | Toggle the sidebar |

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## Worksets and offline guide

Open **Worksets** from the sidebar or press **Ctrl+Alt+J**. Search page names,
saved worksets and the built-in guide. Press Enter to open the first matching page.
Choose **Build**, add pages in the order you use them, rearrange the steps and
save a named workset. Reopen it under **Saved** and choose a step to go there.
Press **Ctrl+Alt+J** again to pick up at the next step. A step changes the view;
it never automatically runs a command. Up to 24 worksets are stored locally in
`worksets.txt` alongside appearance settings.

To reuse inputs, drop them into the app first. **Attach last drop** adds up to
64 local paths to a draft. Saving records the paths in plain text, not the files
or unsaved changes. Review the list and use **Open inputs in this view** to send
it through the normal drop handler. Existing format and item limits still apply.
Removing a workset never removes source files.

From Hub or a shortcut, `Minutes.exe --handoff "C:\Example\input"` routes local
paths through the same import flow at startup. Use supported input types only.

## WinUI 3 and local builds

The Windows downloads use WinUI 3 and a local Rust engine. Settings and
Worksets live in `%LOCALAPPDATA%\Rusty\Minutes.WinUI`, separate from the classic app.

For a framework-dependent build, use the .NET 10 SDK, Windows App Runtime 2, stable Rust
for MSVC, Visual C++ tools and the Windows SDK:

```powershell
dotnet build .\winui\RustyMinutes.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --release --manifest-path .\winui\engine\Cargo.toml
```

Open `Minutes.exe` in the build output. Keep `rusty-minutes-engine.exe` and
the other output files beside it. Press **Ctrl+Alt+J** for Worksets and help.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Build and test

Use current stable Rust for Windows MSVC, Visual Studio C++ Build Tools and a Windows SDK including the resource compiler. The classic app uses the vendored native `pulse_ui` (eframe/egui), `rfd` file dialogs, Rust `regex` and `serde`/`serde_json` for workspaces. Cargo fetches build dependencies as needed.

```powershell
cargo fmt --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
```

For ARM64 cross-builds, install the corresponding Rust and MSVC targets and run `.\release.ps1 -Architecture arm64`. Tests use synthetic transcripts and cover timestamps, speakers, rule limitations, review state, per-person drafts and workspace round trips.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
