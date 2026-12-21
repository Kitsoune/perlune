use std::collections::HashSet;
use std::path::Path;

use image::RgbaImage;
use perlune_core::bead::catalog;
use perlune_core::convert::{Recipe, Style, convert};
use perlune_core::format::{Creation, Format, Size};
use perlune_core::pattern::Pattern;
use perlune_core::photo::trim;
use perlune_core::stitchable::{Issue, check};
use perlune_core::weave::{Cell, Grid, Technique};

const TECHNIQUES: [Technique; 2] = [Technique::BrickStitch, Technique::Loom];
const DRAWINGS: [&str; 4] = ["nutcracker", "cat", "owl", "robin"];

fn drawing(name: &str) -> RgbaImage {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/samples")
        .join(format!("{name}.png"));
    trim(&image::open(path).unwrap().into_rgba8()).unwrap()
}

fn earring(name: &str, technique: Technique, style: Style) -> Pattern {
    let image = drawing(name);
    let format = Format::new(Creation::Earrings, Size::Classic);
    let limits = format.limits(technique);
    let recipe = Recipe::preset(style, limits.colors);
    let aspect = image.width() as f32 / image.height() as f32;
    let (columns, rows) = format.suggest(technique, aspect, recipe.tuning.proportions);
    let grid = Grid::new(technique, columns, rows).unwrap();
    convert(&image, grid, catalog(), &recipe).unwrap().pattern
}

struct Measures {
    beads: usize,
    colors: usize,
    patches: usize,
    isolated: usize,
    symmetry: f32,
}

fn measure(pattern: &Pattern) -> Measures {
    let grid = pattern.grid();
    let mut seen = HashSet::new();
    let (mut patches, mut isolated) = (0, 0);
    for cell in grid.cells() {
        let Some(slot) = pattern.slot_at(cell).filter(|_| seen.insert(cell)) else {
            continue;
        };
        let mut pending = vec![cell];
        let mut size = 0;
        while let Some(current) = pending.pop() {
            size += 1;
            for near in grid.neighbors(current) {
                if pattern.slot_at(near) == Some(slot) && seen.insert(near) {
                    pending.push(near);
                }
            }
        }
        patches += 1;
        isolated += usize::from(size == 1);
    }
    let mirrored = |cell: Cell| Cell::new(cell.row, grid.row_len(cell.row) - 1 - cell.column);
    let same = grid
        .cells()
        .filter(|&cell| pattern.slot_at(cell) == pattern.slot_at(mirrored(cell)))
        .count();
    Measures {
        beads: pattern.bead_count(),
        colors: pattern.usage().len(),
        patches,
        isolated,
        symmetry: same as f32 / grid.len() as f32,
    }
}

fn dark_beads(pattern: &Pattern, rows: std::ops::Range<f32>) -> Vec<Cell> {
    let grid = pattern.grid();
    grid.cells()
        .filter(|cell| rows.contains(&(cell.row as f32 / grid.rows() as f32)))
        .filter(|&cell| {
            pattern
                .slot_at(cell)
                .is_some_and(|slot| pattern.bead(slot).color.to_lab().l < 25.0)
        })
        .collect()
}

#[test]
fn earrings_stay_small_and_weavable() {
    for name in DRAWINGS {
        for technique in TECHNIQUES {
            for style in Style::PRESETS {
                let pattern = earring(name, technique, style);
                let grid = pattern.grid();
                let measures = measure(&pattern);
                assert!(grid.columns() <= 15 && grid.rows() <= 30, "{name}");
                assert!(measures.beads <= 450, "{name} {}", measures.beads);
                assert!((1..=6).contains(&measures.colors), "{name}");
                let is_blocked = check(&pattern)
                    .iter()
                    .any(|issue| matches!(issue, Issue::LooseBeads(_) | Issue::EmptyLoomCells(_)));
                assert!(!is_blocked, "{name} {technique:?} {style:?}");
            }
        }
    }
}

#[test]
fn recognition_keeps_both_eyes_of_the_nutcracker() {
    for technique in TECHNIQUES {
        let pattern = earring("nutcracker", technique, Style::Recognition);
        let grid = pattern.grid();
        let middle = grid.size_mm().0 / 2.0;
        let eyes = dark_beads(&pattern, 0.21..0.285);
        let left = eyes
            .iter()
            .filter(|&&cell| grid.bead_rect_mm(cell).center().0 < middle)
            .count();
        assert!(left >= 1, "{technique:?} {eyes:?}");
        assert_eq!(left * 2, eyes.len(), "{technique:?} {eyes:?}");
    }
}

#[test]
fn small_animal_eyes_keep_a_dark_pupil_at_every_handmade_width() {
    let image = drawing("cat");
    let recipe = Recipe::preset(Style::Recognition, 6);
    for columns in 11..=15 {
        let aspect = image.width() as f32 / image.height() as f32;
        let rows = perlune_core::format::rows_for(Technique::BrickStitch, columns, aspect);
        let grid = Grid::new(Technique::BrickStitch, columns, rows).unwrap();
        let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
        let middle = grid.size_mm().0 / 2.0;
        let pupils = dark_beads(&pattern, 0.2..0.55);
        let left = pupils
            .iter()
            .filter(|&&cell| grid.bead_rect_mm(cell).center().0 < middle)
            .count();
        assert!(
            left >= 1 && pupils.len() > left,
            "{columns} wide: {pupils:?}"
        );
    }
}

#[test]
fn front_facing_subjects_become_symmetric() {
    for name in ["nutcracker", "cat", "owl"] {
        for technique in TECHNIQUES {
            for style in Style::PRESETS {
                let symmetry = measure(&earring(name, technique, style)).symmetry;
                assert!(symmetry > 0.97, "{name} {technique:?} {style:?} {symmetry}");
            }
        }
    }
    let profile = measure(&earring(
        "robin",
        Technique::BrickStitch,
        Style::Recognition,
    ));
    assert!(profile.symmetry < 0.8);
}

#[test]
fn styles_give_measurably_different_patterns() {
    for technique in TECHNIQUES {
        let total = |style| {
            DRAWINGS
                .map(|name| measure(&earring(name, technique, style)))
                .into_iter()
                .fold((0, 0, 0), |(patches, colors, isolated), measures| {
                    (
                        patches + measures.patches,
                        colors + measures.colors,
                        isolated + measures.isolated,
                    )
                })
        };
        let recognition = total(Style::Recognition);
        let silhouette = total(Style::Silhouette);
        let colors = total(Style::Colors);
        assert!(silhouette.0 < colors.0 && colors.0 < recognition.0);
        assert!(silhouette.1 < colors.1);
        assert_eq!((silhouette.2, colors.2), (0, 0), "{technique:?}");
    }
}

#[test]
fn source_resolution_does_not_change_the_pattern_size() {
    let small = drawing("cat");
    let large = image::imageops::resize(
        &small,
        small.width() * 4,
        small.height() * 4,
        image::imageops::FilterType::CatmullRom,
    );
    let format = Format::new(Creation::Earrings, Size::Classic);
    let sizes = [&small, &large].map(|image| {
        let aspect = image.width() as f32 / image.height() as f32;
        format.suggest(Technique::BrickStitch, aspect, 0.7)
    });
    assert_eq!(sizes[0], sizes[1]);
}

fn figure_with_slender_arms() -> RgbaImage {
    let near_segment = |x: f32, y: f32, from: (f32, f32), to: (f32, f32)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let along = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - from.0 - along * dx).hypot(y - from.1 - along * dy)
    };
    RgbaImage::from_fn(400, 420, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let is_body = (140.0..260.0).contains(&x) && (90.0..400.0).contains(&y);
        let is_head = (x - 200.0).hypot(y - 50.0) < 45.0;
        let is_arm = near_segment(x, y, (150.0, 140.0), (30.0, 320.0)) < 4.0
            || near_segment(x, y, (250.0, 140.0), (370.0, 320.0)) < 4.0;
        if is_head {
            image::Rgba([240, 196, 160, 255])
        } else if is_body {
            image::Rgba([50, 90, 200, 255])
        } else if is_arm {
            image::Rgba([240, 196, 160, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    })
}

#[test]
fn slender_arms_keep_their_beads_at_handmade_widths() {
    let image = figure_with_slender_arms();
    let recipe = Recipe::preset(Style::Recognition, 6);
    for columns in [11, 13, 15] {
        let aspect = image.width() as f32 / image.height() as f32;
        let rows = perlune_core::format::rows_for(Technique::BrickStitch, columns, aspect);
        let grid = Grid::new(Technique::BrickStitch, columns, rows).unwrap();
        let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
        let (width, height) = grid.size_mm();
        let arm_beads = |is_left: bool| {
            grid.cells()
                .filter(|&cell| {
                    let (x, y) = grid.bead_rect_mm(cell).center();
                    let side = if is_left {
                        x / width < 0.3
                    } else {
                        x / width > 0.7
                    };
                    side && y / height > 0.35
                })
                .filter(|&cell| {
                    pattern
                        .slot_at(cell)
                        .is_some_and(|slot| pattern.bead(slot).color.to_lab().l > 60.0)
                })
                .count()
        };
        assert!(
            arm_beads(true) >= 2 && arm_beads(false) >= 2,
            "{columns} wide: {} left, {} right",
            arm_beads(true),
            arm_beads(false)
        );
    }
}

#[test]
fn dark_jewels_on_a_crown_are_not_taken_for_eyes() {
    let image = RgbaImage::from_fn(300, 400, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let is_jewel = [100.0, 200.0]
            .iter()
            .any(|&center| (x - center).hypot(y - 22.0) < 13.0);
        let is_eye = [120.0, 180.0]
            .iter()
            .any(|&center| (x - center).hypot(y - 150.0) < 12.0);
        let pixel = if is_jewel {
            [15, 12, 14]
        } else if is_eye {
            [70, 45, 40]
        } else if y < 45.0 && (60.0..240.0).contains(&x) {
            [235, 205, 90]
        } else if (x - 150.0).hypot(y - 160.0) < 95.0 {
            [240, 200, 170]
        } else if y > 230.0 && (70.0..230.0).contains(&x) {
            [40, 120, 70]
        } else {
            return image::Rgba([0, 0, 0, 0]);
        };
        image::Rgba([pixel[0], pixel[1], pixel[2], 255])
    });
    let recipe = Recipe::preset(Style::Recognition, 6);
    for columns in [11, 13, 15] {
        let rows = perlune_core::format::rows_for(Technique::BrickStitch, columns, 0.75);
        let grid = Grid::new(Technique::BrickStitch, columns, rows).unwrap();
        let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
        let eyes = dark_beads(&pattern, 0.25..0.5);
        assert!(eyes.len() >= 2, "{columns} wide: {eyes:?}");
    }
}

#[test]
fn drawings_have_few_stray_beads_at_handmade_widths() {
    let recipe = Recipe::preset(Style::Recognition, 6);
    let mut stray = 0;
    for name in DRAWINGS {
        let image = drawing(name);
        let aspect = image.width() as f32 / image.height() as f32;
        for columns in [11, 13, 15] {
            let rows = perlune_core::format::rows_for(Technique::BrickStitch, columns, aspect);
            let grid = Grid::new(Technique::BrickStitch, columns, rows.min(40)).unwrap();
            let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
            stray += grid
                .cells()
                .filter(|&cell| {
                    let slot = pattern.slot_at(cell);
                    slot.is_some()
                        && grid
                            .neighbors(cell)
                            .filter(|&near| pattern.slot_at(near) == slot)
                            .count()
                            == 1
                })
                .count();
        }
    }
    assert!(stray <= 95, "{stray} stray beads");
}

#[test]
fn thin_legs_keep_a_bead() {
    let image = drawing("robin");
    let format = Format::new(Creation::Brooch, Size::Classic);
    let recipe = Recipe::preset(
        Style::Recognition,
        format.limits(Technique::BrickStitch).colors,
    );
    let aspect = image.width() as f32 / image.height() as f32;
    let (columns, rows) = format.suggest(Technique::BrickStitch, aspect, recipe.tuning.proportions);
    let grid = Grid::new(Technique::BrickStitch, columns, rows).unwrap();
    let pattern = convert(&image, grid, catalog(), &recipe).unwrap().pattern;
    let legs = dark_beads(&pattern, 0.9..1.01);
    assert!(!legs.is_empty(), "no leg below the robin");
}
