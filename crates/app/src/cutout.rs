use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use egui::{
    Align2, Color32, ColorImage, Context, CursorIcon, FontId, Key, Modifiers, Pos2, Rect, Response,
    Role, ScrollArea, Sense, Slider, Stroke, TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::mask::{ColorMap, Intent, Mask, MaskEditor};
use perlune_core::photo::Photo;
use perlune_vision::VisionError;

use crate::shared::Shared;
use crate::texts::Text;
use crate::theme::{self, RADIUS};
use crate::widgets::{button, card, icon_button, labeled_slider, tool_button};

const OVERLAY_SIDE: u32 = 900;
const CLOSEST_ZOOM: f32 = 16.0;
const POLYGON_CLOSING_DISTANCE: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Brush,
    Eraser,
    Lasso,
    Polygon,
    Area,
    Wand,
}

const TOOLS: [(Tool, &str, Text, Text); 6] = [
    (
        Tool::Brush,
        icon::PAINT_BRUSH,
        Text::CutBrush,
        Text::CutBrushHint,
    ),
    (
        Tool::Eraser,
        icon::ERASER,
        Text::CutEraser,
        Text::CutEraserHint,
    ),
    (Tool::Lasso, icon::LASSO, Text::CutLasso, Text::CutLassoHint),
    (
        Tool::Polygon,
        icon::POLYGON,
        Text::CutPolygon,
        Text::CutPolygonHint,
    ),
    (
        Tool::Area,
        icon::CURSOR_CLICK,
        Text::CutArea,
        Text::CutAreaHint,
    ),
    (
        Tool::Wand,
        icon::MAGIC_WAND,
        Text::CutWand,
        Text::CutWandHint,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    origin: Pos2,
    scale: f32,
}

impl View {
    fn fit(area: Rect, size: Vec2) -> Self {
        let scale = (area.width() / size.x).min(area.height() / size.y);
        Self {
            origin: area.center() - size * scale / 2.0,
            scale,
        }
    }

    fn to_image(self, position: Pos2) -> (f32, f32) {
        let offset = (position - self.origin) / self.scale;
        (offset.x, offset.y)
    }

    fn to_screen(self, (x, y): (f32, f32)) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }
}

type Search = Receiver<Result<Mask, VisionError>>;

pub struct Cutout {
    photo: Arc<Photo>,
    colors: ColorMap,
    editor: MaskEditor,
    texture: TextureHandle,
    overlay: Option<(u64, TextureHandle)>,
    tool: Tool,
    intent: Intent,
    brush_size: f32,
    tolerance: f32,
    points: Vec<(f32, f32)>,
    last_brush: Option<(f32, f32)>,
    view: Option<View>,
    search: Option<Search>,
    problem: Option<Text>,
}

impl Cutout {
    pub fn new(ctx: &Context, photo: Arc<Photo>, mask: Option<Mask>) -> Self {
        let pixels = photo.pixels();
        let texture = ctx.load_texture(
            "cutout-photo",
            crate::create::color_image(pixels),
            TextureOptions::LINEAR,
        );
        let has_transparency = pixels.pixels().any(|pixel| pixel[3] < 128);
        let is_new = mask.is_none();
        let start = mask.unwrap_or_else(|| Mask::from_alpha(pixels));
        let longest = pixels.width().max(pixels.height()) as f32;
        let mut cutout = Self {
            colors: ColorMap::new(pixels),
            editor: MaskEditor::new(start),
            texture,
            overlay: None,
            tool: Tool::Brush,
            intent: Intent::Keep,
            brush_size: longest / 24.0,
            tolerance: 14.0,
            points: Vec::new(),
            last_brush: None,
            view: None,
            search: None,
            problem: None,
            photo,
        };
        if is_new && !has_transparency {
            cutout.search_subject(ctx);
        }
        cutout
    }

    pub fn mask(&self) -> &Mask {
        self.editor.mask()
    }

    pub fn revision(&self) -> u64 {
        self.editor.revision()
    }

    pub fn is_searching(&self) -> bool {
        self.search.is_some()
    }

    fn search_subject(&mut self, ctx: &Context) {
        let (sender, receiver) = channel();
        let photo = Arc::clone(&self.photo);
        let waker = ctx.clone();
        thread::spawn(move || {
            let result = perlune_vision::find_subject(photo.pixels());
            if sender.send(result).is_ok() {
                waker.request_repaint();
            }
        });
        self.search = Some(receiver);
        self.problem = None;
    }

    pub fn poll(&mut self) {
        let Some(search) = &self.search else {
            return;
        };
        match search.try_recv() {
            Ok(Ok(mask)) => self.editor.replace(mask),
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                self.problem = Some(Text::CutNoSubject);
            }
            Err(TryRecvError::Empty) => return,
        }
        self.search = None;
    }

    pub fn controls(&mut self, ui: &mut Ui, shared: &Shared) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(theme::heading(shared.text(Text::CutTitle)));
            ui.label(theme::soft(shared.text(Text::CutIntro)));
            self.automatic_controls(ui, shared);
            self.tool_grid(ui, shared);
            self.tool_settings(ui, shared);
            self.global_actions(ui, shared);
        });
    }

    fn automatic_controls(&mut self, ui: &mut Ui, shared: &Shared) {
        if self.is_searching() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(shared.text(Text::CutSearching));
            });
            return;
        }
        let find = format!("{}  {}", icon::SPARKLE, shared.text(Text::CutAutomatic));
        if button(ui, &find).clicked() {
            self.search_subject(ui.ctx());
        }
        if let Some(problem) = self.problem {
            ui.label(egui::RichText::new(shared.text(problem)).color(theme::ACCENT));
        }
    }

    fn tool_grid(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for row in TOOLS.chunks(3) {
            ui.horizontal(|ui| {
                for &(tool, symbol, label, hint) in row {
                    let selected = self.tool == tool;
                    let (label, hint) = (shared.text(label), shared.text(hint));
                    if tool_button(ui, symbol, label, hint, selected).clicked() {
                        self.tool = tool;
                        self.points.clear();
                    }
                }
            });
        }
    }

    fn tool_settings(&mut self, ui: &mut Ui, shared: &Shared) {
        card(ui, |ui| {
            let hint = TOOLS
                .iter()
                .find(|(tool, ..)| *tool == self.tool)
                .map(|(.., hint)| shared.text(*hint));
            ui.label(theme::soft(hint.unwrap_or_default()));
            if self.tool != Tool::Eraser {
                ui.horizontal(|ui| {
                    for (intent, label) in [
                        (Intent::Keep, Text::CutKeep),
                        (Intent::Remove, Text::CutRemove),
                    ] {
                        crate::widgets::radio(ui, &mut self.intent, intent, shared.text(label));
                    }
                });
            }
            match self.tool {
                Tool::Brush | Tool::Eraser => {
                    let longest = self.texture.resolution_vec2().max_elem();
                    let shown = format!("{:.0}", self.brush_size / longest * 400.0);
                    let range = longest / 200.0..=longest / 6.0;
                    let slider = Slider::new(&mut self.brush_size, range).logarithmic(true);
                    labeled_slider(ui, shared.text(Text::CutSize), &shown, slider);
                }
                Tool::Area | Tool::Wand => {
                    let shown = format!("{:.0}", self.tolerance);
                    let slider = Slider::new(&mut self.tolerance, 2.0..=60.0);
                    labeled_slider(ui, shared.text(Text::CutTolerance), &shown, slider);
                }
                Tool::Lasso | Tool::Polygon => {}
            }
        });
    }

    fn global_actions(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.horizontal(|ui| {
            let (undo, redo) = (shared.text(Text::Undo), shared.text(Text::Redo));
            if icon_button(ui, icon::ARROW_U_UP_LEFT, undo, self.editor.can_undo()).clicked() {
                self.editor.undo();
            }
            if icon_button(ui, icon::ARROW_U_UP_RIGHT, redo, self.editor.can_redo()).clicked() {
                self.editor.redo();
            }
            if button(ui, shared.text(Text::CutInvert)).clicked() {
                self.editor.invert();
            }
        });
        ui.horizontal(|ui| {
            if button(ui, shared.text(Text::CutTidy)).clicked() {
                self.editor.tidy();
            }
            if button(ui, shared.text(Text::CutKeepAll)).clicked() {
                let (width, height) = self.mask().dimensions();
                self.editor.replace(Mask::all_kept(width, height));
            }
        });
    }

    pub fn canvas(&mut self, ui: &mut Ui, shared: &Shared) {
        self.shortcuts(ui.ctx());
        let area = ui.max_rect();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        response
            .widget_info(|| WidgetInfo::labeled(Role::Image, true, shared.text(Text::CutTitle)));
        let size = self.texture.resolution_vec2();
        let fitted = View::fit(area.shrink(8.0), size);
        let mut view = self.view.unwrap_or(fitted);
        navigate(ui, &response, &mut view, fitted.scale);
        self.view = (view != fitted).then_some(view);
        if !self.is_searching() {
            self.use_tool(ui, &response, view);
        }
        self.paint(ui, area, view, &response);
    }

    fn shortcuts(&mut self, ctx: &Context) {
        let pressed = |modifiers, key| ctx.input_mut(|input| input.consume_key(modifiers, key));
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.editor.redo();
        }
        if pressed(Modifiers::COMMAND, Key::Z) {
            if self.points.is_empty() {
                self.editor.undo();
            } else {
                self.points.pop();
            }
        }
        if !self.points.is_empty() && pressed(Modifiers::NONE, Key::Escape) {
            self.points.clear();
        }
        if pressed(Modifiers::NONE, Key::Enter) {
            self.close_shape();
        }
    }

    fn close_shape(&mut self) {
        let points = std::mem::take(&mut self.points);
        self.editor.lasso(&points, self.intent);
    }

    fn use_tool(&mut self, ui: &Ui, response: &Response, view: View) {
        let is_primary = ui.input(|input| input.pointer.primary_down());
        let held = response
            .interact_pointer_pos()
            .filter(|_| response.is_pointer_button_down_on() && is_primary)
            .map(|position| view.to_image(position));
        let clicked = response
            .interact_pointer_pos()
            .filter(|_| response.clicked())
            .map(|position| view.to_image(position));
        match self.tool {
            Tool::Brush => self.brush(held, self.intent),
            Tool::Eraser => self.brush(held, Intent::Remove),
            Tool::Lasso => match held {
                Some(point) => {
                    if self.points.last() != Some(&point) {
                        self.points.push(point);
                    }
                }
                None if !self.points.is_empty() => self.close_shape(),
                None => {}
            },
            Tool::Polygon => {
                if let Some(point) = clicked {
                    let closes = self.points.len() > 2
                        && self.points.first().is_some_and(|&first| {
                            view.to_screen(first).distance(view.to_screen(point))
                                < POLYGON_CLOSING_DISTANCE
                        });
                    if closes || response.double_clicked() {
                        self.close_shape();
                    } else {
                        self.points.push(point);
                    }
                }
            }
            Tool::Area | Tool::Wand => {
                if let Some((x, y)) = clicked
                    && x >= 0.0
                    && y >= 0.0
                {
                    let connected = self.tool == Tool::Area;
                    let start = (x as u32, y as u32);
                    self.editor.similar_area(
                        &self.colors,
                        start,
                        self.tolerance,
                        connected,
                        self.intent,
                    );
                }
            }
        }
    }

    fn brush(&mut self, held: Option<(f32, f32)>, intent: Intent) {
        match (held, self.last_brush) {
            (Some(point), last) => {
                if last.is_none() {
                    self.editor.begin_stroke();
                }
                let radius = self.brush_size / 2.0;
                self.editor
                    .brush(last.unwrap_or(point), point, radius, intent);
                self.last_brush = Some(point);
            }
            (None, Some(_)) => {
                self.editor.end_stroke();
                self.last_brush = None;
            }
            (None, None) => {}
        }
    }

    pub fn paint_result(&self, ui: &Ui, area: Rect) {
        let rect = crate::create::fit_rect(area, self.texture.resolution_vec2());
        let painter = ui.painter();
        painter.image(
            self.texture.id(),
            rect,
            crate::create::whole_texture(),
            Color32::WHITE,
        );
        if let Some((_, overlay)) = &self.overlay {
            painter.image(
                overlay.id(),
                rect,
                crate::create::whole_texture(),
                Color32::WHITE,
            );
        }
    }

    fn overlay(&mut self, ctx: &Context) -> egui::TextureId {
        let revision = self.editor.revision();
        if let Some((known, texture)) = &self.overlay
            && *known == revision
        {
            return texture.id();
        }
        let image = removed_overlay(self.editor.mask());
        let texture = match self.overlay.take() {
            Some((_, mut texture)) => {
                texture.set(image, TextureOptions::LINEAR);
                texture
            }
            None => ctx.load_texture("cutout-overlay", image, TextureOptions::LINEAR),
        };
        let id = texture.id();
        self.overlay = Some((revision, texture));
        id
    }

    fn paint(&mut self, ui: &Ui, area: Rect, view: View, response: &Response) {
        let painter = ui.painter_at(area);
        let rect = Rect::from_min_size(view.origin, self.texture.resolution_vec2() * view.scale);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(self.texture.id(), rect, uv, Color32::WHITE);
        let overlay = self.overlay(ui.ctx());
        painter.image(overlay, rect, uv, Color32::WHITE);
        let hover = response.hover_pos();
        if !self.points.is_empty() {
            let mut line: Vec<Pos2> = self.points.iter().map(|&p| view.to_screen(p)).collect();
            if self.tool == Tool::Polygon {
                line.extend(hover);
            }
            painter.line(line.clone(), Stroke::new(4.0, theme::SURFACE));
            painter.line(line.clone(), Stroke::new(2.0, theme::ACCENT));
            if self.tool == Tool::Polygon {
                for &point in &line[..self.points.len()] {
                    let ring = Stroke::new(2.0, theme::SURFACE);
                    painter.circle(point, 6.0, theme::ACCENT, ring);
                }
            }
        }
        if let Some(pointer) = hover {
            let is_brush = matches!(self.tool, Tool::Brush | Tool::Eraser);
            if is_brush {
                let radius = self.brush_size / 2.0 * view.scale;
                painter.circle_stroke(pointer, radius, Stroke::new(3.5, theme::INK));
                painter.circle_stroke(pointer, radius, Stroke::new(1.5, theme::SURFACE));
            }
            ui.ctx().set_cursor_icon(if is_brush {
                CursorIcon::None
            } else {
                CursorIcon::Crosshair
            });
        }
    }
}

pub fn legend(ui: &Ui, shared: &Shared, area: Rect) {
    let labels = [
        (theme::SURFACE, Text::CutKept),
        (theme::NIGHT, Text::CutRemoved),
    ];
    let mut left = area.left() + 16.0;
    let y = area.bottom() - 30.0;
    for (color, label) in labels {
        let galley = ui.painter().layout_no_wrap(
            shared.text(label).to_owned(),
            FontId::new(15.0, theme::semibold()),
            theme::INK,
        );
        let chip = Rect::from_min_size(pos2(left, y - 15.0), vec2(galley.size().x + 46.0, 30.0));
        ui.painter().rect(
            chip,
            RADIUS,
            theme::SURFACE,
            Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
        let swatch = Rect::from_center_size(pos2(left + 18.0, y), vec2(16.0, 16.0));
        ui.painter().rect(
            swatch,
            4.0,
            color,
            Stroke::new(1.0, theme::INK_SOFT),
            egui::StrokeKind::Inside,
        );
        let text = Align2::LEFT_CENTER.anchor_size(pos2(left + 34.0, y), galley.size());
        ui.painter().galley(text.min, galley, theme::INK);
        left = chip.right() + 10.0;
    }
}

fn navigate(ui: &Ui, response: &Response, view: &mut View, fitted_scale: f32) {
    let is_panning = response.dragged_by(egui::PointerButton::Middle)
        || response.dragged_by(egui::PointerButton::Secondary);
    if is_panning {
        view.origin += response.drag_delta();
    }
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    let (wheel, pinch) = ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
    let wanted = view.scale * (wheel * 0.004).exp() * pinch;
    let scale = wanted.clamp(fitted_scale * 0.6, CLOSEST_ZOOM.max(fitted_scale));
    let factor = scale / view.scale;
    if (factor - 1.0).abs() > f32::EPSILON {
        view.origin = pointer + (view.origin - pointer) * factor;
        view.scale = scale;
    }
}

fn removed_overlay(mask: &Mask) -> ColorImage {
    let (width, height) = mask.dimensions();
    let step = (width.max(height) as f32 / OVERLAY_SIDE as f32).max(1.0);
    let (columns, rows) = (
        (width as f32 / step).ceil() as u32,
        (height as f32 / step).ceil() as u32,
    );
    let kept = |x: u32, y: u32| {
        let source = |value: u32, limit: u32| ((value as f32 * step) as u32).min(limit - 1);
        mask.is_kept(source(x, width), source(y, height))
    };
    let mut pixels = Vec::with_capacity((columns * rows) as usize);
    for y in 0..rows {
        for x in 0..columns {
            let is_kept = kept(x, y);
            let on_edge = (x + 1 < columns && kept(x + 1, y) != is_kept)
                || (y + 1 < rows && kept(x, y + 1) != is_kept);
            pixels.push(match (is_kept, on_edge) {
                (_, true) => theme::ACCENT,
                (true, false) => Color32::TRANSPARENT,
                (false, false) => {
                    let is_stripe = (x + y) % 14 < 5;
                    theme::NIGHT.gamma_multiply(if is_stripe { 0.86 } else { 0.74 })
                }
            });
        }
    }
    ColorImage::new([columns as usize, rows as usize], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_shows_removed_areas_and_their_border() {
        let mask = Mask::from_fn(40, 20, |x, _| x < 20);
        let overlay = removed_overlay(&mask);
        let at = |x: usize, y: usize| overlay.pixels()[y * overlay.resolution()[0] + x];
        assert_eq!(at(5, 5), Color32::TRANSPARENT);
        assert_eq!(at(19, 5), theme::ACCENT);
        assert!(at(30, 5).a() > 150);
    }

    #[test]
    fn views_convert_both_ways() {
        let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(300.0, 200.0));
        let view = View::fit(area, vec2(600.0, 600.0));
        let point = (123.0, 456.0);
        let back = view.to_image(view.to_screen(point));
        assert!((back.0 - point.0).abs() < 0.01 && (back.1 - point.1).abs() < 0.01);
    }
}
