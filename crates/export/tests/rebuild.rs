use std::path::Path;

use image::{Rgba, RgbaImage};
use perlune_core::bead::{Bead, catalog, find_in_catalog};
use perlune_core::color::delta_e;
use perlune_core::pattern::{Pattern, Slot};
use perlune_core::rebuild::{estimate, rebuild};
use perlune_core::weave::{Cell, Grid, Technique};
use perlune_export::render_beads;

const CODES: [&str; 5] = ["DB0010", "DB0200", "DB0723", "DB0724", "DB0651"];

fn beads(codes: &[&str]) -> Vec<Bead> {
    codes
        .iter()
        .map(|code| find_in_catalog(code).unwrap().clone())
        .collect()
}

fn known_work(technique: Technique) -> Pattern {
    let grid = Grid::new(technique, 13, 18).unwrap();
    let (width, height) = grid.size_mm();
    let slots = grid
        .cells()
        .map(|cell| {
            let (x, y) = grid.bead_rect_mm(cell).center();
            let (u, v) = (x / width - 0.5, y / height - 0.5);
            let slot: Slot = match () {
                () if v < -0.28 => 2,
                () if v < -0.16 => 1,
                () if u.abs() > 0.3 => 0,
                () if v.abs() < 0.06 && u.abs() < 0.12 => 4,
                () if v > 0.3 => 3,
                () => 1,
            };
            let is_outside = technique == Technique::BrickStitch && u.hypot(v) > 0.56;
            (!is_outside).then_some(slot)
        })
        .collect();
    Pattern::new(grid, beads(&CODES), slots).unwrap()
}

fn photographed(pattern: &Pattern, degrees: f32, pixels_per_mm: f32, noise: f32) -> RgbaImage {
    const MARGIN: f32 = 1.25;
    let mut flat = render_beads(pattern, pixels_per_mm).unwrap();
    for cell in pattern.grid().cells() {
        let rect = pattern.grid().bead_rect_mm(cell);
        let (center_x, _) = rect.center();
        let streak_x = ((center_x - rect.width * 0.05) * pixels_per_mm) as u32
            ..=((center_x + rect.width * 0.05) * pixels_per_mm) as u32;
        let streak_y = ((rect.y + rect.height * 0.25) * pixels_per_mm) as u32
            ..=((rect.y + rect.height * 0.75) * pixels_per_mm) as u32;
        for y in streak_y {
            for x in streak_x.clone() {
                if x < flat.width() && y < flat.height() && flat.get_pixel(x, y)[3] > 128 {
                    flat.put_pixel(x, y, Rgba([250, 250, 250, 255]));
                }
            }
        }
    }
    let (width, height) = (flat.width() as f32, flat.height() as f32);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let visible = |x: i32, y: i32| {
        (0..flat.width() as i32).contains(&x)
            && (0..flat.height() as i32).contains(&y)
            && flat.get_pixel(x as u32, y as u32)[3] > 128
    };
    RgbaImage::from_fn((width * MARGIN) as u32, (height * MARGIN) as u32, |x, y| {
        let (dx, dy) = (
            x as f32 - width * MARGIN / 2.0,
            y as f32 - height * MARGIN / 2.0,
        );
        let source_x = (dx * cos + dy * sin + width / 2.0) as i32;
        let source_y = (-dx * sin + dy * cos + height / 2.0) as i32;
        let grain = (((x * 7919 + y * 104_729) % 101) as f32 / 50.0 - 1.0) * noise;
        let light = 0.88 + 0.12 * (x as f32 / width);
        if visible(source_x, source_y) {
            let pixel = flat.get_pixel(source_x as u32, source_y as u32);
            let tone = |channel: u8| (f32::from(channel) * light + grain).clamp(0.0, 255.0) as u8;
            return Rgba([tone(pixel[0]), tone(pixel[1]), tone(pixel[2]), 255]);
        }
        let is_gap = [(-3, 0), (3, 0), (0, -3), (0, 3)]
            .into_iter()
            .any(|(ox, oy)| visible(source_x + ox, source_y + oy));
        if is_gap {
            Rgba([38, 34, 36, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    })
}

fn bead_at(pattern: &Pattern, row: i32, half_column: i32) -> Option<&Bead> {
    let row = usize::try_from(row).ok()?;
    let column = half_column - i32::from(pattern.grid().is_shifted(row));
    if column < 0 || column % 2 != 0 {
        return None;
    }
    let cell = Cell::new(row, (column / 2) as usize);
    pattern.slot_at(cell).map(|slot| pattern.bead(slot))
}

fn agreement(expected: &Pattern, found: &Pattern) -> f32 {
    agreement_within(expected, found, 20.0)
}

fn agreement_within(expected: &Pattern, found: &Pattern, tolerance: f32) -> f32 {
    let grid = expected.grid();
    let offsets = (-6..=6).flat_map(|row| (-8..=8).map(move |half| (row, half)));
    offsets
        .map(|(row_offset, half_offset)| {
            let same = grid
                .cells()
                .filter(|cell| {
                    let row = cell.row as i32;
                    let half = cell.column as i32 * 2 + i32::from(grid.is_shifted(cell.row));
                    let wanted = bead_at(expected, row, half);
                    let read = bead_at(found, row + row_offset, half + half_offset);
                    match (wanted, read) {
                        (None, None) => true,
                        (Some(a), Some(b)) => {
                            delta_e(a.color.to_lab(), b.color.to_lab()) < tolerance
                        }
                        _ => false,
                    }
                })
                .count();
            same as f32 / grid.len() as f32
        })
        .fold(0.0, f32::max)
}

#[test]
fn a_photographed_work_is_read_back() {
    for technique in [Technique::BrickStitch, Technique::Loom] {
        let work = known_work(technique);
        let smallest_readable = match technique {
            Technique::BrickStitch => 10.0,
            Technique::Loom => 14.0,
        };
        for (degrees, scale, noise) in [
            (0.0, 14.0, 0.0),
            (4.0, 14.0, 12.0),
            (-7.0, smallest_readable, 8.0),
        ] {
            let photo = photographed(&work, degrees, scale, noise);
            let found = estimate(&photo).expect("a lattice is found");
            println!("{technique:?} {degrees} {found:?}");
            assert_eq!(found.lattice.technique, technique);
            assert!((found.lattice.tilt_degrees - degrees).abs() < 1.2);
            let rebuilt = rebuild(&photo, &found.lattice, &beads(&CODES), 6).unwrap();
            let agreement = agreement(&work, &rebuilt.pattern);
            println!("agreement {agreement:.3}");
            assert!(agreement > 0.95, "{technique:?} {degrees}: {agreement}");
        }
    }
}

#[test]
fn plain_pictures_give_no_confident_lattice() {
    let gradient = RgbaImage::from_fn(300, 300, |x, y| {
        Rgba([(x / 2) as u8, (y / 2) as u8, 120, 255])
    });
    assert!(estimate(&gradient).is_none_or(|found| found.confidence < 0.12));
    assert!(estimate(&RgbaImage::new(200, 200)).is_none());
}

fn hand_drawn_chart(folder: &Path) -> Pattern {
    let references = [
        ('R', "DB0683"),
        ('W', "DB0200"),
        ('N', "DB0010"),
        ('O', "DB0651"),
        ('P', "DB2116"),
        ('G', "DB1833"),
    ];
    let drawing = std::fs::read_to_string(folder.join("pingouin.txt")).unwrap();
    let rows: Vec<&str> = drawing.lines().collect();
    let grid = Grid::new(Technique::BrickStitch, rows[0].len(), rows.len()).unwrap();
    let slots = rows
        .concat()
        .chars()
        .map(|letter| {
            references
                .iter()
                .position(|&(known, _)| known == letter)
                .map(|slot| slot as Slot)
        })
        .collect();
    Pattern::new(grid, beads(&references.map(|(_, code)| code)), slots).unwrap()
}

#[test]
#[ignore = "needs the private reference photo"]
fn the_real_penguin_is_compared_with_its_hand_drawn_chart() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../prive");
    let photo = image::open(folder.join("pingouin-detoure.png"))
        .unwrap()
        .into_rgba8();
    let found = estimate(&photo).expect("a lattice is found");
    println!("{found:?}");
    let chart = hand_drawn_chart(&folder);
    let sources = [
        ("perles", chart.palette().to_vec()),
        ("catalogue", catalog().to_vec()),
    ];
    for (name, available) in sources {
        let rebuilt = rebuild(&photo, &found.lattice, &available, 7).unwrap();
        println!(
            "{name}: {} beads, {}x{}, doubtful {}, realigned {:?}, agreement {:.3}",
            rebuilt.pattern.bead_count(),
            rebuilt.pattern.grid().columns(),
            rebuilt.pattern.grid().rows(),
            rebuilt.doubtful.len(),
            rebuilt.realigned_rows,
            agreement(&chart, &rebuilt.pattern)
        );
        render_beads(&rebuilt.pattern, 20.0)
            .unwrap()
            .save(folder.join(format!("pingouin-reconstruit-{name}.png")))
            .unwrap();
    }
    assert_eq!(found.lattice.technique, Technique::BrickStitch);
}

#[test]
fn a_metal_hook_above_the_work_is_not_read_as_beads() {
    let work = known_work(Technique::BrickStitch);
    let mut photo = photographed(&work, 0.0, 14.0, 4.0);
    let top = (0..photo.height())
        .find(|&y| (0..photo.width()).any(|x| photo.get_pixel(x, y)[3] > 128))
        .unwrap();
    let center = photo.width() as f32 / 2.0;
    let radius = 22.0;
    let ring_center = top as f32 - radius - 6.0;
    let mut tall = RgbaImage::new(photo.width(), photo.height() + 80);
    image::imageops::overlay(&mut tall, &photo, 0, 80);
    photo = tall;
    for y in 0..photo.height() {
        for x in 0..photo.width() {
            let (dx, dy) = (x as f32 - center, y as f32 - (ring_center + 80.0));
            let on_ring = (dx.hypot(dy) - radius).abs() < 3.0;
            let on_wire = dx.abs() < 2.5
                && (ring_center + radius + 80.0..top as f32 + 82.0).contains(&(y as f32));
            let inside_ring = dx.hypot(dy) < radius;
            if on_ring || on_wire {
                let shine = (190.0 + 60.0 * (dx / radius).sin()) as u8;
                photo.put_pixel(x, y, Rgba([shine, (f32::from(shine) * 0.8) as u8, 70, 255]));
            } else if inside_ring {
                photo.put_pixel(x, y, Rgba([228, 226, 220, 255]));
            }
        }
    }
    let found = estimate(&photo).expect("a lattice is found");
    let rebuilt = rebuild(&photo, &found.lattice, &beads(&CODES), 6).unwrap();
    assert_eq!(rebuilt.pattern.grid().rows(), work.grid().rows());
}

#[test]
fn lighting_and_shadows_do_not_change_the_colors_read() {
    let work = known_work(Technique::BrickStitch);
    for (name, tint) in [
        ("dim", [0.74, 0.74, 0.74]),
        ("warm", [0.9, 0.8, 0.66]),
        ("cool", [0.76, 0.82, 0.9]),
    ] {
        let mut photo = photographed(&work, 2.0, 14.0, 4.0);
        for pixel in photo.pixels_mut() {
            for channel in 0..3 {
                pixel[channel] = (f32::from(pixel[channel]) * tint[channel]) as u8;
            }
        }
        let found = estimate(&photo).expect("a lattice is found");
        let rebuilt = rebuild(&photo, &found.lattice, catalog(), 6).unwrap();
        let agreement = agreement_within(&work, &rebuilt.pattern, 12.0);
        let colors = rebuilt.pattern.usage().len();
        println!("{name}: agreement {agreement:.3}, {colors} colors");
        assert!(agreement > 0.95, "{name}: {agreement}");
        assert_eq!(colors, work.usage().len(), "{name}");
    }
}

#[test]
fn light_gray_beads_without_white_are_not_brightened() {
    let white_work = known_work(Technique::BrickStitch);
    let grid = *white_work.grid();
    let slots = grid.cells().map(|cell| white_work.slot_at(cell)).collect();
    let codes = ["DB0010", "DB0357", "DB0723", "DB0724", "DB0651"];
    let work = Pattern::new(grid, beads(&codes), slots).unwrap();
    let photo = photographed(&work, 2.0, 14.0, 4.0);
    let found = estimate(&photo).expect("a lattice is found");
    let rebuilt = rebuild(&photo, &found.lattice, catalog(), 6).unwrap();
    let agreement = agreement_within(&work, &rebuilt.pattern, 8.0);
    assert!(agreement > 0.95, "{agreement}");
}
