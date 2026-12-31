use anyhow::{Context, Result, bail, ensure};
use rusty_minutes_engine::{
    analysis::{Item, Kind, State},
    notes::{self, Draft, Edit, Input, Meeting},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
};

#[derive(Default)]
pub struct Engine {
    meeting: Option<Meeting>,
    dirty: bool,
    loading: Option<Loading>,
    history: Option<Change>,
    redo: bool,
}

#[derive(Default)]
struct Progress {
    cancelled: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}

struct Loading {
    progress: Arc<Progress>,
    worker: JoinHandle<Result<Meeting>>,
    workspace: bool,
}

enum Change {
    Review(usize, Option<Item>),
    Draft(String, Option<Edit>),
    Title(String),
}

impl Change {
    fn label(&self) -> String {
        match self {
            Self::Review(i, _) => format!("review item #{}", i + 1),
            Self::Draft(key, _) => format!("follow-up for {key}"),
            Self::Title(_) => "meeting title".into(),
        }
    }

    fn swap(&mut self, m: &mut Meeting) -> Result<()> {
        match self {
            Self::Review(i, previous) => {
                if let Some(old) = previous.take() {
                    if *i == m.items.len() {
                        m.items.push(old);
                    } else {
                        let item = m.items.get_mut(*i).context("Review item not found.")?;
                        *previous = Some(std::mem::replace(item, old));
                    }
                } else {
                    ensure!(*i + 1 == m.items.len(), "Review list changed.");
                    *previous = m.items.pop();
                }
            }
            Self::Draft(key, previous) => {
                *previous = match previous.take() {
                    Some(edit) => m.edits.insert(key.clone(), edit),
                    None => m.edits.remove(key),
                };
            }
            Self::Title(old) => std::mem::swap(&mut m.title, old),
        }
        Ok(())
    }
}

fn path(req: &Value, ext: Option<&str>) -> Result<PathBuf> {
    let raw = match req.get("paths") {
        None => &req["path"],
        Some(Value::Array(paths)) if paths.len() == 1 => &paths[0],
        _ => bail!("Open one transcript or workspace at a time."),
    };
    let path = PathBuf::from(raw.as_str().context("Choose a file.")?);
    ensure!(
        crate::store::local(&path),
        "Choose a file on a local drive."
    );
    if let Some(ext) = ext {
        ensure!(
            path.extension()
                .is_some_and(|value| value.eq_ignore_ascii_case(ext)),
            "Choose a new .{ext} file."
        );
    } else {
        ensure!(
            path.symlink_metadata()?.is_file(),
            "Choose a regular file, not a folder or link."
        );
    }
    Ok(path)
}

fn index(req: &Value) -> Result<usize> {
    req["id"]
        .as_u64()
        .map(|n| n as usize)
        .context("Choose an item.")
}

fn overview(m: &Meeting) -> Value {
    json!({"name":m.title,"source":m.transcript.origin,"turns":m.transcript.turns.len(),
           "skipped":m.transcript.skipped,"included":m.included().count(),"total":m.items.len(),
           "unassigned":m.included().filter(|(_,i)|i.kind==Kind::Action&&i.owner.trim().is_empty()).count(),
           "pending":m.items.iter().filter(|i|i.state == State::Pending).count()})
}

fn preview(text: &str) -> String {
    let mut short: String = text.chars().take(150).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    short
}

fn page(req: &Value, rows: &[usize], show: impl Fn(usize) -> Value) -> Value {
    const SIZE: usize = 80;
    let pages = rows.len().div_ceil(SIZE).max(1);
    let selected = req["select"]
        .as_u64()
        .and_then(|id| rows.iter().position(|n| *n == id as usize))
        .or_else(|| {
            req["after"]
                .as_u64()
                .map(|id| rows.partition_point(|n| *n <= id as usize) % rows.len().max(1))
        });
    let page = selected
        .map(|n| n / SIZE)
        .unwrap_or(req["page"].as_u64().unwrap_or_default() as usize)
        .min(pages - 1);
    let items: Vec<_> = rows
        .iter()
        .skip(page * SIZE)
        .take(SIZE)
        .map(|n| show(*n))
        .collect();
    json!({"rows":items,"page":page,"pages":pages,"total":rows.len(),"selected":selected.and_then(|i| rows.get(i))})
}

fn turns(m: &Meeting, req: &Value) -> Value {
    let query = req["query"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let rows: Vec<_> = m
        .transcript
        .turns
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            query.is_empty()
                || t.link().to_lowercase().contains(&query)
                || t.text.to_lowercase().contains(&query)
        })
        .map(|(i, _)| i)
        .collect();
    page(req, &rows, |i| {
        let turn = &m.transcript.turns[i];
        json!({"id":i,"label":turn.link(),"summary":preview(&turn.text)})
    })
}

fn items(m: &Meeting, req: &Value) -> Value {
    let rows: Vec<_> = m
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            (req["state"].is_null() || req["state"] == item.state.label())
                && (req["kind"].is_null() || req["kind"] == item.kind.label())
        })
        .map(|(i, _)| i)
        .collect();
    page(req, &rows, |i| {
        let item = &m.items[i];
        json!({"id":i,"label":format!("{} · {}",item.kind.label(),item.state.label()),"summary":preview(&item.text)})
    })
}

fn draft(m: &Meeting, req: &Value) -> Result<Draft> {
    m.drafts()
        .into_iter()
        .find(|d| req["key"] == d.key)
        .context("Select a person with included items.")
}

#[derive(Deserialize)]
struct Review {
    kind: Kind,
    text: String,
    owner: String,
    date: String,
    state: State,
}

fn update(m: &mut Meeting, req: &Value) -> Result<Change> {
    let fields: Review = serde_json::from_value(req.clone())?;
    let id = index(req)?;
    let original = m.items.get_mut(id).context("Review item not found.")?;
    let mut item = original.clone();
    item.kind = fields.kind;
    item.owner = fields.owner;
    item.date = fields.date;
    item.text = fields.text.replace("\r\n", "\n").replace('\r', "\n");
    ensure!(
        !item.owner.contains(['\r', '\n']) && !item.date.contains(['\r', '\n']),
        "Use a single line for owner and date."
    );
    match fields.state {
        State::Included => item.include()?,
        State::Pending => item.edited(),
        State::Dismissed => item.state = State::Dismissed,
    }
    Ok(Change::Review(id, Some(std::mem::replace(original, item))))
}

fn change_draft(m: &mut Meeting, req: &Value, op: &str) -> Result<Change> {
    let draft = draft(m, req)?;
    let previous = Change::Draft(draft.key.clone(), m.edits.get(&draft.key).cloned());
    match op {
        "editDraft" => {
            let text = req["text"]
                .as_str()
                .context("Missing draft text.")?
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            // Editing an out-of-date draft isn't approval of the new source items.
            if text == draft.generated && !draft.stale(&m.edits) {
                m.edits.remove(&draft.key);
            } else {
                let edit = m.edits.entry(draft.key).or_insert_with(|| Edit {
                    based_on: draft.generated,
                    text: String::new(),
                });
                edit.text = text;
            }
        }
        "reset" if req["confirmed"] == true => {
            m.edits.remove(&draft.key);
        }
        "keep" if req["confirmed"] == true => {
            m.edits
                .get_mut(&draft.key)
                .context("No edited draft to keep.")?
                .based_on = draft.generated;
        }
        _ => bail!("Compare the current items and confirm how to resolve the draft."),
    }
    Ok(previous)
}

impl Engine {
    fn accept_meeting(&mut self, meeting: Meeting, workspace: bool) -> Value {
        self.dirty = !workspace;
        self.history = None;
        self.redo = false;
        let result = json!({"info":overview(&meeting),"dirty":self.dirty});
        self.meeting = Some(meeting);
        result
    }

    fn progress(&mut self, cancel: bool) -> Result<Value> {
        let loading = self.loading.as_ref().context("No transcript is loading.")?;
        if cancel {
            loading.progress.cancelled.store(true, Ordering::Relaxed);
        } else if !loading.worker.is_finished() {
            return Ok(
                json!({"running":true,"done":loading.progress.done.load(Ordering::Relaxed),
                "total":loading.progress.total.load(Ordering::Relaxed)}),
            );
        }
        let loading = self.loading.take().context("No transcript is loading.")?;
        let result = loading
            .worker
            .join()
            .map_err(|_| anyhow::anyhow!("Transcript analysis stopped unexpectedly."))?;
        if cancel {
            return Ok(json!({"cancelled":true}));
        }
        Ok(self.accept_meeting(result?, loading.workspace))
    }

    pub fn handle(&mut self, req: &Value) -> Result<Value> {
        let op = req["op"].as_str().context("Missing command.")?;
        if op == "progress" {
            return self.progress(req["cancel"] == true);
        }
        ensure!(
            self.loading.is_none(),
            "Finish or cancel the current analysis first."
        );
        if matches!(op, "open" | "analyze") {
            ensure!(
                !self.dirty || req["discard"] == true,
                "Save or discard unsaved workspace changes first."
            );
            let input = if op == "open" {
                Input::File(path(req, None)?)
            } else {
                Input::Paste(
                    req["text"]
                        .as_str()
                        .context("Paste a transcript first.")?
                        .to_owned(),
                )
            };
            let workspace = matches!(&input,Input::File(p) if p.extension().is_some_and(|e|e.eq_ignore_ascii_case("minutes")));
            if req["background"] == true {
                let progress = Arc::new(Progress::default());
                let control = Arc::clone(&progress);
                let worker = thread::Builder::new().spawn(move || {
                    Meeting::load(input, |done, total| {
                        control.done.store(done, Ordering::Relaxed);
                        control.total.store(total, Ordering::Relaxed);
                        !control.cancelled.load(Ordering::Relaxed)
                    })
                })?;
                self.loading = Some(Loading {
                    progress,
                    worker,
                    workspace,
                });
                return Ok(json!({"running":true,"done":0,"total":0}));
            }
            let meeting = Meeting::load(input, |_, _| true)?;
            return Ok(self.accept_meeting(meeting, workspace));
        }
        let m = self
            .meeting
            .as_mut()
            .context("Open or analyze a transcript first.")?;
        match op {
            "overview" => return Ok(overview(m)),
            "speakers" => return Ok(json!(m.transcript.speakers)),
            "history" => {
                return Ok(
                    json!({"label":self.history.as_ref().map(Change::label),"redo":self.redo}),
                );
            }
            "undo" | "redo" => {
                ensure!(
                    req["confirmed"] == true && self.redo == (op == "redo"),
                    "Confirm the current change."
                );
                self.history
                    .as_mut()
                    .context("No change to undo.")?
                    .swap(m)?;
                self.redo = !self.redo;
                self.dirty = true;
                return Ok(overview(m));
            }
            "turns" => return Ok(turns(m, req)),
            "turn" => {
                let id = index(req)?;
                let turn = m.transcript.turns.get(id).context("Turn not found.")?;
                let linked: Vec<_> = m
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.turn == id)
                    .map(|(n, i)| json!({"id":n,"kind":i.kind.label(),"state":i.state.label()}))
                    .collect();
                return Ok(
                    json!({"label":turn.link(),"original":m.transcript.original(id),"linked":linked}),
                );
            }
            "items" => return Ok(items(m, req)),
            "item" => {
                let item = m.items.get(index(req)?).context("Review item not found.")?;
                return Ok(
                    json!({"item":item,"label":m.transcript.turns[item.turn].link(),
                    "original":m.transcript.original(item.turn)}),
                );
            }
            "manual" => {
                let id = index(req)?;
                ensure!(id < m.transcript.turns.len(), "Turn not found.");
                let kind: Kind = serde_json::from_value(req["kind"].clone())?;
                self.history = Some(Change::Review(m.items.len(), None));
                self.redo = false;
                m.items.push(Item::manual(&m.transcript, id, kind));
                self.dirty = true;
                return Ok(json!({"id":m.items.len()-1}));
            }
            "title" => {
                let title = req["title"].as_str().context("Missing title.")?;
                ensure!(
                    !title.contains(['\r', '\n']),
                    "Use a single-line meeting name."
                );
                self.history = Some(Change::Title(std::mem::replace(
                    &mut m.title,
                    title.to_owned(),
                )));
            }
            "review" => self.history = Some(update(m, req)?),
            "drafts" => {
                let rows: Vec<_> = m.drafts().into_iter().map(|d|
                    json!({"key":d.key,"name":d.recipient,"count":d.items.len(),"stale":d.stale(&m.edits),"edited":m.edits.contains_key(&d.key)})).collect();
                return Ok(json!(rows));
            }
            "draftItems" => {
                let draft = draft(m, req)?;
                return Ok(page(req, &draft.items, |id| {
                    let item = &m.items[id];
                    json!({"id":id,"label":m.transcript.turns[item.turn].link(),"summary":preview(&item.text)})
                }));
            }
            "draft" => {
                let draft = draft(m, req)?;
                return Ok(
                    json!({"recipient":draft.recipient,"generated":draft.generated,"text":draft.body(&m.edits),"stale":draft.stale(&m.edits)}),
                );
            }
            "editDraft" | "reset" | "keep" => self.history = Some(change_draft(m, req, op)?),
            "workspace" => {
                notes::write_new(&path(req, Some("minutes"))?, &m.workspace().bytes()?)?;
                self.dirty = false;
                return Ok(json!(true));
            }
            "output" => {
                let text = if req["key"].is_string() {
                    let draft = draft(m, req)?;
                    ensure!(
                        !draft.stale(&m.edits),
                        "Reviewed items changed. Compare and resolve this draft first."
                    );
                    ensure!(
                        !draft.body(&m.edits).trim().is_empty(),
                        "Write draft text before exporting."
                    );
                    draft.body(&m.edits).to_owned()
                } else {
                    ensure!(
                        m.included().next().is_some(),
                        "Include at least one item in Review."
                    );
                    m.minutes(req["quotes"] == true)
                };
                if req["path"].is_string() {
                    notes::write_new(&path(req, Some("txt"))?, text.as_bytes())?;
                    return Ok(json!(true));
                }
                return Ok(json!({"text":text}));
            }
            _ => bail!("Unknown Minutes command."),
        }
        self.dirty = true;
        self.redo = false;
        Ok(overview(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Result<Engine> {
        let mut app = Engine::default();
        app.handle(
            &json!({"op":"analyze","text":"Mira: I'll send the notes.\nLee: We agreed to review."}),
        )?;
        Ok(app)
    }

    fn include(text: &str) -> Value {
        json!({"op":"review","id":0,"state":"Included","kind":"Action","text":text,"owner":"Mira","date":""})
    }

    #[test]
    fn revising_included_items_requires_explicit_draft_resolution() -> Result<()> {
        let mut app = sample()?;
        app.handle(&include("Send notes"))?;
        app.handle(&json!({"op":"editDraft","key":"mira","text":"My message"}))?;
        app.handle(&include("Send final notes"))?;
        let output = json!({"op":"output","key":"mira"});
        assert!(app.handle(&output).is_err());
        app.handle(&json!({"op":"editDraft","key":"mira","text":"My revised message"}))?;
        assert!(app.handle(&output).is_err());
        app.handle(&json!({"op":"keep","key":"mira","confirmed":true}))?;
        assert_eq!(app.handle(&output)?["text"], "My revised message");
        assert!(
            !app.handle(&json!({"op":"output"}))?["text"]
                .as_str()
                .unwrap()
                .contains("Lee")
        );
        Ok(())
    }

    #[test]
    fn failed_import_and_existing_destination_preserve_reviewed_content() -> Result<()> {
        let mut app = sample()?;
        app.handle(&include("Send notes"))?;
        assert!(
            app.handle(&json!({"op":"analyze","text":"Replacement"}))
                .is_err()
        );
        assert!(
            app.handle(&json!({"op":"analyze","discard":true,"text":""}))
                .is_err()
        );
        let dir = tempfile::tempdir_in("src")?;
        let path = std::path::absolute(dir.path().join("source.minutes"))?;
        let save = json!({"op":"workspace","path":path});
        app.handle(&save)?;
        app.handle(&include("Later edit"))?;
        assert!(app.handle(&save).is_err());
        assert!(app.handle(&json!({"op":"open","path":path})).is_err());
        app.handle(&json!({"op":"open","path":path,"discard":true}))?;
        let result = app.handle(&json!({"op":"output","quotes":true}))?;
        assert!(result["text"].as_str().unwrap().contains("Send notes"));
        Ok(())
    }

    #[test]
    fn cancelled_analysis_and_multiple_handoff_inputs_leave_prior_meeting_intact() -> Result<()> {
        let mut app = sample()?;
        app.handle(&include("Retain this action"))?;
        assert!(
            app.handle(&json!({"op":"open","paths":["one.srt","two.srt"],"discard":true}))
                .is_err()
        );
        app.handle(&json!({"op":"analyze","text":"New meeting","background":true,"discard":true}))?;
        assert!(
            app.handle(&json!({"op":"title","title":"Conflicting change"}))
                .is_err()
        );
        assert_eq!(
            app.handle(&json!({"op":"progress","cancel":true}))?["cancelled"],
            true
        );
        assert!(
            app.handle(&json!({"op":"output"}))?["text"]
                .as_str()
                .unwrap()
                .contains("Retain this action")
        );
        Ok(())
    }

    #[test]
    fn linked_draft_navigation_and_review_undo_restore_the_right_citation() -> Result<()> {
        let mut app = sample()?;
        app.handle(&include("Send notes"))?;
        let linked = app.handle(&json!({"op":"draftItems","key":"mira"}))?;
        assert_eq!(linked["rows"][0]["id"], 0);
        assert!(
            linked["rows"][0]["label"]
                .as_str()
                .unwrap()
                .contains("Mira")
        );
        app.handle(&include("Updated wording"))?;
        app.handle(&json!({"op":"undo","confirmed":true}))?;
        let original = app.handle(&json!({"op":"item","id":0}))?;
        assert_eq!(original["item"]["text"], "Send notes");
        app.handle(&json!({"op":"redo","confirmed":true}))?;
        assert_eq!(
            app.handle(&json!({"op":"item","id":0}))?["item"]["text"],
            "Updated wording"
        );
        let manual = app.handle(&json!({"op":"manual","id":1,"kind":"Question"}))?;
        app.handle(&json!({"op":"undo","confirmed":true}))?;
        assert!(app.handle(&json!({"op":"item","id":manual["id"]})).is_err());
        Ok(())
    }
}
