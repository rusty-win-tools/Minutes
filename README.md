![Rusty Minutes](docs/images/banner.svg)

# Minutes

Turn a local transcript into reviewed meeting minutes and editable follow-up drafts. Suggestions come from offline English rules, with the original wording and source location alongside each item. **Minutes never sends messages.**

[Download Minutes for Windows](https://github.com/rusty-win-tools/Minutes/releases/latest) · Choose x64 or ARM64, extract the archive and run `Minutes.exe`.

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

No accounts, uploads or automatic transcript saves. Only appearance preferences and a session lock are stored under `%LOCALAPPDATA%\Minutes`. Work stays in memory unless you save, export or copy it. Save sensitive workspaces only to trusted storage; clipboard history and sync are controlled by Windows.

| Shortcut | Action |
| --- | --- |
| Ctrl+O | Open transcript or workspace |
| Ctrl+Enter | Analyze pasted text or include the selected review item |
| Ctrl+F | Find in the transcript |
| Ctrl+S | Save a new workspace |
| Ctrl+E | Preview the minutes |
| Ctrl+B | Toggle the sidebar |

## Build and test

Use current stable Rust for Windows MSVC, Visual Studio C++ Build Tools and a Windows SDK including the resource compiler. The app uses the vendored native `pulse_ui` (eframe/egui), `rfd` file dialogs, Rust `regex` and `serde`/`serde_json` for workspaces. Cargo fetches build dependencies as needed.

```powershell
cargo fmt --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
```

For ARM64 cross-builds, install the corresponding Rust and MSVC targets and run `.\release.ps1 -Architecture arm64`. Tests use synthetic transcripts and cover timestamps, speakers, rule limitations, review state, per-person drafts and workspace round trips.
