use crate::{
    analysis::{Item, Kind, State},
    notes::{Draft, Edit, Meeting},
};
use pulse_ui::{
    self as p, Palette,
    egui::{self, Key, Label, Modifiers, RichText, ScrollArea, TextEdit, Ui},
};

pub const SOURCE: usize = 0;
pub const REVIEW: usize = 1;
pub const DRAFTS: usize = 2;
pub const EXPORT: usize = 3;

pub enum Action {
    None,
    Page(usize),
    New,
    Open,
    Save,
    Export(String, &'static str),
    Copy(String),
    Reset(String),
    Notice(String),
}

pub struct Editor {
    pub meeting: Meeting,
    pub dirty: bool,
    turn: usize,
    search: String,
    turns: Vec<usize>,
    focus_turn: bool,
    manual: Kind,
    item: usize,
    kind: Option<Kind>,
    state: Option<State>,
    focus_item: bool,
    drafts: Vec<Draft>,
    recipient: usize,
    rebuild: bool,
    quotes: bool,
    preview: Option<String>,
}

impl Editor {
    pub fn new(meeting: Meeting) -> Self {
        let state = meeting
            .items
            .iter()
            .any(|item| item.state == State::Pending)
            .then_some(State::Pending);
        let turns = (0..meeting.transcript.turns.len()).collect();
        Self {
            meeting,
            dirty: false,
            turn: 0,
            turns,
            search: String::new(),
            focus_turn: false,
            manual: Kind::Action,
            item: 0,
            state,
            kind: None,
            focus_item: false,
            drafts: Vec::new(),
            recipient: 0,
            rebuild: true,
            quotes: true,
            preview: None,
        }
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.rebuild = true;
        self.preview = None;
    }

    fn go_to_item(&mut self, index: usize) -> Action {
        self.item = index;
        self.state = None;
        self.kind = None;
        self.focus_item = true;
        Action::Page(REVIEW)
    }

    fn go_to_source(&mut self, index: usize) -> Action {
        self.search.clear();
        self.turns = (0..self.meeting.transcript.turns.len()).collect();
        self.turn = index;
        self.focus_turn = true;
        Action::Page(SOURCE)
    }

    pub fn show(&mut self, ui: &mut Ui, t: Palette, page: usize) -> Action {
        let save = ui
            .horizontal(|ui| {
                let width = (ui.available_width() - 285.).max(150.);
                if page == SOURCE {
                    if ui
                        .add(
                            TextEdit::singleline(&mut self.meeting.title)
                                .hint_text("Meeting title")
                                .char_limit(180)
                                .desired_width(width),
                        )
                        .on_hover_text("Meeting title used in notes and follow-ups")
                        .changed()
                    {
                        self.changed();
                    }
                } else {
                    ui.add_sized(
                        [width, p::CONTROL],
                        Label::new(p::section(self.meeting.title()))
                            .truncate()
                            .halign(egui::Align::Min),
                    )
                    .on_hover_text(self.meeting.title());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save = ui
                        .button("Save workspace")
                        .on_hover_text(
                            "New .minutes file with transcript, review and draft edits · Ctrl+S",
                        )
                        .clicked();
                    if self.dirty {
                        ui.colored_label(t.warning, "Unsaved edits");
                    }
                    save
                })
                .inner
            })
            .inner;
        ui.separator();
        let next = match page {
            SOURCE => self.source(ui, t),
            REVIEW => self.review(ui, t),
            DRAFTS => self.followups(ui, t),
            _ => self.export(ui, t),
        };
        if save { Action::Save } else { next }
    }

    fn source(&mut self, ui: &mut Ui, t: Palette) -> Action {
        let mut next = Action::None;
        p::header(ui, "Transcript", |ui| {
            let title = format!("Review ({})", self.meeting.items.len());
            if p::primary(ui, t, &title).clicked() {
                next = Action::Page(REVIEW);
            }
            if ui.button("Open file").clicked() {
                next = Action::Open;
            }
            if ui.button("New").clicked() {
                next = Action::New;
            }
        });
        let transcript = &self.meeting.transcript;
        let source = format!(
            "{} turns · {} speakers · {}",
            transcript.turns.len(),
            transcript.speakers.len(),
            transcript.origin
        );
        ui.add(Label::new(p::small(t, &source)).truncate())
            .on_hover_text(source);
        if !transcript.skipped.is_empty() {
            let lines = transcript
                .skipped
                .iter()
                .take(12)
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "{} caption blocks skipped · check the original, starting at lines {lines}",
                        transcript.skipped.len()
                    ))
                    .color(t.warning),
                )
                .truncate(),
            )
            .on_hover_text("Unreadable or empty timing blocks were not analyzed.");
        }
        let before = self.search.clone();
        p::filter_bar(
            ui,
            t,
            &mut self.search,
            "Find speaker, wording or timestamp",
            &format!("{} turns", self.turns.len()),
        );
        if before != self.search {
            let mut filter = p::TextFilter::new(self.search.trim());
            self.turns = transcript
                .turns
                .iter()
                .enumerate()
                .filter(|(_, turn)| {
                    filter.matches(&turn.text)
                        || filter.matches(&turn.speaker)
                        || filter.matches(&turn.time)
                })
                .map(|(i, _)| i)
                .collect();
            self.turn = self.turns.first().copied().unwrap_or(0);
            self.focus_turn = true;
        }
        if self.turns.is_empty() {
            p::empty(
                ui,
                t,
                "\u{e721}",
                "No matching turns",
                "Clear the filter or try a speaker name.",
            );
            return next;
        }
        let mut add = false;
        let mut jump = None;
        ui.columns(2, |cols| {
            let mut list = ScrollArea::vertical().id_salt("turns");
            if self.focus_turn {
                let row = self.turns.iter().position(|i| *i == self.turn).unwrap_or(0);
                list = list
                    .vertical_scroll_offset((62. + cols[0].spacing().item_spacing.y) * row as f32);
                self.focus_turn = false;
            }
            list.show_rows(&mut cols[0], 62., self.turns.len(), |ui, rows| {
                for row in rows {
                    let i = self.turns[row];
                    let turn = &transcript.turns[i];
                    if p::item(ui, t, &turn.text, &turn.link(), self.turn == i).clicked() {
                        self.turn = i;
                    }
                }
            });
            let turn = &transcript.turns[self.turn];
            ScrollArea::vertical()
                .id_salt(("turn", self.turn))
                .show(&mut cols[1], |ui| {
                    p::panel(ui, t, |ui| {
                        ui.label(RichText::new(turn.link()).color(t.accent));
                        ui.add(Label::new(&turn.text).wrap().selectable(true));
                        ui.collapsing("Original lines", |ui| {
                            ui.add(
                                Label::new(transcript.original(self.turn))
                                    .wrap()
                                    .selectable(true),
                            );
                        });
                        ui.separator();
                        ui.label(p::small(t, "Create an item from this turn"));
                        ui.horizontal_wrapped(|ui| {
                            kind_combo(ui, &mut self.manual);
                            add = ui.button("Add for review").clicked();
                        });
                        let mut linked = self
                            .meeting
                            .items
                            .iter()
                            .enumerate()
                            .filter(|(_, item)| item.turn == self.turn)
                            .peekable();
                        if linked.peek().is_some() {
                            ui.label(p::section("Linked items"));
                        }
                        for (i, item) in linked {
                            let label = format!("{} · {}", item.kind.label(), item.state.label());
                            if p::item(ui, t, &item.text, &label, false).clicked() {
                                jump = Some(i);
                            }
                        }
                    });
                });
        });
        if add {
            let item = Item::manual(transcript, self.turn, self.manual);
            self.meeting.items.push(item);
            self.changed();
            return self.go_to_item(self.meeting.items.len() - 1);
        }
        if let Some(i) = jump {
            return self.go_to_item(i);
        }
        next
    }

    fn review(&mut self, ui: &mut Ui, t: Palette) -> Action {
        let mut next = Action::None;
        let accepted = self.meeting.included().count();
        let pending = self
            .meeting
            .items
            .iter()
            .filter(|i| i.state == State::Pending)
            .count();
        p::header(ui, "Review", |ui| {
            if ui.button("Follow-ups").clicked() {
                next = Action::Page(DRAFTS);
            }
            if ui.button("Add from transcript").clicked() {
                next = Action::Page(SOURCE);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let old = (self.state, self.kind);
            egui::ComboBox::from_id_salt("state-filter")
                .width(135.)
                .selected_text(self.state.map_or("All states", State::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.state, None, "All states");
                    for state in [State::Pending, State::Included, State::Dismissed] {
                        ui.selectable_value(&mut self.state, Some(state), state.label());
                    }
                });
            egui::ComboBox::from_id_salt("type-filter")
                .width(155.)
                .selected_text(self.kind.map_or("All types", Kind::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.kind, None, "All types");
                    for kind in Kind::ALL {
                        ui.selectable_value(&mut self.kind, Some(kind), kind.label());
                    }
                });
            if old != (self.state, self.kind) {
                self.focus_item = true;
            }
            p::badge(ui, t, &format!("{pending} pending · {accepted} included"));
        });
        let rows = self
            .meeting
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                (self.state.is_none_or(|s| s == item.state)
                    && self.kind.is_none_or(|k| k == item.kind))
                .then_some(i)
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            let (title, body) = if self.meeting.items.is_empty() {
                (
                    "No suggestions",
                    "Select a transcript turn to add a decision, action or question manually.",
                )
            } else if pending == 0 && self.state == Some(State::Pending) {
                (
                    "Review queue complete",
                    "Only included items will appear in minutes and follow-ups.",
                )
            } else {
                (
                    "Nothing here",
                    "Show all items to change earlier review choices.",
                )
            };
            p::empty(ui, t, "\u{e8a5}", title, body);
            if !self.meeting.items.is_empty() && ui.button("Show all items").clicked() {
                self.state = None;
                self.kind = None;
            }
            return next;
        }
        if !rows.contains(&self.item) {
            self.item = rows[0];
            self.focus_item = true;
        }
        let mut edited = false;
        let mut source = None;
        let mut decision = None;
        ui.columns(2, |cols| {
            let mut list = ScrollArea::vertical().id_salt("items");
            if self.focus_item {
                let row = rows.iter().position(|&i| i == self.item).unwrap_or(0);
                list = list.vertical_scroll_offset(
                    (62. + cols[0].spacing().item_spacing.y) * row.saturating_sub(1) as f32,
                );
                self.focus_item = false;
            }
            list.show_rows(&mut cols[0], 62., rows.len(), |ui, range| {
                for row in range {
                    let i = rows[row];
                    let item = &self.meeting.items[i];
                    let detail = [
                        item.kind.label(),
                        item.state.label(),
                        item.owner.trim(),
                        item.date.trim(),
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                    if p::item(ui, t, &item.text, &detail, self.item == i).clicked() {
                        self.item = i;
                    }
                }
            });
            let item = &mut self.meeting.items[self.item];
            let right = &mut cols[1];
            right.horizontal_wrapped(|ui| {
                if p::primary(ui, t, "Include & next").clicked()
                    || (ui.is_enabled()
                        && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter)))
                {
                    decision = Some(State::Included);
                }
                if ui.button("Dismiss").clicked() {
                    decision = Some(State::Dismissed);
                }
                if item.state != State::Pending && ui.button("Reopen").clicked() {
                    decision = Some(State::Pending);
                }
            });
            ScrollArea::vertical()
                .id_salt(("review", self.item))
                .show(right, |ui| {
                    p::panel(ui, t, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            edited |= kind_combo(ui, &mut item.kind);
                            if ui.button("View source").clicked() {
                                source = Some(item.turn);
                            }
                        });
                        let turn = &self.meeting.transcript.turns[item.turn];
                        ui.label(RichText::new(turn.link()).color(t.accent));
                        ui.label(p::small(t, format!("Original cue: {}", item.why)));
                        ui.label(p::small(
                            t,
                            "Proposed wording · edits require inclusion again",
                        ));
                        edited |= ui
                            .add(
                                TextEdit::multiline(&mut item.text)
                                    .id_salt(("wording", self.item))
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY),
                            )
                            .changed();
                        ui.label("Owner / follow-up recipient");
                        ui.horizontal(|ui| {
                            let names = &self.meeting.transcript.speakers;
                            let extra = if names.is_empty() { 0. } else { 55. };
                            edited |= ui
                                .add(
                                    TextEdit::singleline(&mut item.owner)
                                        .id_salt(("owner", self.item))
                                        .char_limit(120)
                                        .hint_text("Unassigned")
                                        .desired_width((ui.available_width() - extra).max(80.)),
                                )
                                .changed();
                            if !names.is_empty() {
                                ui.menu_button("…", |ui| {
                                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                                        for name in names {
                                            if ui.button(name).clicked() {
                                                item.owner.clone_from(name);
                                                edited = true;
                                                ui.close();
                                            }
                                        }
                                    });
                                })
                                .response
                                .on_hover_text("Choose a speaker");
                            }
                        });
                        ui.label("Date wording");
                        edited |= ui
                            .add(
                                TextEdit::singleline(&mut item.date)
                                    .id_salt(("date", self.item))
                                    .char_limit(300)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Not specified"),
                            )
                            .changed();
                        ui.separator();
                        ui.label(p::small(t, "Original excerpt"));
                        ui.add(Label::new(&item.quote).wrap().selectable(true));
                    });
                });
        });
        if edited {
            let item = &mut self.meeting.items[self.item];
            item.edited();
            if self.kind.is_some_and(|k| k != item.kind) {
                self.kind = None;
            }
            if self.state.is_some_and(|s| s != State::Pending) {
                self.state = None;
            }
            self.changed();
        }
        if let Some(turn) = source {
            return self.go_to_source(turn);
        }
        if let Some(state) = decision {
            let item = &mut self.meeting.items[self.item];
            if state == State::Included {
                if let Err(e) = item.include() {
                    return Action::Notice(e.to_string());
                }
            } else {
                item.state = state;
            }
            self.changed();
            if state != State::Pending {
                self.item = rows
                    .iter()
                    .copied()
                    .find(|&i| i > self.item)
                    .unwrap_or(rows[0]);
                self.focus_item = true;
            }
        }
        next
    }

    fn followups(&mut self, ui: &mut Ui, t: Palette) -> Action {
        if self.rebuild {
            let key = self.drafts.get(self.recipient).map(|d| &d.key);
            let current = self.meeting.drafts();
            self.recipient = current
                .iter()
                .position(|d| Some(&d.key) == key)
                .unwrap_or(0);
            self.drafts = current;
            self.rebuild = false;
        }
        let mut next = Action::None;
        p::header(ui, "Follow-ups", |ui| {
            if ui.button("Review items").clicked() {
                next = Action::Page(REVIEW);
            }
        });
        let unassigned = self
            .meeting
            .included()
            .filter(|(_, i)| i.kind == Kind::Action && i.owner.trim().is_empty())
            .count();
        ui.label(p::small(t, "Nothing is sent. Each draft uses one person's included items. Check the wording before copying."));
        if unassigned > 0 {
            ui.colored_label(
                t.warning,
                format!("{unassigned} included actions have no owner and are only in the minutes."),
            );
        }
        if self.drafts.is_empty() {
            p::empty(
                ui,
                t,
                "\u{e8bd}",
                "No recipients yet",
                "Set an owner on a review item, then choose Include & next.",
            );
            return next;
        }
        let mut jump = None;
        ui.columns(2, |cols| {
            ScrollArea::vertical().id_salt("people").show_rows(&mut cols[0], 62., self.drafts.len(), |ui, rows| {
                for i in rows {
                    let draft = &self.drafts[i];
                    let status = if draft.stale(&self.meeting.edits) { "Check changes" }
                        else if self.meeting.edits.contains_key(&draft.key) { "Edited" } else { "Generated" };
                    let detail = format!("{status} · {} included", draft.items.len());
                    if p::item(ui, t, &draft.recipient, &detail, i == self.recipient).clicked() { self.recipient = i; }
                }
            });
            let draft = &self.drafts[self.recipient];
            let stale = draft.stale(&self.meeting.edits);
            let right = &mut cols[1];
            let mut copy = false;
            let mut export = false;
            let editable = !draft.body(&self.meeting.edits).trim().is_empty() && !stale;
            right.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(editable, |ui| {
                    copy = ui.button("Copy").clicked();
                    export = p::primary(ui, t, "Export draft").clicked();
                });
                if self.meeting.edits.contains_key(&draft.key) && ui.button("Reset").clicked() {
                    next = Action::Reset(draft.key.clone());
                }
            });
            ScrollArea::vertical().id_salt(("draft", &draft.key)).show(right, |ui| {
                if stale {
                    ui.colored_label(t.warning, "The meeting or included items changed. Reset to rebuild or check your edits against the new draft.");
                    ui.collapsing("New draft", |ui| { ui.label(&draft.generated); });
                    if ui.button("Keep my edited draft").clicked()
                        && let Some(edit) = self.meeting.edits.get_mut(&draft.key)
                    {
                        edit.based_on.clone_from(&draft.generated);
                        self.dirty = true;
                    }
                }
                let mut body = draft.body(&self.meeting.edits).to_owned();
                if ui.add(TextEdit::multiline(&mut body).id_salt(("note", &draft.key)).desired_rows(13)
                    .desired_width(f32::INFINITY)).changed()
                {
                    self.dirty = true;
                    if body == draft.generated {
                        self.meeting.edits.remove(&draft.key);
                    } else {
                        self.meeting.edits.entry(draft.key.clone()).or_insert_with(|| Edit {
                            based_on: draft.generated.clone(), text: String::new(),
                        }).text = body;
                    }
                }
                if copy { next = Action::Copy(draft.body(&self.meeting.edits).to_owned()); }
                if export { next = Action::Export(draft.body(&self.meeting.edits).to_owned(), "Follow-up.txt"); }
                ui.label(p::section("Linked review items"));
                for &i in &draft.items {
                    let item = &self.meeting.items[i];
                    if p::item(ui, t, &item.text, &self.meeting.transcript.turns[item.turn].link(), false).clicked() {
                        jump = Some(i);
                    }
                }
            });
        });
        if let Some(i) = jump {
            return self.go_to_item(i);
        }
        next
    }

    fn export(&mut self, ui: &mut Ui, t: Palette) -> Action {
        let total = self.meeting.included().count();
        let mut copy = false;
        let mut export = false;
        p::header(ui, "Minutes", |ui| {
            if total > 0 {
                export = p::primary(ui, t, "Export .txt").clicked();
                copy = ui.button("Copy").clicked();
            }
        });
        if total == 0 {
            p::empty(
                ui,
                t,
                "\u{e8a5}",
                "Nothing included yet",
                "Review suggestions and include only the items you have checked.",
            );
            if ui.button("Review items").clicked() {
                return Action::Page(REVIEW);
            }
            return Action::None;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut self.quotes, "Include source excerpts")
                .changed()
            {
                self.preview = None;
            }
            p::badge(
                ui,
                t,
                &format!(
                    "{total} included · {} omitted",
                    self.meeting.items.len() - total
                ),
            );
        });
        ui.label(p::small(t, "Preview includes the source name or full path. Export individual drafts from Follow-ups."));
        let text = self
            .preview
            .get_or_insert_with(|| self.meeting.minutes(self.quotes));
        ScrollArea::vertical().id_salt("preview").show(ui, |ui| {
            p::panel(ui, t, |ui| {
                ui.add(Label::new(text.as_str()).wrap().selectable(true));
            });
        });
        if export {
            Action::Export(text.clone(), "Minutes.txt")
        } else if copy {
            Action::Copy(text.clone())
        } else {
            Action::None
        }
    }
}

fn kind_combo(ui: &mut Ui, selected: &mut Kind) -> bool {
    let old = *selected;
    egui::ComboBox::from_id_salt("item-kind")
        .width(145.)
        .selected_text(selected.label())
        .show_ui(ui, |ui| {
            for kind in Kind::ALL {
                ui.selectable_value(selected, kind, kind.label());
            }
        });
    old != *selected
}
