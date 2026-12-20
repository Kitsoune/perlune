use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use egui::{
    Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Layout, Margin, Popup, Rect,
    Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::format::Creation;
use perlune_core::language::Language;
use perlune_core::pattern::Pattern;
use perlune_core::project::Project;

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement};
use crate::beads::bar_frame;
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme::{self, RADIUS};
use crate::widgets::{checkbox, focus_ring, icon_button, quiet_button, radio};

const SMALLEST_TILE: f32 = 292.0;
const LARGEST_TILE: f32 = 440.0;
const LIBRARY_HEIGHT: f32 = 360.0;
const GAP: f32 = 18.0;

struct Sample {
    pattern: Pattern,
    painter: PatternPainter,
}

impl Sample {
    fn new(bytes: &[u8]) -> Self {
        Self::of(
            Project::from_bytes(bytes)
                .expect("the embedded patterns are validated by tests")
                .pattern,
        )
    }

    fn of(pattern: Pattern) -> Self {
        Self {
            pattern,
            painter: PatternPainter::default(),
        }
    }

    fn paint(&self, ui: &Ui, shared: &Shared, area: Rect) {
        self.paint_at(ui, shared, Placement::fit(area, self.pattern.grid()), area);
    }

    fn paint_at(&self, ui: &Ui, shared: &Shared, placement: Placement, clip: Rect) {
        self.painter.paint(
            &ui.painter_at(clip),
            &shared.art,
            &self.pattern,
            0,
            placement,
            Look::default(),
        );
    }
}

type Loaded = (PathBuf, Option<Pattern>);

pub struct HomeScreen {
    logo: Sample,
    samples: [(Creation, Sample); 4],
    shelf: HashMap<PathBuf, Option<Sample>>,
    loading: Option<Receiver<Loaded>>,
    listed: Vec<PathBuf>,
}

impl HomeScreen {
    pub fn new() -> Self {
        let sample = |creation, bytes| (creation, Sample::new(bytes));
        Self {
            logo: Sample::new(include_bytes!("../assets/moon.perlune")),
            samples: [
                sample(
                    Creation::Earrings,
                    include_bytes!("../assets/sample-earrings.perlune").as_slice(),
                ),
                sample(
                    Creation::Bracelet,
                    include_bytes!("../assets/sample-bracelet.perlune"),
                ),
                sample(
                    Creation::Brooch,
                    include_bytes!("../assets/sample-brooch.perlune"),
                ),
                sample(
                    Creation::Custom,
                    include_bytes!("../assets/sample-custom.perlune"),
                ),
            ],
            shelf: HashMap::new(),
            loading: None,
            listed: Vec::new(),
        }
    }

    pub fn refresh(&mut self) {
        self.listed.clear();
        self.shelf.clear();
    }

    fn load_shelf(&mut self, ctx: &Context, recent: &[PathBuf]) {
        if self.listed != recent {
            self.listed = recent.to_vec();
            let (sender, receiver) = channel();
            let (paths, waker) = (recent.to_vec(), ctx.clone());
            thread::spawn(move || {
                for path in paths {
                    let pattern = Project::load(&path).ok().map(|project| project.pattern);
                    if sender.send((path, pattern)).is_err() {
                        return;
                    }
                    waker.request_repaint();
                }
            });
            self.loading = Some(receiver);
        }
        if let Some(loading) = &self.loading {
            for (path, pattern) in loading.try_iter() {
                self.shelf.insert(path, pattern.map(Sample::of));
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        self.load_shelf(ui.ctx(), shared.recent());
        let mut action = None;
        egui::Panel::top("home-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                action = self.top_bar(ui, shared);
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::PANEL).inner_margin(Margin {
                left: 48,
                right: 36,
                top: 28,
                bottom: 12,
            }))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 12.0);
                    ui.label(theme::title(shared.text(Text::HomeTitle)));
                    ui.add_space(8.0);
                    action = action.take().or(self.creations(ui, shared));
                    ui.add_space(26.0);
                    action = action.take().or(self.library(ui, shared));
                });
            });
        action
    }

    fn top_bar(&self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            let (logo, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
            self.logo.paint(ui, shared, logo);
            ui.label(theme::heading("Perlune").size(24.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let settings = shared.text(Text::Settings);
                let opener = icon_button(ui, icon::GEAR, settings, true);
                settings_menu(&opener, shared);
                let beads = format!("{}  {}", icon::DOTS_NINE, shared.text(Text::MyBeads));
                if quiet_button(ui, &beads).clicked() {
                    action = Some(Action::ShowBeads);
                }
                let open = format!("{}  {}", icon::FOLDER_OPEN, shared.text(Text::OpenPattern));
                if quiet_button(ui, &open).clicked() {
                    action = Some(Action::ChooseProject);
                }
            });
        });
        action
    }

    fn creations(&self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let width = (ui.available_width() - GAP * 3.0) / 4.0;
        let height = (ui.clip_rect().height() - LIBRARY_HEIGHT).clamp(SMALLEST_TILE, LARGEST_TILE);
        let mut action = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (creation, sample) in &self.samples {
                if creation_tile(ui, shared, *creation, sample, vec2(width, height)).clicked() {
                    action = Some(Action::Create(*creation));
                }
            }
        });
        action
    }

    fn library(&self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let mut action = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP * 2.0;
            let width = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width(width * 0.64);
                ui.label(theme::heading(shared.text(Text::RecentPatterns)));
                ui.add_space(4.0);
                action = self.recent(ui, shared);
            });
            ui.vertical(|ui| {
                ui.label(theme::heading(shared.text(Text::HaveBeadwork)));
                ui.add_space(4.0);
                if rebuild_tile(ui, shared).clicked() {
                    action = Some(Action::RebuildFromPhoto);
                }
            });
        });
        action
    }

    fn recent(&self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        const COLUMNS: usize = 3;
        if shared.recent().is_empty() {
            Frame::new()
                .stroke(Stroke::new(1.0, theme::LINE))
                .corner_radius(RADIUS)
                .inner_margin(20)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(theme::soft(shared.text(Text::NoRecentPattern)));
                });
            return None;
        }
        let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
        let mut action = None;
        for row in shared.recent().chunks(COLUMNS) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for path in row {
                    let sample = self.shelf.get(path).and_then(Option::as_ref);
                    if recent_tile(ui, shared, path, sample, width).clicked() {
                        action = Some(Action::OpenProject(path.clone()));
                    }
                }
            });
            ui.add_space(6.0);
        }
        action
    }
}

fn settings_menu(opener: &Response, shared: &mut Shared) {
    Popup::menu(opener)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(330.0)
        .show(|ui| {
            ui.label(theme::strong(shared.text(Text::LanguageTitle)));
            let mut language = shared.language();
            ui.horizontal(|ui| {
                radio(ui, &mut language, Language::French, "Français");
                radio(ui, &mut language, Language::English, "English");
            });
            if language != shared.language() {
                shared.set_language(ui.ctx(), language);
            }
            ui.separator();
            let mut is_shown = shared.shows_activity();
            if checkbox(ui, &mut is_shown, shared.text(Text::DiscordActivity)).changed() {
                shared.show_activity(ui.ctx(), is_shown);
            }
            ui.label(theme::soft(shared.text(Text::DiscordHint)).size(15.0));
        });
}

fn tile(ui: &mut Ui, label: &str, size: egui::Vec2) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let is_active = response.hovered() || response.has_focus();
    let border = if is_active {
        Stroke::new(2.0, theme::GARNET)
    } else {
        Stroke::new(1.0, theme::LINE)
    };
    ui.painter()
        .rect(rect, RADIUS, theme::SURFACE, border, StrokeKind::Inside);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    (rect, response.on_hover_cursor(CursorIcon::PointingHand))
}

fn creation_tile(
    ui: &mut Ui,
    shared: &Shared,
    creation: Creation,
    sample: &Sample,
    size: egui::Vec2,
) -> Response {
    const LEGEND: f32 = 78.0;
    let name = shared.creation_name(creation);
    let (rect, response) = tile(ui, name, size);
    let stage = Rect::from_min_max(
        rect.min + vec2(2.0, 2.0),
        pos2(rect.right() - 2.0, rect.bottom() - LEGEND),
    );
    ui.painter().rect_filled(stage, RADIUS, theme::NIGHT);
    let inner = stage.shrink(16.0);
    if creation == Creation::Earrings {
        let grid = sample.pattern.grid();
        for share in [0.28, 0.72] {
            let center = pos2(
                inner.left() + inner.width() * share,
                inner.center().y + 10.0,
            );
            let half =
                Rect::from_center_size(center, vec2(inner.width() * 0.42, inner.height() - 20.0));
            let placement = Placement::fit(half, grid);
            paint_hook(ui, placement.bounds(grid));
            sample.paint_at(ui, shared, placement, stage);
        }
    } else if creation == Creation::Bracelet {
        let grid = sample.pattern.grid();
        let (_, height_mm) = grid.size_mm();
        let mut placement = Placement::fit(inner, grid);
        placement.pixels_per_mm = inner.height() * 2.6 / height_mm;
        let bounds = placement.bounds(grid);
        placement.origin = stage.center() - bounds.size() / 2.0;
        sample.paint_at(ui, shared, placement, stage);
    } else {
        sample.paint(ui, shared, inner);
    }
    let painter = ui.painter();
    let left = rect.left() + 18.0;
    painter.text(
        pos2(left, rect.bottom() - LEGEND + 28.0),
        Align2::LEFT_CENTER,
        name,
        FontId::new(20.0, theme::semibold()),
        theme::INK,
    );
    painter.text(
        pos2(left, rect.bottom() - LEGEND + 53.0),
        Align2::LEFT_CENTER,
        shared.creation_hint(creation),
        FontId::proportional(16.0),
        theme::INK_SOFT,
    );
    response
}

fn paint_hook(ui: &Ui, work: Rect) {
    let gold = Stroke::new(2.0, Color32::from_rgb(0xD9, 0xAE, 0x5F));
    let top = work.center_top();
    ui.painter().circle_stroke(top - vec2(0.0, 5.0), 5.0, gold);
    let curve: Vec<_> = (0..=14)
        .map(|step| {
            let angle = std::f32::consts::PI * (step as f32 / 14.0);
            top + vec2(8.0 - 8.0 * angle.cos(), -14.0 - 12.0 * angle.sin())
        })
        .collect();
    ui.painter().line(curve, gold);
}

fn recent_tile(
    ui: &mut Ui,
    shared: &Shared,
    path: &Path,
    sample: Option<&Sample>,
    width: f32,
) -> Response {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let (rect, response) = tile(ui, &name, vec2(width, 112.0));
    let picture = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(84.0, 92.0));
    ui.painter().rect_filled(picture, 6.0, theme::MAT);
    let facts = match sample {
        Some(sample) => {
            sample.paint(ui, shared, picture.shrink(6.0));
            shared.beads(sample.pattern.bead_count())
        }
        None => String::new(),
    };
    let left = picture.right() + 12.0;
    let room = rect.right() - left - 10.0;
    let mut title = egui::text::LayoutJob::simple(
        name.into_owned(),
        FontId::new(16.0, theme::semibold()),
        theme::INK,
        room,
    );
    title.wrap.max_rows = 2;
    let title = ui.painter().layout_job(title);
    let height = title.size().y;
    ui.painter()
        .galley(pos2(left, rect.top() + 22.0), title, theme::INK);
    ui.painter().text(
        pos2(left, rect.top() + 32.0 + height),
        Align2::LEFT_CENTER,
        facts,
        FontId::proportional(15.0),
        theme::INK_SOFT,
    );
    response.on_hover_text(path.display().to_string())
}

fn rebuild_tile(ui: &mut Ui, shared: &Shared) -> Response {
    let title = shared.text(Text::RebuildTitle);
    let (rect, response) = tile(ui, title, vec2(ui.available_width(), 112.0));
    let badge = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(72.0, 92.0));
    let painter = ui.painter();
    painter.rect_filled(badge, 6.0, theme::GARNET_TINT);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        icon::CAMERA,
        FontId::proportional(38.0),
        theme::GARNET,
    );
    let left = badge.right() + 14.0;
    let room = rect.right() - left - 12.0;
    painter.text(
        pos2(left, rect.top() + 28.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(17.0, theme::semibold()),
        theme::INK,
    );
    let hint = painter.layout(
        shared.text(Text::RebuildHint).to_owned(),
        FontId::proportional(15.0),
        theme::INK_SOFT,
        room,
    );
    painter.galley(pos2(left, rect.top() + 44.0), hint, theme::INK_SOFT);
    response
}

pub fn drop_overlay(ui: &Ui, shared: &Shared) {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-overlay"));
    let painter = ui.ctx().layer_painter(layer);
    let area = ui.ctx().content_rect();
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
    use perlune_core::stitchable::{Issue, check};

    use super::*;

    #[test]
    fn embedded_patterns_can_really_be_woven() {
        let home = HomeScreen::new();
        let samples = home.samples.iter().map(|(_, sample)| sample);
        for sample in samples.chain([&home.logo]) {
            let is_blocked = check(&sample.pattern)
                .iter()
                .any(|issue| matches!(issue, Issue::LooseBeads(_) | Issue::EmptyLoomCells(_)));
            assert!(!is_blocked);
            assert!(sample.pattern.bead_count() > 100);
        }
    }
}
