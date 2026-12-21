use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Frame, Id, LayerId, Layout,
    Margin, Mesh, Order, Popup, Rect, Response, RichText, Role, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::bead::find_in_catalog;
use perlune_core::language::Language;
use perlune_core::pattern::Pattern;
use perlune_core::project::Project;
use perlune_core::weave::{Grid, Technique};

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme::{self, RADIUS};
use crate::widgets::{checkbox, focus_ring, icon_button, quiet_button, radio};

const SMALLEST_ENTRY: f32 = 250.0;
const LARGEST_ENTRY: f32 = 300.0;
const LIBRARY_HEIGHT: f32 = 330.0;
const GAP: f32 = 18.0;
const NIGHT_OVERLAP: f32 = 120.0;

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
    converted: Sample,
    drawing: Sample,
    picture: Option<egui::TextureHandle>,
    shelf: HashMap<PathBuf, Option<Sample>>,
    loading: Option<Receiver<Loaded>>,
    listed: Vec<PathBuf>,
}

impl HomeScreen {
    pub fn new() -> Self {
        Self {
            logo: Sample::new(include_bytes!("../assets/moon.perlune")),
            converted: Sample::new(include_bytes!("../assets/sample-brooch.perlune")),
            drawing: Sample::of(drawing_in_progress()),
            picture: None,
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
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::PANEL))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let full = ui.max_rect();
                    let backdrop = ui.painter().add(Shape::Noop);
                    let mut night_bottom = full.top();
                    Frame::new()
                        .inner_margin(Margin {
                            left: 48,
                            right: 36,
                            top: 22,
                            bottom: 28,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width() - 12.0);
                            action = self.hero(ui, shared);
                            ui.add_space(26.0);
                            ui.label(
                                RichText::new(shared.text(Text::HomeTitle))
                                    .font(FontId::new(26.0, theme::semibold()))
                                    .color(theme::MOON),
                            );
                            ui.add_space(10.0);
                            night_bottom = ui.cursor().top() + NIGHT_OVERLAP;
                            action = action.take().or(self.entries(ui, shared));
                            ui.add_space(30.0);
                            action = action.take().or(self.library(ui, shared));
                        });
                    let night = Rect::from_x_y_ranges(full.x_range(), full.top()..=night_bottom);
                    ui.painter().set(backdrop, night_sky(night));
                });
            });
        action
    }

    pub fn intro(&self, ui: &Ui, shared: &Shared, elapsed: f32) -> bool {
        const WEAVING: f32 = 1.1;
        const NAME: (f32, f32) = (0.75, 1.35);
        const FADE: (f32, f32) = (1.9, 2.35);
        let stage = |(from, to): (f32, f32)| ease(((elapsed - from) / (to - from)).clamp(0.0, 1.0));
        let opacity = 1.0 - stage(FADE);
        let layer = LayerId::new(Order::Foreground, Id::unique("intro"));
        let mut painter = ui.ctx().layer_painter(layer);
        painter.set_opacity(opacity);
        let area = ui.ctx().content_rect();
        painter.add(night_sky(area));
        let size = (area.height() * 0.3).clamp(140.0, 240.0);
        let moon = Rect::from_center_size(area.center() - vec2(0.0, size * 0.35), vec2(size, size));
        painter.circle_filled(
            moon.center(),
            size * 0.62,
            theme::SILVER.gamma_multiply(0.08),
        );
        self.logo.painter.paint(
            &painter,
            &shared.art,
            &self.logo.pattern,
            0,
            Placement::fit(moon, self.logo.pattern.grid()),
            Look {
                revealed: stage((0.0, WEAVING)),
                ..Look::default()
            },
        );
        let name = stage(NAME);
        painter.text(
            pos2(area.center().x, moon.bottom() + 46.0 + (1.0 - name) * 14.0),
            Align2::CENTER_CENTER,
            "Perlune",
            FontId::new(64.0, theme::display()),
            theme::MOON.gamma_multiply(name),
        );
        painter.text(
            pos2(area.center().x, moon.bottom() + 96.0),
            Align2::CENTER_CENTER,
            shared.text(Text::Tagline),
            FontId::proportional(18.0),
            theme::SILVER.gamma_multiply(stage((1.1, 1.6))),
        );
        elapsed < FADE.1
    }

    fn hero(&self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            let (logo, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
            ui.painter()
                .circle_filled(logo.center(), 50.0, theme::SILVER.gamma_multiply(0.08));
            self.logo.paint(ui, shared, logo);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Perlune")
                        .font(FontId::new(48.0, theme::display()))
                        .color(theme::MOON),
                );
                ui.label(RichText::new(shared.text(Text::Tagline)).color(theme::SILVER));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.scope(|ui| {
                    on_night(ui);
                    let settings = shared.text(Text::Settings);
                    let opener = icon_button(ui, icon::GEAR, settings, true);
                    settings_menu(&opener, shared);
                    let open = format!("{}  {}", icon::FOLDER_OPEN, shared.text(Text::OpenPattern));
                    if quiet_button(ui, &open).clicked() {
                        action = Some(Action::ChooseProject);
                    }
                });
            });
        });
        action
    }

    fn entries(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let width = (ui.available_width() - GAP) / 2.0;
        let height =
            (ui.clip_rect().height() - LIBRARY_HEIGHT).clamp(SMALLEST_ENTRY, LARGEST_ENTRY);
        let picture = self
            .picture
            .get_or_insert_with(|| {
                let image = image::load_from_memory(include_bytes!("../assets/cat.png"))
                    .map(|image| image.into_rgba8())
                    .unwrap_or_default();
                ui.ctx().load_texture(
                    "home-picture",
                    crate::create::color_image(&image),
                    egui::TextureOptions::LINEAR,
                )
            })
            .clone();
        let mut action = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let size = vec2(width, height);
            let image = Entry {
                icon: icon::IMAGE,
                title: shared.text(Text::FromImageTitle),
                hint: shared.text(Text::FromImageHint),
                button: shared.text(Text::FromImageStart),
            };
            if entry_card(ui, &image, size, |ui, stage| {
                self.paint_conversion(ui, shared, &picture, stage);
            })
            .clicked()
            {
                action = Some(Action::StartFromImage);
            }
            let drawing = Entry {
                icon: icon::PAINT_BRUSH,
                title: shared.text(Text::DrawTitle),
                hint: shared.text(Text::DrawHint),
                button: shared.text(Text::DrawStart),
            };
            if entry_card(ui, &drawing, size, |ui, stage| {
                self.paint_drawing(ui, shared, stage);
            })
            .clicked()
            {
                action = Some(Action::Draw);
            }
        });
        action
    }

    fn paint_conversion(
        &self,
        ui: &Ui,
        shared: &Shared,
        picture: &egui::TextureHandle,
        stage: Rect,
    ) {
        let inner = stage.shrink(22.0);
        let half = vec2((inner.width() - 44.0) / 2.0, inner.height());
        let left = Rect::from_min_size(inner.min, half);
        let right = Rect::from_min_size(pos2(inner.right() - half.x, inner.top()), half);
        let photo = crate::create::fit_rect(left.shrink(6.0), picture.resolution_vec2());
        ui.painter()
            .rect_filled(photo.expand(6.0), 6.0, theme::MOON);
        ui.painter().image(
            picture.id(),
            photo,
            crate::create::whole_texture(),
            Color32::WHITE,
        );
        ui.painter().text(
            pos2(inner.center().x, inner.center().y),
            Align2::CENTER_CENTER,
            icon::ARROW_RIGHT,
            FontId::proportional(28.0),
            theme::GOLD,
        );
        self.converted.paint_at(
            ui,
            shared,
            Placement::fit(right.shrink(4.0), self.converted.pattern.grid()),
            stage,
        );
    }

    fn paint_drawing(&self, ui: &Ui, shared: &Shared, stage: Rect) {
        let grid = self.drawing.pattern.grid();
        let placement = Placement::fit(stage.shrink(26.0), grid);
        self.drawing.painter.paint(
            &ui.painter_at(stage),
            &shared.art,
            &self.drawing.pattern,
            0,
            placement,
            Look {
                empty_cells: Some(Color32::from_white_alpha(46)),
                ..Look::default()
            },
        );
        let last = grid
            .cells()
            .filter(|&cell| self.drawing.pattern.slot_at(cell).is_some())
            .min_by_key(|cell| (cell.row, std::cmp::Reverse(cell.column)));
        if let Some(cell) = last {
            let bead = placement.rect(grid.bead_rect_mm(cell));
            ui.painter().text(
                bead.right_top() + vec2(4.0, -2.0),
                Align2::LEFT_BOTTOM,
                icon::PAINT_BRUSH,
                FontId::proportional(36.0),
                theme::GOLD,
            );
        }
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
                ui.label(theme::heading(shared.text(Text::BeadLibraryTitle)));
                ui.add_space(4.0);
                if side_tile(
                    ui,
                    icon::DOTS_NINE,
                    Text::MyBeads,
                    Text::BeadLibraryHint,
                    shared,
                )
                .clicked()
                {
                    action = Some(Action::ShowBeads);
                }
                ui.add_space(10.0);
                if side_tile(
                    ui,
                    icon::CAMERA,
                    Text::RebuildTitle,
                    Text::RebuildHint,
                    shared,
                )
                .clicked()
                {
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
            ui.separator();
            ui.label(theme::strong(format!(
                "Perlune {}",
                env!("CARGO_PKG_VERSION")
            )));
            ui.label(theme::soft(shared.text(Text::MadeBy)));
            ui.hyperlink_to(
                "github.com/Kitsoune/perlune",
                "https://github.com/Kitsoune/perlune",
            );
        });
}

fn tile(ui: &mut Ui, label: &str, size: egui::Vec2) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let is_active = response.hovered() || response.has_focus();
    let border = if is_active {
        Stroke::new(2.0, theme::ACCENT)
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

struct Entry<'a> {
    icon: &'a str,
    title: &'a str,
    hint: &'a str,
    button: &'a str,
}

fn entry_card(
    ui: &mut Ui,
    entry: &Entry<'_>,
    size: egui::Vec2,
    illustrate: impl FnOnce(&Ui, Rect),
) -> Response {
    let (rect, response) = tile(ui, entry.button, size);
    let stage = Rect::from_min_size(
        rect.min + vec2(10.0, 10.0),
        vec2(rect.width() * 0.46, rect.height() - 20.0),
    );
    ui.painter().rect_filled(stage, RADIUS, theme::NIGHT);
    illustrate(ui, stage);
    let left = stage.right() + 26.0;
    let room = rect.right() - left - 24.0;
    let painter = ui.painter();
    let badge = Rect::from_min_size(pos2(left, rect.top() + 28.0), vec2(48.0, 48.0));
    painter.rect_filled(badge, 12.0, theme::ACCENT_TINT);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        entry.icon,
        FontId::proportional(28.0),
        theme::ACCENT,
    );
    let title = painter.layout(
        entry.title.to_owned(),
        FontId::new(26.0, theme::display()),
        theme::INK,
        room,
    );
    let mut top = badge.bottom() + 14.0;
    let title_height = title.size().y;
    painter.galley(pos2(left, top), title, theme::INK);
    top += title_height + 6.0;
    let hint = painter.layout(
        entry.hint.to_owned(),
        FontId::proportional(16.0),
        theme::INK_SOFT,
        room,
    );
    painter.galley(pos2(left, top), hint, theme::INK_SOFT);
    let label = format!("{}  {}", entry.button, icon::ARROW_RIGHT);
    let text = painter.layout_no_wrap(label, FontId::new(17.0, theme::semibold()), Color32::WHITE);
    let button = Rect::from_min_size(
        pos2(left, rect.bottom() - 28.0 - theme::CONTROL_HEIGHT),
        vec2(text.size().x + 40.0, theme::CONTROL_HEIGHT),
    );
    let fill = if response.hovered() {
        theme::ACCENT_DEEP
    } else {
        theme::ACCENT
    };
    painter.rect_filled(button, RADIUS, fill);
    painter.galley(button.center() - text.size() / 2.0, text, Color32::WHITE);
    response
}

fn drawing_in_progress() -> Pattern {
    let (Ok(grid), Some(red), Some(light)) = (
        Grid::new(Technique::BrickStitch, 11, 10),
        find_in_catalog("DB0727").cloned(),
        find_in_catalog("DB0200").cloned(),
    ) else {
        return Pattern::new(
            Grid::new(Technique::Loom, 2, 2).expect("a tiny grid"),
            Vec::new(),
            vec![None; 4],
        )
        .expect("an empty pattern");
    };
    let (width, height) = grid.size_mm();
    let slots = grid
        .cells()
        .map(|cell| {
            let (x, y) = grid.bead_rect_mm(cell).center();
            let x = (x / width - 0.5) * 2.6;
            let y = (0.42 - y / height) * 2.6;
            let inside = (x * x + y * y - 1.0).powi(3) - x * x * y.powi(3) <= 0.0;
            let is_drawn = cell.row >= 2 || cell.column >= 3;
            let is_shine = cell.row == 2 && cell.column == 7;
            (inside && is_drawn).then_some(u16::from(is_shine))
        })
        .collect();
    Pattern::new(grid, vec![red, light], slots).expect("the slots exist")
}

fn side_tile(ui: &mut Ui, symbol: &str, title: Text, hint: Text, shared: &Shared) -> Response {
    let title = shared.text(title);
    let (rect, response) = tile(ui, title, vec2(ui.available_width(), 104.0));
    let badge = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(72.0, 84.0));
    let painter = ui.painter();
    painter.rect_filled(badge, 6.0, theme::ACCENT_TINT);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        symbol,
        FontId::proportional(36.0),
        theme::ACCENT,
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
        shared.text(hint).to_owned(),
        FontId::proportional(15.0),
        theme::INK_SOFT,
        room,
    );
    painter.galley(pos2(left, rect.top() + 44.0), hint, theme::INK_SOFT);
    response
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

fn on_night(ui: &mut Ui) {
    let visuals = ui.visuals_mut();
    visuals.override_text_color = Some(theme::MOON);
    for state in [
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        state.weak_bg_fill = Color32::from_white_alpha(28);
        state.bg_fill = Color32::from_white_alpha(28);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.5, theme::MOON);
    }
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.5, theme::MOON);
}

fn night_sky(area: Rect) -> Shape {
    const BEADS: u32 = 46;
    let mut mesh = Mesh::default();
    let corners = [
        (area.left_top(), theme::NIGHT),
        (area.right_top(), theme::DUSK),
        (area.right_bottom(), theme::NIGHT),
        (area.left_bottom(), theme::MIDNIGHT),
    ];
    for (position, color) in corners {
        mesh.colored_vertex(position, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    let mut shapes = vec![Shape::mesh(mesh)];
    for index in 0..BEADS {
        let hash = index.wrapping_mul(2_654_435_761).rotate_left(13) ^ 0x9E37_79B9;
        let x = (hash % 1000) as f32 / 1000.0;
        let y = ((hash / 1000) % 1000) as f32 / 1000.0;
        let center = pos2(
            area.left() + area.width() * x,
            area.top() + area.height() * (0.08 + 0.6 * y),
        );
        let (color, size) = if index % 9 == 0 {
            (theme::GOLD.gamma_multiply(0.55), 6.0)
        } else {
            (
                theme::SILVER.gamma_multiply(0.12 + (hash % 7) as f32 * 0.03),
                4.0 + (hash % 3) as f32,
            )
        };
        shapes.push(Shape::rect_filled(
            Rect::from_center_size(center, vec2(size * 1.2, size)),
            CornerRadius::same((size / 2.5) as u8),
            color,
        ));
    }
    Shape::Vec(shapes)
}

fn ease(progress: f32) -> f32 {
    progress * progress * (3.0 - 2.0 * progress)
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
        for sample in [&home.converted, &home.logo] {
            let is_blocked = check(&sample.pattern)
                .iter()
                .any(|issue| matches!(issue, Issue::LooseBeads(_) | Issue::EmptyLoomCells(_)));
            assert!(!is_blocked);
            assert!(sample.pattern.bead_count() > 100);
        }
    }
}
