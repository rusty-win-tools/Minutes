use crate::{
    analysis::{self, Item, Kind, State},
    transcript::{self, FORMATS, Format, MAX_TEXT, Transcript},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

const MAX_WORKSPACE: usize = 64 * 1024 * 1024;
pub enum Input {
    File(PathBuf),
    Paste(String),
}

pub struct Meeting {
    pub title: String,
    pub transcript: Transcript,
    pub items: Vec<Item>,
    pub edits: BTreeMap<String, Edit>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Edit {
    pub based_on: String,
    pub text: String,
}

pub struct Draft {
    pub key: String,
    pub recipient: String,
    pub generated: String,
    pub items: Vec<usize>,
}

impl Draft {
    pub fn stale(&self, edits: &BTreeMap<String, Edit>) -> bool {
        edits
            .get(&self.key)
            .is_some_and(|edit| edit.based_on != self.generated)
    }

    pub fn body<'a>(&'a self, edits: &'a BTreeMap<String, Edit>) -> &'a str {
        edits
            .get(&self.key)
            .map_or(&self.generated, |edit| &edit.text)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Workspace {
    version: u8,
    origin: String,
    format: Format,
    source_text: String,
    title: String,
    items: Vec<Item>,
    edits: BTreeMap<String, Edit>,
}

impl Workspace {
    pub fn bytes(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self)?;
        ensure!(
            bytes.len() <= MAX_WORKSPACE,
            "Workspace exceeds 64 MiB. Export minutes and individual drafts instead."
        );
        Ok(bytes)
    }

    fn restore(bytes: &[u8]) -> Result<Meeting> {
        let saved: Self = serde_json::from_slice(bytes).context("Invalid Minutes workspace")?;
        ensure!(saved.version == 1, "Unsupported workspace version.");
        let transcript = Transcript::with_format(saved.origin, saved.source_text, saved.format)?;
        for item in &saved.items {
            ensure!(
                !item.quote.is_empty()
                    && transcript
                        .turns
                        .get(item.turn)
                        .is_some_and(|turn| turn.text.contains(&item.quote)),
                "A saved item does not match the embedded transcript."
            );
            ensure!(
                item.state != State::Included || !item.text.trim().is_empty(),
                "An included item is empty."
            );
        }
        Ok(Meeting {
            title: saved.title,
            transcript,
            items: saved.items,
            edits: saved.edits,
        })
    }
}

impl Meeting {
    pub fn load(input: Input, progress: impl Fn(usize, usize) -> bool) -> Result<Self> {
        let (title, transcript) = match input {
            Input::Paste(text) => (
                "Meeting".into(),
                Transcript::parse("Pasted text".into(), text, "")?,
            ),
            Input::File(path) => {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                ensure!(
                    FORMATS.contains(&ext.as_str()),
                    "Choose a TXT, MD, VTT, SRT, TRANSCRIPT or MINUTES file."
                );
                let info = fs::metadata(&path)?;
                ensure!(info.is_file(), "Choose one file, not a folder.");
                if ext == "minutes" {
                    ensure!(
                        info.len() <= MAX_WORKSPACE as u64,
                        "Workspace exceeds 64 MiB."
                    );
                    return Workspace::restore(&fs::read(&path)?);
                }
                ensure!(
                    info.len() <= MAX_TEXT as u64,
                    "File exceeds 8 MiB. Split it into shorter transcripts."
                );
                let title = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let body = transcript::decode(&fs::read(&path)?)?;
                (
                    title,
                    Transcript::parse(path.display().to_string(), body, &ext)?,
                )
            }
        };
        let items = analysis::analyze(&transcript, |i| progress(i, transcript.turns.len()))?;
        Ok(Self {
            title,
            transcript,
            items,
            edits: BTreeMap::new(),
        })
    }

    pub fn workspace(&self) -> Workspace {
        Workspace {
            version: 1,
            title: self.title.clone(),
            origin: self.transcript.origin.clone(),
            format: self.transcript.format,
            source_text: self.transcript.raw.clone(),
            items: self.items.clone(),
            edits: self.edits.clone(),
        }
    }

    pub fn title(&self) -> &str {
        if self.title.trim().is_empty() {
            "Meeting"
        } else {
            self.title.trim()
        }
    }

    pub fn included(&self) -> impl Iterator<Item = (usize, &Item)> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.state == State::Included)
    }

    pub fn minutes(&self, quotes: bool) -> String {
        let mut out = format!(
            "{}  |  Meeting minutes\nSource: {}\n",
            self.title(),
            self.transcript.origin
        );
        let skipped = self.transcript.skipped.len();
        if skipped > 0 {
            out.push_str(&format!(
                "Warning: {skipped} unreadable or empty caption block(s) skipped.\n"
            ));
        }
        out.push_str("Reviewed items only. Dates are wording, not calendar conversions.\n");
        for (kind, heading) in [
            (Kind::Decision, "Decisions"),
            (Kind::Action, "Actions"),
            (Kind::Question, "Open questions"),
            (Kind::Date, "Dates mentioned"),
        ] {
            let mut rows = self
                .included()
                .filter(|(_, item)| item.kind == kind)
                .peekable();
            if rows.peek().is_none() {
                continue;
            }
            out.push_str(&format!("\n{heading}\n"));
            for (_, item) in rows {
                out.push_str(&format!("\n- {}\n", item.text.trim()));
                if !item.owner.trim().is_empty() {
                    out.push_str(&format!("  Owner: {}\n", item.owner.trim()));
                } else if kind == Kind::Action {
                    out.push_str("  Owner: Unassigned\n");
                }
                if !item.date.trim().is_empty() {
                    out.push_str(&format!("  Date wording: {}\n", item.date.trim()));
                }
                out.push_str(&format!(
                    "  Source: {}\n",
                    self.transcript.turns[item.turn].link()
                ));
                if quotes {
                    out.push_str(&format!("  Excerpt: “{}”\n", item.quote));
                }
            }
        }
        out
    }

    pub fn drafts(&self) -> Vec<Draft> {
        let mut drafts = BTreeMap::<String, Draft>::new();
        for (i, item) in self.included() {
            let recipient = item.owner.split_whitespace().collect::<Vec<_>>().join(" ");
            if recipient.is_empty() {
                continue;
            }
            let key = recipient.to_lowercase();
            let draft = drafts.entry(key.clone()).or_insert_with(|| {
                let generated = format!("Subject: Follow-up · {}\n\nHi {recipient},\n\nPlease check these items from our meeting:\n", self.title());
                Draft { key, recipient, generated, items: Vec::new() }
            });
            draft.items.push(i);
            draft
                .generated
                .push_str(&format!("\n- {}: {}", item.kind.label(), item.text.trim()));
            if !item.date.trim().is_empty() {
                draft
                    .generated
                    .push_str(&format!("\n  Date wording: {}", item.date.trim()));
            }
            draft.generated.push_str(&format!(
                "\n  [{}]\n",
                self.transcript.turns[item.turn].link()
            ));
        }
        drafts
            .into_values()
            .map(|mut draft| {
                draft
                    .generated
                    .push_str("\nPlease flag any corrections or blockers.\n\nThanks!");
                draft
            })
            .collect()
    }
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::create_new(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            anyhow::anyhow!("Choose a new file name. Minutes does not replace existing files.")
        } else {
            error.into()
        }
    })?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}
