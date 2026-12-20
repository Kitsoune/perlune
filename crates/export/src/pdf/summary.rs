use std::ops::Range;

use krilla::Document;
use perlune_core::language::Language;
use perlune_core::pattern::{Pattern, Usage, slot_label};
use perlune_core::stitchable::starting_row;
use perlune_core::weave::Technique;

use super::canvas::{Fonts, PORTRAIT, PdfCanvas, add_page};
use super::{MARGIN, Style, content_width, rule, words, wrap, write};
use crate::PdfOptions;
use crate::csv::grams_rounded_up;
use crate::error::ExportError;
use crate::font::{Align, Weight, baseline_centered_on};
use crate::raster::render_beads;
use crate::shape::{Canvas, Rect, flat_bead};
use crate::texts::{Texts, fill};
use crate::tiling::paginate;

const TITLE_SIZE: f32 = 18.0 * 25.4 / 72.0;
const TITLE_LINE: f32 = 8.0;
const PICTURE_MAX_HEIGHT: f32 = 100.0;
const PICTURE_MAX_ZOOM: f32 = 6.0;
const PICTURE_PIXELS_PER_MM: f32 = 8.0;
const FACT_LINE: f32 = 6.2;
const FACT_LABEL_WIDTH: f32 = 58.0;
const SWATCH_SCALE: f32 = 4.0;
const ROW_MIN_HEIGHT: f32 = 8.0;
const TEXT_LINE: f32 = 4.7;
const ROW_PADDING: f32 = 3.2;
const HEADER_HEIGHT: f32 = 8.0;
const COLUMN_SWATCH: f32 = MARGIN;
const COLUMN_LETTER: f32 = 23.0;
const COLUMN_REFERENCE: f32 = 36.0;
const COLUMN_NAME: f32 = 60.0;
const NAME_WIDTH: f32 = 76.0;
const COLUMN_QUANTITY_END: f32 = 164.0;

struct Front {
    title_lines: Vec<String>,
    picture: Rect,
    facts: Vec<(String, String)>,
    start_sentence: Option<String>,
    table_top: f32,
}

fn centimetres(texts: &Texts, language: Language, pattern: &Pattern) -> String {
    let (width, height) = pattern.worked_size_mm();
    let (width, height) = (
        language.decimal(width / 10.0, 1),
        language.decimal(height / 10.0, 1),
    );
    fill(texts.finished_size_value, &[&width, &height])
}

fn facts(texts: &Texts, language: Language, pattern: &Pattern) -> Vec<(String, String)> {
    let grid = pattern.grid();
    let mut facts = vec![
        (
            texts.technique,
            texts.technique_name(pattern.technique()).to_owned(),
        ),
        (
            texts.size,
            fill(texts.size_value, &[&grid.columns(), &grid.rows()]),
        ),
        (texts.finished_size, centimetres(texts, language, pattern)),
        (texts.total_beads, pattern.bead_count().to_string()),
        (texts.colors, pattern.usage().len().to_string()),
    ];
    if pattern.technique() == Technique::Loom {
        facts.push((texts.warp_threads, (grid.columns() + 1).to_string()));
    }
    facts
        .into_iter()
        .map(|(label, value)| (texts.labeled(label), value))
        .collect()
}

fn start_sentence(texts: &Texts, pattern: &Pattern) -> Option<String> {
    if pattern.technique() != Technique::BrickStitch {
        return None;
    }
    starting_row(pattern).map(|row| fill(texts.start_with_row, &[&(row + 1)]))
}

fn picture_area(pattern: &Pattern, top: f32) -> Rect {
    let (width, height) = pattern.grid().size_mm();
    let zoom = (content_width() / width)
        .min(PICTURE_MAX_HEIGHT / height)
        .min(PICTURE_MAX_ZOOM);
    let (shown_width, shown_height) = (width * zoom, height * zoom);
    Rect {
        x: MARGIN + (content_width() - shown_width) / 2.0,
        y: top,
        width: shown_width,
        height: shown_height,
    }
}

fn front(pattern: &Pattern, options: &PdfOptions, texts: &Texts) -> Front {
    let title_style = Style {
        size: TITLE_SIZE,
        weight: Weight::Bold,
        color: super::INK,
    };
    let title_lines = wrap(
        &words(&options.title),
        (content_width(), content_width()),
        title_style,
    );
    let title_bottom =
        MARGIN + TITLE_SIZE + title_lines.len().saturating_sub(1) as f32 * TITLE_LINE;
    let picture = picture_area(pattern, title_bottom + 5.0);
    let facts = facts(texts, options.language, pattern);
    let sentence = start_sentence(texts, pattern);
    let facts_bottom = picture.y
        + picture.height
        + 8.0
        + (facts.len() + usize::from(sentence.is_some())) as f32 * FACT_LINE;
    Front {
        title_lines,
        picture,
        facts,
        start_sentence: sentence,
        table_top: facts_bottom + 3.0,
    }
}

fn draw_front(
    canvas: &mut PdfCanvas<'_, '_>,
    pattern: &Pattern,
    front: &Front,
) -> Result<(), ExportError> {
    let title_style = Style {
        size: TITLE_SIZE,
        weight: Weight::Bold,
        color: super::INK,
    };
    for (index, line) in front.title_lines.iter().enumerate() {
        let baseline = MARGIN + TITLE_SIZE + index as f32 * TITLE_LINE;
        write(canvas, line, (MARGIN, baseline), title_style, Align::Start);
    }
    let pixels_per_mm = PICTURE_PIXELS_PER_MM * front.picture.width / pattern.grid().size_mm().0;
    canvas.image(&render_beads(pattern, pixels_per_mm)?, front.picture);
    let mut baseline = front.picture.y + front.picture.height + 8.0;
    for (label, value) in &front.facts {
        write(
            canvas,
            label,
            (MARGIN, baseline),
            Style::body(Weight::SemiBold),
            Align::Start,
        );
        write(
            canvas,
            value,
            (MARGIN + FACT_LABEL_WIDTH, baseline),
            Style::body(Weight::Regular),
            Align::Start,
        );
        baseline += FACT_LINE;
    }
    if let Some(sentence) = &front.start_sentence {
        write(
            canvas,
            sentence,
            (MARGIN, baseline),
            Style::body(Weight::SemiBold),
            Align::Start,
        );
    }
    Ok(())
}

struct TableRow {
    name_lines: Vec<String>,
    height: f32,
}

fn table_rows(
    pattern: &Pattern,
    texts: &Texts,
    usage: &[Usage],
    language: Language,
) -> Vec<TableRow> {
    let style = Style::body(Weight::Regular);
    let mut rows: Vec<_> = usage
        .iter()
        .map(|usage| {
            let name = pattern.bead(usage.slot).localized_name(language);
            let name_lines = wrap(&words(&name), (NAME_WIDTH, NAME_WIDTH), style);
            let height = ROW_MIN_HEIGHT.max(name_lines.len() as f32 * TEXT_LINE + ROW_PADDING);
            TableRow { name_lines, height }
        })
        .collect();
    rows.push(TableRow {
        name_lines: vec![texts.total.to_owned()],
        height: ROW_MIN_HEIGHT,
    });
    rows
}

fn draw_table_header(canvas: &mut PdfCanvas<'_, '_>, texts: &Texts, top: f32) -> f32 {
    let style = Style::body(Weight::SemiBold);
    let baseline = baseline_centered_on(top + HEADER_HEIGHT / 2.0, style.weight, style.size);
    for (title, x, align) in [
        (texts.letter, COLUMN_LETTER, Align::Start),
        (texts.reference, COLUMN_REFERENCE, Align::Start),
        (texts.name, COLUMN_NAME, Align::Start),
        (texts.quantity, COLUMN_QUANTITY_END, Align::End),
        (texts.grams, MARGIN + content_width(), Align::End),
    ] {
        write(canvas, title, (x, baseline), style, align);
    }
    rule(canvas, MARGIN, top + HEADER_HEIGHT, content_width());
    top + HEADER_HEIGHT
}

struct TableContext<'a> {
    pattern: &'a Pattern,
    usage: &'a [Usage],
    rows: &'a [TableRow],
    language: Language,
}

fn draw_table_rows(
    canvas: &mut PdfCanvas<'_, '_>,
    context: &TableContext<'_>,
    range: Range<usize>,
    top: f32,
) {
    let mut y = top;
    for index in range {
        let row = &context.rows[index];
        let center = y + row.height / 2.0;
        match context.usage.get(index) {
            Some(usage) => draw_usage_row(canvas, context, usage, row, y),
            None => draw_total_row(canvas, context, row, center),
        }
        y += row.height;
        rule(canvas, MARGIN, y, content_width());
    }
}

fn cell(
    canvas: &mut PdfCanvas<'_, '_>,
    text: &str,
    x: f32,
    center: f32,
    weight: Weight,
    align: Align,
) {
    let style = Style::body(weight);
    let baseline = baseline_centered_on(center, weight, style.size);
    write(canvas, text, (x, baseline), style, align);
}

fn draw_usage_row(
    canvas: &mut PdfCanvas<'_, '_>,
    context: &TableContext<'_>,
    usage: &Usage,
    row: &TableRow,
    y: f32,
) {
    let center = y + row.height / 2.0;
    let bead = context.pattern.bead(usage.slot);
    let (column_pitch, row_pitch) = context.pattern.grid().pitch_mm();
    let size = Rect {
        x: COLUMN_SWATCH,
        y: center - row_pitch * SWATCH_SCALE / 2.0,
        width: column_pitch * SWATCH_SCALE,
        height: row_pitch * SWATCH_SCALE,
    };
    canvas.bead(&flat_bead(size, bead.color));
    cell(
        canvas,
        &slot_label(usage.slot),
        COLUMN_LETTER,
        center,
        Weight::SemiBold,
        Align::Start,
    );
    cell(
        canvas,
        &bead.code,
        COLUMN_REFERENCE,
        center,
        Weight::Regular,
        Align::Start,
    );
    let first = center - (row.name_lines.len() - 1) as f32 * TEXT_LINE / 2.0;
    for (index, line) in row.name_lines.iter().enumerate() {
        cell(
            canvas,
            line,
            COLUMN_NAME,
            first + index as f32 * TEXT_LINE,
            Weight::Regular,
            Align::Start,
        );
    }
    cell(
        canvas,
        &usage.count.to_string(),
        COLUMN_QUANTITY_END,
        center,
        Weight::Regular,
        Align::End,
    );
    let grams = context.language.decimal(grams_rounded_up(usage), 1);
    cell(
        canvas,
        &grams,
        MARGIN + content_width(),
        center,
        Weight::Regular,
        Align::End,
    );
}

fn draw_total_row(
    canvas: &mut PdfCanvas<'_, '_>,
    context: &TableContext<'_>,
    row: &TableRow,
    center: f32,
) {
    let grams: f32 = context.usage.iter().map(grams_rounded_up).sum();
    cell(
        canvas,
        &row.name_lines[0],
        COLUMN_NAME,
        center,
        Weight::SemiBold,
        Align::Start,
    );
    cell(
        canvas,
        &context.pattern.bead_count().to_string(),
        COLUMN_QUANTITY_END,
        center,
        Weight::SemiBold,
        Align::End,
    );
    let grams = context.language.decimal(grams, 1);
    cell(
        canvas,
        &grams,
        MARGIN + content_width(),
        center,
        Weight::SemiBold,
        Align::End,
    );
}

pub(super) fn add_pages(
    document: &mut Document,
    fonts: &Fonts,
    pattern: &Pattern,
    options: &PdfOptions,
) -> Result<(), ExportError> {
    let texts = Texts::of(options.language);
    let front = front(pattern, options, texts);
    let usage = pattern.usage();
    let rows = table_rows(pattern, texts, &usage, options.language);
    let heights: Vec<_> = rows.iter().map(|row| row.height).collect();
    let bottom = PORTRAIT.height - MARGIN;
    let pages = paginate(
        &heights,
        bottom - front.table_top - HEADER_HEIGHT,
        bottom - MARGIN - HEADER_HEIGHT,
    );
    let context = TableContext {
        pattern,
        usage: &usage,
        rows: &rows,
        language: options.language,
    };
    for (index, range) in pages.into_iter().enumerate() {
        let mut outcome = Ok(());
        add_page(document, fonts, PORTRAIT, |canvas| {
            let mut top = MARGIN;
            if index == 0 {
                outcome = draw_front(canvas, pattern, &front);
                top = front.table_top;
            }
            if !range.is_empty() {
                let rows_top = draw_table_header(canvas, texts, top);
                draw_table_rows(canvas, &context, range, rows_top);
            }
        });
        outcome?;
    }
    Ok(())
}
