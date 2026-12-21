use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use egui::{
    Align, Align2, ColorImage, Context, FontId, Layout, Rect, RichText, ScrollArea, Sense, Slider,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::bead::{Bead, find_in_catalog};
use perlune_core::convert::{Conversion, ConversionError, Recipe, Style, Tuning};
use perlune_core::format::{
    Creation, Format, LONGEST_BAND_MM, Limits, SHORTEST_BAND_MM, band_rows, fit, soften,
};
use perlune_core::mask::Mask;
use perlune_core::photo::{Adjustments, Photo};
use perlune_core::project::{Band, Project, Source, SourceSettings};
use perlune_core::weave::{Grid, MIN_SIDE, Technique, pitch_mm, rows_for_columns};

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement, paint_bead};
use crate::beads::{BeadPicker, Picked, Scope, bar_frame, bead_button, scope_choice};
use crate::cutout::{Cutout, legend};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{
    card, checkbox, choice_card, labeled_slider, primary_button, quiet_button, radio, segmented,
    steps,
};
use crate::worker::{BandPlan, Job, Outcome, Worker};

const SIDE_PANEL: f32 = 400.0;
const POINTS_PER_MM: f32 = 96.0 / 25.4;
const FREE_LIMITS: (usize, usize) = (15, 40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Format,
    Picture,
    Motif,
}

const STEPS: [Step; 3] = [Step::Format, Step::Picture, Step::Motif];

#[derive(Clone, PartialEq)]
struct Request {
    mask_revision: u64,
    adjustments: Adjustments,
    motifs: Vec<(Grid, Recipe)>,
    band: Option<BandPlan>,
    scope: Scope,
    library_revision: u64,
}

struct Preview {
    result: Result<Conversion, ConversionError>,
    painter: PatternPainter,
    revision: u64,
}

struct Picture {
    photo: Arc<Photo>,
    cutout: Cutout,
    applied: Option<(u64, Arc<Mask>, f32)>,
    beadwork: Beadwork,
}

enum Beadwork {
    Unknown,
    Checking(Receiver<bool>),
    Known(bool),
}

impl Picture {
    fn check_beadwork(&mut self, ctx: &Context) {
        const BEADED: f32 = 0.1;
        match &self.beadwork {
            Beadwork::Unknown if !self.cutout.is_searching() => {
                let image = self
                    .photo
                    .develop(&Adjustments::default(), Some(self.cutout.mask()));
                let (sender, receiver) = channel();
                let waker = ctx.clone();
                thread::spawn(move || {
                    let found = perlune_core::photo::trim(&image)
                        .and_then(|image| perlune_core::rebuild::estimate(&image))
                        .is_some_and(|estimate| estimate.confidence >= BEADED);
                    if sender.send(found).is_ok() {
                        waker.request_repaint();
                    }
                });
                self.beadwork = Beadwork::Checking(receiver);
            }
            Beadwork::Checking(receiver) => match receiver.try_recv() {
                Ok(found) => self.beadwork = Beadwork::Known(found),
                Err(TryRecvError::Disconnected) => self.beadwork = Beadwork::Known(false),
                Err(TryRecvError::Empty) => {}
            },
            _ => {}
        }
    }
}

pub struct CreateScreen {
    picture: Option<Picture>,
    name: String,
    step: Step,
    format: Format,
    technique: Technique,
    share: f32,
    free_limits: (usize, usize),
    band: Band,
    adjustments: Adjustments,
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
    pub fn new(ctx: &Context, creation: Creation) -> Self {
        let format = Format::new(creation, creation.usual_size());
        let technique = creation.usual_technique();
        Self {
            picture: None,
            name: String::new(),
            step: Step::Format,
            technique,
            share: 1.0,
            free_limits: FREE_LIMITS,
            band: Band::default(),
            adjustments: Adjustments::default(),
            scope: Scope::All,
            max_colors: format.limits(technique).colors,
            format,
            background: None,
            style: Style::Recognition,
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
        let settings = source.settings;
        let mut screen = Self::new(ctx, settings.format.creation);
        screen.set_picture(ctx, source.photo.clone(), source.mask.clone(), name);
        screen.step = Step::Motif;
        screen.format = settings.format;
        screen.technique = grid.technique();
        screen.free_limits = (grid.columns(), grid.rows());
        screen.band = settings.band;
        screen.adjustments = settings.adjustments;
        screen.max_colors = settings.max_colors;
        screen.style = settings.style;
        screen.tuning = settings.tuning;
        screen
    }

    pub fn set_picture(&mut self, ctx: &Context, photo: Photo, mask: Option<Mask>, name: String) {
        let photo = Arc::new(photo);
        let cutout = Cutout::new(ctx, Arc::clone(&photo), mask);
        self.picture = Some(Picture {
            photo,
            cutout,
            applied: None,
            beadwork: Beadwork::Unknown,
        });
        self.name = name;
        self.previews.clear();
        self.submitted = None;
    }

    pub fn technique(&self) -> Technique {
        self.technique
    }

    pub fn selected_pixels(&self) -> Option<usize> {
        self.picture
            .as_ref()
            .map(|picture| picture.cutout.mask().kept_count())
    }

    pub fn is_computing(&self) -> bool {
        let is_searching = self
            .picture
            .as_ref()
            .is_some_and(|picture| picture.cutout.is_searching());
        let is_waiting = self.step == Step::Motif && self.submitted.is_none();
        is_searching || is_waiting || self.worker.is_busy()
    }

    pub fn name_from(path: &Path) -> String {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        self.collect();
        if let Some(picture) = &mut self.picture {
            picture.cutout.poll();
            picture.check_beadwork(ui.ctx());
        }
        let mut action = self.top_bar(ui, shared);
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
                Step::Format => self.format_preview(ui, shared),
                Step::Picture => {
                    action = action.take().or(self.picture_canvas(ui, shared));
                }
                Step::Motif => self.motif_preview(ui, shared),
            });
        self.pick_background(ui, shared);
        if self.step == Step::Motif {
            self.submit_if_changed(shared);
        }
        action
    }

    fn top_bar(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let mut action = None;
        egui::Panel::top("create-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let back = format!("{}  {}", icon::ARROW_LEFT, shared.text(Text::Back));
                    if quiet_button(ui, &back).clicked() {
                        match self.step {
                            Step::Format => action = Some(Action::Back),
                            Step::Picture => self.step = Step::Format,
                            Step::Motif => self.step = Step::Picture,
                        }
                    }
                    ui.add_space(16.0);
                    let names = [Text::StepFormat, Text::StepPicture, Text::StepMotif]
                        .map(|name| shared.text(name));
                    if let Some(step) = steps(ui, &names, self.step as usize) {
                        self.step = STEPS[step];
                    }
                    if self.picture.is_some() && self.step == Step::Picture {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let other =
                                format!("{}  {}", icon::IMAGE, shared.text(Text::OtherImage));
                            if quiet_button(ui, &other).clicked() {
                                action = Some(Action::ChooseImage);
                            }
                        });
                    }
                });
            });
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
                    action = self.next_button(ui, shared);
                });
            });
        match self.step {
            Step::Format => self.format_controls(ui, shared),
            Step::Picture => match &mut self.picture {
                Some(picture) if matches!(picture.beadwork, Beadwork::Known(true)) => {
                    card(ui, |ui| {
                        ui.label(theme::strong(shared.text(Text::BeadworkFound)));
                        ui.label(theme::soft(shared.text(Text::BeadworkHint)));
                        ui.add_space(6.0);
                        if primary_button(ui, shared.text(Text::BeadworkRead), true).clicked() {
                            action = Some(Action::ReadBeadwork(
                                Box::new((*picture.photo).clone()),
                                self.name.clone(),
                            ));
                        }
                    });
                    ui.add_space(8.0);
                    picture.cutout.controls(ui, shared);
                }
                Some(picture) => picture.cutout.controls(ui, shared),
                None => {
                    ui.label(theme::heading(shared.text(Text::PictureTitle)));
                    ui.label(theme::soft(shared.text(Text::PictureIntro)));
                }
            },
            Step::Motif => self.motif_controls(ui, shared),
        }
        action
    }

    fn next_button(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        match self.step {
            Step::Format => {
                if primary_button(ui, shared.text(Text::Continue), true).clicked() {
                    self.step = Step::Picture;
                }
            }
            Step::Picture => {
                let Some(picture) = &self.picture else {
                    let choose = format!("{}  {}", icon::IMAGE, shared.text(Text::ChooseImage));
                    return primary_button(ui, &choose, true)
                        .clicked()
                        .then_some(Action::ChooseImage);
                };
                let is_ready =
                    !picture.cutout.is_searching() && picture.cutout.mask().kept_count() > 0;
                if primary_button(ui, shared.text(Text::Continue), is_ready).clicked() {
                    self.step = Step::Motif;
                }
            }
            Step::Motif => {
                let is_ready = !self.worker.is_busy() && self.chosen().is_some();
                if primary_button(ui, shared.text(Text::CreatePattern), is_ready).clicked() {
                    return self.finish();
                }
            }
        }
        None
    }

    fn limits(&self) -> Limits {
        let limits = self.format.limits(self.technique);
        if self.format.creation == Creation::Custom {
            Limits {
                columns: self.free_limits.0,
                rows: self.free_limits.1,
                ..limits
            }
        } else {
            limits
        }
    }

    fn format_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(theme::heading(shared.text(Text::CreationTitle)));
            let mut creation = self.format.creation;
            for row in Creation::ALL.chunks(2) {
                let names = row
                    .iter()
                    .map(|&option| (option, shared.creation_name(option)))
                    .collect::<Vec<_>>();
                segmented(ui, &mut creation, &names);
            }
            if creation != self.format.creation {
                self.choose_creation(creation);
            }
            if self.format.creation.sizes().len() > 1 {
                ui.add_space(6.0);
                ui.label(theme::heading(shared.text(Text::SizeTitle)));
                let names: Vec<_> = self
                    .format
                    .creation
                    .sizes()
                    .iter()
                    .map(|&size| (size, shared.size_name(self.format.creation, size)))
                    .collect();
                let before = self.format.size;
                segmented(ui, &mut self.format.size, &names);
                if before != self.format.size {
                    self.max_colors = self.format.limits(self.technique).colors;
                }
            }
            ui.add_space(6.0);
            ui.label(theme::heading(shared.text(Text::TechniqueTitle)));
            self.technique_cards(ui, shared);
            if self.format.creation == Creation::Custom {
                card(ui, |ui| self.free_size_controls(ui, shared));
            }
            if self.format.is_band() {
                card(ui, |ui| self.band_controls(ui, shared));
            }
        });
    }

    fn choose_creation(&mut self, creation: Creation) {
        self.format = Format::new(creation, creation.usual_size());
        self.technique = creation.usual_technique();
        self.max_colors = self.format.limits(self.technique).colors;
        self.share = 1.0;
        if creation != Creation::Custom && self.style == Style::Detailed {
            self.style = Style::Recognition;
        }
    }

    fn technique_cards(&mut self, ui: &mut Ui, shared: &Shared) {
        for (technique, hint) in [
            (Technique::BrickStitch, Text::BrickStitchHint),
            (Technique::Loom, Text::LoomHint),
        ] {
            let name = shared.technique_name(technique);
            let selected = self.technique == technique;
            let response = choice_card(ui, name, selected, 84.0, |ui| {
                technique_sample(ui, shared, technique);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::strong(name));
                    ui.label(theme::soft(shared.text(hint)));
                });
            });
            if response.clicked() {
                self.technique = technique;
            }
        }
    }

    fn free_size_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        let (column_pitch, row_pitch) = pitch_mm(self.technique);
        let (columns, rows) = &mut self.free_limits;
        for (label, value, pitch) in [
            (Text::LargestWidth, columns, column_pitch),
            (Text::LargestHeight, rows, row_pitch),
        ] {
            let size = shared.centimeters(*value as f32 * pitch);
            let shown = format!("{value}  ({size} cm)");
            let slider = Slider::new(value, 6..=200).logarithmic(true);
            labeled_slider(ui, shared.text(label), &shown, slider);
        }
    }

    fn band_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        let shown = format!("{} cm", shared.centimeters(self.band.length_mm));
        let range = SHORTEST_BAND_MM..=LONGEST_BAND_MM;
        let slider = Slider::new(&mut self.band.length_mm, range).step_by(5.0);
        labeled_slider(ui, shared.text(Text::BandLength), &shown, slider);
        ui.label(theme::soft(shared.text(Text::BandLengthHint)));
        let mut is_repeated = self.band.repeat_gap.is_some();
        radio(ui, &mut is_repeated, true, shared.text(Text::BandRepeated));
        radio(ui, &mut is_repeated, false, shared.text(Text::BandCentered));
        if !is_repeated {
            self.band.repeat_gap = None;
            return;
        }
        let gap = self.band.repeat_gap.get_or_insert(3);
        let shown = gap.to_string();
        let slider = Slider::new(gap, 0..=20);
        labeled_slider(ui, shared.text(Text::BandGap), &shown, slider);
    }

    fn format_preview(&self, ui: &mut Ui, shared: &Shared) {
        let limits = self.limits();
        let rows = if self.format.is_band() {
            band_rows(self.technique, self.band.length_mm)
        } else {
            limits.rows
        };
        let (Ok(grid), Some(blank)) = (
            Grid::new(self.technique, limits.columns, rows),
            find_in_catalog("DB0200"),
        ) else {
            return;
        };
        let area = ui.max_rect();
        let placement = Placement::fit(area.shrink2(vec2(60.0, 50.0)), &grid);
        if placement.pixels_per_mm >= 2.4 {
            for cell in grid.cells() {
                let rect = placement.rect(grid.bead_rect_mm(cell));
                paint_bead(ui.painter(), &shared.art, rect, blank, self.technique);
            }
        } else {
            let bounds = placement.bounds(&grid);
            ui.painter().rect_filled(bounds, 4.0, theme::SURFACE);
        }
        let most = if self.format.is_band() {
            Text::FinishedBand
        } else {
            Text::UpTo
        };
        let facts = format!(
            "{} {} × {rows} {}   {}",
            shared.text(most),
            limits.columns,
            shared.text(Text::Beads),
            shared.size(grid.size_mm())
        );
        caption(ui, area, &facts);
        actual_size_frame(ui, shared, area, grid.size_mm());
    }

    fn picture_canvas(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let area = ui.max_rect();
        let Some(picture) = &mut self.picture else {
            return drop_zone(ui, shared, area);
        };
        picture.cutout.canvas(ui, shared);
        legend(ui, shared, area);
        None
    }

    fn motif_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(theme::heading(shared.text(Text::ResultTitle)));
            for style in Style::PRESETS {
                self.style_card(ui, shared, style);
            }
            if self.format.creation == Creation::Custom {
                self.style_card(ui, shared, Style::Detailed);
            }
            self.style_card(ui, shared, Style::Custom);
            if self.style == Style::Custom {
                card(ui, |ui| self.tuning_controls(ui, shared));
            }
            card(ui, |ui| {
                if !self.format.is_band() {
                    let shown = format!("{:.0} %", self.share * 100.0);
                    let slider = Slider::new(&mut self.share, 0.35..=1.0);
                    labeled_slider(ui, shared.text(Text::MotifSize), &shown, slider);
                }
                let shown = self.max_colors.to_string();
                let slider = Slider::new(&mut self.max_colors, 2..=24);
                labeled_slider(ui, shared.text(Text::MaxColors), &shown, slider);
            });
            card(ui, |ui| self.bead_source_controls(ui, shared));
            card(ui, |ui| self.light_controls(ui, shared));
            checkbox(ui, &mut self.compare, shared.text(Text::ComparePhoto));
        });
    }

    fn bead_source_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::strong(shared.text(Text::BeadsToUse)));
        scope_choice(ui, shared, &mut self.scope, "conversion-scope");
        if self.scope == Scope::Stock && shared.library.owned().is_empty() {
            ui.label(RichText::new(shared.text(Text::StockEmpty)).color(theme::ACCENT));
        }
        if self.fills_background() {
            ui.label(theme::strong(shared.text(Text::LoomBackground)));
            if bead_button(ui, shared, self.background.as_ref()).clicked() {
                self.picker = Some(BeadPicker::default());
            }
        }
    }

    fn light_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        for (label, value) in [
            (Text::Brightness, &mut self.adjustments.brightness),
            (Text::Contrast, &mut self.adjustments.contrast),
        ] {
            let shown = format!("{:+.0}", *value * 100.0);
            let slider = Slider::new(value, -0.6..=0.6).trailing_fill(false);
            labeled_slider(ui, shared.text(label), &shown, slider);
        }
    }

    fn fills_background(&self) -> bool {
        self.technique == Technique::Loom || self.format.is_band()
    }

    fn style_card(&mut self, ui: &mut Ui, shared: &Shared, style: Style) {
        let name = shared.style_name(style);
        let preview = find(&self.previews, style);
        let response = choice_card(ui, name, self.style == style, 92.0, |ui| {
            let (thumbnail, _) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::hover());
            if let Some((preview, conversion)) = preview.and_then(Preview::success) {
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
                ui.painter().text(
                    thumbnail.center(),
                    Align2::CENTER_CENTER,
                    icon::SLIDERS_HORIZONTAL,
                    FontId::proportional(30.0),
                    theme::INK_SOFT,
                );
            }
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(theme::strong(name));
                ui.label(theme::soft(shared.text(style_hint(style))).size(15.0));
                if let Some((_, conversion)) = preview.and_then(Preview::success) {
                    let pattern = &conversion.pattern;
                    let facts = format!(
                        "{}, {}",
                        shared.beads(pattern.bead_count()),
                        shared.colors(pattern.usage().len())
                    );
                    ui.label(RichText::new(facts).size(15.0));
                }
            });
        });
        if response.clicked() {
            self.style = style;
        }
    }

    fn tuning_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        let tuning = &mut self.tuning;
        for (label, value) in [
            (Text::TuningDetail, &mut tuning.detail),
            (Text::TuningFlatness, &mut tuning.flatness),
            (Text::TuningProportions, &mut tuning.proportions),
            (Text::TuningVividness, &mut tuning.vividness),
            (Text::Dithering, &mut tuning.dithering),
        ] {
            let shown = format!("{:.0}", *value * 100.0);
            labeled_slider(
                ui,
                shared.text(label),
                &shown,
                Slider::new(value, 0.0..=1.0),
            );
        }
        if tuning.dithering > 0.0 {
            ui.label(theme::soft(shared.text(Text::DitheringHint)));
        }
        checkbox(ui, &mut tuning.symmetry, shared.text(Text::TuningSymmetry));
    }

    fn pick_background(&mut self, ui: &Ui, shared: &Shared) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        match picker.show(ui, shared, shared.text(Text::LoomBackground)) {
            Picked::Waiting => {}
            Picked::Cancelled => self.picker = None,
            Picked::Chosen(bead) => {
                self.background = Some(bead);
                self.picker = None;
            }
        }
    }

    fn recipe(&self, style: Style) -> Recipe {
        Recipe {
            tuning: if style == Style::Custom {
                self.tuning
            } else {
                Tuning::preset(style)
            },
            background: self.background.clone(),
            fill_background: self.fills_background(),
            ..Recipe::preset(style, self.max_colors)
        }
    }

    fn motif_grid(&self, recipe: &Recipe, subject: f32) -> Option<Grid> {
        let proportions = recipe.tuning.proportions;
        let (columns, rows) = if self.format.is_band() {
            self.format.suggest(self.technique, subject, proportions)
        } else {
            let limits = self.limits();
            let within = |value: usize| ((value as f32 * self.share) as usize).max(MIN_SIDE);
            fit(
                self.technique,
                soften(subject, proportions),
                within(limits.columns),
                within(limits.rows),
            )
        };
        Grid::new(self.technique, columns, rows).ok()
    }

    fn submit_if_changed(&mut self, shared: &Shared) {
        let detailed = (self.format.creation == Creation::Custom).then_some(Style::Detailed);
        let others = Style::PRESETS.into_iter().chain(detailed);
        let mut styles = vec![self.style];
        styles.extend(others.filter(|&style| style != self.style));
        let recipes: Vec<Recipe> = styles.into_iter().map(|style| self.recipe(style)).collect();
        let Some(picture) = &mut self.picture else {
            return;
        };
        let (mask, subject) = picture.subject();
        let photo = Arc::clone(&picture.photo);
        let mask_revision = picture.cutout.revision();
        let motifs: Vec<(Grid, Recipe)> = recipes
            .into_iter()
            .filter_map(|recipe| Some((self.motif_grid(&recipe, subject)?, recipe)))
            .collect();
        let band = self.format.is_band().then(|| BandPlan {
            rows: band_rows(self.technique, self.band.length_mm),
            arrangement: self.band.arrangement(),
            background: self.background.clone(),
        });
        let request = Request {
            mask_revision,
            adjustments: self.adjustments,
            motifs: motifs.clone(),
            band: band.clone(),
            scope: self.scope,
            library_revision: shared.library_revision(),
        };
        if self.submitted.as_ref() == Some(&request) {
            return;
        }
        self.worker.submit(Job {
            photo,
            mask,
            adjustments: self.adjustments,
            beads: Arc::new(available_beads(shared, self.scope)),
            motifs,
            band,
        });
        self.submitted = Some(request);
    }

    fn collect(&mut self) {
        for outcome in self.worker.poll() {
            if let Outcome::Converted(style, result) = outcome {
                self.preview_count += 1;
                let preview = Preview {
                    result,
                    painter: PatternPainter::default(),
                    revision: self.preview_count,
                };
                self.previews.retain(|(known, _)| *known != style);
                self.previews.push((style, preview));
            }
        }
    }

    fn chosen(&self) -> Option<&Conversion> {
        find(&self.previews, self.style)?.result.as_ref().ok()
    }

    fn finish(&self) -> Option<Action> {
        let picture = self.picture.as_ref()?;
        let project = Project {
            pattern: self.chosen()?.pattern.clone(),
            source: Some(Source {
                photo: (*picture.photo).clone(),
                mask: Some(picture.cutout.mask().clone()),
                settings: SourceSettings {
                    adjustments: self.adjustments,
                    style: self.style,
                    tuning: self.tuning,
                    max_colors: self.max_colors,
                    format: self.format,
                    band: self.band,
                },
            }),
        };
        Some(Action::StartEditing(Box::new(project), self.name.clone()))
    }

    fn motif_preview(&self, ui: &mut Ui, shared: &Shared) {
        let mut area = ui.max_rect();
        if self.compare
            && let Some(picture) = &self.picture
        {
            let (left, right) = area.split_left_right_at_fraction(0.4);
            picture
                .cutout
                .paint_result(ui, left.with_max_x(left.right() - 12.0));
            area = right.with_min_x(right.left() + 12.0);
        }
        let Some(preview) = find(&self.previews, self.style) else {
            message_in(ui, area, shared.text(Text::Working));
            return;
        };
        let conversion = match &preview.result {
            Ok(conversion) => conversion,
            Err(error) => {
                let message = match error {
                    ConversionError::NoBeads => Text::ErrorNoBeads,
                    ConversionError::EmptyImage => Text::ErrorEmptyImage,
                    ConversionError::Inconsistent(_) => Text::ErrorConversion,
                };
                message_in(ui, area, shared.text(message));
                return;
            }
        };
        let pattern = &conversion.pattern;
        let grid = pattern.grid();
        let paint = |rect: Rect| {
            preview.painter.paint(
                ui.painter(),
                &shared.art,
                pattern,
                preview.revision,
                Placement::fit(rect, grid),
                Look::default(),
            );
        };
        paint(area.shrink2(vec2(40.0, 48.0)));
        let facts = if self.worker.is_busy() {
            shared.text(Text::Working).to_owned()
        } else {
            format!(
                "{} × {}   {}   {}",
                grid.columns(),
                grid.rows(),
                shared.size(pattern.worked_size_mm()),
                shared.beads(pattern.bead_count()),
            )
        };
        caption(ui, area, &facts);
        if let Some(frame) = actual_size_frame(ui, shared, area, grid.size_mm()) {
            paint(frame);
        }
    }
}

impl Preview {
    fn success(&self) -> Option<(&Self, &Conversion)> {
        self.result
            .as_ref()
            .ok()
            .map(|conversion| (self, conversion))
    }
}

impl Picture {
    fn subject(&mut self) -> (Arc<Mask>, f32) {
        let revision = self.cutout.revision();
        if let Some((known, mask, aspect)) = &self.applied
            && *known == revision
        {
            return (Arc::clone(mask), *aspect);
        }
        let mask = Arc::new(self.cutout.mask().clone());
        let aspect = mask
            .bounds()
            .map_or(1.0, |(_, _, width, height)| width as f32 / height as f32);
        self.applied = Some((revision, Arc::clone(&mask), aspect));
        (mask, aspect)
    }
}

pub fn actual_size_frame(
    ui: &Ui,
    shared: &Shared,
    area: Rect,
    size_mm: (f32, f32),
) -> Option<Rect> {
    const LARGEST: f32 = 200.0;
    const NARROWEST: f32 = 116.0;
    let size = vec2(size_mm.0, size_mm.1) * POINTS_PER_MM;
    if size.x > LARGEST || size.y > LARGEST {
        return None;
    }
    let frame = vec2((size.x + 28.0).max(NARROWEST), size.y + 54.0);
    let outer = Rect::from_min_size(area.right_bottom() - frame, frame);
    let painter = ui.painter();
    painter.rect(
        outer,
        theme::RADIUS,
        theme::SURFACE,
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    painter.text(
        outer.center_bottom() - vec2(0.0, 17.0),
        Align2::CENTER_CENTER,
        shared.text(Text::ActualSize),
        FontId::new(14.0, theme::semibold()),
        theme::INK_SOFT,
    );
    let inner = Rect::from_center_size(outer.center() - vec2(0.0, 13.0), size);
    painter.rect_filled(inner, 2.0, theme::PANEL);
    Some(inner)
}

pub fn caption(ui: &Ui, area: Rect, text: &str) {
    ui.painter().text(
        area.center_bottom(),
        Align2::CENTER_BOTTOM,
        text,
        FontId::new(17.0, theme::semibold()),
        theme::INK,
    );
}

pub fn drop_zone(ui: &mut Ui, shared: &Shared, area: Rect) -> Option<Action> {
    let zone = Rect::from_center_size(area.center(), vec2(area.width().min(560.0), 300.0));
    let response = ui.interact(zone, ui.scope_id().with("drop-zone"), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, shared.text(Text::DropHint))
    });
    let border = if response.hovered() {
        theme::ACCENT
    } else {
        theme::INK_SOFT
    };
    let painter = ui.painter();
    painter.rect(
        zone,
        14.0,
        theme::SURFACE,
        Stroke::new(2.0, border),
        StrokeKind::Inside,
    );
    let line = |offset: f32, text: &str, font: FontId, color: egui::Color32| {
        painter.text(
            zone.center() + vec2(0.0, offset),
            Align2::CENTER_CENTER,
            text,
            font,
            color,
        );
    };
    line(
        -44.0,
        icon::IMAGE,
        FontId::proportional(64.0),
        theme::ACCENT,
    );
    let title = FontId::new(22.0, theme::semibold());
    line(28.0, shared.text(Text::ChooseImage), title, theme::INK);
    let body = FontId::proportional(17.0);
    line(60.0, shared.text(Text::DropHint), body, theme::INK_SOFT);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        .then_some(Action::ChooseImage)
}

pub fn available_beads(shared: &Shared, scope: Scope) -> Vec<Bead> {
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

fn style_hint(style: Style) -> Text {
    match style {
        Style::Recognition => Text::StyleRecognitionHint,
        Style::Silhouette => Text::StyleSilhouetteHint,
        Style::Colors => Text::StyleColorsHint,
        Style::Detailed => Text::StyleDetailedHint,
        Style::Custom => Text::StyleCustomHint,
    }
}

pub fn message_in(ui: &Ui, area: Rect, message: &str) {
    let galley = ui.painter().layout(
        message.to_owned(),
        FontId::new(19.0, theme::semibold()),
        theme::INK,
        area.width().min(420.0),
    );
    let position = area.center() - galley.size() / 2.0;
    ui.painter().galley(position, galley, theme::INK);
}

pub fn technique_sample(ui: &mut Ui, shared: &Shared, technique: Technique) {
    let (rect, _) = ui.allocate_exact_size(vec2(72.0, 56.0), Sense::hover());
    let columns = 4;
    let rows = rows_for_columns(technique, columns, rect.width() / rect.height());
    let (Ok(grid), Some(plain), Some(accent)) = (
        Grid::new(technique, columns, rows),
        find_in_catalog("DB0200"),
        find_in_catalog("DB0723"),
    ) else {
        return;
    };
    let placement = Placement::fit(rect, &grid);
    for cell in grid.cells() {
        let bead = if cell.row == rows / 2 { accent } else { plain };
        let rect = placement.rect(grid.bead_rect_mm(cell));
        paint_bead(ui.painter(), &shared.art, rect, bead, technique);
    }
}

pub fn color_image(image: &image::RgbaImage) -> ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

pub fn fit_rect(area: Rect, size: Vec2) -> Rect {
    let scale = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * scale)
}

pub fn whole_texture() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}
