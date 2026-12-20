use krilla::Document;
use perlune_core::chart::{Run, row_runs};
use perlune_core::pattern::{Pattern, slot_label};

use super::canvas::{Fonts, PORTRAIT, PdfCanvas, add_page};
use super::{MARGIN, Style, content_width, wrap, write};
use crate::PdfOptions;
use crate::font::{Align, Weight, cap_height};
use crate::texts::{Texts, fill};
use crate::tiling::paginate;

const HEADING_SIZE: f32 = 14.0 * 25.4 / 72.0;
const HEADING_SPACE: f32 = 12.0;
const TEXT_SIZE: f32 = 11.0 * 25.4 / 72.0;
const LINE_HEIGHT: f32 = 5.8;
const PARAGRAPH_GAP: f32 = 1.8;
const HANGING_INDENT: f32 = 8.0;

struct Paragraph {
    lines: Vec<String>,
}

fn run_text(texts: &Texts, run: Run) -> String {
    let what = run.slot.map_or_else(|| texts.empty.to_owned(), slot_label);
    fill("({}) {}", &[&run.count, &what])
}

fn first_column(pattern: &Pattern, row: usize) -> usize {
    pattern.beads()[pattern.grid().row_indices(row)]
        .iter()
        .take_while(|slot| slot.is_none())
        .count()
}

fn row_label(texts: &Texts, pattern: &Pattern, row: usize) -> String {
    let name = fill(texts.row, &[&(row + 1)]);
    match first_column(pattern, row) {
        0 => texts.labeled(&name),
        skipped => {
            let start = fill(texts.starting_column, &[&(skipped + 1)]);
            texts.labeled(&format!("{name} {start}"))
        }
    }
}

fn row_tokens(texts: &Texts, pattern: &Pattern, row: usize) -> Option<Vec<String>> {
    let runs = row_runs(pattern, row);
    if runs.is_empty() {
        return None;
    }
    let last = runs.len() - 1;
    let label = row_label(texts, pattern, row);
    let runs = runs.into_iter().enumerate().map(|(index, run)| {
        let text = run_text(texts, run);
        if index == last {
            text
        } else {
            format!("{text},")
        }
    });
    Some(std::iter::once(label).chain(runs).collect())
}

fn paragraphs(texts: &Texts, pattern: &Pattern) -> Vec<Paragraph> {
    let style = Style {
        size: TEXT_SIZE,
        ..Style::body(Weight::Regular)
    };
    (0..pattern.grid().rows())
        .filter_map(|row| row_tokens(texts, pattern, row))
        .map(|tokens| Paragraph {
            lines: wrap(
                &tokens,
                (content_width(), content_width() - HANGING_INDENT),
                style,
            ),
        })
        .collect()
}

fn draw_paragraphs(canvas: &mut PdfCanvas<'_, '_>, paragraphs: &[Paragraph], top: f32) {
    let style = Style {
        size: TEXT_SIZE,
        ..Style::body(Weight::Regular)
    };
    let mut y = top;
    for paragraph in paragraphs {
        for (index, line) in paragraph.lines.iter().enumerate() {
            let x = MARGIN + if index == 0 { 0.0 } else { HANGING_INDENT };
            let baseline = y + cap_height(style.weight, style.size) + 1.0;
            write(canvas, line, (x, baseline), style, Align::Start);
            y += LINE_HEIGHT;
        }
        y += PARAGRAPH_GAP;
    }
}

pub(super) fn add_pages(
    document: &mut Document,
    fonts: &Fonts,
    pattern: &Pattern,
    options: &PdfOptions,
) {
    let texts = Texts::of(options.language);
    let paragraphs = paragraphs(texts, pattern);
    let heights: Vec<_> = paragraphs
        .iter()
        .map(|paragraph| paragraph.lines.len() as f32 * LINE_HEIGHT + PARAGRAPH_GAP)
        .collect();
    let room = PORTRAIT.height - 2.0 * MARGIN;
    for (index, range) in paginate(&heights, room - HEADING_SPACE, room)
        .into_iter()
        .enumerate()
    {
        add_page(document, fonts, PORTRAIT, |canvas| {
            let mut top = MARGIN;
            if index == 0 {
                let heading = Style {
                    size: HEADING_SIZE,
                    ..Style::body(Weight::Bold)
                };
                let baseline = MARGIN + cap_height(heading.weight, heading.size);
                write(
                    canvas,
                    texts.row_by_row,
                    (MARGIN, baseline),
                    heading,
                    Align::Start,
                );
                top += HEADING_SPACE;
            }
            draw_paragraphs(canvas, &paragraphs[range], top);
        });
    }
}
