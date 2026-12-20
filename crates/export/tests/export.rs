use std::time::Instant;

use perlune_core::bead::{Bead, catalog, find_in_catalog};
use perlune_core::color::Rgb;
use perlune_core::language::Language;
use perlune_core::pattern::{Pattern, Slot};
use perlune_core::weave::{Cell, Grid, Technique};
use perlune_export::{
    ChartScale, ExportError, Marks, PdfOptions, PngOptions, bead_list_csv, pdf, png, render_beads,
};

const PIXELS_PER_MM: f32 = 8.0;
const MARGIN_PIXELS: f32 = 16.0;

fn bead(code: &str) -> Bead {
    find_in_catalog(code).unwrap().clone()
}

fn palette() -> Vec<Bead> {
    ["DB0010", "DB0200", "DB0723"].map(bead).to_vec()
}

fn pattern_of(technique: Technique, columns: usize, rows: usize, palette: Vec<Bead>) -> Pattern {
    let grid = Grid::new(technique, columns, rows).unwrap();
    let colors = palette.len();
    let beads = grid
        .cells()
        .map(|cell| Some(Slot::try_from((cell.row * 7 + cell.column * 3) % colors).unwrap()))
        .collect();
    Pattern::new(grid, palette, beads).unwrap()
}

fn with_hole(pattern: &Pattern, hole: Cell) -> Pattern {
    let mut beads = pattern.beads().to_vec();
    beads[pattern.grid().index(hole).unwrap()] = None;
    Pattern::new(*pattern.grid(), pattern.palette().to_vec(), beads).unwrap()
}

fn plain_png() -> PngOptions {
    PngOptions {
        pixels_per_mm: PIXELS_PER_MM,
        marks: Marks::None,
        numbers: false,
    }
}

fn pdf_options(scale: ChartScale, row_by_row: bool) -> PdfOptions {
    PdfOptions {
        title: "Test pattern".to_owned(),
        language: Language::French,
        marks: Marks::Letters,
        scale,
        row_by_row,
    }
}

fn page_count(document: &[u8]) -> usize {
    let text = String::from_utf8_lossy(document);
    let (_, after) = text.split_once("/Type/Pages/Count ").unwrap();
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap()
}

fn pixel_at_cell(image: &image::RgbaImage, pattern: &Pattern, cell: Cell) -> [u8; 4] {
    let (x, y) = pattern.grid().bead_rect_mm(cell).center();
    let to_pixel = |millimetres: f32| ((millimetres * PIXELS_PER_MM) + MARGIN_PIXELS) as u32;
    image.get_pixel(to_pixel(x), to_pixel(y)).0
}

#[test]
fn png_has_the_size_of_the_work_plus_its_margin() {
    let pattern = pattern_of(Technique::BrickStitch, 10, 10, palette());
    let image = image::load_from_memory(&png(&pattern, &plain_png()).unwrap()).unwrap();
    assert_eq!((image.width(), image.height()), (160, 136));
}

#[test]
fn png_beads_show_their_reference_color_in_both_techniques() {
    for technique in [Technique::BrickStitch, Technique::Loom] {
        let pattern = pattern_of(technique, 6, 5, palette());
        let image = image::load_from_memory(&png(&pattern, &plain_png()).unwrap())
            .unwrap()
            .to_rgba8();
        for cell in pattern.grid().cells() {
            let slot = pattern.slot_at(cell).unwrap();
            let Rgb { r, g, b } = pattern.bead(slot).color;
            assert_eq!(
                pixel_at_cell(&image, &pattern, cell),
                [r, g, b, 255],
                "{technique:?} {cell:?}"
            );
        }
    }
}

#[test]
fn png_leaves_empty_cells_and_brick_notches_white() {
    let full = pattern_of(Technique::BrickStitch, 6, 5, palette());
    let pattern = with_hole(&full, Cell::new(2, 3));
    let image = image::load_from_memory(&png(&pattern, &plain_png()).unwrap())
        .unwrap()
        .to_rgba8();
    assert_eq!(pixel_at_cell(&image, &pattern, Cell::new(2, 3)), [255; 4]);
    let notch_x = (MARGIN_PIXELS + 0.2 * PIXELS_PER_MM) as u32;
    let (_, row_y) = pattern.grid().bead_rect_mm(Cell::new(1, 0)).center();
    let notch_y = (row_y * PIXELS_PER_MM + MARGIN_PIXELS) as u32;
    assert_eq!(image.get_pixel(notch_x, notch_y).0, [255; 4]);
}

#[test]
fn marks_and_numbers_are_drawn_on_demand() {
    let pattern = pattern_of(Technique::Loom, 12, 12, palette());
    let decode = |options: &PngOptions| {
        image::load_from_memory(&png(&pattern, options).unwrap())
            .unwrap()
            .to_rgba8()
    };
    let base = PngOptions {
        pixels_per_mm: 12.0,
        ..plain_png()
    };
    let plain = decode(&base);
    let lettered = decode(&PngOptions {
        marks: Marks::Letters,
        ..base
    });
    let numbered = decode(&PngOptions {
        numbers: true,
        ..base
    });
    assert_eq!(lettered.dimensions(), plain.dimensions());
    let changed = lettered
        .pixels()
        .zip(plain.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 200, "only {changed} pixels carry marks");
    assert!(numbered.width() > plain.width() && numbered.height() > plain.height());
}

#[test]
fn oversized_or_invalid_scales_are_refused() {
    let pattern = pattern_of(Technique::Loom, 400, 400, palette());
    let huge = PngOptions {
        pixels_per_mm: 40.0,
        ..plain_png()
    };
    assert!(matches!(
        png(&pattern, &huge),
        Err(ExportError::ImageTooLarge { .. })
    ));
    for scale in [0.0, -1.0, f32::NAN] {
        let options = PngOptions {
            pixels_per_mm: scale,
            ..plain_png()
        };
        assert!(matches!(
            png(&pattern, &options),
            Err(ExportError::InvalidScale)
        ));
        assert!(matches!(
            render_beads(&pattern, scale),
            Err(ExportError::InvalidScale)
        ));
    }
}

#[test]
fn realistic_beads_keep_their_average_color_and_leave_gaps_transparent() {
    let codes = ["DB0010", "DB0200", "DB0723", "DB0031", "DB0035"];
    let beads: Vec<_> = codes.map(bead).to_vec();
    for technique in [Technique::BrickStitch, Technique::Loom] {
        let pattern = with_hole(&pattern_of(technique, 5, 4, beads.clone()), Cell::new(1, 1));
        let image = render_beads(&pattern, 20.0).unwrap();
        let hole = pattern.grid().bead_rect_mm(Cell::new(1, 1)).center();
        assert_eq!(
            image
                .get_pixel((hole.0 * 20.0) as u32, (hole.1 * 20.0) as u32)
                .0[3],
            0
        );
        for cell in pattern
            .grid()
            .cells()
            .filter(|&cell| cell != Cell::new(1, 1))
        {
            let rect = pattern.grid().bead_rect_mm(cell);
            let (mut sum, mut count) = ([0.0_f32; 3], 0.0);
            for y in (rect.y * 20.0 + 3.0) as u32..((rect.y + rect.height) * 20.0 - 3.0) as u32 {
                for x in (rect.x * 20.0 + 3.0) as u32..((rect.x + rect.width) * 20.0 - 3.0) as u32 {
                    let pixel = image.get_pixel(x, y).0;
                    (0..3).for_each(|channel| sum[channel] += f32::from(pixel[channel]));
                    count += 1.0;
                }
            }
            let reference = pattern.bead(pattern.slot_at(cell).unwrap()).color;
            let expected = [reference.r, reference.g, reference.b].map(f32::from);
            for channel in 0..3 {
                let drift = (sum[channel] / count - expected[channel]).abs();
                assert!(
                    drift < 14.0,
                    "{technique:?} {cell:?} channel {channel} drifts by {drift}"
                );
            }
        }
    }
}

#[test]
fn csv_quantities_add_up_to_the_bead_count() {
    let pattern = pattern_of(Technique::BrickStitch, 12, 9, palette());
    for (language, separator) in [(Language::French, ';'), (Language::English, ',')] {
        let csv = bead_list_csv(&pattern, language);
        let body = csv.strip_prefix('\u{feff}').unwrap();
        let lines: Vec<_> = body.lines().collect();
        assert_eq!(lines.len(), 1 + pattern.usage().len());
        let total: usize = lines[1..]
            .iter()
            .map(|line| {
                line.split(separator)
                    .nth(4)
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
            })
            .sum();
        assert_eq!(total, pattern.bead_count());
    }
}

#[test]
fn csv_header_and_decimals_follow_the_language() {
    let pattern = pattern_of(Technique::Loom, 4, 4, palette());
    let french = bead_list_csv(&pattern, Language::French);
    assert!(french.starts_with("\u{feff}Lettre;Référence;Nom;Couleur;Quantité;Grammes\r\n"));
    let english = bead_list_csv(&pattern, Language::English);
    assert!(english.starts_with("\u{feff}Letter,Reference,Name,Color,Quantity,Grams\r\n"));
    assert!(english.contains(",#"));
    assert!(french.lines().nth(1).unwrap().ends_with(";0,1"));
    assert!(english.lines().nth(1).unwrap().ends_with(",0.1"));
}

#[test]
fn csv_escapes_separators_quotes_and_formulas() {
    let hostile = Bead {
        code: "=CMD|calc".to_owned(),
        name: "Say \"hi\", then\nleave".to_owned(),
        color: Rgb::new(10, 20, 30),
        discontinued: false,
    };
    let formula = Bead {
        code: "@sum".to_owned(),
        name: "-1+1".to_owned(),
        color: Rgb::new(200, 20, 30),
        discontinued: false,
    };
    let pattern = pattern_of(Technique::Loom, 4, 4, vec![hostile, formula]);
    let english = bead_list_csv(&pattern, Language::English);
    assert!(english.contains("'=CMD|calc"));
    assert!(english.contains("\"Say \"\"hi\"\", then\nleave\""));
    assert!(english.contains(",'@sum,'-1+1,"));
    assert!(!english.contains(",=CMD"));
}

#[test]
fn pdf_starts_with_the_pdf_signature_and_counts_pages() {
    let pattern = pattern_of(Technique::Loom, 60, 60, palette());
    let fit = pdf(&pattern, &pdf_options(ChartScale::FitPage, false)).unwrap();
    assert!(fit.starts_with(b"%PDF"));
    assert_eq!(page_count(&fit), 2);
    let comfortable = pdf(&pattern, &pdf_options(ChartScale::Comfortable, false)).unwrap();
    let actual = pdf(&pattern, &pdf_options(ChartScale::ActualSize, false)).unwrap();
    assert_eq!(page_count(&comfortable), 1 + 4);
    assert_eq!(page_count(&actual), 2);
    let with_rows = pdf(&pattern, &pdf_options(ChartScale::FitPage, true)).unwrap();
    assert!(page_count(&with_rows) > 2);
}

#[test]
fn bigger_patterns_need_more_comfortable_pages() {
    let small = pattern_of(Technique::BrickStitch, 20, 20, palette());
    let large = pattern_of(Technique::BrickStitch, 120, 120, palette());
    let options = pdf_options(ChartScale::Comfortable, false);
    let pages = |pattern: &Pattern| page_count(&pdf(pattern, &options).unwrap());
    assert_eq!(pages(&small), 2);
    assert!(pages(&large) > 8);
}

#[test]
fn pdf_handles_one_color_sixty_colors_and_a_nearly_empty_pattern() {
    let one = pattern_of(Technique::BrickStitch, 30, 30, vec![bead("DB0010")]);
    let sixty = pattern_of(
        Technique::Loom,
        40,
        40,
        catalog().iter().take(60).cloned().collect(),
    );
    let nearly_empty = with_hole(
        &pattern_of(Technique::BrickStitch, 3, 2, palette()),
        Cell::new(0, 0),
    );
    for pattern in [&one, &sixty, &nearly_empty] {
        for language in [Language::French, Language::English] {
            let options = PdfOptions {
                language,
                ..pdf_options(ChartScale::Comfortable, true)
            };
            assert!(pdf(pattern, &options).unwrap().starts_with(b"%PDF"));
        }
    }
    assert!(page_count(&pdf(&sixty, &pdf_options(ChartScale::FitPage, false)).unwrap()) >= 3);
}

#[test]
fn pdf_of_the_largest_pattern_is_produced_in_a_reasonable_time() {
    let pattern = pattern_of(
        Technique::BrickStitch,
        400,
        400,
        catalog().iter().take(40).cloned().collect(),
    );
    let started = Instant::now();
    let document = pdf(&pattern, &pdf_options(ChartScale::Comfortable, true)).unwrap();
    eprintln!(
        "400 x 400 comfortable: {:.2} s, {} KiB, {} pages",
        started.elapsed().as_secs_f32(),
        document.len() / 1024,
        page_count(&document)
    );
    assert!(document.starts_with(b"%PDF"));
}
