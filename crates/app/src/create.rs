use std::path::Path;
use std::sync::Arc;

use egui::{
    Align, Color32, ColorImage, Context, CursorIcon, Id, Layout, Mesh, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Slider, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
    pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::bead::{Bead, find_in_catalog};
use perlune_core::convert::{Conversion, ConversionError, Recipe, Style, Tuning};
use perlune_core::photo::{Adjustments, Crop, Photo};
use perlune_core::project::{Project, Source, SourceSettings};
use perlune_core::weave::{Cell, Grid, Technique, rows_for_columns};

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement};
use crate::beads::{BeadPicker, Picked, Scope, bar_frame, bead_button, scope_choice};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{
    button, card, checkbox, choice_card, labeled_slider, primary_button, quiet_button, steps,
};
use crate::worker::{ConversionJob, Job, Outcome, Worker};

const SMALLEST_CROP: f32 = 0.04;
const DEFAULT_COLUMNS: usize = 50;
const DEFAULT_COLORS: usize = 16;
const DEFAULT_TOLERANCE: f32 = 14.0;
const SIDE_PANEL: f32 = 400.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Picture,
    Work,
    Result,
}

const STEPS: [Step; 3] = [Step::Picture, Step::Work, Step::Result];

#[derive(Clone, PartialEq)]
struct Request {
    adjustments: Adjustments,
    conversion: Option<(Grid, Scope, u64, Vec<Recipe>)>,
}

struct Preview {
    result: Result<Conversion, ConversionError>,
    painter: PatternPainter,
    revision: u64,
}

pub struct CreateScreen {
    photo: Arc<Photo>,
    photo_texture: TextureHandle,
    developed: Option<TextureHandle>,
    name: String,
    step: Step,
    adjustments: Adjustments,
    technique: Technique,
    columns: usize,
    rows: usize,
    keep_ratio: bool,
    scope: Scope,
    max_colors: usize,
    background: Option<Bead>,
    style: Style,
    tuning: Tuning,
    previews: Vec<(Style, Preview)>,
    preview_count: u64,
    compare: bool,
    picker: Option<BeadPicker>,
    worker: Worker,
    submitted: Option<Request>,
}

impl CreateScreen {
    pub fn new(ctx: &Context, photo: Photo, name: String) -> Self {
        let photo_texture = ctx.load_texture(
            "source-photo",
            color_image(photo.pixels()),
            TextureOptions::LINEAR,
        );
        Self {
            photo: Arc::new(photo),
            photo_texture,
            developed: None,
            name,
            step: Step::Picture,
            adjustments: Adjustments::default(),
            technique: Technique::BrickStitch,
            columns: DEFAULT_COLUMNS,
            rows: DEFAULT_COLUMNS,
            keep_ratio: true,
            scope: Scope::All,
            max_colors: DEFAULT_COLORS,
            background: None,
            style: Style::Faithful,
            tuning: Tuning::preset(Style::Custom),
            previews: Vec::new(),
            preview_count: 0,
            compare: false,
            picker: None,
            worker: Worker::new(ctx.clone()),
            submitted: None,
        }
    }

    pub fn rework(ctx: &Context, source: &Source, grid: &Grid, name: String) -> Self {
        let mut screen = Self::new(ctx, source.photo.clone(), name);
        let settings = source.settings;
        screen.step = Step::Result;
        screen.adjustments = settings.adjustments;
        screen.technique = grid.technique();
        screen.columns = grid.columns();
        screen.rows = grid.rows();
        screen.keep_ratio = screen.rows_for_ratio() == grid.rows();
        screen.max_colors = settings.max_colors;
        screen.style = settings.style;
        screen.tuning = settings.tuning;
        screen
    }

    pub fn is_computing(&self) -> bool {
        self.submitted.is_none() || self.worker.is_busy()
    }

    pub fn name_from(path: &Path) -> String {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        self.collect(ui.ctx());
        let mut action = None;
        egui::Panel::top("create-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let back = format!("{}  {}", icon::ARROW_LEFT, shared.text(Text::Back));
                    if quiet_button(ui, &back).clicked() {
                        match self.step {
                            Step::Picture => action = Some(Action::Back),
                            Step::Work => self.step = Step::Picture,
                            Step::Result => self.step = Step::Work,
                        }
                    }
                    ui.add_space(16.0);
                    let names = [Text::StepPicture, Text::StepWork, Text::StepResult]
                        .map(|name| shared.text(name));
                    if let Some(step) = steps(ui, &names, self.step as usize) {
                        self.step = STEPS[step];
                    }
                });
            });
        egui::Panel::left("create-controls")
            .resizable(false)
            .exact_size(SIDE_PANEL)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(20))
            .show(ui, |ui| {
                action = action.take().or(self.controls(ui, shared));
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::MAT).inner_margin(24))
            .show(ui, |ui| match self.step {
                Step::Picture => self.crop_editor(ui),
                Step::Work => self.preview(ui, shared, Style::Faithful),
                Step::Result => self.preview(ui, shared, self.style),
            });
        if let Some(picker) = &mut self.picker {
            match picker.show(ui, shared, shared.text(Text::LoomBackground)) {
                Picked::Waiting => {}
                Picked::Cancelled => self.picker = None,
                Picked::Chosen(bead) => {
                    self.background = Some(bead);
                    self.picker = None;
                }
            }
        }
        self.submit_if_changed(shared);
        action
    }

    fn controls(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let mut action = None;
        egui::Panel::bottom("create-next")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                top: 12,
                ..Default::default()
            }))
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Center), |ui| {
                    if self.step == Step::Result {
                        let ready = !self.worker.is_busy() && self.chosen().is_some();
                        let create = shared.text(Text::CreatePattern);
                        if primary_button(ui, create, ready).clicked() {
                            action = self.finish();
                        }
                    } else if primary_button(ui, shared.text(Text::Continue), true).clicked() {
                        self.step = STEPS[self.step as usize + 1];
                    }
                });
            });
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| match self.step {
                Step::Picture => self.picture_controls(ui, shared),
                Step::Work => self.work_controls(ui, shared),
                Step::Result => self.result_controls(ui, shared),
            });
        action
    }

    fn picture_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::heading(shared.text(Text::CropTitle)));
        ui.label(theme::soft(shared.text(Text::CropHint)));
        if self.adjustments.crop != Crop::FULL && button(ui, shared.text(Text::ResetCrop)).clicked()
        {
            self.adjustments.crop = Crop::FULL;
        }
        card(ui, |ui| {
            for (label, value) in [
                (Text::Brightness, &mut self.adjustments.brightness),
                (Text::Contrast, &mut self.adjustments.contrast),
            ] {
                let shown = format!("{:+.0}", *value * 100.0);
                let slider = Slider::new(value, -0.6..=0.6).trailing_fill(false);
                labeled_slider(ui, shared.text(label), &shown, slider);
            }
        });
        card(ui, |ui| {
            let mut enabled = self.adjustments.background_tolerance.is_some();
            if checkbox(ui, &mut enabled, shared.text(Text::RemoveBackground)).changed() {
                self.adjustments.background_tolerance = enabled.then_some(DEFAULT_TOLERANCE);
            }
            ui.label(theme::soft(shared.text(Text::BackgroundHint)));
            if let Some(tolerance) = &mut self.adjustments.background_tolerance {
                let shown = format!("{tolerance:.0}");
                labeled_slider(
                    ui,
                    shared.text(Text::BackgroundStrength),
                    &shown,
                    Slider::new(tolerance, 2.0..=50.0),
                );
            }
        });
    }

    fn work_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::heading(shared.text(Text::TechniqueTitle)));
        for (technique, hint) in [
            (Technique::BrickStitch, Text::BrickStitchHint),
            (Technique::Loom, Text::LoomHint),
        ] {
            let name = shared.technique_name(technique);
            let selected = self.technique == technique;
            let clicked = choice_card(ui, name, selected, 84.0, |ui| {
                technique_sample(ui, shared, technique);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::strong(name));
                    ui.label(theme::soft(shared.text(hint)));
                });
            })
            .clicked();
            if clicked && !selected {
                self.change_technique(technique);
            }
        }
        card(ui, |ui| self.size_controls(ui, shared));
        card(ui, |ui| {
            ui.label(theme::strong(shared.text(Text::BeadsToUse)));
            scope_choice(ui, shared, &mut self.scope, "conversion-scope");
            if self.scope == Scope::Stock && shared.library.owned().is_empty() {
                ui.label(RichText::new(shared.text(Text::StockEmpty)).color(theme::GARNET));
            }
            let shown = self.max_colors.to_string();
            labeled_slider(
                ui,
                shared.text(Text::MaxColors),
                &shown,
                Slider::new(&mut self.max_colors, 2..=40),
            );
        });
        if self.technique == Technique::Loom && self.has_transparency() {
            card(ui, |ui| {
                ui.label(theme::strong(shared.text(Text::LoomBackground)));
                if bead_button(ui, shared, self.background.as_ref()).clicked() {
                    self.picker = Some(BeadPicker::default());
                }
            });
        }
    }

    fn size_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        let (width_mm, height_mm) = self.grid().size_mm();
        let describe = |count: usize, millimeters: f32| {
            format!("{count}  ({} cm)", shared.centimeters(millimeters))
        };
        let width = labeled_slider(
            ui,
            shared.text(Text::Width),
            &describe(self.columns, width_mm),
            Slider::new(&mut self.columns, 8..=400).logarithmic(true),
        );
        let ratio = checkbox(ui, &mut self.keep_ratio, shared.text(Text::KeepRatio));
        if self.keep_ratio {
            if width.changed() || ratio.changed() {
                self.rows = self.rows_for_ratio();
            }
            ui.label(theme::soft(format!(
                "{} {}",
                shared.text(Text::Height),
                describe(self.rows, height_mm)
            )));
        } else {
            labeled_slider(
                ui,
                shared.text(Text::Height),
                &describe(self.rows, height_mm),
                Slider::new(&mut self.rows, 8..=400).logarithmic(true),
            );
        }
    }

    fn result_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::heading(shared.text(Text::ResultTitle)));
        for style in Style::PRESETS {
            self.style_card(ui, shared, style);
        }
        self.style_card(ui, shared, Style::Custom);
        if self.style == Style::Custom {
            card(ui, |ui| self.tuning_controls(ui, shared));
        }
        checkbox(ui, &mut self.compare, shared.text(Text::ComparePhoto));
    }

    fn style_card(&mut self, ui: &mut Ui, shared: &Shared, style: Style) {
        let name = shared.style_name(style);
        let preview = find(&self.previews, style);
        let response = choice_card(ui, name, self.style == style, 88.0, |ui| {
            let (thumbnail, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            if let Some(preview) = preview
                && let Ok(conversion) = &preview.result
            {
                let pattern = &conversion.pattern;
                preview.painter.paint(
                    ui.painter(),
                    &shared.art,
                    pattern,
                    preview.revision,
                    Placement::fit(thumbnail, pattern.grid()),
                    Look::default(),
                );
            } else {
                let sliders = egui::FontId::proportional(30.0);
                ui.painter().text(
                    thumbnail.center(),
                    egui::Align2::CENTER_CENTER,
                    icon::SLIDERS_HORIZONTAL,
                    sliders,
                    theme::INK_SOFT,
                );
            }
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(theme::strong(name));
                let summary = match preview.map(|preview| &preview.result) {
                    Some(Ok(conversion)) => format!(
                        "{}, {}",
                        shared.colors(conversion.pattern.usage().len()),
                        shared.text(closeness(conversion.color_gap))
                    ),
                    _ if style == Style::Custom => shared.text(Text::StyleCustomHint).to_owned(),
                    _ => String::new(),
                };
                ui.label(theme::soft(summary));
            });
        });
        if response.clicked() {
            self.style = style;
        }
    }

    fn tuning_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        let percent = |value: f32, most: f32| format!("{:.0}", value / most * 100.0);
        let tuning = &mut self.tuning;
        let shown = percent(tuning.smoothing, 8.0);
        let slider = Slider::new(&mut tuning.smoothing, 0.0..=8.0);
        labeled_slider(ui, shared.text(Text::Smoothing), &shown, slider);
        let shown = percent(tuning.outlines, 1.0);
        let slider = Slider::new(&mut tuning.outlines, 0.0..=1.0);
        labeled_slider(ui, shared.text(Text::OutlineStrength), &shown, slider);
        let shown = percent(tuning.dithering, 1.0);
        let slider = Slider::new(&mut tuning.dithering, 0.0..=1.0);
        labeled_slider(ui, shared.text(Text::Dithering), &shown, slider)
            .on_hover_text(shared.text(Text::DitheringHint));
        if tuning.dithering > 0.0 {
            ui.label(theme::soft(shared.text(Text::DitheringHint)));
        }
    }

    fn change_technique(&mut self, technique: Technique) {
        let (old_width, _) = self.grid().size_mm();
        self.technique = technique;
        let (pitch, _) = perlune_core::weave::pitch_mm(technique);
        self.columns = ((old_width / pitch).round() as usize).clamp(8, 400);
        self.rows = self.rows_for_ratio();
    }

    fn rows_for_ratio(&self) -> usize {
        let (width, height) = self.photo.crop_size(self.adjustments.crop);
        rows_for_columns(self.technique, self.columns, width as f32 / height as f32)
    }

    fn grid(&self) -> Grid {
        Grid::new(self.technique, self.columns, self.rows)
            .expect("sliders and ratio helpers keep both sides within bounds")
    }

    fn has_transparency(&self) -> bool {
        self.adjustments.background_tolerance.is_some()
            || self.photo.pixels().pixels().any(|pixel| pixel[3] < 128)
    }

    fn chosen(&self) -> Option<&Conversion> {
        find(&self.previews, self.style)?.result.as_ref().ok()
    }

    fn finish(&mut self) -> Option<Action> {
        let project = Project {
            pattern: self.chosen()?.pattern.clone(),
            source: Some(Source {
                photo: (*self.photo).clone(),
                settings: SourceSettings {
                    adjustments: self.adjustments,
                    style: self.style,
                    tuning: self.tuning,
                    max_colors: self.max_colors,
                },
            }),
        };
        Some(Action::StartEditing(Box::new(project), self.name.clone()))
    }

    fn recipe(&self, style: Style) -> Recipe {
        Recipe {
            tuning: if style == Style::Custom {
                self.tuning
            } else {
                Tuning::preset(style)
            },
            background: self.background.clone(),
            ..Recipe::preset(style, self.max_colors)
        }
    }

    fn submit_if_changed(&mut self, shared: &Shared) {
        let styles: Vec<Style> = match self.step {
            Step::Picture => Vec::new(),
            Step::Work => vec![Style::Faithful],
            Step::Result if self.style == Style::Custom => {
                [Style::Custom].into_iter().chain(Style::PRESETS).collect()
            }
            Step::Result => Style::PRESETS.to_vec(),
        };
        if self.keep_ratio {
            self.rows = self.rows_for_ratio();
        }
        let recipes: Vec<Recipe> = styles.into_iter().map(|style| self.recipe(style)).collect();
        let request = Request {
            adjustments: self.adjustments,
            conversion: (!recipes.is_empty()).then(|| {
                (
                    self.grid(),
                    self.scope,
                    shared.library_revision(),
                    recipes.clone(),
                )
            }),
        };
        if self.submitted.as_ref() == Some(&request) {
            return;
        }
        let conversion = (!recipes.is_empty()).then(|| ConversionJob {
            grid: self.grid(),
            beads: Arc::new(available_beads(shared, self.scope)),
            recipes,
        });
        self.worker.submit(Job {
            photo: Arc::clone(&self.photo),
            adjustments: self.adjustments,
            conversion,
        });
        self.submitted = Some(request);
    }

    fn collect(&mut self, ctx: &Context) {
        for outcome in self.worker.poll() {
            match outcome {
                Outcome::Developed(image) => {
                    self.developed = Some(ctx.load_texture(
                        "developed-photo",
                        color_image(&image),
                        TextureOptions::LINEAR,
                    ));
                }
                Outcome::Converted(style, result) => {
                    self.preview_count += 1;
                    let preview = Preview {
                        result,
                        painter: PatternPainter::default(),
                        revision: self.preview_count,
                    };
                    self.previews.retain(|(known, _)| *known != style);
                    self.previews.push((style, preview));
                }
                Outcome::Finished => {}
            }
        }
    }

    fn preview(&self, ui: &mut Ui, shared: &Shared, style: Style) {
        let mut area = ui.max_rect();
        if self.compare && self.step == Step::Result {
            let (left, right) = area.split_left_right_at_fraction(0.5);
            area = right.with_min_x(right.left() + 12.0);
            if let Some(texture) = &self.developed {
                let slot = left.with_max_x(left.right() - 12.0);
                let image = fit(slot, texture.resolution_vec2());
                paint_checkerboard(ui, image);
                paint_texture(ui, texture, image, Color32::WHITE);
            }
        }
        match find(&self.previews, style).map(|preview| (preview, &preview.result)) {
            Some((preview, Ok(conversion))) => {
                let pattern = &conversion.pattern;
                let caption_height = 34.0;
                let canvas = area.with_max_y(area.bottom() - caption_height);
                preview.painter.paint(
                    ui.painter(),
                    &shared.art,
                    pattern,
                    preview.revision,
                    Placement::fit(canvas, pattern.grid()),
                    Look::default(),
                );
                let caption = if self.worker.is_busy() {
                    shared.text(Text::Working).to_owned()
                } else {
                    format!(
                        "{}   {}   {}",
                        shared.size(pattern.worked_size_mm()),
                        shared.beads(pattern.bead_count()),
                        shared.colors(pattern.usage().len())
                    )
                };
                ui.painter().text(
                    area.center_bottom(),
                    egui::Align2::CENTER_BOTTOM,
                    caption,
                    egui::FontId::new(17.0, theme::semibold()),
                    theme::INK,
                );
            }
            Some((_, Err(error))) => {
                let message = match error {
                    ConversionError::NoBeads => Text::ErrorNoBeads,
                    ConversionError::EmptyImage => Text::ErrorEmptyImage,
                    ConversionError::Inconsistent(_) => Text::ErrorConversion,
                };
                message_in(ui, area, shared.text(message));
            }
            None => message_in(ui, area, shared.text(Text::Working)),
        }
    }

    fn crop_editor(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let image = fit(area, self.photo_texture.resolution_vec2());
        paint_texture(
            ui,
            &self.photo_texture,
            image,
            Color32::from_white_alpha(70),
        );
        let frame = crop_rect(image, self.adjustments.crop);
        paint_checkerboard(ui, frame);
        match &self.developed {
            Some(texture) => paint_texture(ui, texture, frame, Color32::WHITE),
            None => {
                let crop = self.adjustments.crop;
                let uv = Rect::from_min_size(pos2(crop.x, crop.y), vec2(crop.width, crop.height));
                ui.painter()
                    .image(self.photo_texture.id(), frame, uv, Color32::WHITE);
            }
        }
        ui.painter().rect_stroke(
            frame,
            0.0,
            Stroke::new(2.0, theme::GARNET),
            StrokeKind::Outside,
        );
        let moved = ui
            .interact(frame, Id::unique("crop-move"), Sense::drag())
            .on_hover_cursor(CursorIcon::Grab);
        let mut edited = frame.translate(moved.drag_delta());
        let overflow = vec2(
            (image.left() - edited.left()).max(0.0) + (image.right() - edited.right()).min(0.0),
            (image.top() - edited.top()).max(0.0) + (image.bottom() - edited.bottom()).min(0.0),
        );
        edited = edited.translate(overflow);
        let smallest = image.size() * SMALLEST_CROP;
        for (position, corner) in [
            frame.left_top(),
            frame.right_top(),
            frame.left_bottom(),
            frame.right_bottom(),
        ]
        .into_iter()
        .enumerate()
        {
            let grip = Rect::from_center_size(corner, Vec2::splat(44.0));
            let cursor = if position == 0 || position == 3 {
                CursorIcon::ResizeNwSe
            } else {
                CursorIcon::ResizeNeSw
            };
            let response = ui
                .interact(grip, Id::unique(("crop-corner", position)), Sense::drag())
                .on_hover_cursor(cursor);
            let painter = ui.painter();
            painter.circle(
                corner,
                11.0,
                theme::GARNET,
                Stroke::new(3.0, theme::SURFACE),
            );
            if let Some(pointer) = response
                .interact_pointer_pos()
                .filter(|_| response.dragged())
            {
                move_corner(&mut edited, position, pointer, image, smallest);
            }
        }
        if edited != frame {
            self.adjustments.crop = Crop {
                x: (edited.left() - image.left()) / image.width(),
                y: (edited.top() - image.top()) / image.height(),
                width: edited.width() / image.width(),
                height: edited.height() / image.height(),
            };
        }
    }
}

fn available_beads(shared: &Shared, scope: Scope) -> Vec<Bead> {
    scope
        .beads(shared)
        .into_iter()
        .filter(|bead| scope != Scope::All || !bead.discontinued)
        .collect()
}

fn find(previews: &[(Style, Preview)], style: Style) -> Option<&Preview> {
    previews
        .iter()
        .find(|(known, _)| *known == style)
        .map(|(_, preview)| preview)
}

fn closeness(color_gap: f32) -> Text {
    match color_gap {
        gap if gap < 5.0 => Text::ColorsVeryClose,
        gap if gap < 9.0 => Text::ColorsClose,
        gap if gap < 15.0 => Text::ColorsApproximate,
        _ => Text::ColorsFar,
    }
}

fn move_corner(frame: &mut Rect, corner: usize, pointer: Pos2, image: Rect, smallest: Vec2) {
    let target = image.clamp(pointer);
    if corner.is_multiple_of(2) {
        frame.min.x = target.x.min(frame.max.x - smallest.x);
    } else {
        frame.max.x = target.x.max(frame.min.x + smallest.x);
    }
    if corner < 2 {
        frame.min.y = target.y.min(frame.max.y - smallest.y);
    } else {
        frame.max.y = target.y.max(frame.min.y + smallest.y);
    }
}

fn crop_rect(image: Rect, crop: Crop) -> Rect {
    Rect::from_min_size(
        image.min + vec2(crop.x * image.width(), crop.y * image.height()),
        vec2(crop.width * image.width(), crop.height * image.height()),
    )
}

fn fit(area: Rect, size: Vec2) -> Rect {
    let scale = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * scale)
}

fn paint_texture(ui: &Ui, texture: &TextureHandle, rect: Rect, tint: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(texture.id(), rect, uv, tint);
}

fn paint_checkerboard(ui: &Ui, rect: Rect) {
    const SQUARE: f32 = 12.0;
    ui.painter().rect_filled(rect, 0.0, theme::SURFACE);
    let mut mesh = Mesh::default();
    let columns = (rect.width() / SQUARE).ceil() as usize;
    let rows = (rect.height() / SQUARE).ceil() as usize;
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let corner = rect.min + vec2(column as f32, row as f32) * SQUARE;
            let square = Rect::from_min_size(corner, Vec2::splat(SQUARE)).intersect(rect);
            mesh.add_colored_rect(square, theme::PANEL);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn message_in(ui: &Ui, area: Rect, message: &str) {
    let galley = ui.painter().layout(
        message.to_owned(),
        egui::FontId::new(19.0, theme::semibold()),
        theme::INK,
        area.width().min(420.0),
    );
    let position = area.center() - galley.size() / 2.0;
    ui.painter().galley(position, galley, theme::INK);
}

fn technique_sample(ui: &mut Ui, shared: &Shared, technique: Technique) {
    let (rect, _) = ui.allocate_exact_size(vec2(72.0, 56.0), Sense::hover());
    let columns = 4;
    let rows = rows_for_columns(technique, columns, rect.width() / rect.height());
    let Ok(grid) = Grid::new(technique, columns, rows) else {
        return;
    };
    let placement = Placement::fit(rect, &grid);
    let Some(samples) = ["DB0200", "DB0723"]
        .map(find_in_catalog)
        .into_iter()
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    for cell in grid.cells() {
        let bead = samples[usize::from(is_accent(cell, rows))];
        crate::bead_art::paint_bead(
            ui.painter(),
            &shared.art,
            placement.rect(grid.bead_rect_mm(cell)),
            bead,
            technique,
        );
    }
}

fn is_accent(cell: Cell, rows: usize) -> bool {
    cell.row == rows / 2
}

pub fn color_image(image: &image::RgbaImage) -> ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_corners_never_cross_or_leave_the_image() {
        let image = Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 300.0));
        let smallest = image.size() * SMALLEST_CROP;
        for corner in 0..4 {
            for pointer in [pos2(-999.0, -999.0), pos2(999.0, 999.0), pos2(300.0, 200.0)] {
                let mut frame = image.shrink(40.0);
                move_corner(&mut frame, corner, pointer, image, smallest);
                assert!(image.contains_rect(frame));
                assert!(frame.width() >= smallest.x - 0.01);
                assert!(frame.height() >= smallest.y - 0.01);
            }
        }
    }
}
