use rayon::prelude::*;

use crate::color::{Lab, delta_e};
use crate::pattern::Slot;
use crate::stitchable::majority_slot;
use crate::weave::{Cell, Grid, Technique};

const ROUNDS: usize = 12;
const EDGE_SOFTNESS: f32 = 10.0;
const MEANINGFUL_SPECK: f32 = 22.0;

pub(super) fn flatten(grid: &Grid, targets: &[Option<Lab>], strength: f32) -> Vec<Option<Lab>> {
    let rounds = (strength * 2.0).round() as usize;
    let reach = 3.0 + strength;
    let cells: Vec<Cell> = grid.cells().collect();
    let mut current = targets.to_vec();
    for _ in 0..rounds {
        current = cells
            .par_iter()
            .zip(&current)
            .map(|(&cell, center)| {
                let center = (*center)?;
                let mut sum = center;
                let mut total = 1.0;
                for index in grid.neighbors(cell).filter_map(|cell| grid.index(cell)) {
                    if let Some(neighbor) = current[index] {
                        let weight = (-center.distance_squared(neighbor) / (reach * reach)).exp();
                        sum = sum.plus(neighbor, weight);
                        total += weight;
                    }
                }
                Some(Lab::default().plus(sum, 1.0 / total))
            })
            .collect();
    }
    current
}

pub(super) fn smooth(
    grid: &Grid,
    targets: &[Option<Lab>],
    palette: &[Lab],
    strength: f32,
) -> Vec<Option<Slot>> {
    let cells: Vec<Cell> = grid.cells().collect();
    let gaps: Vec<Vec<f32>> = targets
        .par_iter()
        .map(|target| {
            target.map_or_else(Vec::new, |target| {
                palette.iter().map(|&bead| delta_e(target, bead)).collect()
            })
        })
        .collect();
    let links: Vec<Vec<(usize, f32)>> = cells
        .par_iter()
        .zip(targets)
        .map(|(&cell, target)| {
            let Some(target) = target else {
                return Vec::new();
            };
            grid.neighbors(cell)
                .filter_map(|neighbor| {
                    let index = grid.index(neighbor)?;
                    let gap = delta_e(*target, targets[index]?);
                    Some((index, strength * (-gap / EDGE_SOFTNESS).exp()))
                })
                .collect()
        })
        .collect();

    let mut slots: Vec<Option<Slot>> = gaps.iter().map(|gaps| lowest(gaps)).collect();
    if strength > 0.0 {
        for _ in 0..ROUNDS {
            let mut changed = false;
            for index in 0..slots.len() {
                let mut costs = gaps[index].clone();
                for &(neighbor, weight) in &links[index] {
                    for (slot, cost) in (0..).zip(&mut costs) {
                        if slots[neighbor] != Some(slot) {
                            *cost += weight;
                        }
                    }
                }
                let best = lowest(&costs);
                changed |= best != slots[index];
                slots[index] = best;
            }
            if !changed {
                break;
            }
        }
        remove_specks(grid, &cells, palette, &mut slots);
    }
    slots
}

fn lowest(costs: &[f32]) -> Option<Slot> {
    (0..)
        .zip(costs)
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map(|(slot, _)| slot)
}

fn remove_specks(grid: &Grid, cells: &[Cell], palette: &[Lab], slots: &mut [Option<Slot>]) {
    for (index, &cell) in cells.iter().enumerate() {
        let Some(slot) = slots[index] else {
            continue;
        };
        let is_alone = grid
            .neighbors(cell)
            .filter_map(|neighbor| grid.index(neighbor))
            .all(|neighbor| slots[neighbor] != Some(slot));
        if !is_alone {
            continue;
        }
        if let Some(majority) = majority_slot(grid, slots, cell) {
            let gap = delta_e(palette[usize::from(slot)], palette[usize::from(majority)]);
            if gap < MEANINGFUL_SPECK {
                slots[index] = Some(majority);
            }
        }
    }
}

pub(super) fn dither(
    grid: &Grid,
    targets: &[Option<Lab>],
    palette: &[Lab],
    strength: f32,
) -> Vec<Option<Slot>> {
    let mut carried = vec![Lab::default(); targets.len()];
    let mut slots = vec![None; targets.len()];
    for row in 0..grid.rows() {
        let leftward = row % 2 == 1;
        for step in 0..grid.row_len(row) {
            let column = if leftward {
                grid.row_len(row) - 1 - step
            } else {
                step
            };
            let cell = Cell::new(row, column);
            let Some(index) = grid.index(cell) else {
                continue;
            };
            let Some(target) = targets[index] else {
                continue;
            };
            let wanted = target.plus(carried[index], 1.0);
            let Some((slot, &bead)) = (0..)
                .zip(palette)
                .min_by(|a, b| delta_e(wanted, *a.1).total_cmp(&delta_e(wanted, *b.1)))
            else {
                continue;
            };
            slots[index] = Some(slot);
            let error = wanted.plus(bead, -1.0);
            for (receiver, share) in receivers(grid, cell, leftward) {
                carried[receiver] = carried[receiver].plus(error, share * strength);
            }
        }
    }
    slots
}

fn receivers(grid: &Grid, cell: Cell, leftward: bool) -> impl Iterator<Item = (usize, f32)> + '_ {
    let forward: isize = if leftward { -1 } else { 1 };
    let shift = isize::from(grid.is_shifted(cell.row));
    let (ahead, behind) = if leftward {
        (shift - 1, shift)
    } else {
        (shift, shift - 1)
    };
    let shares: &'static [f32] = match grid.technique() {
        Technique::BrickStitch => &[0.4, 0.3, 0.3],
        Technique::Loom => &[7.0 / 16.0, 3.0 / 16.0, 5.0 / 16.0, 1.0 / 16.0],
    };
    let offsets = match grid.technique() {
        Technique::BrickStitch => [(0, forward), (1, behind), (1, ahead), (0, 0)],
        Technique::Loom => [(0, forward), (1, -forward), (1, 0), (1, forward)],
    };
    offsets
        .into_iter()
        .zip(shares)
        .filter_map(move |((row_step, column_step), &share)| {
            let column = cell.column.checked_add_signed(column_step)?;
            let index = grid.index(Cell::new(cell.row + row_step, column))?;
            Some((index, share))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;

    fn gray(value: u8) -> Lab {
        Rgb::new(value, value, value).to_lab()
    }

    #[test]
    fn brick_dithering_spreads_error_to_the_two_beads_below() {
        let grid = Grid::new(Technique::BrickStitch, 5, 4).unwrap();
        for leftward in [false, true] {
            for row in [0, 1] {
                let cell = Cell::new(row, 2);
                let touched: Vec<_> = receivers(&grid, cell, leftward).collect();
                assert_eq!(touched.len(), 3);
                let neighbors: Vec<_> = grid
                    .neighbors(cell)
                    .filter_map(|neighbor| grid.index(neighbor))
                    .collect();
                assert!(touched.iter().all(|(index, _)| neighbors.contains(index)));
            }
        }
    }

    #[test]
    fn dithering_reproduces_the_average_lightness() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let grid = Grid::new(technique, 40, 40).unwrap();
            let palette = [gray(0), gray(255)];
            let target = gray(119);
            let slots = dither(&grid, &vec![Some(target); grid.len()], &palette, 1.0);
            let lightness: f32 = slots
                .iter()
                .flatten()
                .map(|&slot| palette[usize::from(slot)].l)
                .sum::<f32>()
                / grid.len() as f32;
            assert!((lightness - target.l).abs() < 4.0, "{technique:?}");
        }
    }

    #[test]
    fn smoothing_removes_low_contrast_noise_but_keeps_an_eye() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let grid = Grid::new(technique, 11, 11).unwrap();
            let palette = [gray(200), gray(180), gray(0)];
            let mut targets = vec![Some(gray(200)); grid.len()];
            let noise = grid.index(Cell::new(2, 3)).unwrap();
            let eye = grid.index(Cell::new(6, 6)).unwrap();
            targets[noise] = Some(gray(182));
            targets[eye] = Some(gray(5));
            let slots = smooth(&grid, &targets, &palette, 1.5);
            assert_eq!(slots[noise], Some(0));
            assert_eq!(slots[eye], Some(2));
        }
    }

    #[test]
    fn flattening_calms_texture_without_moving_edges() {
        let grid = Grid::new(Technique::BrickStitch, 20, 20).unwrap();
        let targets: Vec<_> = grid
            .cells()
            .map(|cell| {
                let grain = ((cell.row * 7 + cell.column * 13) % 5) as u8 * 3;
                Some(if cell.column < 10 {
                    gray(60 + grain)
                } else {
                    gray(200 + grain)
                })
            })
            .collect();
        let flat = flatten(&grid, &targets, 5.0);
        let spread = |colors: &[Option<Lab>], left: bool| {
            let tones = grid
                .cells()
                .zip(colors)
                .filter(|(cell, _)| (cell.column < 10) == left)
                .filter_map(|(_, color)| color.map(|color| color.l));
            let (low, high) = tones.fold((f32::MAX, f32::MIN), |(low, high), tone| {
                (low.min(tone), high.max(tone))
            });
            high - low
        };
        for left in [true, false] {
            assert!(spread(&flat, left) < spread(&targets, left) / 2.0);
        }
        let edge = |column| flat[grid.index(Cell::new(10, column)).unwrap()].unwrap().l;
        assert!(edge(10) - edge(9) > 45.0);
    }

    #[test]
    fn empty_targets_stay_empty() {
        let grid = Grid::new(Technique::BrickStitch, 4, 4).unwrap();
        let mut targets = vec![Some(gray(100)); grid.len()];
        targets[0] = None;
        for slots in [
            smooth(&grid, &targets, &[gray(90)], 2.0),
            dither(&grid, &targets, &[gray(90)], 1.0),
        ] {
            assert_eq!(slots[0], None);
            assert!(slots[1..].iter().all(Option::is_some));
        }
    }
}
