use crate::{
    editor::{Action, EXPORT, Editor, SOURCE},
    notes::{self, Input, Meeting},
    transcript::FORMATS,
};
use anyhow::Result;
use pulse_ui::{
    self as p, Latest, Shell, eframe,
    egui::{self, Context, Key, Label, Modifiers, ScrollArea, TextEdit, Ui},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

enum Event {
    Progress(usize, usize),
    Loaded(Box<Meeting>, bool),
    Saved(PathBuf),
    Failed(String),
    Cancelled,
}

struct Job {
    channel: Arc<Latest<Event>>,
    cancel: Arc<AtomicBool>,
    importing: bool,
    workspace: bool,
    progress: Option<(usize, usize)>,
}

enum Intent {
    Load(Input),
    New,
    Close,
    Reset(String),
}

pub struct Minutes {
    shell: Shell,
    page: usize,
    paste: String,
    editor: Option<Editor>,
    job: Option<Job>,
    pending: Option<Intent>,
    error: Option<String>,
    closing: bool,
    session: u64,
}

impl Minutes {
    pub fn new(_: &eframe::CreationContext<'_>, shell: Shell) -> Self {
        Self {
            shell,
            page: SOURCE,
            paste: String::new(),
            editor: None,
            job: None,
            pending: None,
            error: None,
            closing: false,
            session: 0,
        }
    }

    fn start(
        &mut self,
        ctx: &Context,
        importing: bool,
        workspace: bool,
        task: impl FnOnce(&Latest<Event>, &AtomicBool) -> Result<Event> + Send + 'static,
    ) {
        let channel = Latest::new(ctx);
        let cancel = Arc::new(AtomicBool::new(false));
        let (events, stop) = (channel.clone(), cancel.clone());
        self.error = None;
        let worker = std::thread::Builder::new().spawn(move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(&events, &stop)));
            events.post(if stop.load(Ordering::Relaxed) {
                Event::Cancelled
            } else {
                match result {
                    Ok(Ok(ev)) => ev,
                    Ok(Err(e)) => Event::Failed(format!("{e:#}")),
                    Err(_) => Event::Failed("Could not complete the operation.".into()),
                }
            });
        });
        match worker {
            Ok(_) => {
                self.job = Some(Job {
                    channel,
                    cancel,
                    importing,
                    workspace,
                    progress: None,
                })
            }
            Err(e) => self.error = Some(format!("Could not start worker: {e}")),
        }
    }

    fn receive(&mut self) {
        let Some(job) = &mut self.job else {
            return;
        };
        let Some(event) = job.channel.take() else {
            return;
        };
        match event {
            Event::Progress(i, n) => {
                job.progress = Some((i, n));
                return;
            }
            Event::Loaded(meeting, pasted) => {
                self.session += 1;
                let mut editor = Editor::new(*meeting);
                editor.dirty = pasted;
                self.editor = Some(editor);
                self.paste.clear();
                self.page = SOURCE;
            }
            Event::Failed(e) => self.error = Some(e),
            Event::Saved(path) => {
                if job.workspace
                    && let Some(editor) = &mut self.editor
                {
                    editor.dirty = false;
                }
                self.shell.notice(format!("Saved {}", path.display()));
            }
            Event::Cancelled => self
                .shell
                .notice("Import cancelled. The current meeting is unchanged."),
        }
        self.job = None;
    }

    fn unsaved(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| editor.dirty) || !self.paste.trim().is_empty()
    }

    fn request(&mut self, ctx: &Context, intent: Intent) {
        if self.unsaved() || matches!(intent, Intent::Reset(_)) {
            self.pending = Some(intent);
        } else {
            self.perform(ctx, intent);
        }
    }

    fn perform(&mut self, ctx: &Context, intent: Intent) {
        match intent {
            Intent::New => {
                self.page = SOURCE;
                self.editor = None;
                self.error = None;
            }
            Intent::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Intent::Reset(key) => {
                if let Some(editor) = &mut self.editor {
                    editor.meeting.edits.remove(&key);
                    editor.dirty = true;
                }
            }
            Intent::Load(input) => self.start(ctx, true, false, move |events, cancel| {
                let pasted = matches!(input, Input::Paste(_));
                let meeting = Meeting::load(input, |i, n| {
                    events.post(Event::Progress(i, n));
                    !cancel.load(Ordering::Relaxed)
                })?;
                Ok(Event::Loaded(Box::new(meeting), pasted))
            }),
        }
    }

    fn choose(&mut self, ctx: &Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open transcript or saved Minutes workspace")
            .add_filter("Transcripts and workspaces", FORMATS)
            .pick_file()
        {
            self.request(ctx, Intent::Load(Input::File(path)));
        }
    }

    fn save(&mut self, ctx: &Context) {
        let Some(editor) = &self.editor else {
            self.shell.notice("Open or analyze a transcript first.");
            return;
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Save workspace with full transcript and drafts · not encrypted")
            .set_file_name("Meeting.minutes")
            .add_filter("Minutes workspace", &["minutes"])
            .save_file()
        {
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("minutes"))
            {
                self.shell
                    .notice("Use a new file with the .minutes extension.");
                return;
            }
            let workspace = editor.meeting.workspace();
            self.start(ctx, false, true, move |_, _| {
                notes::write_new(&path, &workspace.bytes()?)?;
                Ok(Event::Saved(path))
            });
        }
    }

    fn action(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::None => {}
            Action::Page(page) => self.page = page,
            Action::New => self.request(ctx, Intent::New),
            Action::Open => self.choose(ctx),
            Action::Save => self.save(ctx),
            Action::Reset(key) => self.request(ctx, Intent::Reset(key)),
            Action::Notice(message) => self.shell.notice(message),
            Action::Copy(text) => {
                ctx.copy_text(text);
                self.shell.notice("Copied to clipboard. Nothing was sent.");
            }
            Action::Export(text, name) => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Export to a new text file")
                    .set_file_name(name)
                    .add_filter("Plain text", &["txt"])
                    .save_file()
                {
                    self.start(ctx, false, false, move |_, _| {
                        notes::write_new(&path, text.as_bytes())?;
                        Ok(Event::Saved(path))
                    });
                }
            }
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        let t = self.shell.t;
        p::header(ui, "Transcript", |ui| {
            if p::primary(ui, t, "Open file  ·  Ctrl+O").clicked() {
                self.choose(ui.ctx());
            }
        });
        ScrollArea::vertical().id_salt("start").show(ui, |ui| {
            p::panel(ui, t, |ui| {
                ui.label(p::section("Drop a meeting transcript or paste below"));
                ui.label(p::small(t, "TXT, Markdown, WebVTT, SRT or a saved .minutes workspace"));
                let submit = ui.is_enabled() && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
                ScrollArea::vertical().id_salt("paste").max_height(215.).show(ui, |ui| {
                    ui.add(TextEdit::multiline(&mut self.paste).desired_rows(8)
                        .desired_width(f32::INFINITY).hint_text("Paste dialogue, speaker labels or timed captions…"));
                });
                if p::primary(ui, t, "Analyze text  ·  Ctrl+Enter").clicked() || submit {
                    if self.paste.trim().is_empty() {
                        self.shell.notice("Paste a transcript or open a file.");
                    } else {
                        self.perform(ui.ctx(), Intent::Load(Input::Paste(self.paste.clone())));
                    }
                }
            });
            ui.add_space(6.);
            ui.label(p::section("Review before sharing"));
            ui.label("Offline English rules suggest decisions, commitments and open questions. Check the source and include only what you agree with.");
            ui.label(p::small(t, "Nothing is sent or auto-saved. Save a workspace to keep the transcript, review and draft edits together."));
        });
    }

    fn confirm(&mut self, ctx: &Context) {
        let Some(intent) = &self.pending else {
            return;
        };
        let (title, message, label) = match intent {
            Intent::Reset(_) => (
                "Reset draft?",
                "Replace your edits for this person with a draft based on the current included items?",
                "Reset",
            ),
            Intent::Close => (
                "Unsaved changes",
                "Close without saving? A text export does not save the workspace or your other drafts.",
                "Discard and close",
            ),
            _ => (
                "Replace meeting?",
                "The current workspace or pasted text has unsaved changes. Save your work before switching if you need to keep it.",
                "Discard and continue",
            ),
        };
        let mut confirmed = false;
        let closed = p::dialog(ctx, self.shell.t, title, |ui| {
            ui.label(message);
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel").clicked();
                confirmed = ui.button(label).clicked();
                confirmed || cancel
            })
            .inner
        });
        if confirmed {
            let intent = self.pending.take().unwrap();
            self.perform(ctx, intent);
        } else if closed {
            self.pending = None;
        }
    }
}

impl eframe::App for Minutes {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
        if !self.closing && ctx.input(|i| i.viewport().close_requested()) {
            if self.job.as_ref().is_some_and(|job| !job.importing) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.shell.notice("Finishing the save…");
            } else if self.unsaved() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending = Some(Intent::Close);
            }
        }
        if self.job.is_none() && self.pending.is_none() {
            let mut paths = p::dropped(ctx);
            if paths.len() > 1 {
                self.shell.notice("Open one meeting at a time.");
            } else if let Some(path) = paths.pop() {
                self.request(ctx, Intent::Load(Input::File(path)));
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::O)) {
                self.choose(ctx);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S)) {
                self.save(ctx);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::E)) {
                self.page = EXPORT;
            } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::F)) {
                self.page = SOURCE;
            }
        }
        self.shell.nav(ctx, &mut self.page,
            &[("\u{e8a5}", "Transcript"), ("\u{e73a}", "Review"), ("\u{e8bd}", "Follow-ups"), ("\u{e74e}", "Export")],
            "Ctrl+O   Open\nCtrl+F   Find in source\nCtrl+S   Save workspace\nCtrl+E   Preview minutes"
        );
        let t = self.shell.t;
        p::body(t).show(ctx, |ui| {
            if let Some(job) = &self.job {
                ui.horizontal(|ui| {
                    ui.spinner();
                    if job.importing {
                        if ui.button("Cancel").clicked() {
                            job.cancel.store(true, Ordering::Relaxed);
                        }
                        if let Some((i, n)) = job.progress {
                            ui.label(format!("Analyzing turn {} of {n}", i + 1));
                        } else {
                            ui.label("Reading transcript…");
                        }
                    } else {
                        ui.label("Saving…");
                    }
                });
                if let Some((i, n)) = job.progress {
                    p::meter(ui, t, i as f32 / n as f32, t.accent);
                }
            }
            if let Some(message) = &self.error {
                let dismiss = ui
                    .horizontal(|ui| {
                        let close = ui.button("Dismiss").clicked();
                        ui.add(Label::new(egui::RichText::new(message).color(t.danger)).wrap());
                        close
                    })
                    .inner;
                if dismiss {
                    self.error = None;
                }
            }
            ui.add_enabled_ui(self.job.is_none() && self.pending.is_none(), |ui| {
                if let Some(editor) = &mut self.editor {
                    let action = ui
                        .push_id(self.session, |ui| editor.show(ui, t, self.page))
                        .inner;
                    self.action(ctx, action);
                } else if self.page == SOURCE {
                    self.welcome(ui);
                } else {
                    p::empty(
                        ui,
                        t,
                        "\u{e8a5}",
                        "Start with a transcript",
                        "Open a meeting or paste text. You decide which suggestions to keep.",
                    );
                    if ui.button("Go to transcript").clicked() {
                        self.page = SOURCE;
                    }
                }
            });
        });
        self.confirm(ctx);
        self.shell.finish(ctx);
    }
}
