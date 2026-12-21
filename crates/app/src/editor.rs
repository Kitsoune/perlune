use std::path::PathBuf;

use egui::{
    Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Key, Layout, Modifiers, Painter,
    Popup, Pos2, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use egui_phosphor::regular as icon;
use perlune_core::edit::{Editor, cells_in_rect_mm, line_between};
use perlune_core::pattern::{Pattern, Slot, Usage, slot_label};
use perlune_core::project::{Project, Source};
use perlune_core::stitchable::{Issue, check, starting_row};
use perlune_core::weave::{Cell, Technique};
use perlune_export::Marks;

use crate::action::Action;
use crate::bead_art::{Look, PatternPainter, Placement, contrasting, paint_swatch};
use crate::beads::{BeadPicker, Picked, bar_frame};
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme::{self, RADIUS};
use crate::widgets::{
    button, checkbox, choice_card, icon_button, primary_button, quiet_button, radio, tool_button,
};

const REVEAL_SECONDS: f64 = 1.2;
const CLOSEST_ZOOM: f32 = 90.0;
const GUTTER: Vec2 = vec2(46.0, 28.0);
const EMPTY_PLACE: Color32 = Color32::from_rgba_premultiplied(170, 170, 170, 170);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Hand,
    Brush,
    Fill,
    Pick,
    Select,
    Eraser,
}

struct ToolInfo {
    tool: Tool,
    icon: &'static str,
    label: Text,
    hint: Text,
    key: Key,
}

const TOOLS: [ToolInfo; 6] = [
    ToolInfo {
        tool: Tool::Hand,
        icon: icon::HAND,
        label: Text::ToolHand,
        hint: Text::ToolHandHint,
        key: Key::H,
    },
    ToolInfo {
        tool: Tool::Brush,
        icon: icon::PAINT_BRUSH,
        label: Text::ToolBrush,
        hint: Text::ToolBrushHint,
        key: Key::B,
    },
    ToolInfo {
        tool: Tool::Fill,
        icon: icon::PAINT_BUCKET,
        label: Text::ToolFill,
        hint: Text::ToolFillHint,
        key: Key::F,
    },
    ToolInfo {
        tool: Tool::Pick,
        icon: icon::EYEDROPPER,
        label: Text::ToolPick,
        hint: Text::ToolPickHint,
        key: Key::I,
    },
    ToolInfo {
        tool: Tool::Select,
        icon: icon::SELECTION,
        label: Text::ToolSelect,
        hint: Text::ToolSelectHint,
        key: Key::S,
    },
    ToolInfo {
        tool: Tool::Eraser,
        icon: icon::ERASER,
        label: Text::ToolEraser,
        hint: Text::ToolEraserHint,
        key: Key::E,
    },
];

struct Facts {
    revision: u64,
    usage: Vec<Usage>,
    issues: Vec<Issue>,
    bead_count: usize,
    size_mm: (f32, f32),
    starting_row: Option<usize>,
}

impl Facts {
    fn new(pattern: &Pattern, revision: u64) -> Self {
        Self {
            revision,
            usage: pattern.usage(),
            issues: check(pattern),
            bead_count: pattern.bead_count(),
            size_mm: if pattern.bead_count() == 0 {
                pattern.grid().size_mm()
            } else {
                pattern.worked_size_mm()
            },
            starting_row: match pattern.technique() {
                Technique::BrickStitch => starting_row(pattern),
                Technique::Loom => None,
            },
        }
    }

    fn blocking_cells(&self) -> Option<(&[Cell], Text, Text)> {
        if self.bead_count == 0 {
            return None;
        }
        self.issues.iter().find_map(|issue| match issue {
            Issue::LooseBeads(cells) => {
                Some((cells.as_slice(), Text::LooseBeads, Text::RemoveLooseBeads))
            }
            Issue::EmptyLoomCells(cells) => {
                Some((cells.as_slice(), Text::EmptyCells, Text::FillEmptyCells))
            }
            Issue::WideOverhang(_) | Issue::SplitRows(_) => None,
        })
    }
}

enum Picking {
    NewColor,
    Replacement(Slot),
}

pub struct EditorScreen {
    pub name: String,
    pub path: Option<PathBuf>,
    editor: Editor,
    source: Option<Source>,
    saved_revision: Option<u64>,
    facts: Facts,
    painter: PatternPainter,
    tool: Tool,
    color: Option<Slot>,
    marks: Marks,
    grid_lines: bool,
    empty_cells: bool,
    numbers: bool,
    view: Option<Placement>,
    drag_start: Option<Pos2>,
    last_painted: Option<Cell>,
    selection: Vec<Cell>,
    focus: Option<Slot>,
    picking: Option<(Picking, BeadPicker)>,
    reveal_start: Option<f64>,
}

impl EditorScreen {
    pub fn created(ctx: &Context, project: Project, name: String) -> Self {
        let mut screen = Self::opened(project, name, None);
        screen.saved_revision = None;
        screen.reveal_start = Some(ctx.input(|input| input.time));
        screen
    }

    pub fn opened(project: Project, name: String, path: Option<PathBuf>) -> Self {
        let is_drawn = project.source.is_none();
        let editor = Editor::new(project.pattern);
        let facts = Facts::new(editor.pattern(), editor.revision());
        Self {
            name,
            path,
            color: facts.usage.first().map(|usage| usage.slot),
            saved_revision: Some(editor.revision()),
            facts,
            editor,
            source: project.source,
            painter: PatternPainter::default(),
            tool: Tool::Brush,
            marks: Marks::Letters,
            grid_lines: false,
            empty_cells: is_drawn,
            numbers: true,
            view: None,
            drag_start: None,
            last_painted: None,
            selection: Vec::new(),
            focus: None,
            picking: None,
            reveal_start: None,
        }
    }

    pub fn pattern(&self) -> &Pattern {
        self.editor.pattern()
    }

    pub fn source(&self) -> Option<&Source> {
        self.source.as_ref()
    }

    pub fn project(&self) -> Project {
        Project {
            pattern: self.editor.pattern().clone(),
            source: self.source.clone(),
        }
    }

    pub fn is_saved(&self) -> bool {
        self.saved_revision == Some(self.editor.revision())
    }

    pub fn is_retouched(&self) -> bool {
        self.editor.can_undo()
    }

    pub fn mark_saved(&mut self, path: PathBuf) {
        self.saved_revision = Some(self.editor.revision());
        self.path = Some(path);
    }

    pub fn show(&mut self, ui: &mut Ui, shared: &mut Shared) -> Option<Action> {
        let mut action = None;
        let has_dialog = ui.ctx().memory(|memory| memory.top_modal_layer().is_some());
        if !has_dialog {
            action = self.shortcuts(ui.ctx());
        }
        egui::Panel::top("editor-top")
            .frame(bar_frame())
            .show(ui, |ui| {
                action = action.take().or(self.top_bar(ui, shared));
            });
        egui::Panel::left("editor-tools")
            .resizable(false)
            .exact_size(104.0)
            .frame(Frame::new().fill(theme::SURFACE).inner_margin(10))
            .show(ui, |ui| self.tool_bar(ui, shared));
        egui::Panel::right("editor-beads")
            .resizable(false)
            .exact_size(372.0)
            .frame(Frame::new().fill(theme::PANEL).inner_margin(16))
            .show(ui, |ui| self.bead_panel(ui, shared));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::MAT))
            .show(ui, |ui| self.canvas(ui, shared));
        self.pick_bead(ui, shared);
        if self.facts.revision != self.editor.revision() {
            self.facts = Facts::new(self.editor.pattern(), self.editor.revision());
            ui.ctx().request_repaint();
        }
        action
    }

    fn shortcuts(&mut self, ctx: &Context) -> Option<Action> {
        let redo_with_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let pressed = |modifiers, key| ctx.input_mut(|input| input.consume_key(modifiers, key));
        if pressed(redo_with_shift, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.editor.redo();
        }
        if pressed(Modifiers::COMMAND, Key::Z) {
            self.editor.undo();
        }
        if pressed(Modifiers::COMMAND, Key::S) {
            return Some(Action::Save);
        }
        if !self.selection.is_empty() && pressed(Modifiers::NONE, Key::Escape) {
            self.selection.clear();
        }
        if !ctx.egui_wants_keyboard_input() {
            for info in &TOOLS {
                if pressed(Modifiers::NONE, info.key) {
                    self.tool = info.tool;
                }
            }
        }
        None
    }

    fn top_bar(&mut self, ui: &mut Ui, shared: &Shared) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            let home = format!("{}  {}", icon::HOUSE, shared.text(Text::Home));
            if quiet_button(ui, &home).clicked() {
                action = Some(Action::Home);
            }
            let unsaved = if self.is_saved() { "" } else { " *" };
            let name = if self.name.is_empty() {
                shared.text(Text::Untitled)
            } else {
                &self.name
            };
            ui.add(egui::Label::new(theme::heading(format!("{name}{unsaved}"))).truncate());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let export = format!("{}  {}", icon::EXPORT, shared.text(Text::Export));
                if primary_button(ui, &export, true).clicked() {
                    action = Some(Action::Export);
                }
                let save = format!("{}  {}", icon::FLOPPY_DISK, shared.text(Text::Save));
                if button(ui, &save).clicked() {
                    action = Some(Action::Save);
                }
                ui.add_space(12.0);
                let display = format!("{}  {}", icon::EYE, shared.text(Text::Display));
                let display = button(ui, &display);
                self.display_menu(&display, shared, &mut action);
                let redo = shared.text(Text::Redo);
                if icon_button(ui, icon::ARROW_U_UP_RIGHT, redo, self.editor.can_redo()).clicked() {
                    self.editor.redo();
                }
                let undo = shared.text(Text::Undo);
                if icon_button(ui, icon::ARROW_U_UP_LEFT, undo, self.editor.can_undo()).clicked() {
                    self.editor.undo();
                }
            });
        });
        action
    }

    fn display_menu(&mut self, opener: &Response, shared: &Shared, action: &mut Option<Action>) {
        Popup::menu(opener)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(280.0)
            .show(|ui| {
                checkbox(ui, &mut self.grid_lines, shared.text(Text::ShowGrid));
                checkbox(ui, &mut self.empty_cells, shared.text(Text::ShowEmptyCells));
                checkbox(ui, &mut self.numbers, shared.text(Text::ShowNumbers));
                ui.separator();
                ui.label(theme::strong(shared.text(Text::MarksTitle)));
                for (marks, label) in [
                    (Marks::None, Text::MarksNone),
                    (Marks::Letters, Text::MarksLetters),
                    (Marks::References, Text::MarksReferences),
                ] {
                    radio(ui, &mut self.marks, marks, shared.text(label));
                }
                if self.source.is_some() {
                    ui.separator();
                    let rework = format!(
                        "{}  {}",
                        icon::ARROW_COUNTER_CLOCKWISE,
                        shared.text(Text::Rework)
                    );
                    if quiet_button(ui, &rework).clicked() {
                        *action = Some(Action::Rework);
                        ui.close();
                    }
                }
            });
    }

    fn tool_bar(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.spacing_mut().item_spacing.y = 6.0;
        for info in &TOOLS {
            let selected = self.tool == info.tool;
            let label = shared.text(info.label);
            let hint = shared.text(info.hint);
            if tool_button(ui, info.icon, label, hint, selected).clicked() {
                self.tool = info.tool;
            }
        }
    }

    fn bead_panel(&mut self, ui: &mut Ui, shared: &mut Shared) {
        ui.label(theme::heading(shared.text(Text::BeadsUsed)));
        ui.label(format!(
            "{}, {}",
            shared.beads(self.facts.bead_count),
            shared.colors(self.facts.usage.len())
        ));
        let grid = self.editor.pattern().grid();
        let advice = match self.facts.starting_row {
            Some(row) => format!("{} {}", shared.text(Text::StartAtRow), row + 1),
            None if grid.technique() == Technique::Loom => {
                format!("{} {}", grid.columns() + 1, shared.text(Text::WarpThreads))
            }
            None => String::new(),
        };
        ui.label(theme::soft(format!(
            "{} × {}, {}",
            grid.columns(),
            grid.rows(),
            shared.size(self.facts.size_mm)
        )));
        ui.label(theme::soft(advice));
        self.issue_notice(ui, shared);
        ui.add_space(4.0);
        let add = format!("{}  {}", icon::PLUS, shared.text(Text::AddColor));
        if self.color.is_none() && self.facts.usage.is_empty() {
            Frame::new()
                .fill(theme::ACCENT_TINT)
                .corner_radius(RADIUS)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(theme::strong(shared.text(Text::FirstColorTitle)));
                    ui.label(theme::soft(shared.text(Text::FirstColorHint)));
                    ui.add_space(8.0);
                    if primary_button(ui, &add, true).clicked() {
                        self.picking = Some((Picking::NewColor, BeadPicker::default()));
                    }
                });
        } else if button(ui, &add).clicked() {
            self.picking = Some((Picking::NewColor, BeadPicker::default()));
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        let mut hovered = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let unused = self
                .color
                .filter(|color| self.facts.usage.iter().all(|usage| usage.slot != *color))
                .map(|slot| Usage { slot, count: 0 });
            for usage in unused.iter().chain(&self.facts.usage) {
                let row = self.color_row(ui, shared, usage);
                if row.clicked {
                    self.color = Some(usage.slot);
                    if matches!(self.tool, Tool::Hand | Tool::Eraser | Tool::Pick) {
                        self.tool = Tool::Brush;
                    }
                }
                if row.replace {
                    let picking = Picking::Replacement(usage.slot);
                    self.picking = Some((picking, BeadPicker::default()));
                }
                if row.hovered && usage.count > 0 {
                    hovered = Some(usage.slot);
                }
            }
        });
        self.focus = hovered;
    }

    fn color_row(&self, ui: &mut Ui, shared: &Shared, usage: &Usage) -> ColorRow {
        let bead = self.editor.pattern().bead(usage.slot);
        let selected = self.color == Some(usage.slot);
        let mut replace = false;
        let name = bead.localized_name(shared.language());
        let label = format!("{} {} {name}", slot_label(usage.slot), bead.code);
        let response = choice_card(ui, &label, selected, 72.0, |ui| {
            let (swatch, _) = ui.allocate_exact_size(vec2(48.0, 42.0), Sense::hover());
            paint_swatch(ui.painter(), &shared.art, swatch, bead);
            ui.painter().text(
                swatch.center(),
                Align2::CENTER_CENTER,
                slot_label(usage.slot),
                FontId::new(18.0, theme::semibold()),
                contrasting(bead.color),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = shared.text(Text::ReplaceColor);
                replace = icon_button(ui, icon::SWAP, hint, usage.count > 0).clicked();
                let count = shared.integer(usage.count);
                let note = stock_note(shared, &bead.code, usage);
                paint_color_text(ui, &bead.code, &name, &count, note);
            });
        });
        ColorRow {
            clicked: response.clicked() && !replace,
            hovered: response.contains_pointer(),
            replace,
        }
    }

    fn issue_notice(&mut self, ui: &mut Ui, shared: &Shared) {
        let advisory = self.facts.issues.iter().find_map(|issue| match issue {
            Issue::WideOverhang(_) => Some(Text::WideOverhang),
            Issue::SplitRows(_) => Some(Text::SplitRows),
            Issue::LooseBeads(_) | Issue::EmptyLoomCells(_) => None,
        });
        let Some((cells, message, fix)) = self.facts.blocking_cells() else {
            if let Some(advisory) = advisory {
                let note = format!("{}  {}", icon::INFO, shared.text(advisory));
                ui.label(theme::soft(note));
            }
            return;
        };
        let cells = cells.to_vec();
        Frame::new()
            .fill(theme::NOTICE)
            .corner_radius(RADIUS)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(format!("{}  {}", icon::WARNING, shared.text(message)));
                if button(ui, shared.text(fix)).clicked() {
                    self.repair(cells);
                }
            });
    }

    fn repair(&mut self, cells: Vec<Cell>) {
        if self.editor.pattern().technique() == Technique::Loom {
            self.editor.paint(cells, self.color.or(Some(0)));
            return;
        }
        self.editor.begin_stroke();
        let mut loose = cells;
        while !loose.is_empty() {
            self.editor.paint(loose, None);
            loose = check(self.editor.pattern())
                .into_iter()
                .find_map(|issue| match issue {
                    Issue::LooseBeads(cells) => Some(cells),
                    _ => None,
                })
                .unwrap_or_default();
        }
        self.editor.end_stroke();
    }

    fn pick_bead(&mut self, ui: &Ui, shared: &Shared) {
        let Some((picking, picker)) = &mut self.picking else {
            return;
        };
        let title = match picking {
            Picking::NewColor => Text::AddColor,
            Picking::Replacement(_) => Text::ReplaceColor,
        };
        match picker.show(ui, shared, shared.text(title)) {
            Picked::Waiting => {}
            Picked::Cancelled => self.picking = None,
            Picked::Chosen(bead) => {
                let slot = self.editor.slot_for(&bead);
                if let Picking::Replacement(from) = picking {
                    self.editor.replace(*from, slot);
                } else {
                    self.tool = Tool::Brush;
                }
                self.color = Some(slot);
                self.picking = None;
            }
        }
    }

    fn canvas(&mut self, ui: &mut Ui, shared: &Shared) {
        let area = ui.max_rect();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        response
            .widget_info(|| WidgetInfo::labeled(Role::Image, true, shared.text(Text::BeadsUsed)));
        let grid = *self.editor.pattern().grid();
        let fitted = Placement::fit(area.shrink(GUTTER.x + 6.0), &grid);
        let mut view = self.view.unwrap_or(fitted);
        self.navigate(ui, &response, &mut view, fitted);
        if self.picking.is_none() {
            self.use_tool(ui, &response, view);
        }

        let painter = ui.painter_at(area);
        let revealed = self.reveal(ui.ctx());
        let look = Look {
            marks: if revealed < 1.0 {
                Marks::None
            } else {
                self.marks
            },
            grid_lines: self.grid_lines,
            empty_cells: self.empty_cells.then_some(EMPTY_PLACE),
            revealed,
            focus: self.focus,
        };
        let pattern = self.editor.pattern();
        let revision = self.editor.revision();
        if self.empty_cells {
            painter.rect_filled(view.bounds(&grid), 4.0, theme::SURFACE.gamma_multiply(0.45));
        }
        self.painter
            .paint(&painter, &shared.art, pattern, revision, view, look);
        if self.numbers {
            paint_numbers(&painter, pattern, view, area);
        }
        if let Some((cells, Text::LooseBeads, _)) = self.facts.blocking_cells() {
            circle_cells(&painter, pattern, view, cells, theme::ACCENT, true);
        }
        circle_cells(&painter, pattern, view, &self.selection, theme::INK, false);
        if let (Tool::Select, Some(start), Some(end)) =
            (self.tool, self.drag_start, response.interact_pointer_pos())
        {
            painter.rect(
                Rect::from_two_pos(start, end),
                0.0,
                theme::ACCENT.gamma_multiply(0.12),
                Stroke::new(1.5, theme::ACCENT),
                StrokeKind::Inside,
            );
        }
        self.zoom_bar(ui, shared, area, &mut view, fitted);
        self.selection_bar(ui, shared, area);
        self.view = (view != fitted).then_some(view);
    }

    fn reveal(&mut self, ctx: &Context) -> f32 {
        let Some(start) = self.reveal_start else {
            return 1.0;
        };
        let progress = ((ctx.input(|input| input.time) - start) / REVEAL_SECONDS) as f32;
        if progress >= 1.0 || ctx.global_style().animation_time == 0.0 {
            self.reveal_start = None;
            return 1.0;
        }
        ctx.request_repaint();
        1.0 - (1.0 - progress).powi(3)
    }

    fn navigate(&self, ui: &Ui, response: &Response, view: &mut Placement, fitted: Placement) {
        let panning = self.tool == Tool::Hand && response.dragged()
            || response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary);
        if panning {
            view.origin += response.drag_delta();
        }
        if let Some(pointer) = response.hover_pos() {
            let (wheel, pinch) =
                ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
            let factor = (wheel * 0.004).exp() * pinch;
            if (factor - 1.0).abs() > f32::EPSILON {
                zoom_around(view, pointer, factor, fitted);
            }
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(match self.tool {
                Tool::Hand if response.dragged() => CursorIcon::Grabbing,
                Tool::Hand => CursorIcon::Grab,
                _ => CursorIcon::Crosshair,
            });
        }
    }

    fn use_tool(&mut self, ui: &Ui, response: &Response, view: Placement) {
        let primary_down = ui.input(|input| input.pointer.primary_down());
        let pointer = response
            .interact_pointer_pos()
            .filter(|_| response.is_pointer_button_down_on() && primary_down);
        let grid = *self.editor.pattern().grid();
        let cell_at = |position: Pos2| {
            let (x, y) = view.to_mm(position);
            grid.cell_at_mm(x, y)
        };
        match self.tool {
            Tool::Hand => {}
            Tool::Brush | Tool::Eraser => {
                let slot = match self.tool {
                    Tool::Eraser => None,
                    _ => self.color,
                };
                let may_paint = self.tool == Tool::Eraser || slot.is_some();
                match pointer.map(cell_at) {
                    Some(Some(cell)) if may_paint => {
                        match self.last_painted {
                            Some(previous) => {
                                self.editor.paint(line_between(&grid, previous, cell), slot);
                            }
                            None => {
                                self.editor.begin_stroke();
                                self.editor.paint([cell], slot);
                            }
                        }
                        self.last_painted = Some(cell);
                    }
                    Some(_) => {}
                    None => {
                        if self.last_painted.take().is_some() {
                            self.editor.end_stroke();
                        }
                    }
                }
            }
            Tool::Fill => {
                let cell = clicked_position(response).and_then(cell_at);
                if let (Some(cell), Some(color)) = (cell, self.color) {
                    self.editor.fill(cell, Some(color));
                }
            }
            Tool::Pick => {
                let cell = clicked_position(response).and_then(cell_at);
                if let Some(slot) = cell.and_then(|cell| self.editor.pattern().slot_at(cell)) {
                    self.color = Some(slot);
                    self.tool = Tool::Brush;
                }
            }
            Tool::Select => {
                if let Some(position) = pointer {
                    let start = *self.drag_start.get_or_insert(position);
                    self.selection =
                        cells_in_rect_mm(&grid, view.to_mm(start), view.to_mm(position));
                } else {
                    self.drag_start = None;
                }
            }
        }
    }

    fn zoom_bar(
        &self,
        ui: &mut Ui,
        shared: &Shared,
        area: Rect,
        view: &mut Placement,
        fitted: Placement,
    ) {
        let bar = Rect::from_min_size(area.right_bottom() - vec2(180.0, 68.0), vec2(164.0, 52.0));
        floating(ui, bar, |ui| {
            for (icon, label, factor) in [
                (icon::MINUS, Text::ZoomOut, 1.0 / 1.4),
                (icon::CORNERS_OUT, Text::ZoomFit, 0.0),
                (icon::PLUS, Text::ZoomIn, 1.4),
            ] {
                if icon_button(ui, icon, shared.text(label), true).clicked() {
                    if factor == 0.0 {
                        *view = fitted;
                    } else {
                        zoom_around(view, area.center(), factor, fitted);
                    }
                }
            }
        });
    }

    fn selection_bar(&mut self, ui: &mut Ui, shared: &Shared, area: Rect) {
        if self.selection.is_empty() || self.drag_start.is_some() {
            return;
        }
        let size = vec2(476.0, 60.0);
        let corner = pos2(area.left() + 16.0, area.bottom() - 16.0 - size.y);
        let count = shared.beads(self.selection.len());
        floating(ui, Rect::from_min_size(corner, size), |ui| {
            ui.add_space(8.0);
            ui.label(format!("{count} {}", shared.text(Text::SelectedBeads)));
            if primary_button(ui, shared.text(Text::PaintSelection), self.color.is_some()).clicked()
            {
                let cells = std::mem::take(&mut self.selection);
                self.editor.paint(cells, self.color);
            }
            if button(ui, shared.text(Text::EraseSelection)).clicked() {
                let cells = std::mem::take(&mut self.selection);
                self.editor.paint(cells, None);
            }
            if icon_button(ui, icon::X, shared.text(Text::Cancel), true).clicked() {
                self.selection.clear();
            }
        });
    }
}

struct ColorRow {
    clicked: bool,
    hovered: bool,
    replace: bool,
}

fn clicked_position(response: &Response) -> Option<Pos2> {
    response
        .interact_pointer_pos()
        .filter(|_| response.clicked())
}

fn stock_note(shared: &Shared, code: &str, usage: &Usage) -> (String, Color32) {
    let missing = shared.library.missing_beads(code, usage);
    if shared.library.stock_grams(code).is_some() && missing > 0 {
        let note = format!("{} {}", shared.text(Text::Missing), shared.integer(missing));
        (note, theme::ACCENT)
    } else {
        (shared.grams(usage.grams()), theme::INK_SOFT)
    }
}

fn paint_color_text(
    ui: &Ui,
    code: &str,
    name: &str,
    count: &str,
    (note, note_color): (String, Color32),
) {
    let area = ui.available_rect_before_wrap();
    let (first_line, second_line) = (area.center().y - 12.0, area.center().y + 12.0);
    let strong = FontId::new(17.0, theme::semibold());
    let small = FontId::proportional(15.0);
    let painter = ui.painter();
    let right = area.right() - 2.0;
    painter.text(
        pos2(area.left(), first_line),
        Align2::LEFT_CENTER,
        code,
        strong.clone(),
        theme::INK,
    );
    painter.text(
        pos2(right, first_line),
        Align2::RIGHT_CENTER,
        count,
        strong,
        theme::INK,
    );
    let note_rect = painter.text(
        pos2(right, second_line),
        Align2::RIGHT_CENTER,
        note,
        small.clone(),
        note_color,
    );
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), small, theme::INK_SOFT);
    job.wrap = egui::text::TextWrapping::truncate_at_width(note_rect.left() - area.left() - 8.0);
    let galley = painter.layout_job(job);
    let position = pos2(area.left(), second_line - galley.size().y / 2.0);
    painter.galley(position, galley, theme::INK_SOFT);
}

fn zoom_around(view: &mut Placement, anchor: Pos2, factor: f32, fitted: Placement) {
    let smallest = fitted.pixels_per_mm * 0.5;
    let wanted = view.pixels_per_mm * factor;
    let scale = wanted.clamp(smallest, CLOSEST_ZOOM.max(fitted.pixels_per_mm));
    let factor = scale / view.pixels_per_mm;
    view.origin = anchor + (view.origin - anchor) * factor;
    view.pixels_per_mm = scale;
}

fn floating(ui: &mut Ui, rect: Rect, contents: impl FnOnce(&mut Ui)) {
    ui.painter()
        .add(ui.visuals().popup_shadow.as_shape(rect, RADIUS));
    ui.painter().rect(
        rect,
        RADIUS,
        theme::SURFACE,
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    ui.interact(
        rect,
        ui.scope_id().with("floating-bar").with(rect.min.x as i32),
        Sense::click_and_drag(),
    );
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(4.0))
            .layout(Layout::left_to_right(Align::Center)),
    );
    contents(&mut inner);
}

fn circle_cells(
    painter: &Painter,
    pattern: &Pattern,
    view: Placement,
    cells: &[Cell],
    color: Color32,
    halo: bool,
) {
    let clip = painter.clip_rect();
    for &cell in cells {
        let rect = view.rect(pattern.grid().bead_rect_mm(cell));
        if rect.intersects(clip) {
            let radius = rect.width() * 0.2;
            if halo {
                let stroke = Stroke::new(4.0, theme::SURFACE);
                painter.rect_stroke(rect, radius, stroke, StrokeKind::Middle);
            }
            let stroke = Stroke::new(2.0, color);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Middle);
        }
    }
}

fn paint_numbers(painter: &Painter, pattern: &Pattern, view: Placement, area: Rect) {
    let grid = pattern.grid();
    let bounds = view.bounds(grid);
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let font = FontId::new(14.0, theme::semibold());
    let left = (bounds.left() - 8.0).max(area.left() + GUTTER.x - 8.0);
    let top = (bounds.top() - 6.0).max(area.top() + GUTTER.y - 6.0);
    if bounds.left() < area.left() + GUTTER.x {
        let gutter = area.with_max_x(area.left() + GUTTER.x);
        painter.rect_filled(gutter, 0.0, theme::MAT);
    }
    if bounds.top() < area.top() + GUTTER.y {
        let gutter = area.with_max_y(area.top() + GUTTER.y);
        painter.rect_filled(gutter, 0.0, theme::MAT);
    }
    let row_height = row_pitch * view.pixels_per_mm;
    for row in numbered(grid.rows(), row_height, 17.0) {
        let y = bounds.top() + (row as f32 + 0.5) * row_height;
        if y > area.top() + GUTTER.y {
            number(painter, pos2(left, y), Align2::RIGHT_CENTER, row, &font);
        }
    }
    let column_width = column_pitch * view.pixels_per_mm;
    for column in numbered(grid.columns(), column_width, 30.0) {
        let x = bounds.left() + (column as f32 + 0.5) * column_width;
        if x > area.left() + GUTTER.x {
            number(painter, pos2(x, top), Align2::CENTER_BOTTOM, column, &font);
        }
    }
}

fn number(painter: &Painter, position: Pos2, align: Align2, index: usize, font: &FontId) {
    let text = (index + 1).to_string();
    painter.text(position, align, text, font.clone(), theme::INK);
}

fn numbered(count: usize, pitch: f32, needed: f32) -> impl Iterator<Item = usize> {
    let step = [1, 5, 10, 20, 50]
        .into_iter()
        .find(|&step| step as f32 * pitch >= needed)
        .unwrap_or(100);
    (0..count).filter(move |index| step == 1 || *index == 0 || (index + 1) % step == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_bead_under_the_pointer() {
        let fitted = Placement {
            origin: pos2(50.0, 40.0),
            pixels_per_mm: 5.0,
        };
        let anchor = pos2(321.0, 210.0);
        let mut view = fitted;
        for factor in [1.4, 1.4, 0.5, 3.0, 0.01, 100.0] {
            let before = view.to_mm(anchor);
            zoom_around(&mut view, anchor, factor, fitted);
            let after = view.to_mm(anchor);
            assert!((before.0 - after.0).abs() < 0.01 && (before.1 - after.1).abs() < 0.01);
            assert!((2.5..=CLOSEST_ZOOM).contains(&view.pixels_per_mm));
        }
    }

    #[test]
    fn numbers_thin_out_when_beads_get_small() {
        assert_eq!(numbered(4, 20.0, 17.0).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(numbered(12, 5.0, 17.0).collect::<Vec<_>>(), [0, 4, 9]);
    }
}
