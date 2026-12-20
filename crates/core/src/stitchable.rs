use std::collections::{HashMap, VecDeque};
use std::ops::RangeInclusive;

use crate::pattern::{Pattern, Slot};
use crate::weave::{Cell, Grid, Technique};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    EmptyLoomCells(Vec<Cell>),
    LooseBeads(Vec<Cell>),
    WideOverhang(Vec<Cell>),
    SplitRows(Vec<usize>),
}

pub fn check(pattern: &Pattern) -> Vec<Issue> {
    let grid = pattern.grid();
    match grid.technique() {
        Technique::Loom => {
            let empty: Vec<_> = grid
                .cells()
                .zip(pattern.beads())
                .filter_map(|(cell, slot)| slot.is_none().then_some(cell))
                .collect();
            if empty.is_empty() {
                Vec::new()
            } else {
                vec![Issue::EmptyLoomCells(empty)]
            }
        }
        Technique::BrickStitch => check_brick(grid, pattern.beads()),
    }
}

fn check_brick(grid: &Grid, beads: &[Option<Slot>]) -> Vec<Issue> {
    let Some(base) = starting_row_of(grid, beads) else {
        return Vec::new();
    };
    let attachments = attach_segments(grid, beads, base);
    let mut loose = Vec::new();
    let mut overhanging = Vec::new();
    for attachment in &attachments {
        match attachment.previous {
            Some(previous) => overhanging.extend(overhang_of(grid, beads, attachment, previous)),
            None if attachment.is_attached => {}
            None => loose.extend(attachment.cells()),
        }
    }
    let mut split: Vec<usize> = attachments
        .chunk_by(|a, b| a.row == b.row)
        .filter(|segments| segments.len() > 1)
        .map(|segments| segments[0].row)
        .collect();
    split.dedup();

    let mut issues = Vec::new();
    if !loose.is_empty() {
        issues.push(Issue::LooseBeads(loose));
    }
    if !overhanging.is_empty() {
        issues.push(Issue::WideOverhang(overhanging));
    }
    if !split.is_empty() {
        issues.push(Issue::SplitRows(split));
    }
    issues
}

struct Attachment {
    row: usize,
    columns: RangeInclusive<usize>,
    is_attached: bool,
    previous: Option<usize>,
}

impl Attachment {
    fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        let row = self.row;
        self.columns
            .clone()
            .map(move |column| Cell::new(row, column))
    }
}

fn attach_segments(grid: &Grid, beads: &[Option<Slot>], base: usize) -> Vec<Attachment> {
    let mut attachments: Vec<Attachment> = (0..grid.rows())
        .flat_map(|row| {
            segments(grid, beads, row)
                .into_iter()
                .map(move |columns| Attachment {
                    row,
                    columns,
                    is_attached: false,
                    previous: None,
                })
        })
        .collect();
    let longest = (0..attachments.len())
        .filter(|&index| attachments[index].row == base)
        .max_by_key(|&index| attachments[index].columns.clone().count());
    let mut pending: VecDeque<usize> = longest.into_iter().collect();
    if let Some(start) = longest {
        attachments[start].is_attached = true;
    }
    while let Some(holder) = pending.pop_front() {
        for next in 0..attachments.len() {
            let is_neighbor = attachments[next].row.abs_diff(attachments[holder].row) == 1;
            if is_neighbor
                && !attachments[next].is_attached
                && holds(grid, &attachments[holder], &attachments[next])
            {
                attachments[next].is_attached = true;
                attachments[next].previous = Some(attachments[holder].row);
                pending.push_back(next);
            }
        }
    }
    attachments
}

fn holds(grid: &Grid, holder: &Attachment, next: &Attachment) -> bool {
    next.cells().any(|cell| {
        supports(grid, cell, holder.row)
            .into_iter()
            .all(|support| support.is_some_and(|bead| holder.columns.contains(&bead.column)))
    })
}

fn overhang_of(
    grid: &Grid,
    beads: &[Option<Slot>],
    attachment: &Attachment,
    previous: usize,
) -> Vec<Cell> {
    let cells: Vec<Cell> = attachment.cells().collect();
    let bridged: Vec<bool> = cells
        .iter()
        .map(|&cell| has_bridge(grid, beads, cell, previous))
        .collect();
    wide_overhang(&bridged)
        .map(|offset| cells[offset])
        .collect()
}

fn wide_overhang(bridged: &[bool]) -> impl Iterator<Item = usize> + '_ {
    let touches_bridge = |offset: usize| {
        let before = offset.checked_sub(1).is_some_and(|index| bridged[index]);
        let after = bridged.get(offset + 1).copied().unwrap_or(false);
        before || after
    };
    (0..bridged.len()).filter(move |&offset| !bridged[offset] && !touches_bridge(offset))
}

pub fn starting_row(pattern: &Pattern) -> Option<usize> {
    starting_row_of(pattern.grid(), pattern.beads())
}

fn starting_row_of(grid: &Grid, beads: &[Option<Slot>]) -> Option<usize> {
    (0..grid.rows())
        .filter_map(|row| {
            let longest = segments(grid, beads, row)
                .into_iter()
                .map(Iterator::count)
                .max()?;
            Some((longest, std::cmp::Reverse(row)))
        })
        .max()
        .map(|(_, std::cmp::Reverse(row))| row)
}

fn segments(grid: &Grid, beads: &[Option<Slot>], row: usize) -> Vec<RangeInclusive<usize>> {
    let row_beads = &beads[grid.row_indices(row)];
    let mut found = Vec::new();
    let mut start = None;
    for (column, slot) in row_beads.iter().enumerate() {
        match (slot, start) {
            (Some(_), None) => start = Some(column),
            (None, Some(first)) => {
                found.push(first..=column - 1);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(first) = start {
        found.push(first..=row_beads.len() - 1);
    }
    found
}

fn supports(grid: &Grid, cell: Cell, previous: usize) -> [Option<Cell>; 2] {
    let columns = if grid.is_shifted(cell.row) {
        [Some(cell.column), Some(cell.column + 1)]
    } else {
        [cell.column.checked_sub(1), Some(cell.column)]
    };
    columns.map(|column| {
        let support = Cell::new(previous, column?);
        grid.index(support).map(|_| support)
    })
}

fn has_bridge(grid: &Grid, beads: &[Option<Slot>], cell: Cell, previous: usize) -> bool {
    supports(grid, cell, previous)
        .into_iter()
        .all(|support| support.is_some_and(|support| slot_at(grid, beads, support).is_some()))
}

fn slot_at(grid: &Grid, beads: &[Option<Slot>], cell: Cell) -> Option<Slot> {
    beads[grid.index(cell)?]
}

pub(crate) fn make_stitchable(grid: &Grid, beads: &mut [Option<Slot>], wanted_gaps: &[usize]) {
    if grid.technique() != Technique::BrickStitch {
        return;
    }
    keep_largest_piece(grid, beads);
    fill_single_gaps(grid, beads, wanted_gaps);
    while let Some(base) = starting_row_of(grid, beads) {
        let attachments = attach_segments(grid, beads, base);
        let (attached, loose): (Vec<&Attachment>, Vec<&Attachment>) = attachments
            .iter()
            .partition(|attachment| attachment.is_attached);
        if loose.is_empty() {
            return;
        }
        let missing = loose
            .iter()
            .find_map(|attachment| missing_support(grid, beads, attachment, &attached));
        match missing {
            Some((index, slot)) => beads[index] = Some(slot),
            None => {
                let cells = loose.iter().flat_map(|attachment| attachment.cells());
                for index in cells.filter_map(|cell| grid.index(cell)) {
                    beads[index] = None;
                }
            }
        }
    }
}

fn missing_support(
    grid: &Grid,
    beads: &[Option<Slot>],
    loose: &Attachment,
    attached: &[&Attachment],
) -> Option<(usize, Slot)> {
    let holders = attached
        .iter()
        .filter(|holder| holder.row.abs_diff(loose.row) == 1);
    holders
        .flat_map(|holder| loose.cells().map(move |cell| (holder, cell)))
        .find_map(|(holder, cell)| {
            let [Some(left), Some(right)] = supports(grid, cell, holder.row) else {
                return None;
            };
            [(left, right), (right, left)]
                .into_iter()
                .filter(|(present, _)| holder.columns.contains(&present.column))
                .find_map(|(present, missing)| {
                    Some((grid.index(missing)?, slot_at(grid, beads, present)?))
                })
        })
}

fn fill_single_gaps(grid: &Grid, beads: &mut [Option<Slot>], wanted_gaps: &[usize]) {
    let gaps: Vec<_> = grid
        .cells()
        .filter(|&cell| slot_at(grid, beads, cell).is_none())
        .filter_map(|cell| {
            let left = Cell::new(cell.row, cell.column.checked_sub(1)?);
            let right = Cell::new(cell.row, cell.column + 1);
            slot_at(grid, beads, left)?;
            slot_at(grid, beads, right)?;
            let index = grid
                .index(cell)
                .filter(|index| !wanted_gaps.contains(index))?;
            Some((index, majority_slot(grid, beads, cell)?))
        })
        .collect();
    for (index, slot) in gaps {
        beads[index] = Some(slot);
    }
}

pub(crate) fn majority_slot(grid: &Grid, beads: &[Option<Slot>], cell: Cell) -> Option<Slot> {
    let mut counts: HashMap<Slot, usize> = HashMap::new();
    for neighbor in grid.neighbors(cell) {
        if let Some(slot) = slot_at(grid, beads, neighbor) {
            *counts.entry(slot).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(slot, count)| (count, std::cmp::Reverse(slot)))
        .map(|(slot, _)| slot)
}

pub(crate) fn keep_largest_piece(grid: &Grid, beads: &mut [Option<Slot>]) {
    let mut piece_of = vec![None; beads.len()];
    let mut sizes = Vec::new();
    for (index, cell) in grid.cells().enumerate() {
        if beads[index].is_none() || piece_of[index].is_some() {
            continue;
        }
        let piece = sizes.len();
        let mut size = 0;
        let mut pending = vec![cell];
        piece_of[index] = Some(piece);
        while let Some(current) = pending.pop() {
            size += 1;
            for neighbor in grid.neighbors(current) {
                if let Some(next) = grid.index(neighbor)
                    && beads[next].is_some()
                    && piece_of[next].is_none()
                {
                    piece_of[next] = Some(piece);
                    pending.push(neighbor);
                }
            }
        }
        sizes.push(size);
    }
    let largest = (0..sizes.len()).max_by_key(|&piece| (sizes[piece], std::cmp::Reverse(piece)));
    for (slot, piece) in beads.iter_mut().zip(piece_of) {
        if piece != largest {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bead::find_in_catalog;

    fn pattern(technique: Technique, columns: usize, drawing: &[&str]) -> Pattern {
        let grid = Grid::new(technique, columns, drawing.len()).unwrap();
        let beads = drawing
            .iter()
            .flat_map(|row| row.chars())
            .map(|mark| (mark == '#').then_some(0))
            .collect();
        Pattern::new(
            grid,
            vec![find_in_catalog("DB0010").unwrap().clone()],
            beads,
        )
        .unwrap()
    }

    fn brick(columns: usize, drawing: &[&str]) -> Pattern {
        pattern(Technique::BrickStitch, columns, drawing)
    }

    #[test]
    fn full_rectangles_and_diamonds_can_be_stitched() {
        assert!(check(&brick(4, &["####", "###", "####", "###"])).is_empty());
        let diamond = brick(
            5,
            &["..#..", ".##.", ".###.", "####", ".###.", ".##.", "..#.."],
        );
        assert_eq!(check(&diamond), []);
        assert_eq!(starting_row(&diamond), Some(3));
    }

    #[test]
    fn a_bead_resting_on_a_single_bead_has_no_thread_to_hold_it() {
        let chimney = brick(5, &["..#..", ".#..", ".####"]);
        assert_eq!(check(&chimney), [Issue::LooseBeads(vec![Cell::new(0, 2)])]);
    }

    #[test]
    fn parts_hanging_from_above_are_stitched_downwards() {
        let pompom = brick(
            8,
            &[
                "..#####.", "######.", "##.####.", "##.####", "##.#####", "...####",
            ],
        );
        assert_eq!(check(&pompom), [Issue::SplitRows(vec![2, 3, 4])]);
    }

    #[test]
    fn growing_by_more_than_one_bead_is_flagged() {
        let shelf = brick(8, &["###.....", ".######", "########"]);
        assert_eq!(check(&shelf), [Issue::WideOverhang(vec![Cell::new(0, 0)])]);
    }

    #[test]
    fn rows_with_holes_are_reported() {
        let ears = brick(6, &["##..##", "#####", "######"]);
        assert_eq!(check(&ears), [Issue::SplitRows(vec![0])]);
    }

    #[test]
    fn loom_work_must_be_completely_filled() {
        assert!(check(&pattern(Technique::Loom, 3, &["###", "###"])).is_empty());
        assert_eq!(
            check(&pattern(Technique::Loom, 3, &["###", "#.#"])),
            [Issue::EmptyLoomCells(vec![Cell::new(1, 1)])]
        );
    }

    #[test]
    fn repair_leaves_no_loose_bead() {
        let drawings: [&[&str]; 4] = [
            &["..#..", ".#..", ".####"],
            &["#....", "....", "..###"],
            &["..#...", ".#...", "..#...", ".#...", "######"],
            &["#.#.#.", ".#.#.", "######", "#...#"],
        ];
        for drawing in drawings {
            let source = brick(drawing[0].len(), drawing);
            let mut beads = source.beads().to_vec();
            make_stitchable(source.grid(), &mut beads, &[]);
            let repaired = Pattern::new(*source.grid(), source.palette().to_vec(), beads).unwrap();
            let loose = check(&repaired)
                .into_iter()
                .any(|issue| matches!(issue, Issue::LooseBeads(_)));
            assert!(!loose, "{drawing:?}");
            assert!(repaired.bead_count() >= 3);
        }
    }

    #[test]
    fn empty_patterns_have_no_issue_and_no_start() {
        let empty = brick(3, &["...", ".."]);
        assert_eq!(check(&empty), []);
        assert_eq!(starting_row(&empty), None);
    }
}
