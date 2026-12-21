use std::collections::HashMap;

use image::RgbaImage;

use super::face::{Face, Mark, Marks};
use super::labels::{Label, LabelMap, LabelOptions, Pieces, Region};
use super::layout::Layout;
use crate::color::{Lab, delta_e};
use crate::pattern::Slot;
use crate::weave::{Cell, Grid};

const ROUNDS: usize = 10;
const PHASES: [f32; 5] = [0.0, -0.25, 0.25, -0.5, 0.5];
const CLEAR_WIN: f32 = 0.6;
const LARGEST_SINGLE_EYE: f32 = 1.4;
const LARGEST_PINNED_EYE: f32 = 4.0;
const EDGE_COVERAGE: f32 = 0.97;
const MISSING_COLOR: f32 = 12.0;
const STRADDLE_SHARE: f32 = 0.2;

#[derive(Clone, Copy, Debug)]
pub(super) struct Approach {
    pub labels: LabelOptions,
    pub proportions: f32,
    pub symmetry: bool,
    pub detail: f32,
    pub flatness: f32,
    pub occupancy: f32,
    pub smallest_patch: usize,
}

pub(super) struct Miniature {
    pub slots: Vec<Option<Slot>>,
    pub beads: Vec<usize>,
    pub color_gap: f32,
    pub gaps: Vec<usize>,
}

struct Votes {
    shares: Vec<f32>,
    coverage: f32,
}

struct Feature {
    label: Label,
    center: Cell,
    size: f32,
    salience: f32,
}

struct Scene<'a> {
    map: &'a LabelMap,
    layout: &'a Layout,
    grid: &'a Grid,
    cells: Vec<Cell>,
    regions: Vec<Region>,
    face: Option<Face>,
    eyes: Vec<(usize, Label)>,
}

pub(super) fn miniature(
    image: &RgbaImage,
    grid: &Grid,
    candidates: &[Lab],
    approach: &Approach,
) -> Option<Miniature> {
    let labels = LabelOptions {
        columns: grid.columns(),
        ..approach.labels
    };
    let mut map = LabelMap::new(image, candidates, &labels)?;
    let subject = map.labels.iter().flatten().count() as f32;
    let share = subject / map.labels.len() as f32;
    let bead_area = subject / (grid.len() as f32 * share).max(1.0);
    let mut regions = map.regions();
    let mut face = (approach.detail > 0.0)
        .then(|| Face::find(&map, &regions, bead_area))
        .flatten();
    let marks = face
        .filter(|face| face.eye_area < bead_area * LARGEST_SINGLE_EYE)
        .map(|face| face.marks(&map, bead_area))
        .unwrap_or_default();
    let missing: Vec<Lab> = marks
        .colors()
        .into_iter()
        .filter(|&color| {
            delta_e(color, map.colors[usize::from(map.nearest(color))]) > MISSING_COLOR
        })
        .collect();
    if !missing.is_empty() {
        map.paint(candidates, &labels, &missing)?;
        regions = map.regions();
        face = Face::find(&map, &regions, bead_area);
    }
    let layout = Layout::new(&map, approach.proportions, approach.symmetry, face.as_ref());
    let mut scene = Scene {
        map: &map,
        layout: &layout,
        grid,
        cells: grid.cells().collect(),
        regions,
        face,
        eyes: Vec::new(),
    };
    if face.is_some_and(|face| face.eye_area < bead_area * LARGEST_PINNED_EYE) {
        scene.eyes = scene.eye_cells();
        let drawn = scene.mark_cells(&marks);
        scene.eyes.extend(drawn);
    }
    let (votes, phase) = scene.best_votes();
    let mut occupied = scene.silhouette(&votes, approach.occupancy);
    let mut pins = scene.pin_features(&votes, &occupied, approach.detail);
    if approach.detail > 0.0 {
        for (index, label) in scene.limb_cells(phase) {
            if !occupied[index] {
                occupied[index] = true;
                pins[index] = Some(label);
            }
        }
    }
    let mut slots = scene.assign(&votes, &occupied, &pins, approach);
    scene.merge_small_patches(&mut slots, &pins, approach.smallest_patch);
    scene.blend_stray_shades(&mut slots, &pins);
    let gaps = if approach.detail > 0.0 {
        scene.keep_pieces_apart(&mut slots, &votes, &pins, phase)
    } else {
        Vec::new()
    };
    scene.mirror_face(&mut slots, &votes, &pins);
    let color_gap = scene.color_gap(&votes, &slots);
    Some(Miniature {
        slots,
        color_gap,
        beads: map.beads,
        gaps,
    })
}

impl Scene<'_> {
    fn best_votes(&self) -> (Vec<Votes>, (f32, f32)) {
        let across: &[f32] = if self.layout.mirror.is_some() {
            &PHASES[..1]
        } else {
            &PHASES
        };
        let mut best: Option<(f32, Vec<Votes>, (f32, f32))> = None;
        for &phase_y in &PHASES {
            for &phase_x in across {
                let votes = self.votes(phase_x, phase_y);
                let penalty = (phase_x.abs() + phase_y.abs()) * 0.02;
                let clarity = self.clarity(&votes) - penalty;
                if best.as_ref().is_none_or(|(known, _, _)| clarity > *known) {
                    best = Some((clarity, votes, (phase_x, phase_y)));
                }
            }
        }
        let (_, votes, phase) = best.unwrap_or_default();
        if self.layout.mirror.is_some() {
            (self.balance(&votes), phase)
        } else {
            (votes, phase)
        }
    }

    fn votes(&self, phase_x: f32, phase_y: f32) -> Vec<Votes> {
        let (width_mm, height_mm) = self.grid.size_mm();
        let (column_pitch, row_pitch) = self.grid.pitch_mm();
        let (shift_x, shift_y) = (phase_x * column_pitch, phase_y * row_pitch);
        self.cells
            .iter()
            .map(|&cell| {
                let bead = self.grid.bead_rect_mm(cell);
                let across = |x: f32| self.layout.across.to_source((x + shift_x) / width_mm);
                let down = |y: f32| self.layout.down.to_source((y + shift_y) / height_mm);
                self.count(
                    (across(bead.x), across(bead.x + bead.width)),
                    (down(bead.y), down(bead.y + bead.height)),
                )
            })
            .collect()
    }

    fn count(&self, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Votes {
        let range = |from: f32, to: f32| {
            let first = from.round() as isize;
            first..(to.round() as isize).max(first + 1)
        };
        let mut shares = vec![0.0; self.map.colors.len()];
        let (mut visible, mut total) = (0.0, 0.0);
        for y in range(top, bottom) {
            for x in range(left, right) {
                total += 1.0;
                if let Some(label) = self.map.at(x, y) {
                    shares[usize::from(label)] += 1.0;
                    visible += 1.0;
                }
            }
        }
        if visible > 0.0 {
            for share in &mut shares {
                *share /= visible;
            }
        }
        Votes {
            shares,
            coverage: visible / total,
        }
    }

    fn footprint(&self, cell: Cell, (phase_x, phase_y): (f32, f32)) -> [std::ops::Range<isize>; 2] {
        let (width_mm, height_mm) = self.grid.size_mm();
        let (column_pitch, row_pitch) = self.grid.pitch_mm();
        let (shift_x, shift_y) = (phase_x * column_pitch, phase_y * row_pitch);
        let bead = self.grid.bead_rect_mm(cell);
        let across = |x: f32| self.layout.across.to_source((x + shift_x) / width_mm);
        let down = |y: f32| self.layout.down.to_source((y + shift_y) / height_mm);
        let range = |from: f32, to: f32| {
            let first = from.round() as isize;
            first..(to.round() as isize).max(first + 1)
        };
        [
            range(across(bead.x), across(bead.x + bead.width)),
            range(down(bead.y), down(bead.y + bead.height)),
        ]
    }

    fn main_pieces(&self, pieces: &Pieces, phase: (f32, f32)) -> Vec<(Option<u32>, Option<u32>)> {
        self.cells
            .iter()
            .map(|&cell| {
                let [columns, rows] = self.footprint(cell, phase);
                let mut counts: HashMap<u32, usize> = HashMap::new();
                for y in rows {
                    for x in columns.clone() {
                        let inside = (0..self.map.width as isize).contains(&x)
                            && (0..self.map.height as isize).contains(&y);
                        if !inside {
                            continue;
                        }
                        if let Some(piece) =
                            pieces.of_pixel[y as usize * self.map.width + x as usize]
                        {
                            *counts.entry(piece).or_default() += 1;
                        }
                    }
                }
                let total: usize = counts.values().sum();
                let mut ranked: Vec<(u32, usize)> = counts.into_iter().collect();
                ranked.sort_by_key(|&(piece, count)| (std::cmp::Reverse(count), piece));
                let second = ranked
                    .get(1)
                    .filter(|&&(_, count)| count as f32 >= total as f32 * STRADDLE_SHARE)
                    .map(|&(piece, _)| piece);
                (ranked.first().map(|&(piece, _)| piece), second)
            })
            .collect()
    }

    fn limb_cells(&self, phase: (f32, f32)) -> Vec<(usize, Label)> {
        const SMALLEST_SHARE: f32 = 0.05;
        if !self.map.limbs.contains(&true) {
            return Vec::new();
        }
        self.cells
            .iter()
            .enumerate()
            .filter_map(|(index, &cell)| {
                let [columns, rows] = self.footprint(cell, phase);
                let (mut total, mut limb) = (0, None);
                let mut count = 0;
                for y in rows {
                    for x in columns.clone() {
                        let inside = (0..self.map.width as isize).contains(&x)
                            && (0..self.map.height as isize).contains(&y);
                        total += 1;
                        if !inside {
                            continue;
                        }
                        let pixel = y as usize * self.map.width + x as usize;
                        if self.map.limbs[pixel] {
                            count += 1;
                            limb = self.map.labels[pixel];
                        }
                    }
                }
                let label = limb?;
                (count as f32 >= total as f32 * SMALLEST_SHARE).then_some((index, label))
            })
            .collect()
    }

    fn keep_pieces_apart(
        &self,
        slots: &mut [Option<Slot>],
        votes: &[Votes],
        pins: &[Option<Label>],
        phase: (f32, f32),
    ) -> Vec<usize> {
        let pieces = self.map.pieces();
        let found = self.main_pieces(&pieces, phase);
        let main: Vec<Option<u32>> = found.iter().map(|&(first, _)| first).collect();
        let same_label = |a: u32, b: u32| {
            let label_of = |piece: u32| {
                pieces
                    .of_pixel
                    .iter()
                    .position(|&known| known == Some(piece))
                    .and_then(|index| self.map.labels[index])
            };
            label_of(a) == label_of(b)
        };
        let mut cleared: Vec<usize> = found
            .iter()
            .enumerate()
            .filter(|&(index, &(first, second))| {
                let (Some(first), Some(second)) = (first, second) else {
                    return false;
                };
                votes[index].coverage < EDGE_COVERAGE
                    && pins[index].is_none()
                    && !pieces.touch(first, second)
                    && same_label(first, second)
            })
            .map(|(index, _)| index)
            .collect();
        for (index, &cell) in self.cells.iter().enumerate() {
            for near in self.neighbor_indices(cell).filter(|&near| near > index) {
                let (Some(slot), Some(first), Some(second)) =
                    (slots[index], main[index], main[near])
                else {
                    continue;
                };
                let is_edge = votes[index].coverage.min(votes[near].coverage) < EDGE_COVERAGE;
                if slots[near] != Some(slot)
                    || first == second
                    || !is_edge
                    || pieces.touch(first, second)
                {
                    continue;
                }
                let size = |cell: usize| pieces.sizes[main[cell].unwrap_or(0) as usize];
                let weaker = |a: usize, b: usize| size(a) > size(b);
                let victim = if weaker(index, near) { index } else { near };
                if pins[victim].is_none() {
                    cleared.push(victim);
                }
            }
        }
        let twins: Vec<usize> = cleared
            .iter()
            .filter_map(|&victim| self.twin(victim, self.cells[victim]))
            .filter(|&twin| pins[twin].is_none())
            .collect();
        cleared.extend(twins);
        cleared.sort_unstable();
        cleared.dedup();
        for &victim in &cleared {
            let Some(slot) = slots[victim] else { continue };
            let shares = &votes[victim].shares;
            let runner_up = (0..)
                .zip(shares)
                .filter(|&(label, &share)| label != slot && share > 0.0)
                .max_by(|a, b| a.1.total_cmp(b.1));
            let empty = 1.0 - votes[victim].coverage;
            slots[victim] = match runner_up {
                Some((label, &share)) if share * votes[victim].coverage > empty => Some(label),
                _ => None,
            };
        }
        cleared
    }

    fn mirrored(&self, cell: Cell) -> Cell {
        Cell::new(cell.row, self.grid.row_len(cell.row) - 1 - cell.column)
    }

    fn twin(&self, index: usize, cell: Cell) -> Option<usize> {
        self.layout.mirror?;
        self.grid
            .index(self.mirrored(cell))
            .filter(|&twin| twin != index)
    }

    fn balance(&self, votes: &[Votes]) -> Vec<Votes> {
        self.cells
            .iter()
            .zip(votes)
            .map(|(&cell, own)| {
                let other = self
                    .grid
                    .index(self.mirrored(cell))
                    .map_or(own, |index| &votes[index]);
                let coverage = if (own.coverage - other.coverage).abs() > CLEAR_WIN {
                    own.coverage
                } else {
                    (own.coverage + other.coverage) / 2.0
                };
                let disagree = own.coverage > 0.0
                    && other.coverage > 0.0
                    && winner(&own.shares) != winner(&other.shares)
                    && margin(&own.shares) > CLEAR_WIN
                    && margin(&other.shares) > CLEAR_WIN;
                let shares = if disagree || other.coverage == 0.0 {
                    own.shares.clone()
                } else if own.coverage == 0.0 {
                    other.shares.clone()
                } else {
                    own.shares
                        .iter()
                        .zip(&other.shares)
                        .map(|(a, b)| (a + b) / 2.0)
                        .collect()
                };
                Votes { shares, coverage }
            })
            .collect()
    }

    fn silhouette(&self, votes: &[Votes], threshold: f32) -> Vec<bool> {
        let mut occupied: Vec<bool> = votes
            .iter()
            .map(|votes| votes.coverage >= threshold)
            .collect();
        let corrected: Vec<bool> = self
            .cells
            .iter()
            .enumerate()
            .map(|(index, &cell)| {
                let neighbors: Vec<usize> = self.neighbor_indices(cell).collect();
                let filled = neighbors.iter().filter(|&&near| occupied[near]).count();
                let hesitant = (votes[index].coverage - threshold).abs() < 0.2;
                match (occupied[index], hesitant) {
                    (false, true) if filled + 1 >= neighbors.len() => true,
                    (true, true) if filled <= 1 => false,
                    (current, _) => current,
                }
            })
            .collect();
        occupied.clone_from(&corrected);
        occupied
    }

    fn neighbor_indices(&self, cell: Cell) -> impl Iterator<Item = usize> + '_ {
        self.grid
            .neighbors(cell)
            .filter_map(|near| self.grid.index(near))
    }

    fn cell_at_source(&self, (x, y): (f32, f32)) -> Option<Cell> {
        let (width_mm, height_mm) = self.grid.size_mm();
        self.grid.cell_at_mm(
            self.layout.across.to_grid(x) * width_mm,
            self.layout.down.to_grid(y) * height_mm,
        )
    }

    fn pin_features(&self, votes: &[Votes], occupied: &[bool], detail: f32) -> Vec<Option<Label>> {
        let mut pins = vec![None; self.cells.len()];
        if detail <= 0.0 {
            return pins;
        }
        let filled = occupied.iter().filter(|&&cell| cell).count() as f32;
        for &(index, label) in &self.eyes {
            if occupied[index] {
                pins[index] = Some(label);
            }
        }
        let mut budget = (filled * 0.07 * detail).ceil() as usize;
        for feature in self.features(filled, detail) {
            if budget == 0 {
                break;
            }
            let spots = self.feature_cells(votes, occupied, &pins, &feature);
            let rescued = spots
                .iter()
                .filter(|&&index| winner(&votes[index].shares) != Some(feature.label))
                .count();
            budget = budget.saturating_sub(rescued);
            for index in spots {
                pins[index] = Some(feature.label);
            }
        }
        pins
    }

    fn features(&self, filled: f32, detail: f32) -> Vec<Feature> {
        const SMALLEST: f32 = 0.05;
        const LARGEST: f32 = 4.0;
        const THINNEST: f32 = 0.12;
        let subject = self.map.labels.iter().flatten().count() as f32;
        let bead_area = subject / filled.max(1.0);
        let regions = &self.regions;
        let mut features: Vec<Feature> = regions
            .iter()
            .filter_map(|region| {
                let size = region.area as f32 / bead_area;
                if !(SMALLEST..=LARGEST).contains(&size) || region.solidity < THINNEST {
                    return None;
                }
                if self.face.is_some_and(|face| {
                    face.contains(region.center) && !face.is_on_axis(region.center.0)
                }) {
                    return None;
                }
                let is_paired = regions.iter().any(|other| {
                    other.label == region.label && self.is_mirror_pair(region.center, other.center)
                });
                let pairing = if is_paired { 1.6 } else { 1.0 };
                Some(Feature {
                    label: region.label,
                    center: self.cell_at_source(region.center)?,
                    size,
                    salience: region.contrast / 30.0 * size.min(2.0).sqrt() * pairing,
                })
            })
            .filter(|feature| feature.salience >= 1.15 - 0.75 * detail)
            .collect();
        features.sort_by(|a, b| b.salience.total_cmp(&a.salience));
        features
    }

    fn feature_cells(
        &self,
        votes: &[Votes],
        occupied: &[bool],
        pins: &[Option<Label>],
        feature: &Feature,
    ) -> Vec<usize> {
        const SMALLEST_SHARE: f32 = 0.2;
        let Some(center) = self.grid.index(feature.center) else {
            return Vec::new();
        };
        let share = |index: usize| votes[index].shares[usize::from(feature.label)];
        let mut nearby: Vec<usize> = self
            .neighbor_indices(feature.center)
            .filter(|&index| share(index) >= SMALLEST_SHARE)
            .collect();
        nearby.sort_by(|&a, &b| share(b).total_cmp(&share(a)).then(a.cmp(&b)));
        let wanted = (feature.size * 0.9).round().clamp(1.0, 4.0) as usize;
        let best = nearby
            .first()
            .copied()
            .filter(|&index| share(index) > share(center) + 0.15)
            .unwrap_or(center);
        let others = nearby
            .into_iter()
            .chain([center])
            .filter(|&index| index != best && share(index) >= SMALLEST_SHARE);
        let mut spots: Vec<usize> = [best].into_iter().chain(others).take(wanted).collect();
        if self.layout.mirror.is_some() {
            let twins: Vec<usize> = spots
                .iter()
                .filter_map(|&index| self.twin(index, self.cells[index]))
                .collect();
            spots.extend(twins);
            spots.sort_unstable();
            spots.dedup();
        }
        let is_free = spots.iter().all(|&index| {
            occupied[index]
                && pins[index].is_none()
                && !self
                    .neighbor_indices(self.cells[index])
                    .any(|near| pins[near].is_some())
        });
        if is_free { spots } else { Vec::new() }
    }

    fn row_of(&self, y: f32) -> f32 {
        let (_, height_mm) = self.grid.size_mm();
        let (_, row_pitch) = self.grid.pitch_mm();
        self.layout.down.to_grid(y) * height_mm / row_pitch
    }

    fn center_mm(&self, index: usize) -> f32 {
        self.grid.bead_rect_mm(self.cells[index]).center().0
    }

    fn nearest_in_row(&self, row: usize, x_mm: f32) -> Option<usize> {
        (0..self.grid.row_len(row))
            .filter_map(|column| self.grid.index(Cell::new(row, column)))
            .min_by(|&a, &b| {
                (self.center_mm(a) - x_mm)
                    .abs()
                    .total_cmp(&(self.center_mm(b) - x_mm).abs())
            })
    }

    fn face_axis(&self) -> Option<(usize, f32)> {
        let [(left, _), (right, _)] = self.eyes.get(..2)?.try_into().ok()?;
        Some((
            self.cells[left].row,
            (self.center_mm(left) + self.center_mm(right)) / 2.0,
        ))
    }

    fn on_axis(&self, mark: &Mark, from_row: usize, axis: f32) -> Vec<usize> {
        let (column_pitch, _) = self.grid.pitch_mm();
        let wanted = self.row_of(mark.center.1);
        let (width_mm, _) = self.grid.size_mm();
        let beads_wide = (self.layout.across.to_grid(mark.center.0 + mark.width / 2.0)
            - self.layout.across.to_grid(mark.center.0 - mark.width / 2.0))
            * width_mm
            / column_pitch;
        let best = (from_row..(from_row + 4).min(self.grid.rows()))
            .filter_map(|row| {
                let cell = self.nearest_in_row(row, axis)?;
                let offset = (self.center_mm(cell) - axis).abs() / column_pitch;
                let cost = (row as f32 + 0.5 - wanted).abs() + offset * 3.0;
                Some((cost, row, cell, offset))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, row, cell, offset)) = best else {
            return Vec::new();
        };
        if offset > 0.25 {
            let other = self.nearest_in_row(row, 2.0 * axis - self.center_mm(cell));
            return [Some(cell), other].into_iter().flatten().collect();
        }
        let mut cells = vec![cell];
        if beads_wide >= 2.5 {
            let column = self.cells[cell].column;
            for side in [column.checked_sub(1), Some(column + 1)]
                .into_iter()
                .flatten()
            {
                cells.extend(self.grid.index(Cell::new(row, side)));
            }
        }
        cells
    }

    fn mark_cells(&self, marks: &Marks) -> Vec<(usize, Label)> {
        let Some((eye_row, axis)) = self.face_axis() else {
            return Vec::new();
        };
        let label = |mark: &Mark| self.map.nearest(mark.color);
        let taken: Vec<usize> = self.eyes.iter().map(|&(index, _)| index).collect();
        let mut drawn: Vec<(usize, Label)> = Vec::new();
        let mut next_row = eye_row + 1;
        if let Some(nose) = &marks.nose {
            let cells = self.on_axis(nose, eye_row + 1, axis);
            next_row = cells
                .iter()
                .map(|&cell| self.cells[cell].row + 1)
                .max()
                .unwrap_or(next_row);
            drawn.extend(cells.into_iter().map(|cell| (cell, label(nose))));
        }
        if let Some(mouth) = &marks.mouth {
            let cells = self.on_axis(mouth, next_row, axis);
            drawn.extend(cells.into_iter().map(|cell| (cell, label(mouth))));
        }
        if let Some((left, right)) = &marks.cheeks {
            let (width_mm, _) = self.grid.size_mm();
            let reach = (self.layout.across.to_grid(right.center.0)
                - self.layout.across.to_grid(left.center.0))
                * width_mm
                / 2.0;
            let row = (self.row_of((left.center.1 + right.center.1) / 2.0) as usize)
                .clamp(eye_row, eye_row + 2);
            if let Some(first) = self.nearest_in_row(row, axis - reach) {
                let second = self.nearest_in_row(row, 2.0 * axis - self.center_mm(first));
                for cell in [Some(first), second].into_iter().flatten() {
                    drawn.push((cell, label(left)));
                }
            }
        }
        drawn.retain(|(cell, _)| !taken.contains(cell));
        drawn
    }

    fn mirror_face(&self, slots: &mut [Option<Slot>], votes: &[Votes], pins: &[Option<Label>]) {
        let (Some(face), Some((eye_row, axis))) = (self.face, self.face_axis()) else {
            return;
        };
        let (width_mm, _) = self.grid.size_mm();
        let (column_pitch, _) = self.grid.pitch_mm();
        let to_mm = |x: f32| self.layout.across.to_grid(x) * width_mm;
        let half = (to_mm(face.right.0) - to_mm(face.left.0)) * 1.1;
        let last_row =
            (self.row_of(face.center().1 + face.eye_distance() * 1.0) as usize).max(eye_row);
        for row in eye_row.saturating_sub(1)..=last_row.min(self.grid.rows() - 1) {
            for column in 0..self.grid.row_len(row) {
                let Some(index) = self.grid.index(Cell::new(row, column)) else {
                    continue;
                };
                let x = self.center_mm(index);
                if x >= axis || axis - x > half {
                    continue;
                }
                let Some(twin) = self.nearest_in_row(row, 2.0 * axis - x) else {
                    continue;
                };
                let is_mirror =
                    (self.center_mm(twin) - (2.0 * axis - x)).abs() < column_pitch * 0.25;
                if !is_mirror
                    || slots[index] == slots[twin]
                    || slots[index].is_none()
                    || slots[twin].is_none()
                {
                    continue;
                }
                let (keep, change) = match (pins[index], pins[twin]) {
                    (Some(_), _) => (index, twin),
                    (_, Some(_)) => (twin, index),
                    _ if margin(&votes[index].shares) >= margin(&votes[twin].shares) => {
                        (index, twin)
                    }
                    _ => (twin, index),
                };
                if pins[change].is_none() {
                    slots[change] = slots[keep];
                }
            }
        }
    }

    fn eye_cells(&self) -> Vec<(usize, Label)> {
        let Some(face) = self.face else {
            return Vec::new();
        };
        let (width_mm, height_mm) = self.grid.size_mm();
        let (column_pitch, row_pitch) = self.grid.pitch_mm();
        let across = |x: f32| self.layout.across.to_grid(x) * width_mm / column_pitch;
        let (left, right) = (across(face.left.0), across(face.right.0));
        let middle = (left + right) / 2.0;
        let apart = (right - left).max(2.0);
        let height = self.layout.down.to_grid(face.center().1) * height_mm / row_pitch;
        let mut best: Option<(f32, [Cell; 2])> = None;
        let first_row = (height - 1.5).max(0.0) as usize;
        for row in first_row..(first_row + 4).min(self.grid.rows()) {
            let center = |cell: Cell| self.grid.bead_rect_mm(cell).center().0 / column_pitch;
            let length = self.grid.row_len(row);
            for first in 0..length {
                for second in first + 2..length {
                    let pair = [Cell::new(row, first), Cell::new(row, second)];
                    if self.layout.mirror.is_some() && first + second + 1 != length {
                        continue;
                    }
                    let (a, b) = (center(pair[0]), center(pair[1]));
                    let cost = ((a + b) / 2.0 - middle).abs() * 2.0
                        + (b - a - apart).abs()
                        + (row as f32 + 0.5 - height).abs();
                    if best.as_ref().is_none_or(|(known, _)| cost < *known) {
                        best = Some((cost, pair));
                    }
                }
            }
        }
        best.into_iter()
            .flat_map(|(_, pair)| pair)
            .filter_map(|cell| Some((self.grid.index(cell)?, face.label)))
            .collect()
    }

    fn clarity(&self, votes: &[Votes]) -> f32 {
        const FACE_WEIGHT: f32 = 4.0;
        let (width_mm, height_mm) = self.grid.size_mm();
        let (mut sum, mut count) = (0.0, 0.0);
        for (votes, &cell) in votes.iter().zip(&self.cells) {
            let (x, y) = self.grid.bead_rect_mm(cell).center();
            let place = (
                self.layout.across.to_source(x / width_mm),
                self.layout.down.to_source(y / height_mm),
            );
            let is_face = self.face.is_some_and(|face| face.contains(place));
            let weight = if is_face { FACE_WEIGHT } else { 1.0 };
            sum += (votes.coverage - 0.5).abs() * 2.0 * weight;
            count += weight;
            if votes.coverage > 0.5 {
                sum += margin(&votes.shares) * weight;
                count += weight;
            }
        }
        sum / f32::max(count, 1.0)
    }

    fn is_mirror_pair(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let Some(axis) = self.layout.mirror else {
            return false;
        };
        let tolerance = self.map.width as f32 * 0.07;
        (a.0 - axis).abs() > tolerance / 2.0
            && (a.0 + b.0 - 2.0 * axis).abs() < tolerance
            && (a.1 - b.1).abs() < tolerance
    }

    fn assign(
        &self,
        votes: &[Votes],
        occupied: &[bool],
        pins: &[Option<Label>],
        approach: &Approach,
    ) -> Vec<Option<Slot>> {
        let scores: Vec<Vec<f32>> = self
            .cells
            .iter()
            .enumerate()
            .map(|(index, &cell)| self.scores(votes, index, cell, approach.detail))
            .collect();
        let mut slots: Vec<Option<Slot>> = (0..self.cells.len())
            .map(|index| {
                let label = pins[index].or_else(|| winner(&scores[index]))?;
                occupied[index].then_some(Slot::from(label))
            })
            .collect();
        for _ in 0..ROUNDS {
            let mut changed = false;
            for (index, &cell) in self.cells.iter().enumerate() {
                if slots[index].is_none() || pins[index].is_some() {
                    continue;
                }
                let twin = self.twin(index, cell).filter(|&twin| {
                    slots[twin].is_some() && pins[twin].is_none() && scores[twin] == scores[index]
                });
                if twin.is_some_and(|twin| twin < index) {
                    continue;
                }
                let mut costs: Vec<f32> = scores[index].iter().map(|score| -score).collect();
                for near in self.neighbor_indices(cell) {
                    if let Some(slot) = slots[near].filter(|_| pins[near].is_none()) {
                        costs[usize::from(slot)] -= approach.flatness / 6.0;
                    }
                }
                let best = (0..)
                    .zip(&costs)
                    .min_by(|a, b| a.1.total_cmp(b.1))
                    .map(|(slot, _)| slot);
                changed |= best != slots[index];
                slots[index] = best;
                if let Some(twin) = twin {
                    slots[twin] = best;
                }
            }
            if !changed {
                break;
            }
        }
        slots
    }

    fn scores(&self, votes: &[Votes], index: usize, cell: Cell, detail: f32) -> Vec<f32> {
        let own = &votes[index].shares;
        if votes[index].coverage == 0.0 {
            return self.neighbor_shares(votes, cell);
        }
        let Some(main) = winner(own).map(usize::from) else {
            return own.clone();
        };
        let eye_label = self
            .neighbor_indices(cell)
            .find_map(|near| self.eyes.iter().find(|(eye, _)| *eye == near))
            .map(|&(_, label)| usize::from(label));
        own.iter()
            .enumerate()
            .map(|(label, &share)| {
                if eye_label == Some(label) {
                    return 0.0;
                }
                let contrast = delta_e(self.map.colors[label], self.map.colors[main]);
                share * (1.0 + detail * 0.9 * (contrast / 60.0).min(1.0))
            })
            .collect()
    }

    fn neighbor_shares(&self, votes: &[Votes], cell: Cell) -> Vec<f32> {
        let mut shares = vec![0.0; self.map.colors.len()];
        for near in self.neighbor_indices(cell) {
            for (total, share) in shares.iter_mut().zip(&votes[near].shares) {
                *total += share * votes[near].coverage / 6.0;
            }
        }
        shares
    }

    fn merge_small_patches(
        &self,
        slots: &mut [Option<Slot>],
        pins: &[Option<Label>],
        smallest: usize,
    ) {
        for size in 1..smallest {
            let mut seen = vec![false; slots.len()];
            let mut merged = Vec::new();
            for start in 0..slots.len() {
                let Some(slot) = slots[start].filter(|_| !seen[start]) else {
                    continue;
                };
                let patch = self.patch(slots, start, slot, &mut seen);
                let is_kept = patch.iter().any(|&index| pins[index].is_some());
                if patch.len() > size || is_kept {
                    continue;
                }
                if let Some(around) = self.surrounding_slot(slots, &patch, slot) {
                    merged.extend(patch.into_iter().map(|index| (index, around)));
                }
            }
            for (index, around) in merged {
                slots[index] = Some(around);
            }
        }
    }

    fn blend_stray_shades(&self, slots: &mut [Option<Slot>], pins: &[Option<Label>]) {
        const ROUNDS: usize = 2;
        const CLOSE: f32 = 25.0;
        for _ in 0..ROUNDS {
            let changes: Vec<(usize, Slot)> = (0..slots.len())
                .filter(|&index| pins[index].is_none())
                .filter_map(|index| {
                    let own = slots[index]?;
                    let mut counts = vec![0_usize; self.map.colors.len()];
                    for near in self.neighbor_indices(self.cells[index]) {
                        if let Some(slot) = slots[near] {
                            counts[usize::from(slot)] += 1;
                        }
                    }
                    if counts[usize::from(own)] > 1 {
                        return None;
                    }
                    let color = self.map.colors[usize::from(own)];
                    (0..)
                        .zip(&counts)
                        .filter(|&(other, &count)| other != own && count >= 2)
                        .map(|(other, _)| {
                            (other, delta_e(color, self.map.colors[usize::from(other)]))
                        })
                        .filter(|&(_, gap)| gap < CLOSE)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(other, _)| (index, other))
                })
                .collect();
            if changes.is_empty() {
                break;
            }
            for (index, slot) in changes {
                slots[index] = Some(slot);
            }
        }
    }

    fn patch(
        &self,
        slots: &[Option<Slot>],
        start: usize,
        slot: Slot,
        seen: &mut [bool],
    ) -> Vec<usize> {
        let mut patch = vec![start];
        seen[start] = true;
        let mut position = 0;
        while position < patch.len() {
            let cell = self.cells[patch[position]];
            for near in self.neighbor_indices(cell) {
                if slots[near] == Some(slot) && !seen[near] {
                    seen[near] = true;
                    patch.push(near);
                }
            }
            position += 1;
        }
        patch
    }

    fn surrounding_slot(
        &self,
        slots: &[Option<Slot>],
        patch: &[usize],
        slot: Slot,
    ) -> Option<Slot> {
        let mut counts = vec![0_usize; self.map.colors.len()];
        for &index in patch {
            for near in self.neighbor_indices(self.cells[index]) {
                if let Some(other) = slots[near].filter(|&other| other != slot) {
                    counts[usize::from(other)] += 1;
                }
            }
        }
        (0..)
            .zip(counts)
            .filter(|&(_, count)| count > 0)
            .max_by_key(|&(other, count)| (count, std::cmp::Reverse(other)))
            .map(|(other, _)| other)
    }

    fn color_gap(&self, votes: &[Votes], slots: &[Option<Slot>]) -> f32 {
        let (mut sum, mut count) = (0.0, 0.0);
        for (votes, slot) in votes.iter().zip(slots) {
            if let Some(slot) = slot {
                let bead = self.map.colors[usize::from(*slot)];
                sum += votes
                    .shares
                    .iter()
                    .zip(&self.map.colors)
                    .map(|(share, &color)| share * delta_e(color, bead))
                    .sum::<f32>();
                count += 1.0;
            }
        }
        if count > 0.0 { sum / count } else { 0.0 }
    }
}

fn winner(scores: &[f32]) -> Option<Label> {
    (0..)
        .zip(scores)
        .filter(|&(_, &score)| score > 0.0)
        .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)))
        .map(|(label, _)| label)
}

fn margin(shares: &[f32]) -> f32 {
    let (mut first, mut second) = (0.0, 0.0);
    for &share in shares {
        if share > first {
            (first, second) = (share, first);
        } else if share > second {
            second = share;
        }
    }
    first - second
}
