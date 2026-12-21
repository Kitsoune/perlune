use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use egui::{Align, Align2, Context, Frame, Layout, Ui, ViewportCommand, vec2};
use egui_phosphor::regular as icon;
use perlune_core::format::Creation;
use perlune_core::pattern::Pattern;
use perlune_core::photo::Photo;
use perlune_core::project::{EXTENSION, Project, write_atomically};
use perlune_core::weave::Technique;
use perlune_presence::Work;

use crate::action::Action;
use crate::beads::{BeadsScreen, dialog_buttons};
use crate::create::CreateScreen;
use crate::draw::DrawScreen;
use crate::editor::EditorScreen;
use crate::export_dialog::{Choice, ExportDialog};
use crate::home::{HomeScreen, drop_overlay};
use crate::reading::ReadingScreen;
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{button, dialog, primary_button, quiet_button};

const PICTURE_EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];

enum Screen {
    Home,
    Beads,
    Create(Box<CreateScreen>),
    Draw(Box<DrawScreen>),
    Read(Box<ReadingScreen>),
    Edit(Box<EditorScreen>),
}

enum Departure {
    Home,
    Quit,
    Open(PathBuf),
}

pub struct PerluneApp {
    shared: Shared,
    screen: Screen,
    home: HomeScreen,
    beads: BeadsScreen,
    export: Option<ExportDialog>,
    running_export: Option<Receiver<Result<PathBuf, Text>>>,
    departure: Option<Departure>,
    confirm_rework: bool,
    leaving: bool,
    intro: Option<f64>,
    shows_intro: bool,
}

impl PerluneApp {
    pub fn new(ctx: &Context, data_folder: PathBuf) -> Self {
        theme::install(ctx);
        Self {
            shared: Shared::load(ctx, data_folder),
            screen: Screen::Home,
            home: HomeScreen::new(),
            beads: BeadsScreen::default(),
            export: None,
            running_export: None,
            departure: None,
            confirm_rework: false,
            leaving: false,
            intro: None,
            shows_intro: true,
        }
    }

    pub fn skip_intro(&mut self) {
        self.shows_intro = false;
    }

    pub fn replay_intro(&mut self) {
        self.shows_intro = true;
        self.intro = None;
    }

    pub fn open_file(&mut self, ctx: &Context, path: &Path) {
        let is_project = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION));
        if is_project {
            self.open_project(ctx, path);
        } else {
            self.open_image(ctx, path);
        }
    }

    pub fn is_computing(&self) -> bool {
        match &self.screen {
            Screen::Create(create) => create.is_computing(),
            Screen::Read(reading) => reading.is_computing(),
            Screen::Home | Screen::Beads | Screen::Draw(_) | Screen::Edit(_) => false,
        }
    }

    pub fn selected_pixels(&self) -> Option<usize> {
        match &self.screen {
            Screen::Create(create) => create.selected_pixels(),
            _ => None,
        }
    }

    pub fn open_project_snapshot(&self) -> Option<Project> {
        match &self.screen {
            Screen::Edit(editor) => Some(editor.project()),
            _ => None,
        }
    }

    fn open_image(&mut self, ctx: &Context, path: &Path) {
        let Ok(photo) = Photo::open(path) else {
            let message = self.shared.text(Text::ErrorImage).to_owned();
            self.shared.notify(ctx, message);
            return;
        };
        let name = CreateScreen::name_from(path);
        match &mut self.screen {
            Screen::Create(create) => create.set_picture(ctx, photo, None, name),
            Screen::Read(_) => {
                self.screen = Screen::Read(Box::new(ReadingScreen::new(ctx, photo, name)));
            }
            Screen::Home | Screen::Beads | Screen::Draw(_) | Screen::Edit(_) => {
                let mut create = CreateScreen::new(ctx, Creation::Earrings);
                create.set_picture(ctx, photo, None, name);
                self.screen = Screen::Create(Box::new(create));
            }
        }
    }

    pub fn read_beadwork(&mut self, ctx: &Context, path: &Path) {
        match Photo::open(path) {
            Ok(photo) => {
                let name = CreateScreen::name_from(path);
                self.screen = Screen::Read(Box::new(ReadingScreen::new(ctx, photo, name)));
            }
            Err(_) => {
                let message = self.shared.text(Text::ErrorImage).to_owned();
                self.shared.notify(ctx, message);
            }
        }
    }

    fn pick_picture(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter(self.shared.text(Text::PictureFiles), &PICTURE_EXTENSIONS)
            .pick_file()
    }

    fn announce_work(&self) {
        let woven = |technique| match technique {
            Technique::BrickStitch => Work::BrickStitch,
            Technique::Loom => Work::Loom,
        };
        self.shared.announce(match &self.screen {
            Screen::Home | Screen::Beads => Work::Idle,
            Screen::Read(_) => Work::PreparingPicture,
            Screen::Create(create) => woven(create.technique()),
            Screen::Draw(draw) => woven(draw.technique()),
            Screen::Edit(editor) => woven(editor.pattern().technique()),
        });
    }

    fn open_project(&mut self, ctx: &Context, path: &Path) {
        match Project::load(path) {
            Ok(project) => {
                self.shared.remember(ctx, path);
                let name = CreateScreen::name_from(path);
                let editor = EditorScreen::opened(project, name, Some(path.to_owned()));
                self.screen = Screen::Edit(Box::new(editor));
            }
            Err(error) => {
                self.shared.forget(ctx, path);
                self.shared.report(ctx, &error);
            }
        }
    }

    fn has_unsaved_work(&self) -> bool {
        matches!(&self.screen, Screen::Edit(editor) if !editor.is_saved())
    }

    fn depart(&mut self, ctx: &Context, departure: Departure) {
        if self.has_unsaved_work() {
            self.departure = Some(departure);
        } else {
            self.leave(ctx, departure);
        }
    }

    fn leave(&mut self, ctx: &Context, departure: Departure) {
        match departure {
            Departure::Home => self.screen = Screen::Home,
            Departure::Open(path) => self.open_file(ctx, &path),
            Departure::Quit => {
                self.leaving = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn perform(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::Back => self.screen = Screen::Home,
            Action::StartFromImage => {
                self.screen = Screen::Create(Box::new(CreateScreen::new(ctx, Creation::Earrings)));
            }
            Action::Draw => self.screen = Screen::Draw(Box::new(DrawScreen::new())),
            Action::ReadBeadwork(photo, name) => {
                self.screen = Screen::Read(Box::new(ReadingScreen::new(ctx, *photo, name)));
            }
            Action::RebuildFromPhoto => {
                if let Some(path) = self.pick_picture() {
                    self.read_beadwork(ctx, &path);
                }
            }
            Action::Home => self.depart(ctx, Departure::Home),
            Action::ShowBeads => self.screen = Screen::Beads,
            Action::ChooseImage => {
                if let Some(path) = self.pick_picture() {
                    self.open_image(ctx, &path);
                }
            }
            Action::ChooseProject => {
                let picked = rfd::FileDialog::new()
                    .add_filter(self.shared.text(Text::ProjectFiles), &[EXTENSION])
                    .pick_file();
                if let Some(path) = picked {
                    self.open_project(ctx, &path);
                }
            }
            Action::OpenProject(path) => self.open_project(ctx, &path),
            Action::StartEditing(project, name) => {
                let editor = EditorScreen::created(ctx, *project, name);
                self.screen = Screen::Edit(Box::new(editor));
            }
            Action::Rework => {
                if matches!(&self.screen, Screen::Edit(editor) if editor.is_retouched()) {
                    self.confirm_rework = true;
                } else {
                    self.rework(ctx);
                }
            }
            Action::Save => {
                self.save(ctx);
            }
            Action::Export => self.export = Some(ExportDialog::default()),
        }
    }

    fn rework(&mut self, ctx: &Context) {
        if let Screen::Edit(editor) = &self.screen
            && let Some(source) = editor.source()
        {
            let grid = editor.pattern().grid();
            let create = CreateScreen::rework(ctx, source, grid, editor.name.clone());
            self.screen = Screen::Create(Box::new(create));
        }
    }

    fn save(&mut self, ctx: &Context) -> bool {
        let Screen::Edit(editor) = &mut self.screen else {
            return false;
        };
        let path = editor.path.clone().or_else(|| {
            rfd::FileDialog::new()
                .add_filter(self.shared.text(Text::ProjectFiles), &[EXTENSION])
                .set_file_name(format!("{}.{EXTENSION}", file_name(&self.shared, editor)))
                .save_file()
        });
        let Some(path) = path else {
            return false;
        };
        match editor.project().save(&path) {
            Ok(()) => {
                editor.name = CreateScreen::name_from(&path);
                editor.mark_saved(path.clone());
                self.shared.remember(ctx, &path);
                self.home.refresh();
                let message = self.shared.text(Text::Saved).to_owned();
                self.shared.notify(ctx, message);
                true
            }
            Err(error) => {
                self.shared.report(ctx, &error);
                false
            }
        }
    }

    fn dialogs(&mut self, ui: &Ui) {
        self.export_dialog(ui);
        self.finish_export(ui.ctx());
        self.departure_dialog(ui);
        self.rework_dialog(ui);
    }

    fn export_dialog(&mut self, ui: &Ui) {
        let (Some(dialog), Screen::Edit(editor)) = (&mut self.export, &self.screen) else {
            return;
        };
        match dialog.show(ui, &self.shared) {
            Choice::Waiting => {}
            Choice::Cancelled => self.export = None,
            Choice::Confirmed => {
                let extension = dialog.format.extension();
                let name = file_name(&self.shared, editor);
                let picked = rfd::FileDialog::new()
                    .add_filter(self.shared.text(dialog.format.label()), &[extension])
                    .set_file_name(format!("{name}.{extension}"))
                    .save_file();
                let Some(path) = picked else {
                    return;
                };
                let (dialog, pattern) = (dialog.clone(), editor.pattern().clone());
                self.export = None;
                self.start_export(ui.ctx(), dialog, pattern, name, path);
            }
        }
    }

    fn start_export(
        &mut self,
        ctx: &Context,
        dialog: ExportDialog,
        pattern: Pattern,
        title: String,
        path: PathBuf,
    ) {
        let (sender, receiver) = channel();
        let language = self.shared.language();
        let waker = ctx.clone();
        thread::spawn(move || {
            let result = dialog
                .export(&pattern, &title, language)
                .map_err(|_| Text::ErrorExport)
                .and_then(|bytes| write_atomically(&path, &bytes).map_err(|_| Text::ErrorFile))
                .map(|()| path);
            if sender.send(result).is_ok() {
                waker.request_repaint();
            }
        });
        self.running_export = Some(receiver);
        let message = self.shared.text(Text::Exporting).to_owned();
        self.shared.notify(ctx, message);
    }

    fn finish_export(&mut self, ctx: &Context) {
        let Some(receiver) = &self.running_export else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(path)) => {
                let message = self.shared.text(Text::Exported).to_owned();
                self.shared.notify_file(ctx, message, path);
            }
            Ok(Err(problem)) => {
                let message = self.shared.text(problem).to_owned();
                self.shared.notify(ctx, message);
            }
            Err(TryRecvError::Empty) => {
                self.shared.keep_toast(ctx);
                return;
            }
            Err(TryRecvError::Disconnected) => {
                let message = self.shared.text(Text::ErrorExport).to_owned();
                self.shared.notify(ctx, message);
            }
        }
        self.running_export = None;
    }

    fn departure_dialog(&mut self, ui: &Ui) {
        if self.departure.is_none() {
            return;
        }
        let shared = &self.shared;
        let mut save = false;
        let mut discard = false;
        let mut cancel = false;
        let response = dialog(ui, "unsaved").show(ui.ctx(), |ui| {
            ui.set_width(460.0);
            ui.label(theme::heading(shared.text(Text::UnsavedTitle)));
            ui.label(shared.text(Text::UnsavedWarning));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                discard = quiet_button(ui, shared.text(Text::DontSave)).clicked();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    save = primary_button(ui, shared.text(Text::Save), true).clicked();
                    cancel = button(ui, shared.text(Text::Cancel)).clicked();
                });
            });
        });
        cancel |= response.should_close();
        if discard || (save && self.save(ui.ctx())) {
            if let Some(departure) = self.departure.take() {
                self.leave(ui.ctx(), departure);
            }
        } else if cancel {
            self.departure = None;
        }
    }

    fn rework_dialog(&mut self, ui: &Ui) {
        if !self.confirm_rework {
            return;
        }
        let shared = &self.shared;
        let (mut confirmed, mut cancelled) = (false, false);
        let response = dialog(ui, "rework").show(ui.ctx(), |ui| {
            ui.set_width(440.0);
            ui.label(theme::heading(shared.text(Text::ReworkTitle)));
            ui.label(shared.text(Text::ReworkWarning));
            (confirmed, cancelled) = dialog_buttons(ui, shared, Text::ReworkConfirm);
        });
        if confirmed {
            self.confirm_rework = false;
            self.rework(ui.ctx());
        } else if cancelled || response.should_close() {
            self.confirm_rework = false;
        }
    }

    fn toast(&mut self, ui: &Ui) {
        self.shared.expire_toast(ui.ctx());
        let Some(toast) = &self.shared.toast else {
            return;
        };
        let mut closed = false;
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0))
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(theme::INK)
                    .corner_radius(theme::RADIUS)
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_max_width(620.0);
                        ui.horizontal(|ui| {
                            let message = egui::RichText::new(&toast.message);
                            ui.label(message.color(theme::SURFACE));
                            if let Some(file) = &toast.file {
                                let open = self.shared.text(Text::OpenFile);
                                let open = format!("{}  {open}", icon::ARROW_SQUARE_OUT);
                                if button(ui, &open).clicked() {
                                    closed = open::that_detached(file).is_ok();
                                }
                            }
                        });
                    });
            });
        if closed {
            self.shared.toast = None;
        }
    }

    fn handle_files(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        let (hovering, dropped) = ctx.input(|input| {
            let dropped = input
                .raw
                .dropped_files
                .first()
                .map(|file| file.path().to_owned());
            (!input.raw.hovered_files.is_empty(), dropped)
        });
        if hovering {
            drop_overlay(ui, &self.shared);
        }
        if let Some(path) = dropped {
            self.depart(ctx, Departure::Open(path));
        }
        let closing = ctx.input(|input| input.viewport().close_requested());
        if closing && !self.leaving && self.has_unsaved_work() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.departure = Some(Departure::Quit);
        }
    }
}

impl eframe::App for PerluneApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let action = match &mut self.screen {
            Screen::Home => self.home.show(ui, &mut self.shared),
            Screen::Beads => self.beads.show(ui, &mut self.shared),
            Screen::Create(create) => create.show(ui, &mut self.shared),
            Screen::Draw(draw) => draw.show(ui, &mut self.shared),
            Screen::Read(reading) => reading.show(ui, &mut self.shared),
            Screen::Edit(editor) => editor.show(ui, &mut self.shared),
        };
        self.dialogs(ui);
        self.toast(ui);
        self.handle_files(ui);
        self.announce_work();
        if self.shows_intro {
            let now = ui.input(|input| input.time);
            let elapsed = (now - *self.intro.get_or_insert(now)) as f32;
            let skipped = ui.input(|input| {
                input.pointer.any_click()
                    || input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
            });
            if skipped || !self.home.intro(ui, &self.shared, elapsed) {
                self.shows_intro = false;
            }
            ui.ctx().request_repaint();
            return;
        }
        if let Some(action) = action {
            self.perform(ui.ctx(), action);
        }
    }
}

fn file_name(shared: &Shared, editor: &EditorScreen) -> String {
    if editor.name.is_empty() {
        shared.text(Text::Untitled).to_owned()
    } else {
        editor.name.clone()
    }
}
