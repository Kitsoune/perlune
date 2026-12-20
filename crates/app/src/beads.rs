use egui::{
    Align, Align2, Button, ComboBox, DragValue, FontFamily, FontId, Layout, RichText, Role,
    ScrollArea, Sense, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::bead::{Bead, find_in_catalog};
use perlune_core::color::Rgb;
use perlune_core::library::LibraryError;

use crate::action::Action;
use crate::bead_art::paint_swatch;
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme::{self, CONTROL_HEIGHT, RADIUS};
use crate::widgets::{button, card, checkbox, dialog, icon_button, primary_button, quiet_button};

const ROW_HEIGHT: f32 = 56.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Stock,
    Collection(usize),
}

impl Scope {
    pub fn beads(self, shared: &Shared) -> Vec<Bead> {
        match self {
            Self::All => shared.library.beads(),
            Self::Stock => shared.library.owned(),
            Self::Collection(position) => shared.library.collection_beads(position),
        }
    }

    pub fn name(self, shared: &Shared) -> String {
        match self {
            Self::All => shared.text(Text::AllBeads).to_owned(),
            Self::Stock => shared.text(Text::MyStock).to_owned(),
            Self::Collection(position) => shared
                .library
                .collections()
                .get(position)
                .map(|collection| collection.name.clone())
                .unwrap_or_default(),
        }
    }
}

pub fn scope_choice(ui: &mut Ui, shared: &Shared, scope: &mut Scope, salt: &str) {
    ComboBox::from_id_salt(salt)
        .selected_text(scope.name(shared))
        .width(ui.available_width().min(320.0) - 8.0)
        .show_ui(ui, |ui| {
            let collections = (0..shared.library.collections().len()).map(Scope::Collection);
            for option in [Scope::All, Scope::Stock].into_iter().chain(collections) {
                ui.selectable_value(scope, option, option.name(shared));
            }
        });
}

#[derive(Default)]
pub struct BeadList {
    search: String,
    focused: bool,
    scope: Scope,
    found: Vec<(Bead, String)>,
    computed_for: Option<(String, Scope, u64)>,
}

impl BeadList {
    fn refresh(&mut self, shared: &Shared) {
        let key = (self.search.clone(), self.scope, shared.library_revision());
        if self.computed_for.as_ref() == Some(&key) {
            return;
        }
        let words: Vec<String> = fold(&self.search)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        self.found = self
            .scope
            .beads(shared)
            .into_iter()
            .map(|bead| {
                let name = bead.localized_name(shared.language());
                (bead, name)
            })
            .filter(|(bead, name)| {
                let haystack = fold(&format!("{} {} {name}", bead.code, bead.short_code()));
                words.iter().all(|word| haystack.contains(word.as_str()))
            })
            .collect();
        self.computed_for = Some(key);
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &Shared, selected: Option<&str>) -> Option<Bead> {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 340.0).max(220.0);
            let search = ui.add_sized(
                vec2(width, CONTROL_HEIGHT),
                TextEdit::singleline(&mut self.search)
                    .hint_text(format!(
                        "{}  {}",
                        icon::MAGNIFYING_GLASS,
                        shared.text(Text::SearchBeads)
                    ))
                    .align(egui::Align2::LEFT_CENTER),
            );
            if !std::mem::replace(&mut self.focused, true) {
                search.request_focus();
            }
            scope_choice(ui, shared, &mut self.scope, "bead-scope");
        });
        self.refresh(shared);
        if self.found.is_empty() {
            ui.add_space(24.0);
            let message = if self.scope == Scope::Stock && self.search.is_empty() {
                Text::StockEmpty
            } else {
                Text::NoBeadFound
            };
            ui.label(theme::soft(shared.text(message)));
            return None;
        }
        let mut clicked = None;
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            ROW_HEIGHT,
            self.found.len(),
            |ui, rows| {
                for (bead, name) in &self.found[rows] {
                    let is_selected = selected == Some(bead.code.as_str());
                    if bead_row(ui, shared, bead, name, is_selected) {
                        clicked = Some(bead.clone());
                    }
                }
            },
        );
        clicked
    }
}

fn bead_row(ui: &mut Ui, shared: &Shared, bead: &Bead, name: &str, selected: bool) -> bool {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let label = format!("{} {name}", bead.code);
        WidgetInfo::selected(Role::Button, true, selected, label)
    });
    let painter = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        let fill = if selected {
            theme::ACCENT_TINT
        } else {
            theme::SURFACE
        };
        painter.rect_filled(rect, RADIUS, fill);
    }
    let swatch =
        egui::Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), vec2(44.0, 38.0));
    paint_swatch(painter, &shared.art, swatch, bead);
    let left = rect.left() + 70.0;
    let body = FontId::new(17.0, FontFamily::Proportional);
    painter.text(
        pos2(left, rect.center().y),
        Align2::LEFT_CENTER,
        &bead.code,
        FontId::new(17.0, theme::semibold()),
        theme::INK,
    );
    let ink = if bead.discontinued {
        theme::INK_SOFT
    } else {
        theme::INK
    };
    painter.text(
        pos2(left + 92.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        body.clone(),
        ink,
    );
    if let Some(grams) = shared.library.stock_grams(&bead.code) {
        let stock = format!("{}  {}", icon::CHECK_CIRCLE, shared.grams(grams));
        painter.text(
            pos2(rect.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            stock,
            body,
            theme::INK,
        );
    }
    response.clicked()
}

fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

pub enum Picked {
    Waiting,
    Cancelled,
    Chosen(Bead),
}

#[derive(Default)]
pub struct BeadPicker {
    list: BeadList,
}

impl BeadPicker {
    pub fn show(&mut self, ui: &Ui, shared: &Shared, title: &str) -> Picked {
        let mut picked = Picked::Waiting;
        let response = dialog(ui, "bead-picker").show(ui.ctx(), |ui| {
            let available = ui.ctx().content_rect().size();
            ui.set_width((available.x - 120.0).min(760.0));
            ui.set_height((available.y - 140.0).min(620.0));
            ui.horizontal(|ui| {
                ui.label(theme::heading(title));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, icon::X, shared.text(Text::Close), true).clicked() {
                        picked = Picked::Cancelled;
                    }
                });
            });
            if let Some(bead) = self.list.show(ui, shared, None) {
                picked = Picked::Chosen(bead);
            }
        });
        if response.should_close() && matches!(picked, Picked::Waiting) {
            picked = Picked::Cancelled;
        }
        picked
    }
}

#[derive(Default)]
struct Draft {
    code: String,
    name: String,
    color: [u8; 3],
    error: Option<Text>,
}

#[derive(Default)]
pub struct BeadsScreen {
    list: BeadList,
    selected: Option<String>,
    draft: Option<Draft>,
    new_collection: Option<(String, Option<Text>)>,
}

impl BeadsScreen {
    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        let mut action = None;
        egui::Panel::top("beads-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let back = format!("{}  {}", icon::ARROW_LEFT, shared.text(Text::Back));
                    if quiet_button(ui, &back).clicked() {
                        action = Some(Action::Back);
                    }
                    ui.label(theme::heading(shared.text(Text::MyBeads)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let add = format!("{}  {}", icon::PLUS, shared.text(Text::NewBead));
                        if primary_button(ui, &add, true).clicked() {
                            self.draft = Some(Draft {
                                color: [154, 27, 67],
                                ..Draft::default()
                            });
                        }
                        let add = shared.text(Text::NewCollection);
                        if button(ui, add).clicked() {
                            self.new_collection = Some(Default::default());
                        }
                    });
                });
            });
        egui::Panel::right("bead-details")
            .resizable(false)
            .exact_size(360.0)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(20))
            .show(ui, |ui| self.details(ui, shared));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(20))
            .show(ui, |ui| {
                if let Some(bead) = self.list.show(ui, shared, self.selected.as_deref()) {
                    self.selected = Some(bead.code);
                }
            });
        self.draft_dialog(ui, shared);
        self.collection_dialog(ui, shared);
        action
    }

    fn details(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let bead = self
            .selected
            .as_deref()
            .and_then(|code| shared.library.find(code).cloned());
        let Some(bead) = bead else {
            card(ui, |ui| {
                ui.label(shared.text(Text::PickBead));
                ui.label(theme::soft(shared.text(Text::ColorNotice)));
            });
            self.scope_actions(ui, shared);
            return;
        };
        card(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(112.0, 92.0), Sense::hover());
            paint_swatch(ui.painter(), &shared.art, rect, &bead);
            ui.label(theme::heading(&bead.code));
            ui.label(bead.localized_name(shared.language()));
            if bead.discontinued {
                ui.label(theme::soft(shared.text(Text::Discontinued)));
            }
        });
        card(ui, |ui| stock_controls(ui, shared, &bead.code));
        card(ui, |ui| color_controls(ui, shared, &bead));
        if !shared.library.collections().is_empty() {
            card(ui, |ui| collection_controls(ui, shared, &bead.code));
        }
        let remove = format!("{}  {}", icon::TRASH, shared.text(Text::RemoveBead));
        if quiet_button(ui, &remove).clicked() {
            shared.library.remove(&bead.code);
            shared.library_changed(ui.ctx());
            self.selected = None;
        }
    }

    fn scope_actions(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Scope::Collection(position) = self.list.scope {
            let delete = shared.text(Text::DeleteCollection);
            if quiet_button(ui, &format!("{}  {delete}", icon::TRASH)).clicked() {
                shared.library.delete_collection(position);
                self.list.scope = Scope::All;
                shared.library_changed(ui.ctx());
            }
        }
        if shared.library.removed_count() > 0 {
            let restore = shared.text(Text::RestoreRemoved);
            if quiet_button(ui, restore).clicked() {
                shared.library.restore_removed();
                shared.library_changed(ui.ctx());
            }
        }
    }

    fn draft_dialog(&mut self, ui: &Ui, shared: &mut Shared) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let mut confirmed = false;
        let mut cancelled = false;
        let response = dialog(ui, "new-bead").show(ui.ctx(), |ui| {
            ui.set_width(400.0);
            ui.label(theme::heading(shared.text(Text::NewBead)));
            field(ui, shared.text(Text::BeadCode), &mut draft.code);
            field(ui, shared.text(Text::BeadName), &mut draft.name);
            ui.horizontal(|ui| {
                ui.label(shared.text(Text::BeadColor));
                ui.color_edit_button_srgb(&mut draft.color);
            });
            show_error(ui, shared, draft.error);
            (confirmed, cancelled) = dialog_buttons(ui, shared, Text::Add);
        });
        if confirmed {
            let [r, g, b] = draft.color;
            let bead = Bead {
                code: draft.code.trim().to_owned(),
                name: draft.name.trim().to_owned(),
                color: Rgb::new(r, g, b),
                discontinued: false,
            };
            let code = bead.code.clone();
            match shared.library.add(bead) {
                Ok(()) => {
                    shared.library_changed(ui.ctx());
                    self.selected = Some(code);
                    self.draft = None;
                }
                Err(error) => draft.error = Some(describe(&error)),
            }
        } else if cancelled || response.should_close() {
            self.draft = None;
        }
    }

    fn collection_dialog(&mut self, ui: &Ui, shared: &mut Shared) {
        let Some((name, error)) = &mut self.new_collection else {
            return;
        };
        let mut confirmed = false;
        let mut cancelled = false;
        let response = dialog(ui, "new-collection").show(ui.ctx(), |ui| {
            ui.set_width(400.0);
            ui.label(theme::heading(shared.text(Text::NewCollection)));
            field(ui, shared.text(Text::CollectionName), name);
            show_error(ui, shared, *error);
            (confirmed, cancelled) = dialog_buttons(ui, shared, Text::Add);
        });
        if confirmed {
            match shared.library.create_collection(name) {
                Ok(_) => {
                    shared.library_changed(ui.ctx());
                    self.new_collection = None;
                }
                Err(problem) => *error = Some(describe(&problem)),
            }
        } else if cancelled || response.should_close() {
            self.new_collection = None;
        }
    }
}

fn stock_controls(ui: &mut Ui, shared: &mut Shared, code: &str) {
    const ONE_TUBE: f32 = 7.2;
    let grams = shared.library.stock_grams(code);
    let mut owned = grams.is_some();
    if checkbox(ui, &mut owned, shared.text(Text::InStock)).changed() {
        shared.library.set_stock(code, owned.then_some(ONE_TUBE));
        shared.library_changed(ui.ctx());
    }
    if let Some(mut grams) = grams.filter(|_| owned) {
        ui.horizontal(|ui| {
            let label = ui.label(shared.text(Text::Grams));
            let editor = DragValue::new(&mut grams)
                .range(0.0..=5000.0)
                .speed(0.1)
                .custom_formatter(|value, _| shared.language().decimal(value as f32, 1))
                .custom_parser(|text| text.replace(',', ".").parse().ok())
                .suffix(" g");
            if ui.add(editor).labelled_by(label.id).changed() {
                shared.library.set_stock(code, Some(grams));
                shared.library_changed(ui.ctx());
            }
        });
    }
}

fn color_controls(ui: &mut Ui, shared: &mut Shared, bead: &Bead) {
    let mut color = [bead.color.r, bead.color.g, bead.color.b];
    ui.horizontal(|ui| {
        ui.label(shared.text(Text::BeadColor));
        if ui.color_edit_button_srgb(&mut color).changed() {
            let [r, g, b] = color;
            shared.library.edit(Bead {
                color: Rgb::new(r, g, b),
                ..bead.clone()
            });
            shared.library_changed(ui.ctx());
        }
        ui.label(theme::soft(bead.color.to_string()));
    });
    let original = find_in_catalog(&bead.code).filter(|original| *original != bead);
    if let Some(original) = original
        && button(ui, shared.text(Text::RestoreOriginal)).clicked()
    {
        shared.library.edit(original.clone());
        shared.library_changed(ui.ctx());
    }
}

fn collection_controls(ui: &mut Ui, shared: &mut Shared, code: &str) {
    ui.label(theme::strong(shared.text(Text::InCollections)));
    let mut toggled = None;
    for (position, collection) in shared.library.collections().iter().enumerate() {
        let mut inside = collection.codes.contains(code);
        if checkbox(ui, &mut inside, &collection.name).changed() {
            toggled = Some(position);
        }
    }
    if let Some(position) = toggled {
        shared.library.toggle_in_collection(position, code);
        shared.library_changed(ui.ctx());
    }
}

fn field(ui: &mut Ui, label: &str, value: &mut String) {
    let label = ui.label(label);
    ui.add_sized(
        vec2(ui.available_width(), CONTROL_HEIGHT),
        TextEdit::singleline(value).align(egui::Align2::LEFT_CENTER),
    )
    .labelled_by(label.id);
}

fn show_error(ui: &mut Ui, shared: &Shared, error: Option<Text>) {
    if let Some(error) = error {
        ui.label(RichText::new(shared.text(error)).color(theme::ACCENT));
    }
}

pub fn dialog_buttons(ui: &mut Ui, shared: &Shared, confirm: Text) -> (bool, bool) {
    ui.add_space(8.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let confirmed = primary_button(ui, shared.text(confirm), true).clicked();
        let cancelled = button(ui, shared.text(Text::Cancel)).clicked();
        (confirmed, cancelled)
    })
    .inner
}

fn describe(error: &LibraryError) -> Text {
    match error {
        LibraryError::EmptyCode => Text::ErrorCodeMissing,
        LibraryError::DuplicateCode(_) => Text::ErrorCodeTaken,
        LibraryError::EmptyName => Text::ErrorNameMissing,
        LibraryError::DuplicateName(_) => Text::ErrorNameTaken,
    }
}

pub fn bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::NONE)
        .inner_margin(egui::Margin::symmetric(16, 10))
}

pub fn bead_button(ui: &mut Ui, shared: &Shared, bead: Option<&Bead>) -> egui::Response {
    let label = bead.map_or_else(
        || shared.text(Text::Automatic).to_owned(),
        |bead| format!("{}  {}", bead.code, bead.localized_name(shared.language())),
    );
    let response = ui.add(
        Button::new(format!("       {label}"))
            .min_size(vec2(ui.available_width(), CONTROL_HEIGHT))
            .wrap_mode(egui::TextWrapMode::Truncate),
    );
    if let Some(bead) = bead {
        let swatch = egui::Rect::from_center_size(
            pos2(response.rect.left() + 26.0, response.rect.center().y),
            vec2(32.0, 28.0),
        );
        paint_swatch(ui.painter(), &shared.art, swatch, bead);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_case_and_accents() {
        assert_eq!(fold("Doré INTÉRIEUR"), "dore interieur");
    }
}
