use krilla::Document;
use perlune_core::color::Rgb;
use perlune_core::pattern::Pattern;
use perlune_core::weave::Technique;

use super::canvas::{Fonts, LANDSCAPE, PORTRAIT, PageSize, PdfCanvas, add_page};
use super::{MARGIN, MUTED, Style, write};
use crate::chart::{ChartView, Gutter, draw_chart, gutter, visible_marks};
use crate::font::{Align, Weight, cap_height};
use crate::shape::Rect;
use crate::texts::{Texts, fill};
use crate::tiling::{Tile, tiles};
use crate::{ChartScale, Marks, PdfOptions};

const NUMBER_SIZE: f32 = 2.6;
const COMFORTABLE_SIDE: f32 = 5.0;
const MIN_MARK_SIDE: f32 = 1.8;
const HEADER_HEIGHT: f32 = 16.0;
const HEADER_GAP: f32 = 4.0;
const MAP_WIDTH: f32 = 30.0;
const MAP_FILL: Rgb = Rgb::new(238, 238, 238);
const MAP_OUTLINE: Rgb = Rgb::new(150, 150, 150);
const MAP_TILE: Rgb = Rgb::new(90, 90, 90);
const MAP_OUTLINE_WIDTH: f32 = 0.2;

struct Plan {
    page: PageSize,
    scale: f32,
    tiles: Vec<Tile>,
}

fn available(page: PageSize) -> (f32, f32) {
    (
        page.width - 2.0 * MARGIN,
        page.height - 2.0 * MARGIN - HEADER_HEIGHT - HEADER_GAP,
    )
}

fn half_bead_shift(pattern: &Pattern) -> f32 {
    if pattern.technique() == Technique::BrickStitch {
        0.5
    } else {
        0.0
    }
}

fn whole_tile(pattern: &Pattern) -> Vec<Tile> {
    let grid = pattern.grid();
    tiles(grid.rows(), grid.columns(), grid.rows(), grid.columns())
}

fn fit_plan(pattern: &Pattern) -> Plan {
    let grid = pattern.grid();
    let (width, height) = grid.size_mm();
    let fit = |page: PageSize| {
        let (room_width, room_height) = available(page);
        let margin = gutter(grid, NUMBER_SIZE);
        ((room_width - margin.left) / width).min((room_height - margin.top) / height)
    };
    let (page, scale) = [PORTRAIT, LANDSCAPE]
        .map(|page| (page, fit(page)))
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("two orientations are always listed");
    Plan {
        page,
        scale,
        tiles: whole_tile(pattern),
    }
}

fn tiled_plan(pattern: &Pattern, scale: f32) -> Plan {
    let grid = pattern.grid();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let margin = gutter(grid, NUMBER_SIZE);
    let tiles_on = |page: PageSize| {
        let (room_width, room_height) = available(page);
        let columns =
            (room_width - margin.left) / (column_pitch * scale) - half_bead_shift(pattern);
        let rows = (room_height - margin.top) / (row_pitch * scale);
        tiles(
            grid.rows(),
            grid.columns(),
            rows.max(1.0) as usize,
            columns.max(1.0) as usize,
        )
    };
    let (portrait, landscape) = (tiles_on(PORTRAIT), tiles_on(LANDSCAPE));
    if landscape.len() < portrait.len() {
        Plan {
            page: LANDSCAPE,
            scale,
            tiles: landscape,
        }
    } else {
        Plan {
            page: PORTRAIT,
            scale,
            tiles: portrait,
        }
    }
}

fn plan(pattern: &Pattern, scale: ChartScale) -> Plan {
    let (column_pitch, row_pitch) = pattern.grid().pitch_mm();
    match scale {
        ChartScale::FitPage => fit_plan(pattern),
        ChartScale::Comfortable => {
            tiled_plan(pattern, COMFORTABLE_SIDE / column_pitch.min(row_pitch))
        }
        ChartScale::ActualSize => tiled_plan(pattern, 1.0),
    }
}

fn tile_extent(pattern: &Pattern, tile: &Tile) -> (f32, f32) {
    let grid = pattern.grid();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let reaches_edge = tile.columns.end == grid.columns();
    let shift = if reaches_edge {
        0.0
    } else {
        half_bead_shift(pattern)
    };
    (
        (tile.columns.len() as f32 + shift) * column_pitch,
        tile.rows.len() as f32 * row_pitch,
    )
}

fn draw_map(canvas: &mut PdfCanvas<'_, '_>, pattern: &Pattern, tile: &Tile, page: PageSize) {
    let grid = pattern.grid();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let (width, height) = grid.size_mm();
    let zoom = (MAP_WIDTH / width).min(HEADER_HEIGHT / height);
    let frame = Rect {
        x: page.width - MARGIN - width * zoom,
        y: MARGIN,
        width: width * zoom,
        height: height * zoom,
    };
    canvas.rect(
        frame,
        Some(MAP_FILL),
        Some((MAP_OUTLINE, MAP_OUTLINE_WIDTH)),
    );
    let (tile_width, tile_height) = tile_extent(pattern, tile);
    let highlighted = Rect {
        x: frame.x + tile.columns.start as f32 * column_pitch * zoom,
        y: frame.y + tile.rows.start as f32 * row_pitch * zoom,
        width: tile_width * zoom,
        height: tile_height * zoom,
    };
    canvas.rect(highlighted, Some(MAP_TILE), None);
}

fn draw_header(canvas: &mut PdfCanvas<'_, '_>, title: &str, caption: &str) {
    let heading = Style::body(Weight::SemiBold);
    let baseline = MARGIN + cap_height(heading.weight, heading.size);
    write(canvas, title, (MARGIN, baseline), heading, Align::Start);
    let light = Style {
        color: MUTED,
        ..Style::body(Weight::Regular)
    };
    write(
        canvas,
        caption,
        (MARGIN, baseline + 5.5),
        light,
        Align::Start,
    );
}

pub(super) fn add_pages(
    document: &mut Document,
    fonts: &Fonts,
    pattern: &Pattern,
    options: &PdfOptions,
) {
    let texts = Texts::of(options.language);
    let plan = plan(pattern, options.scale);
    let grid = pattern.grid();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let margin = gutter(grid, NUMBER_SIZE);
    let marks = visible_marks(
        options.marks,
        column_pitch.min(row_pitch) * plan.scale,
        MIN_MARK_SIDE,
    );
    for (index, tile) in plan.tiles.iter().enumerate() {
        add_page(document, fonts, plan.page, |canvas| {
            draw_tile_page(
                canvas,
                pattern,
                options,
                &plan,
                (index, tile),
                (texts, marks, &margin),
            );
        });
    }
}

fn draw_tile_page(
    canvas: &mut PdfCanvas<'_, '_>,
    pattern: &Pattern,
    options: &PdfOptions,
    plan: &Plan,
    (index, tile): (usize, &Tile),
    (texts, marks, margin): (&Texts, Marks, &Gutter),
) {
    let caption = if plan.tiles.len() == 1 {
        texts.chart.to_owned()
    } else {
        fill(texts.page_of, &[&(index + 1), &plan.tiles.len()])
    };
    draw_header(canvas, &options.title, &caption);
    if plan.tiles.len() > 1 {
        draw_map(canvas, pattern, tile, plan.page);
    }
    let (room_width, _) = available(plan.page);
    let (tile_width, _) = tile_extent(pattern, tile);
    let used = margin.left + tile_width * plan.scale;
    let origin = (
        MARGIN + (room_width - used) / 2.0 + margin.left,
        MARGIN + HEADER_HEIGHT + HEADER_GAP + margin.top,
    );
    draw_chart(
        canvas,
        pattern,
        &ChartView {
            rows: tile.rows.clone(),
            columns: tile.columns.clone(),
            origin,
            scale: plan.scale,
            marks,
            number_size: Some(NUMBER_SIZE),
        },
    );
}
