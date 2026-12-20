use egui::{Align2, Color32, FontId, Frame, Label, Rect, RichText, Sense, Ui, vec2};
use egui_phosphor::regular as icon;
use perlune_core::language::Language;
use perlune_core::project::Project;

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{button, primary_button, quiet_button};

const REVEAL_SECONDS: f64 = 1.6;

pub struct HomeScreen {
    moon: Project,
    painter: PatternPainter,
    opened_at: Option<f64>,
}

impl HomeScreen {
    pub fn new() -> Self {
        Self {
            moon: Project::from_bytes(include_bytes!("../assets/moon.perlune"))
                .expect("the embedded pattern is validated by tests"),
            painter: PatternPainter::default(),
            opened_at: None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        let width = ui.available_width();
        egui::Panel::right("home-moon")
            .resizable(false)
            .show_separator_line(false)
            .exact_size((width * 0.46).max(380.0))
            .frame(Frame::new().fill(theme::NIGHT).inner_margin(48))
            .show(ui, |ui| self.woven_moon(ui, shared));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::SURFACE)
                    .inner_margin(egui::Margin {
                        left: 64,
                        right: 48,
                        top: 28,
                        bottom: 28,
                    }),
            )
            .show(ui, |ui| welcome(ui, shared))
            .inner
    }

    fn woven_moon(&mut self, ui: &mut Ui, shared: &Shared) {
        let now = ui.input(|input| input.time);
        let start = *self.opened_at.get_or_insert(now);
        let progress = ((now - start) / REVEAL_SECONDS).min(1.0) as f32;
        if progress < 1.0 {
            ui.ctx().request_repaint();
        }
        let area = ui.max_rect();
        let pattern = &self.moon.pattern;
        let look = Look {
            revealed: 1.0 - (1.0 - progress).powi(3),
            ..Look::default()
        };
        self.painter.paint(
            ui.painter(),
            &shared.art,
            pattern,
            0,
            Placement::fit(area, pattern.grid()),
            look,
        );
    }
}

fn welcome(ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(theme::heading("Perlune"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if quiet_button(ui, shared.text(Text::SwitchLanguage)).clicked() {
                let other = match shared.language() {
                    Language::French => Language::English,
                    Language::English => Language::French,
                };
                shared.set_language(ui.ctx(), other);
            }
        });
    });
    let recent_height = if shared.recent().is_empty() {
        0.0
    } else {
        72.0 + 48.0 * shared.recent().len() as f32
    };
    let spare = ui.available_height() - 360.0 - recent_height;
    ui.add_space((spare * 0.42).max(16.0));
    ui.label(theme::title(shared.text(Text::HomeTitle)).size(40.0));
    ui.scope(|ui| {
        ui.set_max_width(480.0);
        ui.label(RichText::new(shared.text(Text::HomeIntro)).size(19.0));
    });
    ui.add_space(14.0);
    let choose = format!("{}  {}", icon::IMAGE, shared.text(Text::ChooseImage));
    if primary_button(ui, &choose, true).clicked() {
        action = Some(Action::ChooseImage);
    }
    ui.label(theme::soft(shared.text(Text::DropHint)));
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        let open = format!("{}  {}", icon::FOLDER_OPEN, shared.text(Text::OpenPattern));
        if button(ui, &open).clicked() {
            action = Some(Action::ChooseProject);
        }
        let beads = format!("{}  {}", icon::DOTS_NINE, shared.text(Text::MyBeads));
        if button(ui, &beads).clicked() {
            action = Some(Action::ShowBeads);
        }
    });
    action.or(recent_patterns(ui, shared))
}

fn recent_patterns(ui: &mut Ui, shared: &Shared) -> Option<Action> {
    if shared.recent().is_empty() {
        return None;
    }
    let mut action = None;
    ui.add_space(22.0);
    ui.label(theme::strong(shared.text(Text::RecentPatterns)));
    ui.spacing_mut().item_spacing.y = 4.0;
    for path in shared.recent() {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let label = Label::new(format!("{}  {name}", icon::CLOCK)).truncate();
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width().min(480.0), 44.0), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.as_ref()));
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, theme::RADIUS, theme::PANEL);
        }
        ui.put(
            rect.shrink2(vec2(10.0, 4.0)),
            label.selectable(false).halign(egui::Align::LEFT),
        );
        if response
            .on_hover_text(path.display().to_string())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            action = Some(Action::OpenProject(path.clone()));
        }
    }
    action
}

pub fn drop_overlay(ui: &Ui, shared: &Shared) {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-overlay"));
    let painter = ui.ctx().layer_painter(layer);
    let area: Rect = ui.ctx().content_rect();
    painter.rect_filled(area, 0.0, theme::NIGHT.gamma_multiply(0.88));
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        shared.text(Text::DropHere),
        FontId::new(32.0, theme::semibold()),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_moon_is_a_stitchable_pattern() {
        let moon = HomeScreen::new().moon;
        assert!(moon.pattern.bead_count() > 500);
        assert!(perlune_core::stitchable::check(&moon.pattern).is_empty());
    }
}
