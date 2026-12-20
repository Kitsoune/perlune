use std::ops::Range;

use perlune_core::color::Rgb;
use perlune_core::pattern::{Pattern, Slot, slot_label};
use perlune_core::weave::{Cell, Grid};

use crate::Marks;
use crate::font::{Align, Weight, aligned_start, baseline_centered_on, text_width};
use crate::shape::{Canvas, Rect, TextRun, flat_bead, inset_bead};

const MARK_WEIGHT: Weight = Weight::SemiBold;
const MARK_SIZE_RATIO: f32 = 0.58;
const MARK_WIDTH_RATIO: f32 = 0.84;
const LABEL_GAP: f32 = 0.45;
const ROW_STEPS: [usize; 4] = [1, 5, 10, 50];
const COLUMN_STEPS: [usize; 4] = [5, 10, 50, 100];
const NUMBER_COLOR: Rgb = Rgb::new(70, 70, 70);
const DARK_MARK: Rgb = Rgb::new(0, 0, 0);
const LIGHT_MARK: Rgb = Rgb::new(255, 255, 255);

pub(crate) struct ChartView {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
    pub origin: (f32, f32),
    pub scale: f32,
    pub marks: Marks,
    pub number_size: Option<f32>,
}

pub(crate) struct Gutter {
    pub left: f32,
    pub top: f32,
}

pub(crate) fn gutter(grid: &Grid, number_size: f32) -> Gutter {
    let widest_row = text_width(Weight::Regular, &grid.rows().to_string(), number_size);
    Gutter {
        left: widest_row + number_size * (LABEL_GAP + 0.2),
        top: number_size * (LABEL_GAP + 0.8),
    }
}

pub(crate) fn visible_marks(marks: Marks, bead_side: f32, minimum_side: f32) -> Marks {
    if bead_side >= minimum_side {
        marks
    } else {
        Marks::None
    }
}

fn mark_text(pattern: &Pattern, slot: Slot, marks: Marks) -> Option<String> {
    match marks {
        Marks::None => None,
        Marks::Letters => Some(slot_label(slot)),
        Marks::References => Some(pattern.bead(slot).short_code().to_owned()),
    }
}

fn common_mark_size(pattern: &Pattern, marks: Marks, scale: f32) -> f32 {
    let (column_pitch, row_pitch) = pattern.grid().pitch_mm();
    let bead = inset_bead(Rect {
        x: 0.0,
        y: 0.0,
        width: column_pitch * scale,
        height: row_pitch * scale,
    });
    let wanted = MARK_SIZE_RATIO * bead.width.min(bead.height);
    let widest = (0..pattern.palette().len())
        .filter_map(|slot| mark_text(pattern, Slot::try_from(slot).ok()?, marks))
        .map(|text| text_width(MARK_WEIGHT, &text, wanted))
        .fold(0.0, f32::max);
    let room = MARK_WIDTH_RATIO * bead.width;
    if widest > room {
        wanted * room / widest
    } else {
        wanted
    }
}

pub(crate) fn draw_chart(canvas: &mut impl Canvas, pattern: &Pattern, view: &ChartView) {
    let mark_size = common_mark_size(pattern, view.marks, view.scale);
    let grid = pattern.grid();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let window_origin = (
        view.columns.start as f32 * column_pitch,
        view.rows.start as f32 * row_pitch,
    );
    for row in view.rows.clone() {
        let columns = view.columns.start..view.columns.end.min(grid.row_len(row));
        for column in columns {
            let cell = Cell::new(row, column);
            if let Some(slot) = pattern.slot_at(cell) {
                let rect = place(grid.bead_rect_mm(cell), window_origin, view);
                draw_bead(canvas, pattern, slot, rect, (view.marks, mark_size));
            }
        }
    }
    if let Some(size) = view.number_size {
        draw_numbers(canvas, grid, view, size);
    }
}

fn place(cell: Rect, window_origin: (f32, f32), view: &ChartView) -> Rect {
    Rect {
        x: view.origin.0 + (cell.x - window_origin.0) * view.scale,
        y: view.origin.1 + (cell.y - window_origin.1) * view.scale,
        width: cell.width * view.scale,
        height: cell.height * view.scale,
    }
}

fn draw_bead(
    canvas: &mut impl Canvas,
    pattern: &Pattern,
    slot: Slot,
    cell: Rect,
    (marks, mark_size): (Marks, f32),
) {
    let bead = pattern.bead(slot);
    let shape = flat_bead(cell, bead.color);
    canvas.bead(&shape);
    let Some(text) = mark_text(pattern, slot, marks) else {
        return;
    };
    let color = if bead.color.is_light() {
        DARK_MARK
    } else {
        LIGHT_MARK
    };
    let (center_x, center_y) = shape.rect.center();
    canvas.text(&TextRun {
        x: aligned_start(MARK_WEIGHT, &text, mark_size, Align::Middle, center_x),
        text: &text,
        baseline: baseline_centered_on(center_y, MARK_WEIGHT, mark_size),
        size: mark_size,
        weight: MARK_WEIGHT,
        color,
    });
}

fn label_step(steps: &[usize], pitch: f32, needed: f32) -> usize {
    steps
        .iter()
        .copied()
        .find(|&step| step as f32 * pitch >= needed)
        .unwrap_or(steps[steps.len() - 1])
}

fn draw_numbers(canvas: &mut impl Canvas, grid: &Grid, view: &ChartView, size: f32) {
    let weight = Weight::Regular;
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let (column_step, row_step) = (
        label_step(
            &COLUMN_STEPS,
            column_pitch * view.scale,
            text_width(weight, &grid.columns().to_string(), size) + size,
        ),
        label_step(&ROW_STEPS, row_pitch * view.scale, size * 1.3),
    );
    let gap = size * LABEL_GAP;
    let mut draw = |text: String, x: f32, align: Align, center_y: Option<f32>| {
        let baseline = center_y.map_or(view.origin.1 - gap, |y| {
            baseline_centered_on(y, weight, size)
        });
        canvas.text(&TextRun {
            x: aligned_start(weight, &text, size, align, x),
            text: &text,
            baseline,
            size,
            weight,
            color: NUMBER_COLOR,
        });
    };
    for row in view.rows.clone().filter(|row| (row + 1) % row_step == 0) {
        let center_y =
            view.origin.1 + ((row - view.rows.start) as f32 + 0.5) * row_pitch * view.scale;
        draw(
            (row + 1).to_string(),
            view.origin.0 - gap,
            Align::End,
            Some(center_y),
        );
    }
    for column in view
        .columns
        .clone()
        .filter(|column| (column + 1) % column_step == 0)
    {
        let center_x = view.origin.0
            + ((column - view.columns.start) as f32 + 0.5) * column_pitch * view.scale;
        draw((column + 1).to_string(), center_x, Align::Middle, None);
    }
}
