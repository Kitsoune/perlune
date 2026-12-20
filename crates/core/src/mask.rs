use std::collections::VecDeque;
use std::io::Cursor;

use image::{GrayImage, ImageFormat, Luma, Rgba, RgbaImage};
use rayon::prelude::*;

use crate::color::{Lab, Rgb};

const HISTORY_LIMIT: usize = 60;
const TIDY_SHARE: f64 = 0.0005;
const TIDY_SMALLEST_LIMIT: f64 = 4.0;
const KEPT_ALPHA: u8 = 128;
const GRAY_KEPT: u8 = 255;
const GRAY_THRESHOLD: u8 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Keep,
    Remove,
}

impl Intent {
    fn keeps(self) -> bool {
        self == Self::Keep
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MaskError {
    #[error("the mask image cannot be processed: {0}")]
    Image(#[from] image::ImageError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    width: u32,
    height: u32,
    words: Vec<u64>,
}

impl Mask {
    pub fn all_kept(width: u32, height: u32) -> Self {
        let mut mask = Self::empty(width, height);
        mask.words.fill(u64::MAX);
        mask.clear_tail();
        mask
    }

    pub fn from_fn(width: u32, height: u32, mut keep: impl FnMut(u32, u32) -> bool) -> Self {
        let mut mask = Self::empty(width, height);
        for y in 0..height {
            for x in 0..width {
                if keep(x, y) {
                    mask.set_index(mask.index(x, y), true);
                }
            }
        }
        mask
    }

    pub fn from_alpha(image: &RgbaImage) -> Self {
        Self::from_fn(image.width(), image.height(), |x, y| {
            image.get_pixel(x, y)[3] >= KEPT_ALPHA
        })
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn is_kept(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height && self.value(self.index(x, y))
    }

    pub fn kept_count(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    pub fn keeps_everything(&self) -> bool {
        self.kept_count() == self.pixel_count()
    }

    pub fn bounds(&self) -> Option<(u32, u32, u32, u32)> {
        let kept = (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|&(x, y)| self.is_kept(x, y));
        let (min_x, min_y, max_x, max_y) = kept.fold(None, |bounds, (x, y)| match bounds {
            None => Some((x, y, x, y)),
            Some((a, b, c, d)) => Some((a.min(x), b.min(y), c.max(x), d.max(y))),
        })?;
        Some((min_x, min_y, max_x - min_x + 1, max_y - min_y + 1))
    }

    pub fn apply(&self, image: &mut RgbaImage) {
        if image.dimensions() != self.dimensions() {
            return;
        }
        for (index, pixel) in image.pixels_mut().enumerate() {
            if !self.value(index) {
                *pixel = Rgba([0, 0, 0, 0]);
            }
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, MaskError> {
        let gray = GrayImage::from_fn(self.width, self.height, |x, y| {
            Luma([if self.is_kept(x, y) { GRAY_KEPT } else { 0 }])
        });
        let mut bytes = Cursor::new(Vec::new());
        gray.write_to(&mut bytes, ImageFormat::Png)?;
        Ok(bytes.into_inner())
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, MaskError> {
        let gray = image::load_from_memory_with_format(bytes, ImageFormat::Png)?.into_luma8();
        Ok(Self::from_fn(gray.width(), gray.height(), |x, y| {
            gray.get_pixel(x, y)[0] >= GRAY_THRESHOLD
        }))
    }

    fn empty(width: u32, height: u32) -> Self {
        let pixels = width as usize * height as usize;
        Self {
            width,
            height,
            words: vec![0; pixels.div_ceil(64)],
        }
    }

    fn pixel_count(&self) -> usize {
        self.width as usize * self.height as usize
    }

    fn index(&self, x: u32, y: u32) -> usize {
        y as usize * self.width as usize + x as usize
    }

    fn value(&self, index: usize) -> bool {
        self.words[index / 64] >> (index % 64) & 1 == 1
    }

    fn set_index(&mut self, index: usize, keep: bool) {
        let bit = 1u64 << (index % 64);
        if keep {
            self.words[index / 64] |= bit;
        } else {
            self.words[index / 64] &= !bit;
        }
    }

    fn clear_tail(&mut self) {
        let used = self.pixel_count() % 64;
        if used != 0
            && let Some(last) = self.words.last_mut()
        {
            *last &= (1u64 << used) - 1;
        }
    }

    fn invert(&mut self) {
        self.words.iter_mut().for_each(|word| *word = !*word);
        self.clear_tail();
    }

    fn flip_all(&mut self, indices: &[u32]) {
        for &index in indices {
            let index = index as usize;
            self.set_index(index, !self.value(index));
        }
    }

    fn clamped_column(&self, value: f64) -> u32 {
        value.clamp(0.0, f64::from(self.width)) as u32
    }

    fn clamped_row(&self, value: f64) -> u32 {
        value.clamp(0.0, f64::from(self.height)) as u32
    }

    fn paint_capsule(&mut self, from: (f64, f64), to: (f64, f64), radius: f64, keep: bool) {
        let first_row = self.clamped_row((from.1.min(to.1) - radius).floor());
        let last_row = self.clamped_row((from.1.max(to.1) + radius).ceil());
        for y in first_row..last_row {
            let (first_column, last_column) = self.capsule_columns(from, to, radius, y);
            for x in first_column..last_column {
                let center = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                if distance_to_segment_squared(center, from, to) <= radius * radius {
                    self.set_index(self.index(x, y), keep);
                }
            }
        }
    }

    fn capsule_columns(
        &self,
        from: (f64, f64),
        to: (f64, f64),
        radius: f64,
        row: u32,
    ) -> (u32, u32) {
        let center_y = f64::from(row) + 0.5;
        let rise = to.1 - from.1;
        let (low, high) = if rise.abs() < 1e-9 {
            (0.0, 1.0)
        } else {
            let a = ((center_y - radius - from.1) / rise).clamp(0.0, 1.0);
            let b = ((center_y + radius - from.1) / rise).clamp(0.0, 1.0);
            (a.min(b), a.max(b))
        };
        let run = to.0 - from.0;
        let (x_low, x_high) = (from.0 + low * run, from.0 + high * run);
        (
            self.clamped_column((x_low.min(x_high) - radius).floor()),
            self.clamped_column((x_low.max(x_high) + radius).ceil()),
        )
    }

    fn paint_polygon(&mut self, points: &[(f64, f64)], keep: bool) {
        let (top, bottom) = points
            .iter()
            .fold((f64::MAX, f64::MIN), |(top, bottom), point| {
                (top.min(point.1), bottom.max(point.1))
            });
        let mut crossings = Vec::new();
        for y in self.clamped_row(top.floor())..self.clamped_row(bottom.ceil()) {
            polygon_crossings(points, f64::from(y) + 0.5, &mut crossings);
            for pair in crossings.as_chunks::<2>().0 {
                let start = self.clamped_column((pair[0] - 0.5).ceil());
                let end = self.clamped_column((pair[1] - 0.5).ceil());
                for x in start..end {
                    self.set_index(self.index(x, y), keep);
                }
            }
        }
    }

    fn regions_smaller_than(&self, kept: bool, limit: f64) -> Vec<u32> {
        let total = self.pixel_count();
        let mut visited = vec![false; total];
        let mut small = Vec::new();
        for start in 0..total {
            if visited[start] || self.value(start) != kept {
                continue;
            }
            let region =
                self.connected_region(start, &mut visited, |index| self.value(index) == kept);
            if region.len() < total && (region.len() as f64) < limit {
                small.extend(region);
            }
        }
        small
    }

    pub fn largest_piece(&self) -> Self {
        let mut visited = vec![false; self.pixel_count()];
        let mut largest = Vec::new();
        for start in 0..self.pixel_count() {
            if !visited[start] && self.value(start) {
                let piece = self.connected_region(start, &mut visited, |index| self.value(index));
                if piece.len() > largest.len() {
                    largest = piece;
                }
            }
        }
        let mut alone = Self::empty(self.width, self.height);
        for index in largest {
            alone.set_index(index as usize, true);
        }
        alone
    }

    fn connected_region(
        &self,
        start: usize,
        visited: &mut [bool],
        accepts: impl Fn(usize) -> bool,
    ) -> Vec<u32> {
        let width = self.width as usize;
        let height = self.height as usize;
        let mut region = Vec::new();
        let mut pending = vec![start];
        visited[start] = true;
        while let Some(index) = pending.pop() {
            region.push(index as u32);
            let (x, y) = (index % width, index / width);
            let neighbors = [
                (x > 0).then(|| index - 1),
                (x + 1 < width).then(|| index + 1),
                (y > 0).then(|| index - width),
                (y + 1 < height).then(|| index + width),
            ];
            for neighbor in neighbors.into_iter().flatten() {
                if !visited[neighbor] && accepts(neighbor) {
                    visited[neighbor] = true;
                    pending.push(neighbor);
                }
            }
        }
        region
    }
}

fn distance_to_segment_squared(point: (f64, f64), from: (f64, f64), to: (f64, f64)) -> f64 {
    let (run, rise) = (to.0 - from.0, to.1 - from.1);
    let length_squared = run * run + rise * rise;
    let along = if length_squared == 0.0 {
        0.0
    } else {
        (((point.0 - from.0) * run + (point.1 - from.1) * rise) / length_squared).clamp(0.0, 1.0)
    };
    let (nearest_x, nearest_y) = (from.0 + along * run, from.1 + along * rise);
    (point.0 - nearest_x).powi(2) + (point.1 - nearest_y).powi(2)
}

fn polygon_crossings(points: &[(f64, f64)], row_center: f64, crossings: &mut Vec<f64>) {
    crossings.clear();
    for (index, &start) in points.iter().enumerate() {
        let end = points[(index + 1) % points.len()];
        if (start.1 <= row_center) != (end.1 <= row_center) {
            let progress = (row_center - start.1) / (end.1 - start.1);
            crossings.push(start.0 + progress * (end.0 - start.0));
        }
    }
    crossings.sort_by(f64::total_cmp);
}

fn finite_point(point: (f32, f32)) -> Option<(f64, f64)> {
    (point.0.is_finite() && point.1.is_finite()).then(|| (f64::from(point.0), f64::from(point.1)))
}

pub struct ColorMap {
    width: u32,
    height: u32,
    labs: Vec<Lab>,
}

impl ColorMap {
    pub fn new(image: &RgbaImage) -> Self {
        let labs = image
            .as_raw()
            .par_chunks_exact(4)
            .map(|pixel| Rgb::new(pixel[0], pixel[1], pixel[2]).to_lab())
            .collect();
        Self {
            width: image.width(),
            height: image.height(),
            labs,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MaskEditor {
    mask: Mask,
    undo_steps: VecDeque<Vec<u64>>,
    redo_steps: Vec<Vec<u64>>,
    stroke_start: Option<Vec<u64>>,
    revision: u64,
}

impl MaskEditor {
    pub fn new(mask: Mask) -> Self {
        Self {
            mask,
            undo_steps: VecDeque::new(),
            redo_steps: Vec::new(),
            stroke_start: None,
            revision: 0,
        }
    }

    pub fn mask(&self) -> &Mask {
        &self.mask
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_steps.is_empty() || self.stroke_changed()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_steps.is_empty()
    }

    pub fn undo(&mut self) {
        self.end_stroke();
        let Some(previous) = self.undo_steps.pop_back() else {
            return;
        };
        let current = std::mem::replace(&mut self.mask.words, previous);
        self.redo_steps.push(current);
        self.revision += 1;
    }

    pub fn redo(&mut self) {
        self.end_stroke();
        let Some(next) = self.redo_steps.pop() else {
            return;
        };
        let current = std::mem::replace(&mut self.mask.words, next);
        self.push_undo_step(current);
        self.revision += 1;
    }

    pub fn begin_stroke(&mut self) {
        if self.stroke_start.is_none() {
            self.stroke_start = Some(self.mask.words.clone());
        }
    }

    pub fn end_stroke(&mut self) {
        if let Some(start) = self.stroke_start.take()
            && start != self.mask.words
        {
            self.push_undo_step(start);
        }
    }

    pub fn brush(&mut self, from: (f32, f32), to: (f32, f32), radius: f32, intent: Intent) {
        let (Some(from), Some(to)) = (finite_point(from), finite_point(to)) else {
            return;
        };
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let radius = f64::from(radius);
        self.change(|mask| mask.paint_capsule(from, to, radius, intent.keeps()));
    }

    pub fn lasso(&mut self, points: &[(f32, f32)], intent: Intent) {
        let points: Vec<(f64, f64)> = points.iter().filter_map(|&p| finite_point(p)).collect();
        if points.len() < 3 {
            return;
        }
        self.change(|mask| mask.paint_polygon(&points, intent.keeps()));
    }

    pub fn similar_area(
        &mut self,
        colors: &ColorMap,
        start: (u32, u32),
        tolerance: f32,
        connected: bool,
        intent: Intent,
    ) {
        let (width, height) = self.mask.dimensions();
        if (colors.width, colors.height) != (width, height)
            || tolerance.is_nan()
            || start.0 >= width
            || start.1 >= height
        {
            return;
        }
        let start_index = self.mask.index(start.0, start.1);
        let reference = colors.labs[start_index];
        let limit = tolerance.max(0.0).powi(2);
        let matches = |index: usize| colors.labs[index].distance_squared(reference) <= limit;
        let selected: Vec<u32> = if connected {
            let mut visited = vec![false; self.mask.pixel_count()];
            self.mask
                .connected_region(start_index, &mut visited, matches)
        } else {
            (0..self.mask.pixel_count())
                .filter(|&index| matches(index))
                .map(|index| index as u32)
                .collect()
        };
        let keep = intent.keeps();
        self.change(|mask| {
            selected
                .iter()
                .for_each(|&index| mask.set_index(index as usize, keep))
        });
    }

    pub fn invert(&mut self) {
        self.change(Mask::invert);
    }

    pub fn replace(&mut self, mask: Mask) {
        if mask.dimensions() == self.mask.dimensions() {
            self.change(|current| current.words = mask.words);
        }
    }

    pub fn tidy(&mut self) {
        let limit = (self.mask.pixel_count() as f64 * TIDY_SHARE).max(TIDY_SMALLEST_LIMIT);
        self.change(|mask| {
            for kept in [true, false] {
                let small = mask.regions_smaller_than(kept, limit);
                mask.flip_all(&small);
            }
        });
    }

    fn stroke_changed(&self) -> bool {
        self.stroke_start
            .as_ref()
            .is_some_and(|start| *start != self.mask.words)
    }

    fn change(&mut self, edit: impl FnOnce(&mut Mask)) {
        let before = self.mask.words.clone();
        edit(&mut self.mask);
        if before == self.mask.words {
            return;
        }
        self.revision += 1;
        self.redo_steps.clear();
        if self.stroke_start.is_none() {
            self.push_undo_step(before);
        }
    }

    fn push_undo_step(&mut self, words: Vec<u64>) {
        self.undo_steps.push_back(words);
        if self.undo_steps.len() > HISTORY_LIMIT {
            self.undo_steps.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn editor(width: u32, height: u32) -> MaskEditor {
        MaskEditor::new(Mask::all_kept(width, height))
    }

    fn removed_count(mask: &Mask) -> usize {
        let (width, height) = mask.dimensions();
        width as usize * height as usize - mask.kept_count()
    }

    fn solid(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba(color))
    }

    fn two_red_squares() -> RgbaImage {
        RgbaImage::from_fn(40, 20, |x, y| {
            let inside = (2..12).contains(&y) && ((2..12).contains(&x) || (24..34).contains(&x));
            if inside {
                Rgba([200, 20, 20, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        })
    }

    fn star(center: f32, radius: f32) -> Vec<(f32, f32)> {
        [0, 2, 4, 1, 3]
            .iter()
            .map(|&tip| {
                let angle = -std::f32::consts::FRAC_PI_2 + tip as f32 * std::f32::consts::TAU / 5.0;
                (center + radius * angle.cos(), center + radius * angle.sin())
            })
            .collect()
    }

    fn history_bytes(editor: &MaskEditor) -> usize {
        let steps = editor.undo_steps.iter().chain(editor.redo_steps.iter());
        steps.map(|words| words.len() * 8).sum()
    }

    #[test]
    fn constructors_report_counts_and_dimensions() {
        let mask = Mask::all_kept(13, 7);
        assert_eq!(mask.dimensions(), (13, 7));
        assert_eq!(mask.kept_count(), 91);
        assert!(mask.keeps_everything());
        let half = Mask::from_fn(10, 10, |x, _| x < 5);
        assert_eq!(half.kept_count(), 50);
        assert!(!half.keeps_everything());
        assert!(half.is_kept(4, 9) && !half.is_kept(5, 0));
    }

    #[test]
    fn from_alpha_and_apply_follow_the_mask() {
        let mut image =
            RgbaImage::from_fn(4, 1, |x, _| Rgba([9, 9, 9, [0, 127, 128, 255][x as usize]]));
        let mask = Mask::from_alpha(&image);
        assert_eq!(
            (0..4).map(|x| mask.is_kept(x, 0)).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        image.put_pixel(0, 0, Rgba([5, 6, 7, 255]));
        mask.apply(&mut image);
        assert_eq!(*image.get_pixel(0, 0), Rgba([0, 0, 0, 0]));
        assert_eq!(*image.get_pixel(3, 0), Rgba([9, 9, 9, 255]));
        let mut other = solid(2, 2, [1, 2, 3, 255]);
        mask.apply(&mut other);
        assert_eq!(other, solid(2, 2, [1, 2, 3, 255]));
    }

    #[test]
    fn only_the_largest_piece_is_isolated() {
        let mask = Mask::from_fn(40, 20, |x, y| y > 2 && (x < 10 || (20..35).contains(&x)));
        let piece = mask.largest_piece();
        assert_eq!(piece.kept_count(), 15 * 17);
        assert!(piece.is_kept(25, 10) && !piece.is_kept(5, 10));
        assert_eq!(
            Mask::from_fn(8, 8, |_, _| false)
                .largest_piece()
                .kept_count(),
            0
        );
    }

    #[test]
    fn bounds_cover_exactly_the_kept_pixels() {
        assert_eq!(Mask::all_kept(9, 5).bounds(), Some((0, 0, 9, 5)));
        assert_eq!(Mask::from_fn(9, 5, |_, _| false).bounds(), None);
        let spots = Mask::from_fn(20, 20, |x, y| (x, y) == (3, 4) || (x, y) == (12, 15));
        assert_eq!(spots.bounds(), Some((3, 4, 10, 12)));
    }

    #[test]
    fn free_lasso_removes_the_inside_of_a_polygon() {
        let mut editor = editor(30, 30);
        let square = [(5.0, 5.0), (25.0, 5.0), (25.0, 25.0), (5.0, 25.0)];
        editor.lasso(&square, Intent::Remove);
        assert_eq!(removed_count(editor.mask()), 400);
        assert!(!editor.mask().is_kept(5, 5) && !editor.mask().is_kept(24, 24));
        assert!(editor.mask().is_kept(4, 5) && editor.mask().is_kept(25, 25));
        editor.lasso(&[(0.0, 0.0), (30.0, 0.0), (30.0, 30.0)], Intent::Keep);
        assert!(editor.mask().is_kept(25, 5));
    }

    #[test]
    fn lasso_follows_the_even_odd_rule_on_a_self_crossing_polygon() {
        let mut editor = editor(120, 120);
        editor.lasso(&star(60.0, 50.0), Intent::Remove);
        assert!(!editor.mask().is_kept(60, 18));
        assert!(editor.mask().is_kept(60, 60));
        assert!(!editor.mask().is_kept(60, 40));
    }

    #[test]
    fn lasso_needs_three_points() {
        let mut editor = editor(10, 10);
        editor.lasso(&[(1.0, 1.0), (8.0, 8.0)], Intent::Remove);
        editor.lasso(&[], Intent::Remove);
        assert!(!editor.can_undo());
        assert_eq!(editor.revision(), 0);
    }

    #[test]
    fn brush_stays_continuous_on_a_fast_diagonal() {
        let mut editor = editor(200, 160);
        editor.brush((5.0, 5.0), (190.0, 150.0), 2.0, Intent::Remove);
        let mask = editor.mask();
        let mut visited = vec![false; 200 * 160];
        let mut pending = vec![(5u32, 5u32)];
        let mut reached = 0;
        while let Some((x, y)) = pending.pop() {
            if x >= 200 || y >= 160 || visited[(y * 200 + x) as usize] || mask.is_kept(x, y) {
                continue;
            }
            visited[(y * 200 + x) as usize] = true;
            reached += 1;
            pending.extend([
                (x + 1, y),
                (x.wrapping_sub(1), y),
                (x, y + 1),
                (x, y.wrapping_sub(1)),
            ]);
        }
        assert_eq!(reached, removed_count(mask));
        for step in 0..=1000 {
            let along = step as f32 / 1000.0;
            let (x, y) = (5.0 + 185.0 * along, 5.0 + 145.0 * along);
            assert!(!mask.is_kept(x as u32, y as u32), "gap at {x},{y}");
        }
        assert!(mask.is_kept(100, 20) && mask.is_kept(20, 100));
        let length = 185.0_f32.hypot(145.0);
        let expected = 4.0 * length + std::f32::consts::PI * 4.0;
        assert!((removed_count(mask) as f32 - expected).abs() < expected * 0.1);
    }

    #[test]
    fn brush_touches_only_pixels_near_the_segment_and_eraser_restores() {
        let mut editor = editor(60, 60);
        editor.brush((30.0, 30.0), (30.0, 30.0), 5.0, Intent::Remove);
        let mask = editor.mask();
        assert!(!mask.is_kept(30, 30) && mask.is_kept(36, 30) && mask.is_kept(30, 24));
        editor.brush((30.0, 30.0), (30.0, 30.0), 50.0, Intent::Keep);
        assert!(editor.mask().keeps_everything());
    }

    #[test]
    fn wand_connected_selects_one_area_and_global_selects_both() {
        let colors = ColorMap::new(&two_red_squares());
        let mut connected = editor(40, 20);
        connected.similar_area(&colors, (5, 5), 10.0, true, Intent::Remove);
        assert_eq!(removed_count(connected.mask()), 100);
        assert!(!connected.mask().is_kept(2, 2) && connected.mask().is_kept(26, 5));
        let mut global = editor(40, 20);
        global.similar_area(&colors, (5, 5), 10.0, false, Intent::Remove);
        assert_eq!(removed_count(global.mask()), 200);
        assert!(!global.mask().is_kept(26, 5));
    }

    #[test]
    fn wand_tolerance_limits() {
        let image = RgbaImage::from_fn(4, 1, |x, _| Rgba([100 + 10 * x as u8, 100, 100, 255]));
        let colors = ColorMap::new(&image);
        let lab = |x: u32| Rgb::new(100 + 10 * x as u8, 100, 100).to_lab();
        let distance = lab(0).distance_squared(lab(2)).sqrt();
        let removed = |tolerance: f32| {
            let mut editor = editor(4, 1);
            editor.similar_area(&colors, (0, 0), tolerance, true, Intent::Remove);
            removed_count(editor.mask())
        };
        assert_eq!(removed(0.0), 1);
        assert_eq!(removed(-5.0), 1);
        assert_eq!(removed(distance + 0.01), 3);
        assert_eq!(removed(distance - 0.01), 2);
        assert_eq!(removed(10_000.0), 4);
        assert_eq!(removed(f32::INFINITY), 4);
        assert_eq!(removed(f32::NAN), 0);
    }

    #[test]
    fn wand_ignores_bad_starts_and_mismatched_colors() {
        let colors = ColorMap::new(&solid(10, 10, [1, 2, 3, 255]));
        let mut editor = editor(10, 10);
        editor.similar_area(&colors, (10, 0), 50.0, true, Intent::Remove);
        editor.similar_area(&colors, (0, u32::MAX), 50.0, false, Intent::Remove);
        let mut wrong_size = MaskEditor::new(Mask::all_kept(5, 5));
        wrong_size.similar_area(&colors, (1, 1), 50.0, true, Intent::Remove);
        assert_eq!(editor.revision() + wrong_size.revision(), 0);
    }

    #[test]
    fn tools_chain_and_history_walks_back_and_forth_identically() {
        let colors = ColorMap::new(&two_red_squares());
        let mut editor = editor(40, 20);
        let mut states = vec![editor.mask().clone()];
        editor.similar_area(&colors, (5, 5), 10.0, true, Intent::Remove);
        states.push(editor.mask().clone());
        editor.begin_stroke();
        editor.brush((20.0, 3.0), (20.0, 16.0), 2.0, Intent::Remove);
        editor.brush((20.0, 16.0), (38.0, 16.0), 2.0, Intent::Remove);
        editor.end_stroke();
        states.push(editor.mask().clone());
        let strip = [(0.0, 0.0), (15.0, 0.0), (15.0, 20.0), (0.0, 20.0)];
        editor.lasso(&strip, Intent::Keep);
        states.push(editor.mask().clone());
        editor.lasso(&[(14.0, 0.0), (30.0, 0.0), (30.0, 20.0)], Intent::Remove);
        states.push(editor.mask().clone());
        editor.invert();
        states.push(editor.mask().clone());
        for pair in states.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
        for expected in states.iter().rev().skip(1) {
            editor.undo();
            assert_eq!(editor.mask(), expected);
        }
        assert!(!editor.can_undo() && editor.can_redo());
        for expected in states.iter().skip(1) {
            editor.redo();
            assert_eq!(editor.mask(), expected);
        }
        assert!(!editor.can_redo());
    }

    #[test]
    fn unchanged_operations_leave_no_history() {
        let mut editor = editor(20, 20);
        editor.brush((5.0, 5.0), (8.0, 8.0), 2.0, Intent::Keep);
        editor.lasso(&[(1.0, 1.0), (5.0, 1.0), (5.0, 5.0)], Intent::Keep);
        editor.replace(Mask::all_kept(20, 20));
        editor.tidy();
        assert!(!editor.can_undo());
        assert_eq!(editor.revision(), 0);
        editor.brush((5.0, 5.0), (8.0, 8.0), 2.0, Intent::Remove);
        assert_eq!(editor.revision(), 1);
        editor.brush((5.0, 5.0), (8.0, 8.0), 2.0, Intent::Remove);
        assert_eq!(editor.revision(), 1);
        editor.undo();
        assert_eq!(editor.revision(), 2);
        editor.undo();
        assert_eq!(editor.revision(), 2);
    }

    #[test]
    fn a_new_change_clears_redo() {
        let mut editor = editor(20, 20);
        editor.brush((5.0, 5.0), (8.0, 8.0), 2.0, Intent::Remove);
        editor.undo();
        assert!(editor.can_redo());
        editor.brush((15.0, 15.0), (15.0, 15.0), 2.0, Intent::Remove);
        assert!(!editor.can_redo());
    }

    #[test]
    fn a_stroke_is_one_undo_step_and_undo_closes_it() {
        let mut editor = editor(50, 50);
        editor.begin_stroke();
        for step in 0..10 {
            let x = 5.0 + step as f32 * 4.0;
            editor.brush((x, 10.0), (x + 4.0, 10.0), 2.0, Intent::Remove);
        }
        editor.end_stroke();
        editor.undo();
        assert!(editor.mask().keeps_everything() && !editor.can_undo());
        editor.redo();
        assert!(!editor.mask().keeps_everything());
        editor.begin_stroke();
        editor.brush((5.0, 30.0), (40.0, 30.0), 2.0, Intent::Remove);
        assert!(editor.can_undo());
        editor.undo();
        assert!(editor.mask().is_kept(20, 30) && !editor.mask().is_kept(20, 10));
        editor.begin_stroke();
        editor.end_stroke();
        assert!(editor.can_undo());
    }

    #[test]
    fn history_keeps_sixty_steps_in_little_memory() {
        let mut editor = editor(1600, 1600);
        for step in 0..70 {
            let y = 10.0 + step as f32 * 20.0;
            editor.brush((10.0, y), (1500.0, y), 3.0, Intent::Remove);
        }
        let bytes = history_bytes(&editor);
        println!("history of 60 steps on 1600 x 1600: {} KiB", bytes / 1024);
        assert!(bytes < 30_000_000);
        let mut undone = 0;
        while editor.can_undo() {
            editor.undo();
            undone += 1;
        }
        assert_eq!(undone, 60);
        assert!(!editor.mask().is_kept(500, 10 + 20 * 9));
        assert!(editor.mask().is_kept(500, 10 + 20 * 10));
    }

    #[test]
    fn invert_and_replace_are_undoable() {
        let mut editor = editor(8, 8);
        editor.invert();
        assert_eq!(editor.mask().kept_count(), 0);
        editor.invert();
        assert!(editor.mask().keeps_everything());
        editor.replace(Mask::from_fn(8, 8, |x, _| x == 0));
        assert_eq!(editor.mask().kept_count(), 8);
        editor.replace(Mask::all_kept(9, 9));
        assert_eq!(editor.mask().kept_count(), 8);
        editor.undo();
        assert!(editor.mask().keeps_everything());
    }

    #[test]
    fn tidy_keeps_large_areas_and_removes_specks_and_holes() {
        let mut editor = MaskEditor::new(Mask::from_fn(100, 100, |x, y| {
            let large = (10..60).contains(&x) && (10..60).contains(&y);
            let speck = (80..82).contains(&x) && (80..82).contains(&y);
            let hole = (30..32).contains(&x) && (30..32).contains(&y);
            (large || speck) && !hole
        }));
        editor.tidy();
        let mask = editor.mask();
        assert!(!mask.is_kept(80, 80) && !mask.is_kept(81, 81));
        assert!(mask.is_kept(30, 30) && mask.is_kept(31, 31));
        assert_eq!(mask.kept_count(), 2500);
        assert!(!mask.is_kept(5, 5) && mask.is_kept(40, 40));
        editor.undo();
        assert!(editor.mask().is_kept(80, 80) && !editor.mask().is_kept(30, 30));
    }

    #[test]
    fn tidy_never_erases_a_picture_made_of_a_single_region() {
        let mut tiny = MaskEditor::new(Mask::all_kept(1, 1));
        tiny.tidy();
        assert!(tiny.mask().keeps_everything() && !tiny.can_undo());
        let mut empty = MaskEditor::new(Mask::from_fn(2, 2, |_, _| false));
        empty.tidy();
        assert_eq!(empty.mask().kept_count(), 0);
    }

    #[test]
    fn encode_and_decode_round_trip() {
        let mask = Mask::from_fn(37, 19, |x, y| (x * 7 + y * 3) % 5 < 2);
        let decoded = Mask::decode(&mask.encode().unwrap()).unwrap();
        assert_eq!(decoded, mask);
        let everything = Mask::all_kept(65, 3);
        assert_eq!(
            Mask::decode(&everything.encode().unwrap()).unwrap(),
            everything
        );
    }

    #[test]
    fn decode_rejects_damaged_bytes() {
        let bytes = Mask::all_kept(30, 30).encode().unwrap();
        assert!(Mask::decode(b"").is_err());
        assert!(Mask::decode(b"not a png at all").is_err());
        assert!(Mask::decode(&bytes[..bytes.len() / 2]).is_err());
        let mut damaged = bytes.clone();
        damaged[..8].fill(0);
        assert!(Mask::decode(&damaged).is_err());
    }

    #[test]
    fn everything_outside_the_image_is_safe() {
        let mut editor = editor(20, 20);
        let mask = editor.mask().clone();
        assert!(!mask.is_kept(20, 0) && !mask.is_kept(0, 20) && !mask.is_kept(u32::MAX, u32::MAX));
        editor.brush((-100.0, -100.0), (-50.0, -20.0), 5.0, Intent::Remove);
        editor.brush((500.0, 500.0), (900.0, 40.0), 5.0, Intent::Remove);
        editor.brush((1e30, 1e30), (-1e30, 1e30), 1e30, Intent::Keep);
        let before = [(-50.0, -50.0), (-10.0, -50.0), (-10.0, -10.0)];
        editor.lasso(&before, Intent::Remove);
        let after = [(100.0, 100.0), (200.0, 100.0), (200.0, 200.0)];
        editor.lasso(&after, Intent::Remove);
        assert_eq!(editor.revision(), 0);
        assert_eq!(editor.mask(), &mask);
    }

    #[test]
    fn non_finite_input_is_ignored() {
        let mut editor = editor(20, 20);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            editor.brush((bad, 5.0), (5.0, 5.0), 3.0, Intent::Remove);
            editor.brush((5.0, 5.0), (5.0, bad), 3.0, Intent::Remove);
            editor.brush((5.0, 5.0), (8.0, 8.0), bad, Intent::Remove);
            editor.lasso(&[(bad, 1.0), (15.0, 1.0), (15.0, 15.0)], Intent::Remove);
        }
        editor.brush((5.0, 5.0), (8.0, 8.0), 0.0, Intent::Remove);
        editor.brush((5.0, 5.0), (8.0, 8.0), -3.0, Intent::Remove);
        assert_eq!(editor.revision(), 0);
        let square = [(f32::NAN, 0.0), (2.0, 2.0), (12.0, 2.0), (12.0, 12.0)];
        editor.lasso(&square, Intent::Remove);
        assert!(!editor.mask().is_kept(8, 5));
    }

    #[test]
    fn tools_are_fast_enough_on_a_large_photo() {
        let image = RgbaImage::from_fn(1600, 1200, |x, y| {
            let band = ((x / 200 + y / 150) % 2) as u8;
            Rgba([60 + 120 * band, (x % 40) as u8, 90, 255])
        });
        let colors = ColorMap::new(&image);
        let mut editor = editor(1600, 1200);
        let measure = |label: &str, limit_ms: u128, action: &mut dyn FnMut()| {
            let started = Instant::now();
            action();
            let elapsed = started.elapsed();
            println!("{label}: {elapsed:?}");
            assert!(elapsed.as_millis() < limit_ms, "{label} took {elapsed:?}");
        };
        measure("brush stroke of 200 segments", 1500, &mut || {
            editor.begin_stroke();
            for step in 0..200 {
                let x = 50.0 + step as f32 * 7.0;
                let y = 100.0 + step as f32;
                editor.brush((x, y), (x + 7.0, y + 1.0), 25.0, Intent::Remove);
            }
            editor.end_stroke();
        });
        measure("lasso of 200 points", 1500, &mut || {
            let circle: Vec<(f32, f32)> = (0..200)
                .map(|step| {
                    let angle = step as f32 * std::f32::consts::TAU / 200.0;
                    (800.0 + 700.0 * angle.cos(), 600.0 + 500.0 * angle.sin())
                })
                .collect();
            editor.lasso(&circle, Intent::Keep);
        });
        measure("similar_area connected", 1500, &mut || {
            editor.similar_area(&colors, (10, 10), 25.0, true, Intent::Remove);
        });
        measure("similar_area global", 1500, &mut || {
            editor.similar_area(&colors, (500, 500), 25.0, false, Intent::Keep);
        });
        measure("undo", 500, &mut || editor.undo());
    }
}
