use std::path::{Path, PathBuf};

use egui::Context;
use perlune_core::convert::Style;
use perlune_core::format::{Creation, Size};
use perlune_core::language::Language;
use perlune_core::library::Library;
use perlune_core::project::{FileError, write_atomically};
use perlune_core::weave::Technique;
use perlune_presence::{Presence, Work};
use serde::{Deserialize, Serialize};

use crate::bead_art::BeadArt;
use crate::texts::Text;

const RECENT_LIMIT: usize = 6;
const TOAST_SECONDS: f64 = 5.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    shows_activity: bool,
    recent: Vec<PathBuf>,
}

pub struct Toast {
    pub message: String,
    pub file: Option<PathBuf>,
    expires: f64,
}

pub struct Shared {
    pub library: Library,
    pub art: BeadArt,
    pub toast: Option<Toast>,
    settings: Settings,
    presence: Presence,
    folder: PathBuf,
    library_revision: u64,
}

impl Shared {
    pub fn load(ctx: &Context, folder: PathBuf) -> Self {
        let mut shared = Self {
            library: Library::default(),
            art: BeadArt::new(ctx),
            toast: None,
            settings: read_settings(&folder.join("settings.json")),
            presence: Presence::start(),
            library_revision: 0,
            folder,
        };
        shared.presence.set_enabled(shared.settings.shows_activity);
        match Library::load(&shared.library_path()) {
            Ok(library) => shared.library = library,
            Err(_) => {
                let damaged = shared.library_path().with_extension("damaged.json");
                let kept = std::fs::rename(shared.library_path(), damaged).is_ok();
                if kept {
                    shared.notify(ctx, shared.text(Text::LibraryDamaged).to_owned());
                }
            }
        }
        shared
    }

    fn library_path(&self) -> PathBuf {
        self.folder.join("library.json")
    }

    pub fn language(&self) -> Language {
        self.settings.language
    }

    pub fn set_language(&mut self, ctx: &Context, language: Language) {
        self.settings.language = language;
        self.library_revision += 1;
        self.save_settings(ctx);
    }

    pub fn shows_activity(&self) -> bool {
        self.settings.shows_activity
    }

    pub fn show_activity(&mut self, ctx: &Context, is_shown: bool) {
        self.settings.shows_activity = is_shown;
        self.presence.set_enabled(is_shown);
        self.save_settings(ctx);
    }

    pub fn announce(&self, work: Work) {
        self.presence.set_work(work);
    }

    pub fn creation_name(&self, creation: Creation) -> &'static str {
        self.text(match creation {
            Creation::Earrings => Text::Earrings,
            Creation::Bracelet => Text::Bracelet,
            Creation::Brooch => Text::Brooch,
            Creation::Custom => Text::Custom,
        })
    }

    pub fn creation_hint(&self, creation: Creation) -> &'static str {
        self.text(match creation {
            Creation::Earrings => Text::EarringsHint,
            Creation::Bracelet => Text::BraceletHint,
            Creation::Brooch => Text::BroochHint,
            Creation::Custom => Text::CustomHint,
        })
    }

    pub fn size_name(&self, creation: Creation, size: Size) -> &'static str {
        self.text(match (creation, size) {
            (Creation::Bracelet, Size::Small) => Text::SizeNarrow,
            (Creation::Bracelet, Size::Large) => Text::SizeWide,
            (_, Size::Small) => Text::SizeSmall,
            (_, Size::Classic) => Text::SizeClassic,
            (_, Size::Large) => Text::SizeLarge,
        })
    }

    pub fn text(&self, text: Text) -> &'static str {
        text.get(self.language())
    }

    pub fn library_revision(&self) -> u64 {
        self.library_revision
    }

    pub fn library_changed(&mut self, ctx: &Context) {
        self.library_revision += 1;
        if let Err(error) = self.library.save(&self.library_path()) {
            self.report(ctx, &error);
        }
    }

    pub fn recent(&self) -> &[PathBuf] {
        &self.settings.recent
    }

    pub fn remember(&mut self, ctx: &Context, path: &Path) {
        self.settings.recent.retain(|known| known != path);
        self.settings.recent.insert(0, path.to_owned());
        self.settings.recent.truncate(RECENT_LIMIT);
        self.save_settings(ctx);
    }

    pub fn forget(&mut self, ctx: &Context, path: &Path) {
        self.settings.recent.retain(|known| known != path);
        self.save_settings(ctx);
    }

    fn save_settings(&mut self, ctx: &Context) {
        let saved = serde_json::to_vec_pretty(&self.settings)
            .map_err(FileError::from)
            .and_then(|bytes| write_atomically(&self.folder.join("settings.json"), &bytes));
        if let Err(error) = saved {
            self.report(ctx, &error);
        }
    }

    pub fn notify(&mut self, ctx: &Context, message: String) {
        self.show_toast(ctx, message, None);
    }

    pub fn notify_file(&mut self, ctx: &Context, message: String, file: PathBuf) {
        self.show_toast(ctx, message, Some(file));
    }

    fn show_toast(&mut self, ctx: &Context, message: String, file: Option<PathBuf>) {
        self.toast = Some(Toast {
            message,
            file,
            expires: ctx.input(|input| input.time) + TOAST_SECONDS,
        });
    }

    pub fn keep_toast(&mut self, ctx: &Context) {
        if let Some(toast) = &mut self.toast {
            toast.expires = ctx.input(|input| input.time) + TOAST_SECONDS;
        }
    }

    pub fn expire_toast(&mut self, ctx: &Context) {
        if let Some(toast) = &self.toast {
            let left = toast.expires - ctx.input(|input| input.time);
            if left <= 0.0 {
                self.toast = None;
            } else {
                ctx.request_repaint_after_secs(left as f32);
            }
        }
    }

    pub fn report(&mut self, ctx: &Context, error: &FileError) {
        let message = match error {
            FileError::Io(_) => Text::ErrorFile,
            FileError::Damaged(_)
            | FileError::DamagedEncoding
            | FileError::DamagedImage(_)
            | FileError::DamagedMask(_) => Text::ErrorDamaged,
            FileError::NotAProject => Text::ErrorNotAProject,
            FileError::TooRecent(_) => Text::ErrorTooRecent,
        };
        self.notify(ctx, self.text(message).to_owned());
    }

    pub fn technique_name(&self, technique: Technique) -> &'static str {
        self.text(match technique {
            Technique::BrickStitch => Text::BrickStitch,
            Technique::Loom => Text::Loom,
        })
    }

    pub fn style_name(&self, style: Style) -> &'static str {
        self.text(match style {
            Style::Recognition => Text::StyleRecognition,
            Style::Silhouette => Text::StyleSilhouette,
            Style::Colors => Text::StyleColors,
            Style::Detailed => Text::StyleDetailed,
            Style::Custom => Text::StyleCustom,
        })
    }

    pub fn centimeters(&self, millimeters: f32) -> String {
        self.language().decimal(millimeters / 10.0, 1)
    }

    pub fn size(&self, (width, height): (f32, f32)) -> String {
        format!(
            "{} × {} cm",
            self.centimeters(width),
            self.centimeters(height)
        )
    }

    pub fn beads(&self, count: usize) -> String {
        let unit = if count > 1 { Text::Beads } else { Text::Bead };
        format!("{} {}", self.integer(count), self.text(unit))
    }

    pub fn colors(&self, count: usize) -> String {
        let unit = if count > 1 { Text::Colors } else { Text::Color };
        format!("{count} {}", self.text(unit))
    }

    pub fn grams(&self, grams: f32) -> String {
        let rounded_up = (grams * 10.0).ceil() / 10.0;
        format!("{} g", self.language().decimal(rounded_up, 1))
    }

    pub fn integer(&self, value: usize) -> String {
        let digits = value.to_string();
        let separator = match self.language() {
            Language::French => '\u{a0}',
            Language::English => ',',
        };
        let mut grouped = String::new();
        for (position, digit) in digits.chars().enumerate() {
            if position > 0 && (digits.len() - position).is_multiple_of(3) {
                grouped.push(separator);
            }
            grouped.push(digit);
        }
        grouped
    }
}

fn read_settings(path: &Path) -> Settings {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}
