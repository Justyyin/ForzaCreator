//! Assistant: chat with Claude, Codex or Gemini, a list of tasks, and notes about all of it in Obsidian.

use crate::{
    app::Shared,
    assistant::{self, Event, Provider, Request, Run},
    kit::{self, ToolPage},
    markdown, store,
    theme::{self, Kind, caption, palette, strong},
    vault::{self, Turn, Vault},
};
use eframe::egui::{self, Key, Modifiers, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Message {
    /// Written by the user
    own: bool,
    text: String,
    time: u64,
    actions: Vec<String>,
    files: Vec<PathBuf>,
    error: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Chat {
    id: u64,
    title: String,
    provider: Provider,
    model: String,
    folder: PathBuf,
    write: bool,
    /// Number of the conversation in the program
    session: Option<String>,
    messages: Vec<Message>,
    /// Note in the vault, and the vault it lies in
    note: Option<(String, String)>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Task {
    id: u64,
    text: String,
    done: bool,
    chat: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    next: u64,
    provider: Provider,
    folder: PathBuf,
    write: bool,
    chats: Vec<Chat>,
    tasks: Vec<Task>,
}

fn file() -> PathBuf {
    store::folder().join("assistant.json")
}

impl Data {
    fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(file()) else { return Self::default() };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            let _ = std::fs::rename(file(), file().with_extension("broken.json"));
            Self::default()
        })
    }
    fn save(&self) -> Result<(), String> {
        let work = || {
            std::fs::create_dir_all(store::folder())?;
            let temporary = file().with_extension("tmp");
            std::fs::write(&temporary, serde_json::to_string(self)?)?;
            std::fs::rename(temporary, file())
        };
        work().map_err(|e: std::io::Error| format!("The chats could not be saved: {e}"))
    }
    fn number(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
    fn chat(&mut self, id: u64) -> Option<&mut Chat> {
        self.chats.iter_mut().find(|c| c.id == id)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Chat,
    Tasks,
    Obsidian,
}

struct Working {
    chat: u64,
    task: Option<u64>,
    run: Run,
}

pub struct AssistantPage {
    data: Data,
    view: View,
    open: Option<u64>,
    input: String,
    new_task: String,
    working: Option<Working>,
    /// Tasks that wait for the one before
    waiting: VecDeque<u64>,
    programs: HashMap<Provider, Option<PathBuf>>,
    vaults: Option<Vec<PathBuf>>,
    delete: Option<u64>,
}

impl Default for AssistantPage {
    fn default() -> Self {
        Self {
            data: Data::load(),
            view: View::Chat,
            open: None,
            input: String::new(),
            new_task: String::new(),
            working: None,
            waiting: VecDeque::new(),
            programs: HashMap::new(),
            vaults: None,
            delete: None,
        }
    }
}

fn title_of(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("New chat").trim();
    if line.chars().count() > 48 { line.chars().take(47).chain(['…']).collect() } else { line.to_owned() }
}

impl AssistantPage {
    fn program(&mut self, shared: &Shared, provider: Provider) -> Option<PathBuf> {
        let chosen = shared.settings.assistants.get(provider.program()).map(PathBuf::from).filter(|p| p.is_file());
        chosen.or_else(|| self.programs.entry(provider).or_insert_with(|| assistant::find(provider)).clone())
    }

    fn save(&self, shared: &mut Shared) {
        if let Err(e) = self.data.save() {
            shared.error(e);
        }
    }

    fn new_chat(&mut self, text: &str) -> u64 {
        let id = self.data.number();
        let Data { provider, write, .. } = self.data;
        let folder = self.data.folder.clone();
        self.data.chats.insert(0, Chat { id, title: title_of(text), provider, folder, write, ..Chat::default() });
        id
    }

    /// Sends a text. Only one program works at a time, so two never change the same files.
    fn send(&mut self, ctx: &egui::Context, shared: &mut Shared, chat: Option<u64>, text: String, task: Option<u64>) -> bool {
        let standard = self.data.provider;
        let provider = chat.and_then(|id| self.data.chat(id)).map_or(standard, |c| c.provider);
        let Some(program) = self.program(shared, provider) else {
            shared.error(format!("{} is not installed on this computer.", provider.name()));
            return false;
        };
        let new = chat.is_none();
        let id = chat.unwrap_or_else(|| self.new_chat(&text));
        let Some(chat) = self.data.chat(id) else { return false };
        let request = Request {
            provider,
            program: &program,
            folder: &chat.folder,
            model: chat.model.trim(),
            session: chat.session.as_deref(),
            write: chat.write,
            text: &text,
        };
        let ctx = ctx.clone();
        match Run::start(&request, move || ctx.request_repaint()) {
            Ok(run) => {
                let time = store::now();
                chat.messages.push(Message { own: true, text, time, ..Message::default() });
                chat.messages.push(Message { time, ..Message::default() });
                self.working = Some(Working { chat: id, task, run });
                self.open = Some(id);
                self.save(shared);
                true
            }
            Err(e) => {
                if new {
                    self.data.chats.retain(|c| c.id != id);
                }
                shared.error(e);
                false
            }
        }
    }

    fn receive(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        while let Some(working) = &mut self.working {
            let Some(event) = working.run.next() else { return };
            let (id, task) = (working.chat, working.task);
            let Some(chat) = self.data.chat(id) else {
                self.working = None;
                break;
            };
            let folder = chat.folder.clone();
            let session = &mut chat.session;
            let Some(answer) = chat.messages.last_mut() else { return };
            match event {
                Event::Session(number) => *session = Some(number),
                Event::Text(text, joined) => {
                    if !joined && !answer.text.is_empty() {
                        answer.text += "\n\n";
                    }
                    answer.text += &text;
                }
                Event::Whole(text) if answer.text.is_empty() => answer.text = text,
                Event::Whole(_) => {}
                Event::Action(text) => answer.actions.push(text),
                Event::File(path) => {
                    let path = path.strip_prefix(&folder).map(Path::to_owned).unwrap_or(path);
                    if !answer.files.contains(&path) {
                        answer.files.push(path);
                    }
                }
                Event::Failed(text) => answer.error = Some(text),
                Event::End => {
                    if answer.text.is_empty() && answer.error.is_none() {
                        answer.error = Some("The program ended without an answer.".into());
                    }
                    let good = answer.error.is_none();
                    self.working = None;
                    if let Some(task) = self.data.tasks.iter_mut().find(|t| Some(t.id) == task) {
                        task.done = good;
                        task.chat = Some(id);
                    }
                    if !good {
                        // Later tasks often build on this one.
                        self.waiting.clear();
                    }
                    self.note(shared, id);
                    self.note_tasks(shared);
                    self.save(shared);
                }
            }
        }
        while self.working.is_none()
            && let Some(id) = self.waiting.pop_front()
        {
            self.start_task(ctx, shared, id);
        }
    }

    fn start_task(&mut self, ctx: &egui::Context, shared: &mut Shared, id: u64) {
        let Some(text) = self.data.tasks.iter().find(|t| t.id == id && !t.done).map(|t| t.text.clone()) else { return };
        if !self.send(ctx, shared, None, text, Some(id)) {
            self.waiting.clear();
        }
    }

    /// Writes the last question and answer into the vault.
    fn note(&mut self, shared: &mut Shared, id: u64) {
        let path = shared.settings.vault.clone();
        let (Some(vault), Some(chat)) = (Vault::open(&path), self.data.chat(id)) else { return };
        let [.., question, answer] = &chat.messages[..] else { return };
        let provider = chat.provider.name();
        let known = chat.note.clone().filter(|n| n.0 == path).map(|n| n.1);
        let note = known.map_or_else(|| vault.new_chat(&chat.title, provider, question.time), Ok);
        let written = note.and_then(|note| {
            let turn = Turn {
                provider,
                folder: &chat.folder,
                time: question.time,
                question: &question.text,
                answer: &answer.text,
                actions: &answer.actions,
                files: &answer.files,
                error: answer.error.as_deref(),
            };
            chat.note = Some((path, note.clone()));
            vault.add_turn(&note, &turn)
        });
        match written {
            Ok(()) => shared.status = "Noted in Obsidian.".into(),
            Err(e) => shared.error(e),
        }
    }

    fn note_tasks(&mut self, shared: &mut Shared) {
        let path = &shared.settings.vault;
        let Some(vault) = Vault::open(path) else { return };
        let note = |chat: Option<u64>| {
            let chat = self.data.chats.iter().find(|c| Some(c.id) == chat)?;
            chat.note.as_ref().filter(|n| n.0 == *path).map(|n| n.1.clone())
        };
        let list: Vec<_> = self.data.tasks.iter().map(|t| (t.done, t.text.clone(), note(t.chat))).collect();
        if let Err(e) = vault.write_tasks(&list) {
            shared.error(e);
        }
    }

    // ------------------------------------------------------------ views

    /// Who answers, where it works and what it may do
    fn options(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let idle = self.working.is_none();
        let data = &mut self.data;
        let mut chat = self.open.and_then(|id| data.chats.iter_mut().find(|c| c.id == id));
        let started = chat.is_some();
        let (mut provider, mut folder, mut write) = match &chat {
            Some(c) => (c.provider, c.folder.clone(), c.write),
            None => (data.provider, data.folder.clone(), data.write),
        };
        ui.add_enabled_ui(idle, |ui| {
            ui.horizontal_wrapped(|ui| {
                for p in Provider::ALL {
                    // A conversation stays with the program that knows it.
                    ui.add_enabled_ui(!started || p == provider, |ui| {
                        let look = if p == provider { Kind::Accent } else { Kind::Standard };
                        if theme::button(ui, "", p.name(), look).clicked() {
                            provider = p;
                        }
                    });
                }
                theme::separator(ui);
                let name = if folder.as_os_str().is_empty() { "Choose the working folder".into() } else { kit::file_name(&folder) };
                ui.add_enabled_ui(!started, |ui| {
                    if theme::button(ui, icon::FOLDER_OPEN, &name, Kind::Standard).on_hover_text(folder.display().to_string()).clicked()
                        && let Some(path) = rfd::FileDialog::new().set_title("Folder the assistant works in").pick_folder()
                    {
                        folder = path;
                    }
                });
                ui.checkbox(&mut write, "May change files").on_hover_text("In the working folder. Without this it is told to only read. Copy important files first");
                if let Some(chat) = &mut chat {
                    kit::text_field(ui, &mut chat.model, 150.0, "Model (standard)");
                }
            });
        });
        match chat {
            Some(chat) => chat.write = write,
            None if (provider, &folder, write) != (data.provider, &data.folder, data.write) => {
                (data.provider, data.folder, data.write) = (provider, folder, write);
                self.save(shared);
            }
            None => {}
        }
    }

    /// Says how to get a program that is missing.
    fn missing(&mut self, ui: &mut Ui, shared: &mut Shared, provider: Provider) {
        ui.label(strong(format!("{} was not found on this computer", provider.name()), 16.0));
        let text = format!(
            "The app works with the command line program of {}. Install it in the terminal, sign in there once, then check again. An account of {} is needed; what it costs depends on your plan there.",
            provider.name(),
            provider.company()
        );
        ui.label(text);
        for (title, command) in ["Install", "Sign in"].iter().zip(provider.setup()) {
            ui.horizontal(|ui| {
                ui.label(*title);
                ui.label(RichText::new(command).monospace());
                if theme::button(ui, icon::COPY, "", Kind::Ghost).on_hover_text("Copy").clicked() {
                    ui.ctx().copy_text(command.into());
                }
            });
        }
        if provider == Provider::Gemini {
            caption(ui, "Google replaced Gemini CLI with another program for free accounts in June 2026. It needs a paid account or an API key.", 12.0);
        }
        ui.horizontal(|ui| {
            if theme::button(ui, icon::ARROWS_CLOCKWISE, "Check again", Kind::Accent).clicked() {
                self.programs.clear();
            }
            if theme::button(ui, icon::FILE, "Choose the program", Kind::Standard).clicked()
                && let Some(path) = rfd::FileDialog::new().pick_file()
            {
                shared.settings.assistants.insert(provider.program().into(), path.display().to_string());
                shared.save();
            }
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        if theme::button(ui, icon::PLUS, "New chat", Kind::Standard).clicked() {
            self.open = None;
        }
        ui.add_space(4.0);
        ScrollArea::vertical().id_salt("chats").auto_shrink(false).show(ui, |ui| {
            for chat in &self.data.chats {
                let working = self.working.as_ref().is_some_and(|w| w.chat == chat.id);
                let (date, time) = vault::local_time(chat.messages.last().map_or(0, |m| m.time));
                let detail = if working { "Working…".into() } else { format!("{}, {date} {time}", chat.provider.name()) };
                let row = kit::list_row(ui, self.open == Some(chat.id), &chat.title, &detail);
                if row.clicked() {
                    self.open = Some(chat.id);
                }
                row.context_menu(|ui| {
                    if ui.add_enabled(!working, egui::Button::new("Delete chat")).clicked() {
                        self.delete = Some(chat.id);
                        ui.close();
                    }
                });
            }
        });
    }

    fn chat(&mut self, ui: &mut Ui, shared: &mut Shared) {
        self.options(ui, shared);
        theme::line(ui);
        let current = self.open.and_then(|id| self.data.chats.iter().position(|c| c.id == id));
        let provider = current.map_or(self.data.provider, |i| self.data.chats[i].provider);
        let there = self.program(shared, provider).is_some();
        let working = self.working.as_ref().is_some_and(|w| Some(w.chat) == self.open);
        let height = (ui.available_height() - 118.0).max(80.0);
        ScrollArea::vertical().id_salt(("chat", self.open)).auto_shrink(false).max_height(height).stick_to_bottom(true).show(ui, |ui| {
            if !there {
                self.missing(ui, shared, provider);
            }
            match current {
                Some(i) => {
                    let chat = &self.data.chats[i];
                    for (n, message) in chat.messages.iter().enumerate() {
                        let last = working && n + 1 == chat.messages.len();
                        ui.push_id(n, |ui| bubble(ui, message, chat.provider, last));
                    }
                }
                None if there => {
                    ui.label(strong("What should be done?", 18.0));
                    ui.label("Ask a question or describe a task. The assistant sees the files in the working folder.");
                    caption(
                        ui,
                        format!("What you write, and the files it reads, are sent to {} by its own program. Torqsmith stores no keys or passwords.", provider.company()),
                        12.0,
                    );
                }
                None => {}
            }
        });
        ui.add_space(6.0);
        let enter = ui.ctx().memory(|m| m.has_focus(egui::Id::unique("assistant-input"))) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let edit = egui::TextEdit::multiline(&mut self.input).id(egui::Id::unique("assistant-input")).desired_rows(3).desired_width(f32::INFINITY);
        ScrollArea::vertical().id_salt("input").max_height(66.0).show(ui, |ui| ui.add(edit.hint_text("Message (Enter sends, Shift+Enter starts a new line)").margin(vec2(8.0, 6.0))));
        ui.horizontal(|ui| {
            if theme::button(ui, icon::PAPERCLIP, "Add file path", Kind::Ghost).clicked()
                && let Some(paths) = rfd::FileDialog::new().pick_files()
            {
                self.attach(&paths);
            }
            if working {
                if theme::button(ui, icon::STOP, "Stop", Kind::Standard).clicked() {
                    self.stop();
                }
                ui.spinner();
            } else {
                let no_folder = current.map_or(&self.data.folder, |i| &self.data.chats[i].folder).as_os_str().is_empty();
                let ready = there && self.working.is_none() && !self.input.trim().is_empty() && !no_folder;
                let click = kit::command(ui, icon::PAPER_PLANE_RIGHT, "Send", "Starts the assistant", ready);
                if (click || enter) && ready {
                    let text = std::mem::take(&mut self.input).trim().to_owned();
                    if !self.send(&ui.ctx().clone(), shared, self.open, text.clone(), None) {
                        self.input = text;
                    }
                }
                if no_folder {
                    caption(ui, "Choose the working folder first.", 12.0);
                } else if self.working.is_some() {
                    caption(ui, "Another chat is still working.", 12.0);
                }
            }
        });
    }

    fn stop(&mut self) {
        self.waiting.clear();
        if let Some(working) = &self.working {
            working.run.stop();
            if let Some(answer) = self.data.chat(working.chat).and_then(|c| c.messages.last_mut()) {
                answer.error = Some("Stopped".into());
            }
        }
    }

    fn attach(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if !self.input.is_empty() && !self.input.ends_with('\n') {
                self.input.push('\n');
            }
            self.input += &format!("{}\n", path.display());
        }
    }

    fn tasks(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label("Write down what has to be done. Each task gets a chat of its own; several run one after the other.");
        self.open = None;
        self.options(ui, shared);
        let provider = self.data.provider;
        let there = self.program(shared, provider).is_some();
        if !there {
            self.missing(ui, shared, provider);
        }
        theme::line(ui);
        let mut add = false;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 260.0).max(120.0);
            kit::text_field(ui, &mut self.new_task, width, "New task");
            add = ui.input(|i| i.key_pressed(Key::Enter));
            add |= theme::button(ui, icon::PLUS, "Add", Kind::Standard).clicked();
            let ready = there && self.working.is_none() && !self.data.folder.as_os_str().is_empty() && self.data.tasks.iter().any(|t| !t.done);
            if kit::command(ui, icon::PLAY, "Run all open", "One after the other. Stops at the first that fails", ready) {
                self.waiting = self.data.tasks.iter().filter(|t| !t.done).map(|t| t.id).collect();
            }
            if self.working.is_some() && theme::button(ui, icon::STOP, "Stop", Kind::Standard).clicked() {
                self.stop();
            }
        });
        let mut changed = false;
        if add && !self.new_task.trim().is_empty() {
            let id = self.data.number();
            let text = std::mem::take(&mut self.new_task).trim().to_owned();
            self.data.tasks.push(Task { id, text, ..Task::default() });
            changed = true;
        }
        let (mut remove, mut start, mut show) = (None, None, None);
        let busy = self.working.as_ref().and_then(|w| w.task);
        let ready = there && self.working.is_none() && !self.data.folder.as_os_str().is_empty();
        ScrollArea::vertical().id_salt("tasks").auto_shrink(false).show(ui, |ui| {
            for task in &mut self.data.tasks {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut task.done, "").changed();
                    if busy == Some(task.id) {
                        ui.spinner();
                    } else if kit::command(ui, icon::PLAY, "", "Start this task", ready && !task.done) {
                        start = Some(task.id);
                    }
                    if kit::command(ui, icon::CHAT_CIRCLE_DOTS, "", "Show the chat", task.chat.is_some()) {
                        show = task.chat;
                    }
                    if kit::command(ui, icon::TRASH, "", "Remove", busy != Some(task.id)) {
                        remove = Some(task.id);
                    }
                    let text = RichText::new(&task.text);
                    ui.add(egui::Label::new(if task.done { text.strikethrough().color(palette(ui).secondary) } else { text }).wrap());
                });
            }
        });
        if let Some(id) = remove {
            self.data.tasks.retain(|t| t.id != id);
            changed = true;
        }
        if changed {
            self.save(shared);
            self.note_tasks(shared);
        }
        if let Some(id) = start {
            self.start_task(&ui.ctx().clone(), shared, id);
        }
        if show.is_some() {
            (self.open, self.view) = (show, View::Chat);
        }
    }

    fn obsidian(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label("Chats, tasks and saved files are written as notes into the folder Torqsmith of your vault. Nothing else there is changed.");
        ui.add_space(6.0);
        let mut chosen = None;
        if shared.settings.vault.is_empty() {
            let vaults = self.vaults.get_or_insert_with(vault::known);
            if vaults.is_empty() {
                caption(ui, "Obsidian lists no vaults on this computer. Choose the folder of your vault yourself.", 12.0);
            }
            for path in vaults.iter() {
                if kit::list_row(ui, false, &kit::file_name(path), &path.display().to_string()).clicked() {
                    chosen = Some(path.clone());
                }
            }
        } else {
            let path = PathBuf::from(&shared.settings.vault);
            ui.label(strong(format!("Connected: {}", kit::file_name(&path)), 16.0));
            caption(ui, path.display().to_string(), 12.0);
            if !path.is_dir() {
                ui.label(RichText::new("This folder is missing. Nothing can be written there.").color(palette(ui).critical));
            }
            let mut log = shared.settings.vault_log;
            if ui.checkbox(&mut log, "Keep a diary of saved files").changed() {
                shared.settings.vault_log = log;
                shared.save();
            }
        }
        ui.horizontal(|ui| {
            if theme::button(ui, icon::FOLDER_OPEN, "Choose a vault", Kind::Standard).clicked() {
                chosen = rfd::FileDialog::new().set_title("Folder of the Obsidian vault").pick_folder();
            }
            if !shared.settings.vault.is_empty() {
                let index = vault::Vault::open(&shared.settings.vault).map(|v| v.index_note()).unwrap_or_default();
                let there = Path::new(&shared.settings.vault).join(&index).is_file();
                if kit::command(ui, icon::ARROW_SQUARE_OUT, "Open in Obsidian", "Shows the overview note", there) {
                    shared.open_url(&vault::link(&shared.settings.vault, &index));
                }
                if theme::button(ui, icon::X, "Disconnect", Kind::Ghost).on_hover_text("The notes stay").clicked() {
                    shared.settings.vault.clear();
                    shared.save();
                }
            }
        });
        if let Some(path) = chosen {
            if vault::is_vault(&path) {
                shared.settings.vault = path.display().to_string();
                shared.save();
                self.note_tasks(shared);
                if let Some(vault) = Vault::open(&shared.settings.vault)
                    && let Err(e) = vault.log(store::now(), "Connected with Torqsmith")
                {
                    shared.error(e);
                }
            } else {
                shared.error("This folder is no Obsidian vault. Open it in Obsidian once, then choose it again.");
            }
        }
    }
}

fn bubble(ui: &mut Ui, message: &Message, provider: Provider, working: bool) {
    let p = palette(ui);
    let (_, clock) = vault::local_time(message.time);
    let fill = if message.own { p.control_hover } else { p.card };
    theme::glass(ui, fill, 12, 10, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(strong(if message.own { "You" } else { provider.name() }, 13.0));
            caption(ui, &clock, 11.0);
            if !message.text.is_empty() && theme::button(ui, icon::COPY, "", Kind::Ghost).on_hover_text("Copy the text").clicked() {
                ui.ctx().copy_text(message.text.clone());
            }
        });
        if message.own {
            ui.label(&message.text);
        } else {
            markdown::show(ui, &message.text);
        }
        if working {
            ui.horizontal(|ui| {
                ui.spinner();
                caption(ui, message.actions.last().map_or("Working…", String::as_str), 12.0);
            });
        }
        if !message.files.is_empty() {
            let names: Vec<String> = message.files.iter().map(|f| f.display().to_string()).collect();
            ui.label(RichText::new(format!("Changed: {}", names.join(", "))).size(12.0));
        }
        if !message.actions.is_empty() && !working {
            ui.collapsing(format!("Steps ({})", message.actions.len()), |ui| {
                message.actions.iter().for_each(|a| {
                    ui.label(RichText::new(a).monospace().size(11.0));
                });
            });
        }
        if let Some(error) = &message.error {
            ui.label(RichText::new(error).color(p.critical));
        }
    });
    ui.add_space(6.0);
}

impl ToolPage for AssistantPage {
    fn show(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx, shared);
        if let Some(id) = self.delete {
            let answer = kit::dialog(&ctx, "Delete this chat?", "Delete", true, |ui| {
                ui.label("It is removed from this app. Its note in Obsidian stays.");
            });
            if let Some(yes) = answer {
                self.delete = None;
                if yes {
                    self.data.chats.retain(|c| c.id != id);
                    self.open = self.open.filter(|o| *o != id);
                    self.save(shared);
                }
            }
        }
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            theme::page_header(ui, "Assistant", "Give Claude, Codex or Gemini tasks for your mod. Everything can be written down in Obsidian.", |ui| {
                for (view, title) in [(View::Chat, "Chat"), (View::Tasks, "Tasks"), (View::Obsidian, "Obsidian")] {
                    if kit::pivot(ui, self.view == view, title) {
                        self.view = view;
                    }
                }
            });
            match self.view {
                View::Chat => kit::columns(ui, &[1.0, 3.2], |ui, i| if i == 0 { self.list(ui) } else { self.chat(ui, shared) }),
                View::Tasks => kit::columns(ui, &[1.0], |ui, _| self.tasks(ui, shared)),
                View::Obsidian => kit::columns(ui, &[1.0], |ui, _| self.obsidian(ui, shared)),
            }
        });
    }

    fn open(&mut self, _ctx: &egui::Context, _shared: &mut Shared, path: PathBuf) {
        self.view = View::Chat;
        self.attach(&[path]);
    }

    #[cfg(test)]
    fn demo(&mut self, _what: &str) {
        self.data = Data { folder: "/mods/por_911turbos_23".into(), ..Data::default() };
        let id = self.new_chat("Check the carbin of my car for missing models");
        let answer = Message {
            text: "Two models are missing:\n\n- `bumperF_a.modelbin`\n- `hood_b.modelbin`\n\nI corrected the paths in **por_911turbos_23.xml**.".into(),
            actions: vec!["Read por_911turbos_23.xml".into(), "Edit por_911turbos_23.xml".into()],
            files: vec!["por_911turbos_23.xml".into()],
            time: 1_798_000_000,
            ..Message::default()
        };
        let question = Message { own: true, text: "Check the carbin of my car for missing models".into(), time: 1_798_000_000, ..Message::default() };
        self.data.chat(id).unwrap().messages = vec![question, answer];
        self.data.tasks = vec![Task { id: 7, text: "Rename all textures".into(), ..Task::default() }, Task { id: 8, text: "Write a description".into(), done: true, chat: Some(id) }];
        match std::env::var("TORQSMITH_DEMO").as_deref() {
            Ok("tasks") => self.view = View::Tasks,
            Ok("obsidian") => self.view = View::Obsidian,
            Ok("new") => {}
            _ => self.open = Some(id),
        }
    }
}
