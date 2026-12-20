mod canvas;
mod charts;
mod instructions;
mod summary;

use krilla::Document;
use krilla::metadata::Metadata;
use perlune_core::color::Rgb;
use perlune_core::pattern::Pattern;

use crate::PdfOptions;
use crate::error::ExportError;
use crate::font::{Align, Weight, aligned_start, text_width};
use crate::shape::{Canvas, Rect, TextRun};

use canvas::{Fonts, PORTRAIT, PdfCanvas};

const MARGIN: f32 = 12.0;
const MILLIMETRES_PER_POINT: f32 = 25.4 / 72.0;
const BODY_SIZE: f32 = 10.0 * MILLIMETRES_PER_POINT;
const INK: Rgb = Rgb::new(0, 0, 0);
const MUTED: Rgb = Rgb::new(85, 85, 85);
const RULE: Rgb = Rgb::new(205, 205, 205);
const RULE_WIDTH: f32 = 0.2;

#[derive(Clone, Copy)]
struct Style {
    size: f32,
    weight: Weight,
    color: Rgb,
}

impl Style {
    const fn body(weight: Weight) -> Self {
        Self {
            size: BODY_SIZE,
            weight,
            color: INK,
        }
    }
}

fn content_width() -> f32 {
    PORTRAIT.width - 2.0 * MARGIN
}

fn write(canvas: &mut PdfCanvas<'_, '_>, text: &str, at: (f32, f32), style: Style, align: Align) {
    canvas.text(&TextRun {
        text,
        x: aligned_start(style.weight, text, style.size, align, at.0),
        baseline: at.1,
        size: style.size,
        weight: style.weight,
        color: style.color,
    });
}

fn rule(canvas: &mut PdfCanvas<'_, '_>, x: f32, y: f32, width: f32) {
    let line = Rect {
        x,
        y,
        width,
        height: RULE_WIDTH,
    };
    canvas.rect(line, Some(RULE), None);
}

fn wrap(tokens: &[String], widths: (f32, f32), style: Style) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for token in tokens {
        let limit = if lines.is_empty() { widths.0 } else { widths.1 };
        let candidate = if current.is_empty() {
            token.clone()
        } else {
            format!("{current} {token}")
        };
        if current.is_empty() || text_width(style.weight, &candidate, style.size) <= limit {
            current = candidate;
        } else {
            lines.push(std::mem::replace(&mut current, token.clone()));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

pub(crate) fn pdf(pattern: &Pattern, options: &PdfOptions) -> Result<Vec<u8>, ExportError> {
    let fonts = Fonts::new();
    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(options.title.clone()));
    summary::add_pages(&mut document, &fonts, pattern, options)?;
    charts::add_pages(&mut document, &fonts, pattern, options);
    if options.row_by_row {
        instructions::add_pages(&mut document, &fonts, pattern, options);
    }
    document
        .finish()
        .map_err(|error| ExportError::Pdf(format!("{error:?}")))
}
