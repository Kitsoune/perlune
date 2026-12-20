use perlune_core::color::Rgb;
use perlune_core::weave::RectMm;

use crate::font::Weight;

pub(crate) type Rect = RectMm;

const BEAD_INSET: f32 = 0.02;
const CORNER_RATIO: f32 = 0.24;
const OUTLINE_DARKENING: f32 = 0.4;
const OUTLINE_RATIO: f32 = 0.05;

pub(crate) enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Close,
}

pub(crate) struct FlatBead {
    pub rect: Rect,
    pub fill: Rgb,
    pub outline: Rgb,
    pub outline_width: f32,
}

pub(crate) struct TextRun<'a> {
    pub text: &'a str,
    pub x: f32,
    pub baseline: f32,
    pub size: f32,
    pub weight: Weight,
    pub color: Rgb,
}

pub(crate) trait Canvas {
    fn bead(&mut self, bead: &FlatBead);
    fn text(&mut self, run: &TextRun<'_>);
}

pub(crate) fn inset_bead(cell: Rect) -> Rect {
    let (dx, dy) = (cell.width * BEAD_INSET, cell.height * BEAD_INSET);
    Rect {
        x: cell.x + dx,
        y: cell.y + dy,
        width: cell.width - 2.0 * dx,
        height: cell.height - 2.0 * dy,
    }
}

pub(crate) fn shrunk(rect: Rect, amount: f32) -> Rect {
    Rect {
        x: rect.x + amount,
        y: rect.y + amount,
        width: rect.width - 2.0 * amount,
        height: rect.height - 2.0 * amount,
    }
}

pub(crate) fn flat_bead(cell: Rect, color: Rgb) -> FlatBead {
    FlatBead {
        rect: inset_bead(cell),
        fill: color,
        outline: color.mix(Rgb::new(0, 0, 0), OUTLINE_DARKENING),
        outline_width: cell.width.min(cell.height) * OUTLINE_RATIO,
    }
}

pub(crate) fn rounded_outline(rect: Rect) -> [Segment; 10] {
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;
    let (right, bottom) = (x + width, y + height);
    let r = width.min(height) * CORNER_RATIO;
    [
        Segment::Move(x + r, y),
        Segment::Line(right - r, y),
        Segment::Quad(right, y, right, y + r),
        Segment::Line(right, bottom - r),
        Segment::Quad(right, bottom, right - r, bottom),
        Segment::Line(x + r, bottom),
        Segment::Quad(x, bottom, x, bottom - r),
        Segment::Line(x, y + r),
        Segment::Quad(x, y, x + r, y),
        Segment::Close,
    ]
}
