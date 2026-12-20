use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use egui::{
    Align, Color32, Context, FontId, Layout, Rect, ScrollArea, Slider, Stroke, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};
use egui_phosphor::regular as icon;
use image::RgbaImage;
use perlune_core::bead::Bead;
use perlune_core::photo::{Adjustments, Photo};
use perlune_core::project::Project;
use perlune_core::rebuild::{Estimate, Lattice, Rebuilt, estimate, rebuild};
use perlune_core::weave::{Technique, pitch_mm};

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement};
use crate::beads::{Scope, bar_frame, scope_choice};
use crate::create::{available_beads, color_image, fit_rect, message_in, whole_texture};
use crate::cutout::{Cutout, legend};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{button, card, labeled_slider, primary_button, quiet_button, radio, steps};

const SIDE_PANEL: f32 = 400.0;
const TRUSTED: f32 = 0.22;

#[derive(Clone, PartialEq)]
struct Request {
    lattice: Lattice,
    max_colors: usize,
    scope: Scope,
    library_revision: u64,
}

struct Isolated {
    revision: u64,
    image: Arc<RgbaImage>,
    texture: TextureHandle,
}

enum Found {
    Estimated(Option<Estimate>),
    Rebuilt(Option<Rebuilt>),
}

pub struct ReadingScreen {
    name: String,
    photo: Arc<Photo>,
    cutout: Cutout,
    is_aligning: bool,
    isolated: Option<Isolated>,
    lattice: Option<Lattice>,
    start: Option<Lattice>,
    confidence: f32,
    max_colors: usize,
    scope: Scope,
    rebuilt: Option<Rebuilt>,
    painter: PatternPainter,
    version: u64,
    submitted: Option<Request>,
    running: Option<Receiver<Found>>,
}

impl ReadingScreen {
    pub fn new(ctx: &Context, photo: Photo, name: String) -> Self {
        let photo = Arc::new(photo);
        Self {
            name,
            cutout: Cutout::new(ctx, Arc::clone(&photo), None),
            photo,
            is_aligning: false,
            isolated: None,
            lattice: None,
            start: None,
            confidence: 0.0,
            max_colors: 7,
            scope: Scope::All,
            rebuilt: None,
            painter: PatternPainter::default(),
            version: 0,
            submitted: None,
            running: None,
        }
    }

    pub fn is_computing(&self) -> bool {
        self.cutout.is_searching() || self.running.is_some()
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        self.cutout.poll();
        self.collect();
        let mut action = self.top_bar(ui, shared);
        egui::Panel::left("reading-controls")
            .resizable(false)
            .exact_size(SIDE_PANEL)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(20))
            .show(ui, |ui| {
                egui::Panel::bottom("reading-next")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        top: 12,
                        ..Default::default()
                    }))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::top_down_justified(Align::Center), |ui| {
                            action = action.take().or(self.next_button(ui, shared));
                        });
                    });
                if self.is_aligning {
                    self.alignment_controls(ui, shared);
                } else {
                    card(ui, |ui| {
                        ui.label(format!(
                            "{}  {}",
                            icon::INFO,
                            shared.text(Text::ReadingIsolateHint)
                        ));
                    });
                    ui.add_space(6.0);
                    self.cutout.controls(ui, shared);
                }
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::MAT).inner_margin(24))
            .show(ui, |ui| {
                if self.is_aligning {
                    self.comparison(ui, shared);
                } else {
                    let area = ui.max_rect();
                    self.cutout.canvas(ui, shared);
                    legend(ui, shared, area);
                }
            });
        if self.is_aligning {
            self.isolate(ui.ctx());
            self.submit_if_changed(ui.ctx(), shared);
        }
        action
    }

    fn top_bar(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let mut action = None;
        egui::Panel::top("reading-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let back = format!("{}  {}", icon::ARROW_LEFT, shared.text(Text::Back));
                    if quiet_button(ui, &back).clicked() {
                        if self.is_aligning {
                            self.is_aligning = false;
                        } else {
                            action = Some(Action::Back);
                        }
                    }
                    ui.add_space(16.0);
                    let names = [Text::StepIsolate, Text::StepAlign].map(|name| shared.text(name));
                    if steps(ui, &names, usize::from(self.is_aligning)).is_some() {
                        self.is_aligning = false;
                    }
                });
            });
        action
    }

    fn next_button(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        if !self.is_aligning {
            let is_ready = !self.cutout.is_searching() && self.cutout.mask().kept_count() > 0;
            if primary_button(ui, shared.text(Text::Continue), is_ready).clicked() {
                self.is_aligning = true;
            }
            return None;
        }
        let is_ready = self.rebuilt.is_some() && self.running.is_none();
        if primary_button(ui, shared.text(Text::OpenInEditor), is_ready).clicked() {
            let pattern = self.rebuilt.as_ref()?.pattern.clone();
            let project = Project {
                pattern,
                source: None,
            };
            return Some(Action::StartEditing(Box::new(project), self.name.clone()));
        }
        None
    }

    fn isolate(&mut self, ctx: &Context) {
        let revision = self.cutout.revision();
        let is_known = self
            .isolated
            .as_ref()
            .is_some_and(|isolated| isolated.revision == revision);
        if is_known {
            return;
        }
        let image = self.photo.develop(
            &Adjustments::default(),
            Some(&self.cutout.mask().largest_piece()),
        );
        let Some(image) = perlune_core::photo::trim(&image) else {
            return;
        };
        let texture =
            ctx.load_texture("isolated-work", color_image(&image), TextureOptions::LINEAR);
        self.isolated = Some(Isolated {
            revision,
            image: Arc::new(image),
            texture,
        });
        self.rebuilt = None;
        self.submitted = None;
        self.search_lattice(ctx);
    }

    fn search_lattice(&mut self, ctx: &Context) {
        let Some(isolated) = &self.isolated else {
            return;
        };
        self.lattice = None;
        let image = Arc::clone(&isolated.image);
        self.run(ctx, move || Found::Estimated(estimate(&image)));
    }

    fn run(&mut self, ctx: &Context, task: impl FnOnce() -> Found + Send + 'static) {
        let (sender, receiver) = channel();
        let waker = ctx.clone();
        thread::spawn(move || {
            if sender.send(task()).is_ok() {
                waker.request_repaint();
            }
        });
        self.running = Some(receiver);
    }

    fn collect(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        match running.try_recv() {
            Ok(Found::Estimated(found)) => {
                self.confidence = found.map_or(0.0, |found| found.confidence);
                self.lattice = found.map(|found| found.lattice).or_else(|| {
                    self.isolated
                        .as_ref()
                        .map(|isolated| guess(&isolated.image))
                });
                self.start = self.lattice;
            }
            Ok(Found::Rebuilt(rebuilt)) => {
                self.rebuilt = rebuilt;
                self.version += 1;
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {}
        }
        self.running = None;
    }

    fn submit_if_changed(&mut self, ctx: &Context, shared: &Shared) {
        let (Some(isolated), Some(lattice)) = (&self.isolated, self.lattice) else {
            return;
        };
        if self.running.is_some() {
            return;
        }
        let request = Request {
            lattice,
            max_colors: self.max_colors,
            scope: self.scope,
            library_revision: shared.library_revision(),
        };
        if self.submitted.as_ref() == Some(&request) {
            return;
        }
        let image = Arc::clone(&isolated.image);
        let beads: Vec<Bead> = available_beads(shared, self.scope);
        let max_colors = self.max_colors;
        self.submitted = Some(request);
        self.run(ctx, move || {
            Found::Rebuilt(rebuild(&image, &lattice, &beads, max_colors).ok())
        });
    }

    fn alignment_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(theme::heading(shared.text(Text::AlignTitle)));
            self.report(ui, shared);
            if let (Some(lattice), Some(start)) = (&mut self.lattice, self.start) {
                card(ui, |ui| lattice_controls(ui, shared, lattice, &start));
            }
            if button(ui, shared.text(Text::AlignAgain)).clicked() && self.running.is_none() {
                self.search_lattice(ui.ctx());
                self.submitted = None;
            }
            card(ui, |ui| {
                let shown = self.max_colors.to_string();
                let slider = Slider::new(&mut self.max_colors, 2..=20);
                labeled_slider(ui, shared.text(Text::MaxColors), &shown, slider);
                ui.label(theme::strong(shared.text(Text::BeadsToUse)));
                scope_choice(ui, shared, &mut self.scope, "reading-scope");
            });
        });
    }

    fn report(&self, ui: &mut Ui, shared: &Shared) {
        if self.lattice.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(shared.text(Text::AlignSearching));
            });
            return;
        }
        let advice = if self.confidence >= TRUSTED {
            Text::AlignTrusted
        } else {
            Text::AlignDoubtful
        };
        ui.label(theme::soft(shared.text(advice)));
        let Some(rebuilt) = &self.rebuilt else {
            return;
        };
        if !rebuilt.realigned_rows.is_empty() {
            let rows: Vec<String> = rebuilt
                .realigned_rows
                .iter()
                .map(|row| (row + 1).to_string())
                .collect();
            let message = format!("{} {}", shared.text(Text::AlignRealigned), rows.join(", "));
            ui.label(format!("{}  {message}", icon::INFO));
        }
        if !rebuilt.doubtful.is_empty() {
            let count = shared.beads(rebuilt.doubtful.len());
            ui.label(format!(
                "{}  {count} {}",
                icon::QUESTION,
                shared.text(Text::AlignToCheck)
            ));
        }
    }

    fn comparison(&self, ui: &mut Ui, shared: &Shared) {
        let area = ui.max_rect();
        let (left, right) = area.split_left_right_at_fraction(0.5);
        let (left, right) = (
            left.with_max_x(left.right() - 14.0),
            right.with_min_x(right.left() + 14.0),
        );
        if let Some(isolated) = &self.isolated {
            let rect = fit_rect(
                left.shrink2(vec2(0.0, 30.0)),
                isolated.texture.resolution_vec2(),
            );
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, theme::SURFACE);
            painter.image(isolated.texture.id(), rect, whole_texture(), Color32::WHITE);
            if let Some(lattice) = &self.lattice {
                let scale = rect.width() / isolated.image.width() as f32;
                paint_lattice(ui, lattice, rect, scale, &isolated.image);
            }
        }
        let Some(rebuilt) = &self.rebuilt else {
            message_in(ui, right, shared.text(Text::Working));
            return;
        };
        let grid = rebuilt.pattern.grid();
        let placement = Placement::fit(right.shrink2(vec2(0.0, 40.0)), grid);
        self.painter.paint(
            ui.painter(),
            &shared.art,
            &rebuilt.pattern,
            self.version,
            placement,
            Look::default(),
        );
        for &cell in &rebuilt.doubtful {
            let center = placement.rect(grid.bead_rect_mm(cell)).center();
            let ring = Stroke::new(1.5, theme::INK);
            ui.painter().circle(center, 4.0, theme::NOTICE, ring);
        }
        let facts = format!(
            "{} × {}   {}   {}",
            grid.columns(),
            grid.rows(),
            shared.beads(rebuilt.pattern.bead_count()),
            shared.technique_name(grid.technique())
        );
        ui.painter().text(
            right.center_bottom(),
            egui::Align2::CENTER_BOTTOM,
            facts,
            FontId::new(17.0, theme::semibold()),
            theme::INK,
        );
    }
}

fn guess(image: &RgbaImage) -> Lattice {
    const USUAL_COLUMNS: f32 = 12.0;
    let technique = Technique::BrickStitch;
    let (column_pitch, row_pitch) = pitch_mm(technique);
    let bead_width = image.width() as f32 / USUAL_COLUMNS;
    let bead_height = bead_width * row_pitch / column_pitch;
    Lattice {
        technique,
        origin: (bead_width / 2.0, bead_height / 2.0),
        bead_width,
        bead_height,
        tilt_degrees: 0.0,
        slant: 0.0,
    }
}

fn lattice_controls(ui: &mut Ui, shared: &Shared, lattice: &mut Lattice, start: &Lattice) {
    ui.horizontal(|ui| {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let name = shared.technique_name(technique);
            radio(ui, &mut lattice.technique, technique, name);
        }
    });
    let (wide, high) = (start.bead_width, start.bead_height);
    let percent = |value: f32, usual: f32| format!("{:.0} %", value / usual * 100.0);
    let shown = percent(lattice.bead_width, wide);
    let slider = Slider::new(&mut lattice.bead_width, wide * 0.6..=wide * 1.6);
    labeled_slider(ui, shared.text(Text::AlignWidth), &shown, slider);
    let shown = percent(lattice.bead_height, high);
    let slider = Slider::new(&mut lattice.bead_height, high * 0.6..=high * 1.6);
    labeled_slider(ui, shared.text(Text::AlignHeight), &shown, slider);
    let shown = format!("{:+.1}°", lattice.tilt_degrees);
    let slider = Slider::new(&mut lattice.tilt_degrees, -20.0..=20.0).trailing_fill(false);
    labeled_slider(ui, shared.text(Text::AlignTilt), &shown, slider);
    let mut across = lattice.origin.0 - start.origin.0;
    let mut down = lattice.origin.1 - start.origin.1;
    let shown = format!("{:+.0} %", across / wide * 100.0);
    let slider = Slider::new(&mut across, -wide..=wide).trailing_fill(false);
    labeled_slider(ui, shared.text(Text::AlignAcross), &shown, slider);
    let shown = format!("{:+.0} %", down / high * 100.0);
    let slider = Slider::new(&mut down, -high..=high).trailing_fill(false);
    labeled_slider(ui, shared.text(Text::AlignDown), &shown, slider);
    lattice.origin = (start.origin.0 + across, start.origin.1 + down);
}

fn paint_lattice(ui: &Ui, lattice: &Lattice, rect: Rect, scale: f32, image: &RgbaImage) {
    let reach = (image.width() as f32 / lattice.bead_width)
        .max(image.height() as f32 / lattice.bead_height) as i32
        + 4;
    let radius = (lattice.bead_height * scale * 0.16).clamp(1.5, 5.0);
    let painter = ui.painter_at(rect);
    for row in -reach..=reach {
        let shift =
            i32::from(lattice.technique == Technique::BrickStitch && row.rem_euclid(2) == 1);
        for column in -reach..=reach {
            let (x, y) = lattice.center(row, column * 2 + shift);
            let inside =
                x >= 0.0 && y >= 0.0 && x < image.width() as f32 && y < image.height() as f32;
            if inside && image.get_pixel(x as u32, y as u32)[3] >= 128 {
                let center = rect.min + vec2(x, y) * scale;
                painter.circle(
                    pos2(center.x, center.y),
                    radius,
                    theme::ACCENT,
                    Stroke::new(1.5, Color32::WHITE),
                );
            }
        }
    }
}
