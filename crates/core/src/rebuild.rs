use crate::bead::Bead;
use crate::color::{Lab, Rgb, delta_e};
use crate::convert::{is_shadow, pick_beads};
use crate::pattern::{Pattern, Slot};
use crate::stitchable::keep_largest_piece;
use crate::weave::{Cell, Grid, MAX_SIDE, MIN_SIDE, Technique, pitch_mm};
use image::RgbaImage;
use image::imageops::{self, FilterType};
use rayon::prelude::*;

const ANALYSIS_SIDE: u32 = 420;
const LONGEST_LAG: i32 = 64;
const NARROWEST_BEAD: f32 = 5.0;
const WIDEST_BEAD: f32 = 46.0;
const STEEPEST_TILT: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lattice {
    pub technique: Technique,
    pub origin: (f32, f32),
    pub bead_width: f32,
    pub bead_height: f32,
    pub tilt_degrees: f32,
    pub slant: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rebuilt {
    pub pattern: Pattern,
    pub doubtful: Vec<Cell>,
    pub realigned_rows: Vec<usize>,
    pub first_row: i32,
    pub first_half_column: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub lattice: Lattice,
    pub confidence: f32,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RebuildError {
    #[error("no bead was found in the selected area")]
    NoBeads,
    #[error("the work is too large or too small to be read")]
    Size,
}

impl Lattice {
    pub fn center(&self, row: i32, half_column: i32) -> (f32, f32) {
        let along = half_column as f32 * 0.5 * self.bead_width;
        let down = row as f32 * self.bead_height;
        self.place(along, down)
    }

    fn place(&self, along: f32, down: f32) -> (f32, f32) {
        let (sin, cos) = self.tilt_degrees.to_radians().sin_cos();
        let along = along + down * self.slant;
        (
            self.origin.0 + along * cos - down * sin,
            self.origin.1 + along * sin + down * cos,
        )
    }

    fn locate(&self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.tilt_degrees.to_radians().sin_cos();
        let (dx, dy) = (x - self.origin.0, y - self.origin.1);
        let down = -dx * sin + dy * cos;
        let along = dx * cos + dy * sin - down * self.slant;
        (along / self.bead_width, down / self.bead_height)
    }

    fn is_shifted(&self, row: i32) -> bool {
        self.technique == Technique::BrickStitch && row.rem_euclid(2) == 1
    }

    fn scaled(&self, factor: f32) -> Self {
        Self {
            origin: (self.origin.0 * factor, self.origin.1 * factor),
            bead_width: self.bead_width * factor,
            bead_height: self.bead_height * factor,
            ..*self
        }
    }
}

struct Relief {
    width: usize,
    height: usize,
    values: Vec<f32>,
    inside: Vec<bool>,
}

impl Relief {
    fn new(image: &RgbaImage) -> Self {
        let (width, height) = (image.width() as usize, image.height() as usize);
        let inside: Vec<bool> = image.pixels().map(|pixel| pixel[3] >= 128).collect();
        let light: Vec<f32> = image
            .pixels()
            .map(|pixel| Rgb::new(pixel[0], pixel[1], pixel[2]).to_lab().l)
            .collect();
        let reach = (width.max(height) / 40).max(3);
        let light = local_mean(&light, &inside, width, height, 1);
        let difference = fine_lines(&light, width, height);
        let energy: Vec<f32> = difference.iter().map(|value| value * value).collect();
        let spread = local_mean(&energy, &inside, width, height, reach);
        let values = (0..light.len())
            .map(|index| {
                if inside[index] {
                    (difference[index] / (spread[index].sqrt() + 1.5)).clamp(-2.5, 2.5)
                } else {
                    0.0
                }
            })
            .collect();
        Self {
            width,
            height,
            values,
            inside,
        }
    }

    fn at(&self, x: f32, y: f32) -> Option<f32> {
        let (left, top) = (x.floor(), y.floor());
        if left < 0.0 || top < 0.0 {
            return None;
        }
        let (column, row) = (left as usize, top as usize);
        if column + 1 >= self.width || row + 1 >= self.height {
            return None;
        }
        let index = row * self.width + column;
        if !self.inside[index] {
            return None;
        }
        let (fx, fy) = (x - left, y - top);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let upper = mix(self.values[index], self.values[index + 1], fx);
        let lower = mix(
            self.values[index + self.width],
            self.values[index + self.width + 1],
            fx,
        );
        Some(mix(upper, lower, fy))
    }
}

fn fine_lines(light: &[f32], width: usize, height: usize) -> Vec<f32> {
    let darkest = |values: &[f32]| spread_extreme(values, width, height, f32::min);
    let lightest = |values: &[f32]| spread_extreme(values, width, height, f32::max);
    let without_gaps = darkest(&lightest(light));
    let without_shine = lightest(&darkest(light));
    light
        .iter()
        .zip(without_gaps.iter().zip(&without_shine))
        .map(|(&value, (&closed, &opened))| (value - opened) - (closed - value))
        .collect()
}

fn spread_extreme(
    values: &[f32],
    width: usize,
    height: usize,
    pick: fn(f32, f32) -> f32,
) -> Vec<f32> {
    const REACH: usize = 3;
    let along =
        |index: usize, limit: usize| index.saturating_sub(REACH)..(index + REACH + 1).min(limit);
    let across: Vec<f32> = (0..values.len())
        .map(|index| {
            let (x, y) = (index % width, index / width);
            along(x, width)
                .map(|near| values[y * width + near])
                .fold(values[index], pick)
        })
        .collect();
    (0..values.len())
        .map(|index| {
            let (x, y) = (index % width, index / width);
            along(y, height)
                .map(|near| across[near * width + x])
                .fold(across[index], pick)
        })
        .collect()
}

fn local_mean(
    values: &[f32],
    inside: &[bool],
    width: usize,
    height: usize,
    reach: usize,
) -> Vec<f32> {
    let mut sums = vec![(0.0_f64, 0.0_f64); (width + 1) * (height + 1)];
    for y in 0..height {
        let mut line = (0.0, 0.0);
        for x in 0..width {
            let index = y * width + x;
            if inside[index] {
                line.0 += f64::from(values[index]);
                line.1 += 1.0;
            }
            let above = sums[y * (width + 1) + x + 1];
            sums[(y + 1) * (width + 1) + x + 1] = (above.0 + line.0, above.1 + line.1);
        }
    }
    let mut means = Vec::with_capacity(values.len());
    for y in 0..height {
        for x in 0..width {
            let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(width));
            let (top, bottom) = (y.saturating_sub(reach), (y + reach + 1).min(height));
            let corner = |x: usize, y: usize| sums[y * (width + 1) + x];
            let (a, b, c, d) = (
                corner(left, top),
                corner(right, top),
                corner(left, bottom),
                corner(right, bottom),
            );
            let count = d.1 - b.1 - c.1 + a.1;
            let sum = d.0 - b.0 - c.0 + a.0;
            means.push(if count > 0.0 {
                (sum / count) as f32
            } else {
                0.0
            });
        }
    }
    means
}

struct Repetition {
    values: Vec<f32>,
}

impl Repetition {
    fn new(relief: &Relief) -> Self {
        let side = (2 * LONGEST_LAG + 1) as usize;
        let mut values = vec![0.0; side * side];
        for lag_y in 0..=LONGEST_LAG {
            for lag_x in -LONGEST_LAG..=LONGEST_LAG {
                let value = Self::correlation(relief, lag_x, lag_y);
                values[Self::index(lag_x, lag_y)] = value;
                values[Self::index(-lag_x, -lag_y)] = value;
            }
        }
        Self { values }
    }

    fn index(lag_x: i32, lag_y: i32) -> usize {
        let side = 2 * LONGEST_LAG + 1;
        ((lag_y + LONGEST_LAG) * side + lag_x + LONGEST_LAG) as usize
    }

    fn correlation(relief: &Relief, lag_x: i32, lag_y: i32) -> f32 {
        let (width, height) = (relief.width as i32, relief.height as i32);
        let (mut sum, mut count) = (0.0, 0.0);
        for y in 0..(height - lag_y).max(0) {
            let from = (-lag_x).max(0);
            let to = (width - lag_x.max(0)).max(from);
            for x in (from..to).step_by(2) {
                let a = (y * width + x) as usize;
                let b = ((y + lag_y) * width + x + lag_x) as usize;
                if relief.inside[a] && relief.inside[b] {
                    sum += relief.values[a] * relief.values[b];
                    count += 1.0;
                }
            }
        }
        if count > 200.0 { sum / count } else { 0.0 }
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let limit = LONGEST_LAG as f32 - 1.0;
        if x.abs() > limit || y.abs() > limit {
            return 0.0;
        }
        let (left, top) = (x.floor(), y.floor());
        let value = |dx: i32, dy: i32| self.values[Self::index(left as i32 + dx, top as i32 + dy)];
        let (fx, fy) = (x - left, y - top);
        let upper = value(0, 0) * (1.0 - fx) + value(1, 0) * fx;
        let lower = value(0, 1) * (1.0 - fx) + value(1, 1) * fx;
        upper * (1.0 - fy) + lower * fy
    }

    fn score(&self, technique: Technique, width: f32, height: f32, tilt: f32) -> f32 {
        let (sin, cos) = tilt.to_radians().sin_cos();
        let shift = match technique {
            Technique::BrickStitch => 0.5,
            Technique::Loom => 0.0,
        };
        let sample = |columns: f32, rows: f32| {
            let (along, down) = (columns * width, rows * height);
            self.at(along * cos - down * sin, along * sin + down * cos)
        };
        let peaks = sample(1.0, 0.0)
            + sample(shift, 1.0)
            + sample(shift - 1.0, 1.0)
            + sample(0.0, 2.0) * 0.8
            + sample(1.0, 2.0) * 0.5
            + sample(2.0, 0.0) * 0.5;
        let valleys = sample(0.5, 0.0)
            + sample(shift + 0.5, 1.0)
            + sample(shift - 0.5, 1.0)
            + sample(0.0, 0.5) * 0.8
            + sample(0.5, 2.0) * 0.5
            + sample(1.5, 0.0) * 0.5;
        (peaks - valleys) / 4.8
    }
}

pub fn estimate(image: &RgbaImage) -> Option<Estimate> {
    let longest = image.width().max(image.height());
    let factor = (ANALYSIS_SIDE as f32 / longest as f32).min(1.0);
    let small = if factor < 1.0 {
        let side = |value: u32| ((value as f32 * factor).round() as u32).max(1);
        imageops::resize(
            image,
            side(image.width()),
            side(image.height()),
            FilterType::Triangle,
        )
    } else {
        image.clone()
    };
    let relief = Relief::new(&small);
    if relief.inside.iter().filter(|&&inside| inside).count() < 400 {
        return None;
    }
    let repetition = Repetition::new(&relief);
    [Technique::BrickStitch, Technique::Loom]
        .into_iter()
        .flat_map(|technique| likely_periods(&repetition, technique))
        .map(|(technique, width, height, tilt, confidence)| {
            let rough = Lattice {
                technique,
                origin: (0.0, 0.0),
                bead_width: width,
                bead_height: height,
                tilt_degrees: tilt,
                slant: 0.0,
            };
            let lattice = polish(&relief, fit_origin(&relief, rough));
            (fitness(&relief, &lattice), lattice, confidence)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, lattice, confidence)| Estimate {
            lattice: lattice.scaled(1.0 / factor),
            confidence: confidence.clamp(0.0, 1.0),
        })
}

fn without_hanging_parts(
    image: &RgbaImage,
    lattice: &Lattice,
    mut read: Vec<ReadBead>,
) -> Vec<ReadBead> {
    const NARROWEST: usize = 3;
    const LIKENESS: f32 = 0.3;
    const WEAK_ROW: f32 = 0.45;
    let relief = Relief::new(image);
    let row_contrast = |row: i32, read: &[ReadBead]| {
        let values: Vec<f32> = read
            .iter()
            .filter(|bead| bead.row == row)
            .filter_map(|bead| bead_contrast(&relief, lattice, bead.row, bead.half_column, 0.0))
            .collect();
        values.iter().sum::<f32>() / values.len().max(1) as f32
    };
    let mut rows: Vec<i32> = read.iter().map(|bead| bead.row).collect();
    rows.sort_unstable();
    rows.dedup();
    let mut typical: Vec<f32> = rows.iter().map(|&row| row_contrast(row, &read)).collect();
    typical.sort_by(f32::total_cmp);
    let typical = typical.get(typical.len() / 2).copied().unwrap_or(0.0);
    loop {
        let Some(top) = read.iter().map(|bead| bead.row).min() else {
            return read;
        };
        let bottom = read.iter().map(|bead| bead.row).max().unwrap_or(top);
        let is_hanging = |row: i32| {
            let beads: Vec<&ReadBead> = read.iter().filter(|bead| bead.row == row).collect();
            let likeness: Vec<f32> = beads
                .iter()
                .map(|bead| {
                    bead_likeness(image, lattice, bead.row, bead.half_column).unwrap_or(0.0)
                })
                .collect();
            let average = likeness.iter().sum::<f32>() / likeness.len().max(1) as f32;
            let is_weak = row_contrast(row, &read) < typical * WEAK_ROW;
            beads.len() <= NARROWEST && (average < LIKENESS || is_weak)
        };
        let hanging = [top, bottom].into_iter().find(|&row| is_hanging(row));
        match hanging {
            Some(row) if bottom > top => read.retain(|bead| bead.row != row),
            _ => return read,
        }
    }
}

fn bead_likeness(photo: &RgbaImage, lattice: &Lattice, row: i32, half_column: i32) -> Option<f32> {
    let own = bead_patch(photo, lattice, row, half_column)?;
    let mut scores: Vec<f32> = [(-1, -1), (-1, 1), (1, -1), (1, 1)]
        .into_iter()
        .filter_map(|(row_step, half_step)| {
            Some(correlation(
                &own,
                &bead_patch(photo, lattice, row + row_step, half_column + half_step)?,
            ))
        })
        .collect();
    scores.sort_by(|a, b| b.total_cmp(a));
    let best: Vec<f32> = scores.into_iter().take(2).collect();
    (!best.is_empty()).then(|| best.iter().sum::<f32>() / best.len() as f32)
}

fn bead_patch(
    photo: &RgbaImage,
    lattice: &Lattice,
    row: i32,
    half_column: i32,
) -> Option<Vec<f32>> {
    const ACROSS: usize = 12;
    const DOWN: usize = 10;
    let mut values = Vec::with_capacity(ACROSS * DOWN);
    for down in 0..DOWN {
        for across in 0..ACROSS {
            let along =
                half_column as f32 * 0.5 + (across as f32 / (ACROSS - 1) as f32 - 0.5) * 1.1;
            let below = row as f32 + (down as f32 / (DOWN - 1) as f32 - 0.5) * 1.1;
            let (x, y) = lattice.place(along * lattice.bead_width, below * lattice.bead_height);
            if x < 0.0 || y < 0.0 || x >= photo.width() as f32 || y >= photo.height() as f32 {
                return None;
            }
            let pixel = photo.get_pixel(x as u32, y as u32);
            values.push(Rgb::new(pixel[0], pixel[1], pixel[2]).to_lab().l);
        }
    }
    Some(values)
}

fn correlation(first: &[f32], second: &[f32]) -> f32 {
    const FLAT: f32 = 4.0;
    let count = first.len() as f32;
    let mean = |values: &[f32]| values.iter().sum::<f32>() / count;
    let (first_mean, second_mean) = (mean(first), mean(second));
    let (mut both, mut first_spread, mut second_spread) = (0.0, 0.0, 0.0);
    for (a, b) in first.iter().zip(second) {
        both += (a - first_mean) * (b - second_mean);
        first_spread += (a - first_mean).powi(2);
        second_spread += (b - second_mean).powi(2);
    }
    if first_spread / count < FLAT || second_spread / count < FLAT {
        return 0.0;
    }
    both / (first_spread * second_spread).sqrt()
}

type Period = (Technique, f32, f32, f32, f32);

fn likely_periods(repetition: &Repetition, technique: Technique) -> Vec<Period> {
    const PROPORTIONS: [f32; 7] = [0.82, 0.88, 0.94, 1.0, 1.06, 1.12, 1.18];
    const SHARES: [f32; 4] = [0.95, 0.75, 0.55, 0.4];
    const SMALLEST_SCORE: f32 = 0.04;
    let steps = ((WIDEST_BEAD / NARROWEST_BEAD).ln() / 1.02_f32.ln()) as i32;
    let (column_pitch, row_pitch) = pitch_mm(technique);
    let best_by_width: Vec<Period> = (0..=steps)
        .into_par_iter()
        .filter_map(|step| {
            let width = NARROWEST_BEAD * 1.02_f32.powi(step);
            PROPORTIONS
                .into_iter()
                .flat_map(|proportion| {
                    let height = width * row_pitch / column_pitch * proportion;
                    let steepest = STEEPEST_TILT as i32;
                    (-steepest..=steepest).map(move |tilt| (height, tilt as f32))
                })
                .map(|(height, tilt)| {
                    let score = repetition.score(technique, width, height, tilt);
                    (technique, width, height, tilt, score)
                })
                .max_by(|a, b| a.4.total_cmp(&b.4))
        })
        .collect();
    let highest = best_by_width
        .iter()
        .map(|period| period.4)
        .fold(f32::MIN, f32::max);
    if highest <= SMALLEST_SCORE {
        return Vec::new();
    }
    let mut periods: Vec<Period> = SHARES
        .into_iter()
        .filter_map(|share| {
            let smallest = best_by_width
                .iter()
                .filter(|period| period.4 >= highest * share)
                .map(|period| period.1)
                .fold(f32::MAX, f32::min);
            best_by_width
                .iter()
                .filter(|period| period.1 <= smallest * 1.12)
                .max_by(|a, b| a.4.total_cmp(&b.4))
                .copied()
        })
        .collect();
    periods.dedup();
    periods
}

fn fit_origin(relief: &Relief, lattice: Lattice) -> Lattice {
    const STEPS: i32 = 12;
    let center = (relief.width as f32 / 2.0, relief.height as f32 / 2.0);
    let rows = match lattice.technique {
        Technique::BrickStitch => 2,
        Technique::Loom => 1,
    };
    (0..STEPS)
        .flat_map(|across| (0..STEPS * rows).map(move |down| (across, down)))
        .map(|(across, down)| {
            let base = Lattice {
                origin: center,
                ..lattice
            };
            let along = across as f32 / STEPS as f32 * lattice.bead_width;
            let below = down as f32 / STEPS as f32 * lattice.bead_height;
            Lattice {
                origin: base.place(along, below),
                ..lattice
            }
        })
        .map(|candidate| (candidate, fitness(relief, &candidate)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(lattice, |(candidate, _)| candidate)
}

fn polish(relief: &Relief, mut lattice: Lattice) -> Lattice {
    let mut best = fitness(relief, &lattice);
    let mut step = 1.0;
    while step > 0.06 {
        let moves: [fn(&mut Lattice, f32); 6] = [
            |lattice, amount| lattice.origin.0 += amount * 0.15 * lattice.bead_width,
            |lattice, amount| lattice.origin.1 += amount * 0.15 * lattice.bead_height,
            |lattice, amount| lattice.bead_width *= 1.0 + amount * 0.012,
            |lattice, amount| lattice.bead_height *= 1.0 + amount * 0.012,
            |lattice, amount| lattice.tilt_degrees += amount * 0.8,
            |lattice, amount| lattice.slant += amount * 0.015,
        ];
        let mut improved = false;
        for change in moves {
            for direction in [step, -step] {
                let mut candidate = lattice;
                change(&mut candidate, direction);
                let score = fitness(relief, &candidate);
                if score > best {
                    (lattice, best, improved) = (candidate, score, true);
                }
            }
        }
        if !improved {
            step *= 0.6;
        }
    }
    lattice
}

fn rows_and_columns(relief: &Relief, lattice: &Lattice) -> impl Iterator<Item = (i32, i32)> {
    positions(relief.width, relief.height, lattice)
}

fn positions(width: usize, height: usize, lattice: &Lattice) -> impl Iterator<Item = (i32, i32)> {
    let corners = [
        (0.0, 0.0),
        (width as f32, 0.0),
        (0.0, height as f32),
        (width as f32, height as f32),
    ]
    .map(|(x, y)| lattice.locate(x, y));
    let bounds = |pick: fn(&(f32, f32)) -> f32| {
        let (low, high) = corners
            .iter()
            .map(pick)
            .fold((f32::MAX, f32::MIN), |(low, high), value| {
                (low.min(value), high.max(value))
            });
        (low.floor() as i32 - 1, high.ceil() as i32 + 1)
    };
    let (left, right) = bounds(|corner| corner.0);
    let (top, bottom) = bounds(|corner| corner.1);
    let lattice = *lattice;
    (top..=bottom).flat_map(move |row| {
        let shift = i32::from(lattice.is_shifted(row));
        (left..=right).map(move |column| (row, column * 2 + shift))
    })
}

fn fitness(relief: &Relief, lattice: &Lattice) -> f32 {
    let (mut sum, mut count) = (0.0, 0.0);
    for (row, half_column) in rows_and_columns(relief, lattice) {
        if let Some(contrast) = bead_contrast(relief, lattice, row, half_column, 0.0) {
            sum += contrast;
            count += 1.0;
        }
    }
    if count >= 12.0 { sum / count } else { f32::MIN }
}

fn bead_contrast(
    relief: &Relief,
    lattice: &Lattice,
    row: i32,
    half_column: i32,
    offset: f32,
) -> Option<f32> {
    const INNER: [(f32, f32); 5] = [
        (0.0, 0.0),
        (-0.22, 0.0),
        (0.22, 0.0),
        (0.0, -0.22),
        (0.0, 0.22),
    ];
    const BORDER: [(f32, f32); 8] = [
        (-0.5, 0.0),
        (0.5, 0.0),
        (-0.5, 0.25),
        (0.5, -0.25),
        (0.0, -0.5),
        (0.0, 0.5),
        (-0.3, 0.5),
        (0.3, -0.5),
    ];
    let along = half_column as f32 * 0.5 + offset;
    let mean = |points: &[(f32, f32)]| {
        let mut sum = 0.0;
        for &(dx, dy) in points {
            let (x, y) = lattice.place(
                (along + dx) * lattice.bead_width,
                (row as f32 + dy) * lattice.bead_height,
            );
            sum += relief.at(x, y)?;
        }
        Some(sum / points.len() as f32)
    };
    Some(mean(&INNER)? - mean(&BORDER)?)
}

struct ReadBead {
    row: i32,
    half_column: i32,
    color: Lab,
    raw: [f32; 3],
    spread: f32,
}

pub fn rebuild(
    image: &RgbaImage,
    lattice: &Lattice,
    available: &[Bead],
    max_colors: usize,
) -> Result<Rebuilt, RebuildError> {
    let relief = Relief::new(image);
    let read_all = |gains: [f32; 3]| -> Vec<ReadBead> {
        rows_and_columns(&relief, lattice)
            .filter_map(|position| read_bead(image, lattice, position, gains))
            .collect()
    };
    let read = read_all(NO_GAIN);
    let read = match white_gains(&read, highlight(image)) {
        Some(gains) => read_all(gains),
        None => read,
    };
    let read = without_hanging_parts(image, lattice, read);
    if read.len() < 4 || available.is_empty() {
        return Err(RebuildError::NoBeads);
    }
    let placement = Placement::new(lattice, &read)?;
    let colors: Vec<Lab> = read.iter().map(|bead| bead.color).collect();
    let chosen = pick_beads(&colors, available, max_colors);
    let labs: Vec<Lab> = chosen
        .iter()
        .map(|&index| available[index].color.to_lab())
        .collect();
    let mut beads = vec![None; placement.grid.len()];
    let mut doubtful = Vec::new();
    for bead in &read {
        let cell = placement.cell(bead);
        let Some(index) = placement.grid.index(cell) else {
            continue;
        };
        let (slot, is_clear) = match_color(bead.color, &labs);
        beads[index] = Some(slot);
        if !is_clear || bead.spread > 24.0 {
            doubtful.push(cell);
        }
    }
    keep_largest_piece(&placement.grid, &mut beads);
    merge_shadows(&placement.grid, &mut beads, &labs);
    doubtful.retain(|&cell| {
        placement
            .grid
            .index(cell)
            .is_some_and(|index| beads[index].is_some())
    });
    let used: Vec<usize> = (0..chosen.len())
        .filter(|&slot| beads.contains(&Some(slot as Slot)))
        .collect();
    let beads = beads
        .into_iter()
        .map(|bead| {
            bead.and_then(|slot| {
                used.iter()
                    .position(|&known| known == usize::from(slot))
                    .map(|slot| slot as Slot)
            })
        })
        .collect();
    let palette = used
        .iter()
        .map(|&slot| available[chosen[slot]].clone())
        .collect();
    let pattern =
        Pattern::new(placement.grid, palette, beads).map_err(|_| RebuildError::NoBeads)?;
    Ok(Rebuilt {
        pattern,
        doubtful,
        realigned_rows: realigned_rows(&relief, lattice, &placement),
        first_row: placement.first_row,
        first_half_column: placement.first_half_column,
    })
}

const NO_GAIN: [f32; 3] = [1.0, 1.0, 1.0];

fn luminance(linear: [f32; 3]) -> f32 {
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

fn highlight(image: &RgbaImage) -> f32 {
    const SHARE: f32 = 0.99;
    let mut values: Vec<f32> = image
        .pixels()
        .filter(|pixel| pixel[3] >= 128)
        .map(|pixel| luminance(Rgb::new(pixel[0], pixel[1], pixel[2]).to_linear()))
        .collect();
    if values.is_empty() {
        return 1.0;
    }
    let index = ((values.len() - 1) as f32 * SHARE) as usize;
    *values.select_nth_unstable_by(index, f32::total_cmp).1
}

fn white_gains(read: &[ReadBead], highlight: f32) -> Option<[f32; 3]> {
    const HEADROOM: f32 = 1.25;
    const NEUTRAL: f32 = 24.0;
    const PALEST: f32 = 50.0;
    const NEAR_TOP: f32 = 8.0;
    const SMALLEST_SHARE: f32 = 0.06;
    const LARGEST_EXPOSURE: f32 = 2.5;
    const LARGEST_CAST: f32 = 1.6;
    const WHITE: Rgb = Rgb::new(0xEB, 0xE9, 0xED);
    let brightest = read
        .iter()
        .map(|bead| bead.color.l)
        .fold(f32::MIN, f32::max);
    let whites: Vec<&ReadBead> = read
        .iter()
        .filter(|bead| bead.color.chroma() < NEUTRAL && bead.color.l > PALEST)
        .filter(|bead| bead.color.l > brightest - NEAR_TOP)
        .collect();
    if (whites.len() as f32) < read.len() as f32 * SMALLEST_SHARE {
        return None;
    }
    let mut sum = [0.0; 3];
    for bead in &whites {
        for (total, value) in sum.iter_mut().zip(bead.raw) {
            *total += value;
        }
    }
    let count = whites.len() as f32;
    let target = WHITE.to_linear();
    let mean = sum.map(|total| total / count);
    let brightest_allowed = (HEADROOM / highlight.max(1e-3)).max(1.0);
    let wanted = luminance(target) / luminance(mean).max(1e-3);
    let exposure = wanted
        .clamp(1.0 / LARGEST_EXPOSURE, LARGEST_EXPOSURE)
        .min(brightest_allowed);
    let gains: [f32; 3] = std::array::from_fn(|channel| {
        let balance = target[channel] / mean[channel].max(1e-3) / wanted;
        exposure * balance.clamp(1.0 / LARGEST_CAST, LARGEST_CAST)
    });
    Some(gains)
}

fn merge_shadows(grid: &Grid, beads: &mut [Option<Slot>], colors: &[Lab]) {
    const RAREST_SHARE: f32 = 0.2;
    const OUTLINE_SHARE: f32 = 0.5;
    const SAME_CHROMA: f32 = 10.0;
    let total = beads.iter().flatten().count().max(1) as f32;
    let mut counts = vec![0_usize; colors.len()];
    let mut on_outline = vec![0_usize; colors.len()];
    for cell in grid.cells() {
        let Some(slot) = grid.index(cell).and_then(|index| beads[index]) else {
            continue;
        };
        counts[usize::from(slot)] += 1;
        let neighbors: Vec<Cell> = grid.neighbors(cell).collect();
        let is_outline = neighbors.len() < 6
            || neighbors
                .iter()
                .any(|&near| grid.index(near).is_none_or(|index| beads[index].is_none()));
        on_outline[usize::from(slot)] += usize::from(is_outline);
    }
    let target: Vec<Option<Slot>> = (0..colors.len())
        .map(|slot| {
            let is_rare = (counts[slot] as f32) < total * RAREST_SHARE;
            let is_edge = on_outline[slot] as f32 >= counts[slot] as f32 * OUTLINE_SHARE;
            if counts[slot] == 0 || !is_rare || !is_edge {
                return None;
            }
            (0..colors.len())
                .filter(|&other| other != slot && counts[other] >= counts[slot] * 2)
                .filter(|&other| {
                    let (shade, color) = (colors[slot], colors[other]);
                    is_shadow(shade, color) && (shade.chroma() - color.chroma()).abs() < SAME_CHROMA
                })
                .max_by_key(|&other| counts[other])
                .map(|other| other as Slot)
        })
        .collect();
    for bead in beads.iter_mut() {
        if let Some(merged) = bead.and_then(|slot| target[usize::from(slot)]) {
            *bead = Some(merged);
        }
    }
}

fn match_color(color: Lab, palette: &[Lab]) -> (Slot, bool) {
    let mut ranked: Vec<(f32, Slot)> = palette
        .iter()
        .zip(0..)
        .map(|(&known, slot)| (delta_e(color, known), slot))
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let is_clear = ranked
        .get(1)
        .is_none_or(|second| second.0 > ranked[0].0 * 1.25 + 1.0);
    (ranked.first().map_or(0, |best| best.1), is_clear)
}

fn read_bead(
    image: &RgbaImage,
    lattice: &Lattice,
    (row, half_column): (i32, i32),
    gains: [f32; 3],
) -> Option<ReadBead> {
    const SAMPLES: i32 = 7;
    const REACH: f32 = 0.3;
    const SMALLEST_PRESENCE: f32 = 0.55;
    let mut colors = Vec::new();
    let mut raw = [0.0; 3];
    let mut present = 0.0;
    let mut total = 0.0;
    for (across, down) in (0..SAMPLES).flat_map(|a| (0..SAMPLES).map(move |b| (a, b))) {
        let relative = |step: i32| (step as f32 / (SAMPLES - 1) as f32 - 0.5) * 2.0 * 0.45;
        let (dx, dy) = (relative(across), relative(down));
        let (x, y) = lattice.place(
            (half_column as f32 * 0.5 + dx) * lattice.bead_width,
            (row as f32 + dy) * lattice.bead_height,
        );
        total += 1.0;
        if x < 0.0 || y < 0.0 || x >= image.width() as f32 || y >= image.height() as f32 {
            continue;
        }
        let pixel = image.get_pixel(x as u32, y as u32);
        if pixel[3] >= 128 {
            present += 1.0;
            if dx.abs() <= REACH && dy.abs() <= REACH {
                let linear = Rgb::new(pixel[0], pixel[1], pixel[2]).to_linear();
                for (total, value) in raw.iter_mut().zip(linear) {
                    *total += value;
                }
                colors.push(Lab::from_linear(std::array::from_fn(|channel| {
                    (linear[channel] * gains[channel]).min(1.0)
                })));
            }
        }
    }
    if present / total < SMALLEST_PRESENCE || colors.is_empty() {
        return None;
    }
    let color = median(&colors);
    let raw = raw.map(|total| total / colors.len() as f32);
    let spread = colors
        .iter()
        .map(|&sample| sample.distance_squared(color).sqrt())
        .sum::<f32>()
        / colors.len() as f32;
    Some(ReadBead {
        row,
        half_column,
        color,
        raw,
        spread,
    })
}

fn median(colors: &[Lab]) -> Lab {
    let middle = |pick: fn(&Lab) -> f32| {
        let mut values: Vec<f32> = colors.iter().map(pick).collect();
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    };
    Lab::new(
        middle(|color| color.l),
        middle(|color| color.a),
        middle(|color| color.b),
    )
}

struct Placement {
    grid: Grid,
    first_row: i32,
    first_half_column: i32,
}

impl Placement {
    fn new(lattice: &Lattice, read: &[ReadBead]) -> Result<Self, RebuildError> {
        let bounds = |pick: fn(&ReadBead) -> i32| {
            read.iter()
                .map(pick)
                .fold((i32::MAX, i32::MIN), |(low, high), value| {
                    (low.min(value), high.max(value))
                })
        };
        let (first_row, last_row) = bounds(|bead| bead.row);
        let (mut first_half, last_half) = bounds(|bead| bead.half_column);
        let first_row_parity = i32::from(lattice.is_shifted(first_row));
        if lattice.technique == Technique::BrickStitch
            && (first_half - first_row_parity).rem_euclid(2) == 1
        {
            first_half -= 1;
        }
        let columns = ((last_half - first_half) as usize).div_ceil(2) + 1;
        let rows = (last_row - first_row + 1) as usize;
        let side = |value: usize| value.max(MIN_SIDE);
        if columns > MAX_SIDE || rows > MAX_SIDE {
            return Err(RebuildError::Size);
        }
        let grid = Grid::new(lattice.technique, side(columns), side(rows))
            .map_err(|_| RebuildError::Size)?;
        Ok(Self {
            grid,
            first_row,
            first_half_column: first_half,
        })
    }

    fn cell(&self, bead: &ReadBead) -> Cell {
        Cell::new(
            (bead.row - self.first_row) as usize,
            ((bead.half_column - self.first_half_column) / 2) as usize,
        )
    }
}

fn realigned_rows(relief: &Relief, lattice: &Lattice, placement: &Placement) -> Vec<usize> {
    const CLEAR_DIFFERENCE: f32 = 0.35;
    let mut rows = vec![(0.0, 0.0, 0.0); placement.grid.rows()];
    for (row, half_column) in rows_and_columns(relief, lattice) {
        let Some(totals) = usize::try_from(row - placement.first_row)
            .ok()
            .and_then(|index| rows.get_mut(index))
        else {
            continue;
        };
        let aligned = bead_contrast(relief, lattice, row, half_column, 0.0);
        let shifted = bead_contrast(relief, lattice, row, half_column, 0.5);
        if let (Some(aligned), Some(shifted)) = (aligned, shifted) {
            totals.0 += aligned;
            totals.1 += shifted;
            totals.2 += 1.0;
        }
    }
    rows.iter()
        .enumerate()
        .filter(|(_, (aligned, shifted, count))| {
            *count >= 3.0 && (shifted - aligned) / count > CLEAR_DIFFERENCE
        })
        .map(|(row, _)| row)
        .collect()
}
