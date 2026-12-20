use image::RgbaImage;
use rayon::prelude::*;

use crate::color::{Lab, Rgb};
use crate::photo::shrink_to_fit;
use crate::weave::{Cell, Grid, RectMm};

const PIXELS_PER_BEAD: usize = 10;
const DISTINCT_TONES: f32 = 18.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Sample {
    pub coverage: f32,
    pub mean: Lab,
    pub main: Lab,
    pub minor: Lab,
    pub minor_share: f32,
}

impl Sample {
    fn has_two_tones(&self) -> bool {
        self.main.distance_squared(self.minor).sqrt() > DISTINCT_TONES
    }
}

struct Texel {
    linear: [f32; 3],
    lab: Lab,
    alpha: f32,
}

struct Footprint {
    texels: Vec<(usize, f32)>,
    coverage: f32,
}

pub(super) fn sample(image: &RgbaImage, grid: &Grid) -> Vec<Sample> {
    let longest_side = grid.columns().max(grid.rows()) * PIXELS_PER_BEAD;
    let image = shrink_to_fit(image.clone(), longest_side as u32);
    let texels: Vec<Texel> = image
        .as_raw()
        .par_chunks_exact(4)
        .map(|pixel| {
            let linear = Rgb::new(pixel[0], pixel[1], pixel[2]).to_linear();
            Texel {
                linear,
                lab: Lab::from_linear(linear),
                alpha: f32::from(pixel[3]) / 255.0,
            }
        })
        .collect();
    let cells: Vec<Cell> = grid.cells().collect();
    cells
        .par_iter()
        .map(|&cell| {
            let footprint = footprint(&image, grid, grid.bead_rect_mm(cell), &texels);
            summarize(&footprint, &texels)
        })
        .collect()
}

fn footprint(image: &RgbaImage, grid: &Grid, bead: RectMm, texels: &[Texel]) -> Footprint {
    let (width_mm, height_mm) = grid.size_mm();
    let (width, height) = (image.width() as usize, image.height() as usize);
    let columns = overlaps(bead.x, bead.width, width as f32 / width_mm, width);
    let rows = overlaps(bead.y, bead.height, height as f32 / height_mm, height);
    let mut weighted = Vec::with_capacity(columns.len() * rows.len());
    let mut area = 0.0;
    let mut covered = 0.0;
    for &(y, share_y) in &rows {
        for &(x, share_x) in &columns {
            let index = y * width + x;
            let share = share_x * share_y;
            let visible = share * texels[index].alpha;
            area += share;
            covered += visible;
            if visible > 0.0 {
                weighted.push((index, visible));
            }
        }
    }
    Footprint {
        texels: weighted,
        coverage: if area > 0.0 { covered / area } else { 0.0 },
    }
}

fn overlaps(start_mm: f32, length_mm: f32, scale: f32, limit: usize) -> Vec<(usize, f32)> {
    let start = start_mm * scale;
    let end = ((start_mm + length_mm) * scale).min(limit as f32);
    (start as usize..limit)
        .map_while(|pixel| {
            let left = (pixel as f32).max(start);
            let right = (pixel as f32 + 1.0).min(end);
            (right > left).then_some((pixel, right - left))
        })
        .collect()
}

fn summarize(footprint: &Footprint, texels: &[Texel]) -> Sample {
    let weighted = &footprint.texels;
    if weighted.is_empty() {
        return Sample::default();
    }
    let mean = weighted_mean(weighted.iter().copied(), texels);
    let farthest_from = |origin: Lab| {
        weighted
            .iter()
            .map(|&(index, _)| texels[index].lab)
            .max_by(|a, b| {
                a.distance_squared(origin)
                    .total_cmp(&b.distance_squared(origin))
            })
            .unwrap_or(origin)
    };
    let mut first = farthest_from(mean);
    let mut second = farthest_from(first);
    let mut second_share = 0.0;
    let total: f32 = weighted.iter().map(|&(_, weight)| weight).sum();
    for _ in 0..3 {
        let (near_first, near_second): (Vec<_>, Vec<_>) =
            weighted.iter().copied().partition(|&(index, _)| {
                let lab = texels[index].lab;
                lab.distance_squared(first) <= lab.distance_squared(second)
            });
        if near_first.is_empty() || near_second.is_empty() {
            return Sample {
                coverage: footprint.coverage,
                mean,
                main: mean,
                minor: mean,
                minor_share: 0.0,
            };
        }
        second_share = near_second.iter().map(|&(_, weight)| weight).sum::<f32>() / total;
        first = weighted_mean(near_first.into_iter(), texels);
        second = weighted_mean(near_second.into_iter(), texels);
    }
    let (main, minor, minor_share) = if second_share <= 0.5 {
        (first, second, second_share)
    } else {
        (second, first, 1.0 - second_share)
    };
    Sample {
        coverage: footprint.coverage,
        mean,
        main,
        minor,
        minor_share,
    }
}

fn weighted_mean(weighted: impl Iterator<Item = (usize, f32)>, texels: &[Texel]) -> Lab {
    let mut sum = [0.0; 3];
    let mut total = 0.0;
    for (index, weight) in weighted {
        total += weight;
        for (channel, value) in sum.iter_mut().zip(texels[index].linear) {
            *channel += value * weight;
        }
    }
    Lab::from_linear(sum.map(|channel| channel / total))
}

pub(super) fn target_colors(grid: &Grid, samples: &[Sample], outline: f32) -> Vec<Lab> {
    const FAINTEST_LINE: f32 = 0.18;
    const LINE_PROMINENCE: f32 = 1.35;
    let needed_share = 0.5 + (FAINTEST_LINE - 0.5) * outline;
    grid.cells()
        .zip(samples)
        .map(|(cell, sample)| {
            if !sample.has_two_tones() {
                return sample.mean;
            }
            let Some(surroundings) = surrounding_color(grid, samples, cell) else {
                return sample.main;
            };
            let main_gap = sample.main.distance_squared(surroundings).sqrt();
            let minor_gap = sample.minor.distance_squared(surroundings).sqrt();
            let is_line =
                sample.minor_share >= needed_share && minor_gap > main_gap * LINE_PROMINENCE;
            if is_line { sample.minor } else { sample.main }
        })
        .collect()
}

fn surrounding_color(grid: &Grid, samples: &[Sample], cell: Cell) -> Option<Lab> {
    let mut sum = Lab::default();
    let mut count = 0.0;
    for neighbor in grid.neighbors(cell) {
        let sample = samples[grid.index(neighbor)?];
        if sample.coverage > 0.0 {
            sum = sum.plus(sample.mean, 1.0);
            count += 1.0;
        }
    }
    (count > 0.0).then(|| Lab::default().plus(sum, 1.0 / count))
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::weave::Technique;

    #[test]
    fn each_bead_sees_only_its_own_part_of_the_image() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let grid = Grid::new(technique, 6, 4).unwrap();
            let (width_mm, height_mm) = grid.size_mm();
            let (width, height) = ((width_mm * 10.0) as u32, (height_mm * 10.0) as u32);
            let target = Cell::new(1, 2);
            let image = RgbaImage::from_fn(width, height, |x, y| {
                let inside = grid.cell_at_mm((x as f32 + 0.5) / 10.0, (y as f32 + 0.5) / 10.0);
                if inside == Some(target) {
                    Rgba([255, 0, 0, 255])
                } else {
                    Rgba([255, 255, 255, 255])
                }
            });
            let samples = sample(&image, &grid);
            for (cell, sample) in grid.cells().zip(samples) {
                assert_eq!(
                    sample.mean.a > 60.0,
                    cell == target,
                    "{technique:?} {cell:?}"
                );
            }
        }
    }

    #[test]
    fn single_pixel_images_cover_every_bead() {
        let grid = Grid::new(Technique::BrickStitch, 5, 5).unwrap();
        let image = RgbaImage::from_pixel(1, 1, Rgba([10, 120, 200, 255]));
        let expected = Rgb::new(10, 120, 200).to_lab();
        for sample in sample(&image, &grid) {
            assert!(sample.mean.distance_squared(expected) < 0.01);
            assert!((sample.coverage - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn thin_lines_survive_when_outlines_matter() {
        let grid = Grid::new(Technique::Loom, 9, 9).unwrap();
        let (width_mm, height_mm) = grid.size_mm();
        let image = RgbaImage::from_fn(
            (width_mm * 10.0) as u32,
            (height_mm * 10.0) as u32,
            |x, _| {
                if (56..60).contains(&x) {
                    Rgba([0, 0, 0, 255])
                } else {
                    Rgba([255, 255, 255, 255])
                }
            },
        );
        let samples = sample(&image, &grid);
        let line = grid.index(Cell::new(4, 4)).unwrap();
        assert!(target_colors(&grid, &samples, 1.0)[line].l < 10.0);
        assert!(target_colors(&grid, &samples, 0.0)[line].l > 90.0);
    }

    #[test]
    fn edges_between_two_areas_never_produce_a_blended_color() {
        let grid = Grid::new(Technique::Loom, 7, 7).unwrap();
        let image = RgbaImage::from_fn(70, 70, |x, _| {
            if x < 33 {
                Rgba([200, 0, 0, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        });
        let samples = sample(&image, &grid);
        let red = Rgb::new(200, 0, 0).to_lab();
        let white = Rgb::new(255, 255, 255).to_lab();
        for target in target_colors(&grid, &samples, 0.35) {
            let gap = target
                .distance_squared(red)
                .min(target.distance_squared(white));
            assert!(gap < 4.0);
        }
    }
}
