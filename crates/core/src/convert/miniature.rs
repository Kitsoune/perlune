use image::RgbaImage;

use super::labels::{Label, LabelMap, LabelOptions};
use super::layout::Layout;
use crate::color::{Lab, delta_e};
use crate::pattern::Slot;
use crate::weave::{Cell, Grid};

const ROUNDS: usize = 10;
const PHASES: [f32; 5] = [0.0, -0.25, 0.25, -0.5, 0.5];
const CLEAR_WIN: f32 = 0.6;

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
}

pub(super) fn miniature(
    image: &RgbaImage,
    grid: &Grid,
    candidates: &[Lab],
    approach: &Approach,
) -> Option<Miniature> {
    let map = LabelMap::new(image, candidates, &approach.labels)?;
    let layout = Layout::new(&map, approach.proportions, approach.symmetry);
    let scene = Scene {
        map: &map,
        layout: &layout,
        grid,
        cells: grid.cells().collect(),
    };
    let votes = scene.best_votes();
    let occupied = scene.silhouette(&votes, approach.occupancy);
    let pins = scene.pin_features(&votes, &occupied, approach.detail);
    let mut slots = scene.assign(&votes, &occupied, &pins, approach);
    scene.merge_small_patches(&mut slots, &pins, approach.smallest_patch);
    let color_gap = scene.color_gap(&votes, &slots);
    Some(Miniature {
        slots,
        color_gap,
        beads: map.beads,
    })
}

impl Scene<'_> {
    fn best_votes(&self) -> Vec<Votes> {
        let across: &[f32] = if self.layout.mirror.is_some() {
            &PHASES[..1]
        } else {
            &PHASES
        };
        let mut best: Option<(f32, Vec<Votes>)> = None;
        for &phase_y in &PHASES {
            for &phase_x in across {
                let votes = self.votes(phase_x, phase_y);
                let penalty = (phase_x.abs() + phase_y.abs()) * 0.02;
                let clarity = clarity(&votes) - penalty;
                if best.as_ref().is_none_or(|(known, _)| clarity > *known) {
                    best = Some((clarity, votes));
                }
            }
        }
        let votes = best.map(|(_, votes)| votes).unwrap_or_default();
        if self.layout.mirror.is_some() {
            self.balance(&votes)
        } else {
            votes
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
        let regions = self.map.regions();
        let mut features: Vec<Feature> = regions
            .iter()
            .filter_map(|region| {
                let size = region.area as f32 / bead_area;
                if !(SMALLEST..=LARGEST).contains(&size) || region.solidity < THINNEST {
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
        own.iter()
            .enumerate()
            .map(|(label, &share)| {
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

fn clarity(votes: &[Votes]) -> f32 {
    let (mut sum, mut count) = (0.0, 0.0);
    for votes in votes {
        sum += (votes.coverage - 0.5).abs() * 2.0;
        count += 1.0;
        if votes.coverage > 0.5 {
            sum += margin(&votes.shares);
            count += 1.0;
        }
    }
    sum / f32::max(count, 1.0)
}
