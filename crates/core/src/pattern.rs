use serde::{Deserialize, Serialize};

use crate::bead::Bead;
use crate::weave::{Cell, DELICA_11, Grid, Technique};

pub type Slot = u16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "PatternFile", into = "PatternFile")]
pub struct Pattern {
    grid: Grid,
    palette: Vec<Bead>,
    beads: Vec<Option<Slot>>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InvalidPattern {
    #[error("expected {expected} beads, found {found}")]
    BeadCount { expected: usize, found: usize },
    #[error("row {row} holds {found} beads instead of {expected}")]
    RowLength {
        row: usize,
        expected: usize,
        found: usize,
    },
    #[error("a bead refers to color {0}, which is missing from the palette")]
    UnknownSlot(Slot),
}

#[derive(Serialize, Deserialize)]
struct PatternFile {
    grid: Grid,
    palette: Vec<Bead>,
    rows: Vec<Vec<Option<Slot>>>,
}

impl TryFrom<PatternFile> for Pattern {
    type Error = InvalidPattern;

    fn try_from(file: PatternFile) -> Result<Self, Self::Error> {
        if file.rows.len() != file.grid.rows() {
            return Err(InvalidPattern::BeadCount {
                expected: file.grid.len(),
                found: file.rows.iter().map(Vec::len).sum(),
            });
        }
        for (row, beads) in file.rows.iter().enumerate() {
            let expected = file.grid.row_len(row);
            if beads.len() != expected {
                return Err(InvalidPattern::RowLength {
                    row,
                    expected,
                    found: beads.len(),
                });
            }
        }
        Self::new(file.grid, file.palette, file.rows.concat())
    }
}

impl From<Pattern> for PatternFile {
    fn from(pattern: Pattern) -> Self {
        let rows = (0..pattern.grid.rows())
            .map(|row| pattern.beads[pattern.grid.row_indices(row)].to_vec())
            .collect();
        Self {
            grid: pattern.grid,
            palette: pattern.palette,
            rows,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub slot: Slot,
    pub count: usize,
}

impl Usage {
    pub fn grams(&self) -> f32 {
        self.count as f32 / DELICA_11.beads_per_gram
    }
}

impl Pattern {
    pub fn new(
        grid: Grid,
        palette: Vec<Bead>,
        beads: Vec<Option<Slot>>,
    ) -> Result<Self, InvalidPattern> {
        if beads.len() != grid.len() {
            return Err(InvalidPattern::BeadCount {
                expected: grid.len(),
                found: beads.len(),
            });
        }
        let unknown = beads
            .iter()
            .flatten()
            .find(|&&slot| usize::from(slot) >= palette.len());
        match unknown {
            Some(&slot) => Err(InvalidPattern::UnknownSlot(slot)),
            None => Ok(Self {
                grid,
                palette,
                beads,
            }),
        }
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn technique(&self) -> Technique {
        self.grid.technique()
    }

    pub fn palette(&self) -> &[Bead] {
        &self.palette
    }

    pub fn beads(&self) -> &[Option<Slot>] {
        &self.beads
    }

    pub fn slot_at(&self, cell: Cell) -> Option<Slot> {
        self.beads[self.grid.index(cell)?]
    }

    pub fn bead(&self, slot: Slot) -> &Bead {
        &self.palette[usize::from(slot)]
    }

    pub fn slot_for(&mut self, bead: &Bead) -> Slot {
        let existing = self
            .palette
            .iter()
            .position(|known| known.code == bead.code && known.color == bead.color);
        let position = existing.unwrap_or_else(|| {
            self.palette.push(bead.clone());
            self.palette.len() - 1
        });
        Slot::try_from(position).expect("palettes stay far below 65536 colors")
    }

    pub(crate) fn set_index(&mut self, index: usize, slot: Option<Slot>) {
        self.beads[index] = slot;
    }

    pub fn usage(&self) -> Vec<Usage> {
        let mut counts = vec![0; self.palette.len()];
        for &slot in self.beads.iter().flatten() {
            counts[usize::from(slot)] += 1;
        }
        let mut usage: Vec<_> = counts
            .into_iter()
            .zip(0..)
            .filter(|&(count, _)| count > 0)
            .map(|(count, slot)| Usage { slot, count })
            .collect();
        usage.sort_by_key(|usage| std::cmp::Reverse(usage.count));
        usage
    }

    pub fn bead_count(&self) -> usize {
        self.beads.iter().flatten().count()
    }

    pub fn worked_size_mm(&self) -> (f32, f32) {
        let mut bounds: Option<(f32, f32, f32, f32)> = None;
        for (cell, slot) in self.grid.cells().zip(&self.beads) {
            if slot.is_some() {
                let rect = self.grid.bead_rect_mm(cell);
                let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
                let (x0, y0, x1, y1) = bounds.unwrap_or((rect.x, rect.y, right, bottom));
                bounds = Some((
                    x0.min(rect.x),
                    y0.min(rect.y),
                    x1.max(right),
                    y1.max(bottom),
                ));
            }
        }
        bounds.map_or((0.0, 0.0), |(x0, y0, x1, y1)| (x1 - x0, y1 - y0))
    }
}

pub fn slot_label(slot: Slot) -> String {
    let mut remaining = usize::from(slot);
    let mut letters = Vec::new();
    loop {
        letters.push(char::from(b'A' + (remaining % 26) as u8));
        if remaining < 26 {
            break;
        }
        remaining = remaining / 26 - 1;
    }
    letters.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bead::find_in_catalog;

    fn bead(code: &str) -> Bead {
        find_in_catalog(code).unwrap().clone()
    }

    fn small_brick() -> Pattern {
        let grid = Grid::new(Technique::BrickStitch, 3, 2).unwrap();
        let beads = vec![Some(0), Some(1), None, Some(1), Some(1)];
        Pattern::new(grid, vec![bead("DB0010"), bead("DB0200")], beads).unwrap()
    }

    #[test]
    fn usage_counts_every_bead_once_and_skips_empty_cells() {
        let pattern = small_brick();
        let usage = pattern.usage();
        assert_eq!(usage[0], Usage { slot: 1, count: 3 });
        assert_eq!(usage[1], Usage { slot: 0, count: 1 });
        assert_eq!(pattern.bead_count(), 4);
        let counted: usize = usage.iter().map(|usage| usage.count).sum();
        assert_eq!(counted, pattern.bead_count());
    }

    #[test]
    fn one_gram_is_193_beads() {
        let usage = Usage {
            slot: 0,
            count: 386,
        };
        assert!((usage.grams() - 2.0).abs() < 1e-5);
    }

    #[test]
    fn serialization_round_trips_row_by_row() {
        let pattern = small_brick();
        let json = serde_json::to_value(&pattern).unwrap();
        assert_eq!(json["rows"][0].as_array().unwrap().len(), 3);
        assert_eq!(json["rows"][1].as_array().unwrap().len(), 2);
        assert_eq!(serde_json::from_value::<Pattern>(json).unwrap(), pattern);
    }

    #[test]
    fn damaged_files_are_refused() {
        let json = serde_json::to_value(small_brick()).unwrap();
        let mut unknown_slot = json.clone();
        unknown_slot["rows"][0][0] = 9.into();
        let mut short_row = json.clone();
        short_row["rows"][1].as_array_mut().unwrap().pop();
        let mut missing_row = json;
        missing_row["rows"].as_array_mut().unwrap().pop();
        for damaged in [unknown_slot, short_row, missing_row] {
            assert!(serde_json::from_value::<Pattern>(damaged).is_err());
        }
    }

    #[test]
    fn worked_size_ignores_empty_margins() {
        let grid = Grid::new(Technique::Loom, 4, 4).unwrap();
        let mut beads = vec![None; 16];
        beads[5] = Some(0);
        beads[6] = Some(0);
        let pattern = Pattern::new(grid, vec![bead("DB0010")], beads).unwrap();
        let (width, height) = pattern.worked_size_mm();
        assert!((width - 2.6).abs() < 1e-4 && (height - 1.6).abs() < 1e-4);
    }

    #[test]
    fn labels_continue_after_z() {
        let labels = [0, 25, 26, 27, 51, 52, 701, 702].map(slot_label);
        assert_eq!(labels, ["A", "Z", "AA", "AB", "AZ", "BA", "ZZ", "AAA"]);
    }

    #[test]
    fn same_reference_reuses_its_slot() {
        let mut pattern = small_brick();
        assert_eq!(pattern.slot_for(&bead("DB0200")), 1);
        assert_eq!(pattern.slot_for(&bead("DB0723")), 2);
        assert_eq!(pattern.palette().len(), 3);
    }
}
