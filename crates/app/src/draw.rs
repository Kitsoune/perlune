use egui::{Align, DragValue, Frame, Layout, Margin, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;
use perlune_core::format::{Creation, Format, USUAL_BAND_MM, band_rows};
use perlune_core::pattern::Pattern;
use perlune_core::project::Project;
use perlune_core::weave::{Grid, MAX_SIDE, MIN_SIDE, Technique};

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement};
use crate::beads::bar_frame;
use crate::create::{actual_size_frame, caption, technique_sample};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{choice_card, icon_button, primary_button, quiet_button};

const SIDE_PANEL: f32 = 400.0;
const BLANK_SIZE: (usize, usize) = (15, 20);
const LARGEST_SIDE: usize = 200;
const STARTING_POINTS: [Creation; 3] = [Creation::Earrings, Creation::Brooch, Creation::Bracelet];

pub struct DrawScreen {
    technique: Technique,
    columns: usize,
    rows: usize,
    starting_point: Option<Creation>,
    painter: PatternPainter,
}

impl DrawScreen {
    pub fn new() -> Self {
        Self {
            technique: Technique::BrickStitch,
            columns: BLANK_SIZE.0,
            rows: BLANK_SIZE.1,
            starting_point: None,
            painter: PatternPainter::default(),
        }
    }

    pub fn technique(&self) -> Technique {
        self.technique
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        let mut action = None;
        egui::Panel::top("draw-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let back = format!("{}  {}", icon::ARROW_LEFT, shared.text(Text::Back));
                    if quiet_button(ui, &back).clicked() {
                        action = Some(Action::Back);
                    }
                    ui.add_space(16.0);
                    ui.label(theme::heading(shared.text(Text::DrawTitle)));
                });
            });
        egui::Panel::left("draw-controls")
            .resizable(false)
            .exact_size(SIDE_PANEL)
            .frame(Frame::new().fill(theme::PANEL).inner_margin(20))
            .show(ui, |ui| {
                egui::Panel::bottom("draw-start")
                    .show_separator_line(false)
                    .frame(Frame::new().inner_margin(Margin {
                        top: 12,
                        ..Default::default()
                    }))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::top_down_justified(Align::Center), |ui| {
                            let start =
                                format!("{}  {}", icon::PAINT_BRUSH, shared.text(Text::DrawStart));
                            if primary_button(ui, &start, true).clicked() {
                                action = self.blank_project().map(|project| {
                                    Action::StartEditing(Box::new(project), String::new())
                                });
                            }
                        });
                    });
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.controls(ui, shared));
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::MAT).inner_margin(24))
            .show(ui, |ui| self.preview(ui, shared));
        action
    }

    fn controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::heading(shared.text(Text::NewGrid)));
        ui.label(theme::soft(shared.text(Text::DrawHint)));
        ui.add_space(10.0);
        ui.label(theme::strong(shared.text(Text::TechniqueTitle)));
        for (technique, hint) in [
            (Technique::BrickStitch, Text::BrickStitchHint),
            (Technique::Loom, Text::LoomHint),
        ] {
            let name = shared.technique_name(technique);
            let response = choice_card(ui, name, self.technique == technique, 84.0, |ui| {
                technique_sample(ui, shared, technique);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::strong(name));
                    ui.label(theme::soft(shared.text(hint)));
                });
            });
            if response.clicked() && self.technique != technique {
                self.technique = technique;
                if let Some(creation) = self.starting_point {
                    self.start_from(creation);
                }
            }
        }
        ui.add_space(10.0);
        ui.label(theme::strong(shared.text(Text::GridSize)));
        let before = (self.columns, self.rows);
        size_row(ui, shared, Text::GridWidth, &mut self.columns);
        size_row(ui, shared, Text::GridHeight, &mut self.rows);
        if (self.columns, self.rows) != before {
            self.starting_point = None;
        }
        ui.add_space(10.0);
        ui.label(theme::strong(shared.text(Text::StartingPoint)));
        let blank = shared.text(Text::BlankGrid);
        let size = format!("{} × {}", BLANK_SIZE.0, BLANK_SIZE.1);
        if starting_card(ui, blank, &size, self.starting_point.is_none()).clicked() {
            self.starting_point = None;
            (self.columns, self.rows) = BLANK_SIZE;
        }
        for creation in STARTING_POINTS {
            let (columns, rows) = starting_size(creation, self.technique);
            let size = format!("{columns} × {rows}");
            let name = shared.creation_name(creation);
            let chosen = self.starting_point == Some(creation);
            if starting_card(ui, name, &size, chosen).clicked() {
                self.start_from(creation);
            }
        }
    }

    fn start_from(&mut self, creation: Creation) {
        if creation == Creation::Bracelet {
            self.technique = creation.usual_technique();
        }
        (self.columns, self.rows) = starting_size(creation, self.technique);
        self.starting_point = Some(creation);
    }

    fn blank_pattern(&self) -> Option<Pattern> {
        let grid = Grid::new(self.technique, self.columns, self.rows).ok()?;
        Pattern::new(grid, Vec::new(), vec![None; grid.len()]).ok()
    }

    fn blank_project(&self) -> Option<Project> {
        Some(Project {
            pattern: self.blank_pattern()?,
            source: None,
        })
    }

    fn preview(&self, ui: &mut Ui, shared: &Shared) {
        let Some(pattern) = self.blank_pattern() else {
            return;
        };
        let grid = *pattern.grid();
        let area = ui.max_rect();
        let placement = Placement::fit(area.shrink2(vec2(60.0, 50.0)), &grid);
        ui.painter().rect_filled(
            placement.bounds(&grid),
            4.0,
            theme::SURFACE.gamma_multiply(0.45),
        );
        let look = Look {
            empty_cells: Some(egui::Color32::from_white_alpha(200)),
            ..Look::default()
        };
        self.painter.paint(
            &ui.painter_at(area),
            &shared.art,
            &pattern,
            0,
            placement,
            look,
        );
        let facts = format!(
            "{} × {} {}   {}",
            grid.columns(),
            grid.rows(),
            shared.text(Text::Beads),
            shared.size(grid.size_mm())
        );
        caption(ui, area, &facts);
        if let Some(frame) = actual_size_frame(ui, shared, area, grid.size_mm()) {
            let actual = Placement::fit(frame, &grid);
            ui.painter()
                .rect_filled(actual.bounds(&grid), 2.0, theme::LINE);
            self.painter.paint(
                &ui.painter_at(frame),
                &shared.art,
                &pattern,
                0,
                actual,
                look,
            );
        }
    }
}

pub fn starting_size(creation: Creation, technique: Technique) -> (usize, usize) {
    let format = Format::new(creation, creation.usual_size());
    let limits = format.limits(technique);
    let rows = if format.is_band() {
        band_rows(technique, USUAL_BAND_MM)
    } else {
        limits.rows
    };
    (limits.columns, rows)
}

fn size_row(ui: &mut Ui, shared: &Shared, label: Text, value: &mut usize) {
    ui.horizontal(|ui| {
        ui.label(shared.text(label));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let more = format!("{} +1", shared.text(label));
            if icon_button(ui, icon::PLUS, &more, *value < LARGEST_SIDE).clicked() {
                *value += 1;
            }
            ui.add(
                DragValue::new(value)
                    .range(MIN_SIDE..=LARGEST_SIDE.min(MAX_SIDE))
                    .suffix(format!(" {}", shared.text(Text::Beads))),
            );
            let less = format!("{} -1", shared.text(label));
            if icon_button(ui, icon::MINUS, &less, *value > MIN_SIDE).clicked() {
                *value -= 1;
            }
        });
    });
}

fn starting_card(ui: &mut Ui, name: &str, size: &str, chosen: bool) -> egui::Response {
    let label = format!("{name} {size}");
    choice_card(ui, &label, chosen, 48.0, |ui| {
        ui.label(theme::strong(name));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(theme::soft(size));
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_grid_has_the_chosen_size_and_no_bead() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let mut screen = DrawScreen::new();
            screen.technique = technique;
            (screen.columns, screen.rows) = (40, 10);
            let project = screen.blank_project().unwrap();
            let grid = project.pattern.grid();
            assert_eq!(
                (grid.technique(), grid.columns(), grid.rows()),
                (technique, 40, 10)
            );
            assert_eq!(project.pattern.bead_count(), 0);
            assert!(project.source.is_none());
            let reopened = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
            assert_eq!(reopened.pattern, project.pattern);
        }
    }

    #[test]
    fn starting_points_follow_the_creation_sizes() {
        assert_eq!(
            starting_size(Creation::Earrings, Technique::BrickStitch),
            (15, 30)
        );
        let (columns, rows) = starting_size(Creation::Bracelet, Technique::Loom);
        assert!(columns >= 5 && rows >= 60, "{columns} × {rows}");
    }
}
