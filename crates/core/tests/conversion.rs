use std::collections::HashSet;
use std::time::Instant;

use image::{Rgba, RgbaImage};
use perlune_core::bead::{Bead, catalog, find_in_catalog};
use perlune_core::color::{Rgb, delta_e};
use perlune_core::convert::{Conversion, ConversionError, Recipe, Style, convert};
use perlune_core::pattern::Pattern;
use perlune_core::stitchable::{Issue, check};
use perlune_core::weave::{Cell, Grid, Technique, rows_for_columns};

const TECHNIQUES: [Technique; 2] = [Technique::BrickStitch, Technique::Loom];

fn beads(codes: &[&str]) -> Vec<Bead> {
    codes
        .iter()
        .map(|code| find_in_catalog(code).unwrap().clone())
        .collect()
}

fn color_of(code: &str) -> Rgba<u8> {
    let Rgb { r, g, b } = find_in_catalog(code).unwrap().color;
    Rgba([r, g, b, 255])
}

fn grid_for(technique: Technique, columns: usize, image: &RgbaImage) -> Grid {
    let aspect = image.width() as f32 / image.height() as f32;
    Grid::new(
        technique,
        columns,
        rows_for_columns(technique, columns, aspect),
    )
    .unwrap()
}

fn portrait(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
        let face = (u - 0.5).hypot((v - 0.5) * 1.2);
        let eye = (u - 0.38).hypot(v - 0.42).min((u - 0.62).hypot(v - 0.42));
        let grain = ((x * 7919 + y * 104_729) % 17) as f32 - 8.0;
        let shade = |value: f32| (value + grain).clamp(0.0, 255.0) as u8;
        if eye < 0.04 {
            Rgba([18, 16, 20, 255])
        } else if face < 0.36 {
            let light = 1.0 - (u - 0.3).abs() * 0.5;
            Rgba([
                shade(228.0 * light),
                shade(178.0 * light),
                shade(150.0 * light),
                255,
            ])
        } else {
            Rgba([
                shade(60.0 + 60.0 * v),
                shade(110.0),
                shade(150.0 - 40.0 * u),
                255,
            ])
        }
    })
}

fn run(image: &RgbaImage, technique: Technique, columns: usize, style: Style) -> Conversion {
    let grid = grid_for(technique, columns, image);
    convert(image, grid, catalog(), &Recipe::preset(style, 16)).unwrap()
}

fn used_codes(pattern: &Pattern) -> HashSet<&str> {
    pattern
        .usage()
        .iter()
        .map(|usage| pattern.bead(usage.slot).code.as_str())
        .collect()
}

#[test]
fn flat_drawings_come_out_bead_for_bead() {
    for technique in TECHNIQUES {
        let available = beads(&["DB0010", "DB0200", "DB0723", "DB0724"]);
        let grid = Grid::new(technique, 24, 24).unwrap();
        let (width_mm, height_mm) = grid.size_mm();
        let expected = |cell: Cell| {
            let inside_square = (6..18).contains(&cell.row) && (6..18).contains(&cell.column);
            if inside_square { "DB0723" } else { "DB0200" }
        };
        let image = RgbaImage::from_fn(
            (width_mm * 10.0) as u32,
            (height_mm * 10.0) as u32,
            |x, y| {
                let cell = grid.cell_at_mm((x as f32 + 0.5) / 10.0, (y as f32 + 0.5) / 10.0);
                color_of(cell.map_or("DB0200", expected))
            },
        );
        let pattern = convert(
            &image,
            grid,
            &available,
            &Recipe::preset(Style::Detailed, 8),
        )
        .unwrap()
        .pattern;
        assert_eq!(used_codes(&pattern), HashSet::from(["DB0200", "DB0723"]));
        for cell in grid.cells() {
            let bead = pattern.bead(pattern.slot_at(cell).unwrap());
            assert_eq!(bead.code, expected(cell), "{technique:?} {cell:?}");
        }
    }
}

#[test]
fn every_bead_comes_from_the_available_references() {
    let image = portrait(400, 500);
    let stock = beads(&["DB0010", "DB0200", "DB0723", "DB0351", "DB0310"]);
    for technique in TECHNIQUES {
        for style in Style::PRESETS {
            let grid = grid_for(technique, 40, &image);
            let pattern = convert(&image, grid, &stock, &Recipe::preset(style, 20))
                .unwrap()
                .pattern;
            assert!(pattern.palette().iter().all(|bead| stock.contains(bead)));
            assert_eq!(pattern.bead_count(), grid.len());
        }
    }
}

#[test]
fn the_color_limit_is_never_exceeded() {
    let image = portrait(300, 300);
    for technique in TECHNIQUES {
        for max_colors in [1, 2, 5, 12] {
            let grid = grid_for(technique, 40, &image);
            let recipe = Recipe::preset(Style::Detailed, max_colors);
            let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
            assert!(pattern.usage().len() <= max_colors);
        }
    }
}

#[test]
fn simplified_uses_fewer_colors_and_larger_areas_than_faithful() {
    let image = portrait(600, 600);
    for technique in TECHNIQUES {
        let faithful = run(&image, technique, 60, Style::Detailed);
        let simplified = run(&image, technique, 60, Style::Colors);
        assert!(simplified.pattern.usage().len() < faithful.pattern.usage().len());
        assert!(color_changes(&simplified.pattern) < color_changes(&faithful.pattern));
        let faithful_gap = picture_gap(&image, &faithful.pattern);
        assert!(faithful_gap < picture_gap(&image, &simplified.pattern));
        assert!(faithful_gap < 8.0, "{faithful_gap}");
    }
}

fn picture_gap(image: &RgbaImage, pattern: &Pattern) -> f32 {
    let grid = pattern.grid();
    let (width_mm, height_mm) = grid.size_mm();
    let gaps: Vec<f32> = grid
        .cells()
        .filter_map(|cell| {
            let (x, y) = grid.bead_rect_mm(cell).center();
            let pixel = image.get_pixel(
                (x / width_mm * image.width() as f32) as u32,
                (y / height_mm * image.height() as f32) as u32,
            );
            let source = Rgb::new(pixel[0], pixel[1], pixel[2]).to_lab();
            let bead = pattern.bead(pattern.slot_at(cell)?);
            Some(delta_e(source, bead.color.to_lab()))
        })
        .collect();
    gaps.iter().sum::<f32>() / gaps.len() as f32
}

fn color_changes(pattern: &Pattern) -> usize {
    let grid = pattern.grid();
    grid.cells()
        .flat_map(|cell| grid.neighbors(cell).map(move |neighbor| (cell, neighbor)))
        .filter(|&(cell, neighbor)| pattern.slot_at(cell) != pattern.slot_at(neighbor))
        .count()
}

#[test]
fn both_eyes_survive_when_recognition_matters() {
    let image = portrait(600, 600);
    for technique in TECHNIQUES {
        for columns in [12, 15, 24, 50] {
            let pattern = run(&image, technique, columns, Style::Recognition).pattern;
            let grid = pattern.grid();
            let middle = grid.size_mm().0 / 2.0;
            let (left, right): (Vec<Cell>, Vec<Cell>) = grid
                .cells()
                .filter(|&cell| {
                    let bead = pattern.bead(pattern.slot_at(cell).unwrap());
                    bead.color.to_lab().l < 25.0
                })
                .partition(|&cell| grid.bead_rect_mm(cell).center().0 < middle);
            assert!(!left.is_empty(), "{technique:?} {columns}");
            let (smaller, larger) = (left.len().min(right.len()), left.len().max(right.len()));
            assert!(
                smaller * 3 >= larger * 2,
                "{technique:?} {columns}: {smaller} and {larger}"
            );
            for cell in left.iter().chain(&right) {
                let height = cell.row as f32 / grid.rows() as f32;
                assert!((0.2..0.65).contains(&height), "{technique:?} {columns}");
            }
        }
    }
}

#[test]
fn the_two_techniques_are_converted_separately() {
    let image = portrait(400, 400);
    let brick = run(&image, Technique::BrickStitch, 40, Style::Detailed).pattern;
    let loom = run(&image, Technique::Loom, 40, Style::Detailed).pattern;
    assert_ne!(brick.grid().rows(), loom.grid().rows());
    assert_ne!(brick.beads().len(), loom.beads().len());
    let ratio = |pattern: &Pattern| {
        let (width, height) = pattern.grid().size_mm();
        width / height
    };
    assert!((ratio(&brick) - 1.0).abs() < 0.04);
    assert!((ratio(&loom) - 1.0).abs() < 0.04);
}

fn star_on_transparency() -> RgbaImage {
    RgbaImage::from_fn(300, 300, |x, y| {
        let (dx, dy) = (x as f32 - 150.0, y as f32 - 150.0);
        let angle = dy.atan2(dx);
        let radius = 95.0 + 45.0 * (5.0 * angle).cos();
        if dx.hypot(dy) < radius {
            color_of("DB0723")
        } else {
            Rgba([0, 0, 0, 0])
        }
    })
}

#[test]
fn transparent_areas_stay_empty_in_brick_stitch_and_remain_stitchable() {
    let pattern = run(
        &star_on_transparency(),
        Technique::BrickStitch,
        40,
        Style::Detailed,
    )
    .pattern;
    assert!(pattern.slot_at(Cell::new(0, 0)).is_none());
    assert!(pattern.bead_count() > 300);
    let loose = check(&pattern)
        .into_iter()
        .any(|issue| matches!(issue, Issue::LooseBeads(_)));
    assert!(!loose);
}

#[test]
fn transparent_areas_are_filled_with_the_background_bead_on_a_loom() {
    let image = star_on_transparency();
    let grid = grid_for(Technique::Loom, 40, &image);
    let background = find_in_catalog("DB0010").unwrap().clone();
    let recipe = Recipe {
        background: Some(background.clone()),
        ..Recipe::preset(Style::Detailed, 6)
    };
    let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
    assert!(check(&pattern).is_empty());
    let corner = pattern.slot_at(Cell::new(0, 0)).unwrap();
    assert_eq!(pattern.bead(corner), &background);

    let automatic = run(&image, Technique::Loom, 40, Style::Detailed).pattern;
    let corner = automatic.slot_at(Cell::new(0, 0)).unwrap();
    assert!(automatic.bead(corner).color.to_lab().l > 90.0);
}

#[test]
fn empty_stock_and_invisible_images_are_explained() {
    let grid = Grid::new(Technique::Loom, 10, 10).unwrap();
    let recipe = Recipe::preset(Style::Detailed, 8);
    let image = portrait(20, 20);
    assert_eq!(
        convert(&image, grid, &[], &recipe),
        Err(ConversionError::NoBeads)
    );
    assert_eq!(
        convert(&RgbaImage::new(20, 20), grid, catalog(), &recipe),
        Err(ConversionError::EmptyImage)
    );
}

#[test]
fn tiny_and_stretched_images_still_convert() {
    for technique in TECHNIQUES {
        for (width, height) in [(1, 1), (2, 3), (1, 500), (500, 1)] {
            let image = portrait(width, height);
            let grid = Grid::new(technique, 30, 30).unwrap();
            let recipe = Recipe::preset(Style::Detailed, 8);
            let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
            assert_eq!(pattern.bead_count(), grid.len());
        }
    }
}

#[test]
fn changing_the_palette_changes_the_references_but_not_the_shape() {
    let image = star_on_transparency();
    let grid = grid_for(Technique::BrickStitch, 40, &image);
    let recipe = Recipe::preset(Style::Detailed, 8);
    let red = convert(&image, grid, &beads(&["DB0723"]), &recipe)
        .unwrap()
        .pattern;
    let green = convert(&image, grid, &beads(&["DB0724"]), &recipe)
        .unwrap()
        .pattern;
    assert_eq!(red.beads(), green.beads());
    assert_ne!(red.palette(), green.palette());
}

#[test]
fn dithering_is_opt_in_and_stays_within_the_palette() {
    let image = RgbaImage::from_fn(300, 300, |x, _| {
        let value = (x * 255 / 299) as u8;
        Rgba([value, value, value, 255])
    });
    let stock = beads(&["DB0010", "DB0200"]);
    for technique in TECHNIQUES {
        let grid = grid_for(technique, 40, &image);
        let plain = Recipe::preset(Style::Detailed, 8);
        let mut dithered = plain.clone();
        dithered.style = Style::Custom;
        dithered.tuning.dithering = 1.0;
        let plain = convert(&image, grid, &stock, &plain).unwrap().pattern;
        let dithered = convert(&image, grid, &stock, &dithered).unwrap().pattern;
        assert!(color_changes(&dithered) > color_changes(&plain) * 4);
        assert_eq!(dithered.palette().len(), 2);
    }
}

#[test]
fn conversion_is_deterministic() {
    let image = portrait(300, 200);
    for technique in TECHNIQUES {
        let first = run(&image, technique, 50, Style::Detailed);
        assert_eq!(first, run(&image, technique, 50, Style::Detailed));
    }
}

#[test]
fn colors_match_their_references_after_conversion() {
    let image = portrait(300, 300);
    for technique in TECHNIQUES {
        let pattern = run(&image, technique, 40, Style::Detailed).pattern;
        for bead in pattern.palette() {
            let reference = find_in_catalog(&bead.code).unwrap();
            assert!(delta_e(bead.color.to_lab(), reference.color.to_lab()) < f32::EPSILON);
        }
    }
}

#[test]
fn the_largest_patterns_convert_in_reasonable_time() {
    let image = portrait(1600, 1200);
    for technique in TECHNIQUES {
        let grid = Grid::new(technique, 400, 400).unwrap();
        let started = Instant::now();
        let recipe = Recipe::preset(Style::Detailed, 30);
        let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
        println!("{technique:?} 400 x 400: {:?}", started.elapsed());
        assert_eq!(pattern.bead_count(), grid.len());
        assert!(started.elapsed().as_secs() < 30);
    }
}
