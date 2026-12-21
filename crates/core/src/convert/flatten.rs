use std::collections::{HashMap, HashSet, VecDeque};

use rayon::prelude::*;

use crate::color::{Lab, delta_e};

const PASSES: usize = 24;
const SPECK_SHARE: f32 = 0.12;
const LINE_SHARE: f32 = 0.11;
const BLUR_SHARE: f32 = 0.12;
const LIMB_SHARE: f32 = 0.15;
const SLENDER_SHARE: f32 = 0.45;
const SMALLEST_SLENDER_SHARE: f32 = 0.6;
const SHADOW_SHARPNESS: f32 = 0.75;

pub(super) struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Option<Lab>>,
    pub weights: Vec<f32>,
    pub zones: Vec<Option<u32>>,
    pub touching: HashSet<(u32, u32)>,
    pub limbs: Vec<bool>,
}

struct Steps {
    right: Vec<Option<f32>>,
    below: Vec<Option<f32>>,
}

struct Zones {
    of_pixel: Vec<Option<usize>>,
    areas: Vec<usize>,
    colors: Vec<Lab>,
    largest_shade: Vec<usize>,
}

impl Canvas {
    pub fn flatten(&mut self, bead_side: f32, softness: f32) {
        let steps = self.steps();
        self.soften((bead_side * BLUR_SHARE) as usize);
        let mut zones = self.shades();
        let speck = (bead_side * bead_side * SPECK_SHARE).max(2.0) as usize;
        for _ in 0..PASSES {
            if !self.merge_soft_borders(&steps, &mut zones, softness, speck) {
                break;
            }
        }
        self.erase_shine(&steps, &mut zones, (bead_side * bead_side * 1.5) as usize);
        let reach = (bead_side * LINE_SHARE).round().max(1.0) as usize;
        self.touching = self
            .borders(&steps, &zones)
            .into_keys()
            .map(|(a, b)| (a as u32, b as u32))
            .collect();
        let smallest_limb = (bead_side * bead_side * LIMB_SHARE) as usize;
        let lines = self.erase_lines(&mut zones, reach, smallest_limb);
        let slender = self.slender_parts(
            &zones,
            (bead_side * SLENDER_SHARE).round().max(1.0) as usize,
            (bead_side * bead_side * SMALLEST_SLENDER_SHARE) as usize,
        );
        self.limbs = zones
            .of_pixel
            .iter()
            .zip(slender)
            .map(|(zone, is_slender)| is_slender || zone.is_some_and(|zone| lines.contains(&zone)))
            .collect();
        self.zones = zones
            .of_pixel
            .iter()
            .map(|zone| zone.map(|zone| zone as u32))
            .collect();
        let shading = self.shading(&steps, &zones);
        self.weights = zones
            .of_pixel
            .iter()
            .map(|zone| zone.map_or(0.0, |zone| shading[zone]))
            .collect();
        for (pixel, zone) in self.pixels.iter_mut().zip(&zones.of_pixel) {
            *pixel = zone.map(|zone| zones.colors[zone]);
        }
    }

    fn soften(&mut self, reach: usize) {
        if reach == 0 {
            return;
        }
        for vertical in [false, true] {
            let (width, height) = (self.width, self.height);
            let pixels = &self.pixels;
            self.pixels = (0..pixels.len())
                .into_par_iter()
                .map(|index| {
                    pixels[index]?;
                    let (x, y) = (index % width, index / width);
                    let (position, limit) = if vertical { (y, height) } else { (x, width) };
                    let (mut sum, mut count) = (Lab::default(), 0.0);
                    for near in position.saturating_sub(reach)..(position + reach + 1).min(limit) {
                        let near = if vertical {
                            near * width + x
                        } else {
                            y * width + near
                        };
                        if let Some(color) = pixels[near] {
                            sum = sum.plus(color, 1.0);
                            count += 1.0;
                        }
                    }
                    Some(Lab::default().plus(sum, 1.0 / count))
                })
                .collect();
        }
    }

    fn at(&self, x: isize, y: isize) -> Option<Lab> {
        let is_inside =
            (0..self.width as isize).contains(&x) && (0..self.height as isize).contains(&y);
        is_inside
            .then(|| self.pixels[y as usize * self.width + x as usize])
            .flatten()
    }

    fn step(&self, index: usize, (dx, dy): (isize, isize)) -> Option<f32> {
        let (x, y) = ((index % self.width) as isize, (index / self.width) as isize);
        let here = self.at(x, y)?;
        let next = self.at(x + dx, y + dy)?;
        let before = self.at(x - dx, y - dy).unwrap_or(here);
        let after = self.at(x + 2 * dx, y + 2 * dy).unwrap_or(next);
        Some(delta_e(before, after))
    }

    fn steps(&self) -> Steps {
        let along = |direction| {
            (0..self.pixels.len())
                .into_par_iter()
                .map(|index| self.step(index, direction))
                .collect()
        };
        Steps {
            right: along((1, 0)),
            below: along((0, 1)),
        }
    }

    fn neighbors(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, y) = (index % self.width, index / self.width);
        let (width, height) = (self.width, self.height);
        [
            (x > 0).then(|| index - 1),
            (x + 1 < width).then(|| index + 1),
            (y > 0).then(|| index - width),
            (y + 1 < height).then(|| index + width),
        ]
        .into_iter()
        .flatten()
    }

    fn shades(&self) -> Zones {
        const LIGHTNESS_STEP: f32 = 9.0;
        const TINT_STEP: f32 = 12.0;
        let shade = |color: Lab| {
            [
                (color.l / LIGHTNESS_STEP).round() as i32,
                (color.a / TINT_STEP).round() as i32,
                (color.b / TINT_STEP).round() as i32,
            ]
        };
        let shades: Vec<_> = self.pixels.iter().map(|pixel| pixel.map(shade)).collect();
        let mut zones = Zones {
            of_pixel: vec![None; self.pixels.len()],
            areas: Vec::new(),
            colors: Vec::new(),
            largest_shade: Vec::new(),
        };
        for start in 0..self.pixels.len() {
            if shades[start].is_none() || zones.of_pixel[start].is_some() {
                continue;
            }
            let zone = zones.areas.len();
            zones.of_pixel[start] = Some(zone);
            let mut pending = vec![start];
            let (mut sum, mut area) = (Lab::default(), 0);
            while let Some(index) = pending.pop() {
                area += 1;
                if let Some(color) = self.pixels[index] {
                    sum = sum.plus(color, 1.0);
                }
                for near in self.neighbors(index) {
                    if zones.of_pixel[near].is_none() && shades[near] == shades[start] {
                        zones.of_pixel[near] = Some(zone);
                        pending.push(near);
                    }
                }
            }
            zones.areas.push(area);
            zones.largest_shade.push(area);
            zones
                .colors
                .push(Lab::default().plus(sum, 1.0 / area as f32));
        }
        zones
    }

    fn borders(&self, steps: &Steps, zones: &Zones) -> HashMap<(usize, usize), (f32, f32)> {
        let mut borders = HashMap::new();
        for (strengths, offset) in [(&steps.right, 1), (&steps.below, self.width)] {
            for (index, strength) in strengths.iter().enumerate() {
                let Some(strength) = *strength else { continue };
                let (Some(a), Some(b)) = (zones.of_pixel[index], zones.of_pixel[index + offset])
                else {
                    continue;
                };
                if a != b {
                    let (sum, count) = borders.entry((a.min(b), a.max(b))).or_insert((0.0, 0.0));
                    *sum += strength;
                    *count += 1.0;
                }
            }
        }
        borders
    }

    fn merge_soft_borders(
        &self,
        steps: &Steps,
        zones: &mut Zones,
        softness: f32,
        speck: usize,
    ) -> bool {
        let mut borders: Vec<((usize, usize), f32)> = self
            .borders(steps, zones)
            .into_iter()
            .map(|(pair, (sum, count))| (pair, sum / count))
            .collect();
        borders.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let mut closest: HashMap<usize, (usize, f32)> = HashMap::new();
        for &((a, b), _) in &borders {
            let gap = delta_e(zones.colors[a], zones.colors[b]);
            for (zone, other) in [(a, b), (b, a)] {
                let entry = closest.entry(zone).or_insert((other, gap));
                if gap < entry.1 {
                    *entry = (other, gap);
                }
            }
        }
        let mut target: Vec<usize> = (0..zones.areas.len()).collect();
        let mut is_settled = vec![false; zones.areas.len()];
        let mut merged = false;
        for ((a, b), strength) in borders {
            let smaller = if zones.areas[a] < zones.areas[b] {
                a
            } else {
                b
            };
            let is_speck = zones.areas[smaller] < speck
                && closest
                    .get(&smaller)
                    .is_some_and(|&(other, _)| other == a + b - smaller);
            let gap = delta_e(zones.colors[a], zones.colors[b]);
            let is_soft = strength < softness
                || (strength < gap * SHADOW_SHARPNESS
                    && is_shadow(zones.colors[a], zones.colors[b]));
            if is_settled[a] || is_settled[b] || target[a] != a || target[b] != b {
                continue;
            }
            if !(is_soft || is_speck) {
                continue;
            }
            let (kept, lost) = if zones.areas[a] >= zones.areas[b] {
                (a, b)
            } else {
                (b, a)
            };
            target[lost] = kept;
            is_settled[lost] = true;
            zones.areas[kept] += zones.areas[lost];
            if zones.largest_shade[lost] > zones.largest_shade[kept] {
                zones.largest_shade[kept] = zones.largest_shade[lost];
                zones.colors[kept] = zones.colors[lost];
            }
            merged = true;
        }
        for zone in zones.of_pixel.iter_mut().flatten() {
            *zone = target[*zone];
        }
        merged
    }

    fn shading(&self, steps: &Steps, zones: &Zones) -> Vec<f32> {
        const SHADE_WEIGHT: f32 = 0.2;
        let mut weights = vec![1.0; zones.areas.len()];
        for ((a, b), _) in self.borders(steps, zones) {
            let (small, large) = if zones.areas[a] < zones.areas[b] {
                (a, b)
            } else {
                (b, a)
            };
            if zones.areas[large] > zones.areas[small] * 2
                && is_shadow(zones.colors[small], zones.colors[large])
            {
                weights[small] = SHADE_WEIGHT;
            }
        }
        weights
    }

    fn erase_shine(&self, steps: &Steps, zones: &mut Zones, largest: usize) {
        const DARK: f32 = 30.0;
        const DULL: f32 = 22.0;
        let mut around: HashMap<usize, Vec<(usize, f32)>> = HashMap::new();
        for ((a, b), (_, count)) in self.borders(steps, zones) {
            around.entry(a).or_default().push((b, count));
            around.entry(b).or_default().push((a, count));
        }
        let mut target: Vec<usize> = (0..zones.areas.len()).collect();
        for (zone, neighbors) in around {
            let total: f32 = neighbors.iter().map(|(_, count)| count).sum();
            let is_shine = zones.areas[zone] <= largest && zones.colors[zone].chroma() < DULL;
            let dark = neighbors.into_iter().find(|&(near, count)| {
                count > total * 0.8
                    && zones.colors[near].l < DARK
                    && zones.areas[near] > zones.areas[zone] * 2
            });
            if let Some((dark, _)) = dark.filter(|_| is_shine) {
                target[zone] = dark;
            }
        }
        for zone in zones.of_pixel.iter_mut().flatten() {
            *zone = target[*zone];
        }
    }

    fn thick_parts(&self, zones: &Zones, reach: usize) -> Vec<bool> {
        let depths = self.depths(zones);
        let mut is_thick = vec![false; self.pixels.len()];
        for (index, &depth) in depths.iter().enumerate() {
            if depth <= reach {
                continue;
            }
            let (x, y) = (index % self.width, index / self.width);
            for near_y in y.saturating_sub(reach)..(y + reach + 1).min(self.height) {
                for near_x in x.saturating_sub(reach)..(x + reach + 1).min(self.width) {
                    let near = near_y * self.width + near_x;
                    if near_x.abs_diff(x) + near_y.abs_diff(y) <= reach
                        && zones.of_pixel[near] == zones.of_pixel[index]
                    {
                        is_thick[near] = true;
                    }
                }
            }
        }
        is_thick
    }

    fn slender_parts(&self, zones: &Zones, reach: usize, smallest: usize) -> Vec<bool> {
        let is_thick = self.thick_parts(zones, reach);
        let mut slender = vec![false; self.pixels.len()];
        let mut seen = vec![false; self.pixels.len()];
        for start in 0..self.pixels.len() {
            if seen[start] || is_thick[start] || zones.of_pixel[start].is_none() {
                continue;
            }
            let zone = zones.of_pixel[start];
            let mut part = vec![start];
            seen[start] = true;
            let mut position = 0;
            while position < part.len() {
                for near in self.neighbors(part[position]) {
                    if !seen[near] && !is_thick[near] && zones.of_pixel[near] == zone {
                        seen[near] = true;
                        part.push(near);
                    }
                }
                position += 1;
            }
            if part.len() < smallest {
                continue;
            }
            let (mut edge, mut open) = (0, 0);
            for &pixel in &part {
                let outside: Vec<usize> = self
                    .neighbors(pixel)
                    .filter(|&near| is_thick[near] || zones.of_pixel[near] != zone)
                    .collect();
                if outside.is_empty() {
                    continue;
                }
                edge += 1;
                open += usize::from(outside.iter().any(|&near| zones.of_pixel[near].is_none()));
            }
            if open * 3 >= edge {
                for pixel in part {
                    slender[pixel] = true;
                }
            }
        }
        slender
    }

    fn erase_lines(&self, zones: &mut Zones, reach: usize, smallest_limb: usize) -> Vec<usize> {
        let mut is_thick = self.thick_parts(zones, reach);
        let limbs = self.limbs(zones, &is_thick, smallest_limb);
        for (index, zone) in zones.of_pixel.iter().enumerate() {
            if zone.is_some_and(|zone| limbs.contains(&zone)) {
                is_thick[index] = true;
            }
        }
        let mut pending: VecDeque<usize> = (0..self.pixels.len())
            .filter(|&index| is_thick[index])
            .collect();
        if pending.is_empty() {
            return limbs;
        }
        while let Some(index) = pending.pop_front() {
            for near in self.neighbors(index) {
                if !is_thick[near] && zones.of_pixel[near].is_some() {
                    is_thick[near] = true;
                    zones.of_pixel[near] = zones.of_pixel[index];
                    pending.push_back(near);
                }
            }
        }
        limbs
    }

    fn limbs(&self, zones: &Zones, is_thick: &[bool], smallest_limb: usize) -> Vec<usize> {
        const OPEN_SHARE: f32 = 0.35;
        let mut counts: HashMap<usize, (usize, usize, bool)> = HashMap::new();
        for (index, zone) in zones.of_pixel.iter().enumerate() {
            let Some(zone) = *zone else { continue };
            let entry = counts.entry(zone).or_insert((0, 0, false));
            entry.0 += 1;
            entry.2 |= is_thick[index];
            if self
                .neighbors(index)
                .any(|near| zones.of_pixel[near].is_none())
            {
                entry.1 += 1;
            }
        }
        counts
            .into_iter()
            .filter(|&(_, (area, open, thick))| {
                !thick && area >= smallest_limb && open as f32 >= area as f32 * OPEN_SHARE
            })
            .map(|(zone, _)| zone)
            .collect()
    }

    fn depths(&self, zones: &Zones) -> Vec<usize> {
        let mut depths = vec![0; self.pixels.len()];
        let mut pending = VecDeque::new();
        for index in 0..self.pixels.len() {
            if zones.of_pixel[index].is_none() {
                continue;
            }
            let same = self
                .neighbors(index)
                .filter(|&near| zones.of_pixel[near] == zones.of_pixel[index])
                .count();
            if same < 4 {
                depths[index] = 1;
                pending.push_back(index);
            }
        }
        while let Some(index) = pending.pop_front() {
            for near in self.neighbors(index) {
                if zones.of_pixel[near].is_some() && depths[near] == 0 {
                    depths[near] = depths[index] + 1;
                    pending.push_back(near);
                }
            }
        }
        depths
    }
}

pub(crate) fn is_shadow(first: Lab, second: Lab) -> bool {
    const PALE: f32 = 55.0;
    const COLORFUL: f32 = 20.0;
    const DEEPEST: f32 = 34.0;
    let (first_chroma, second_chroma) = (first.chroma(), second.chroma());
    let are_pale = first.l.min(second.l) > PALE && first_chroma.min(second_chroma) < COLORFUL;
    if are_pale && first_chroma.max(second_chroma) < COLORFUL * 1.3 {
        return true;
    }
    first_chroma.min(second_chroma) > COLORFUL
        && first.hue_gap(second) < 22.0
        && (first.l - second.l).abs() < DEEPEST
}
