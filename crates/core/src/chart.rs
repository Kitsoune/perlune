use crate::pattern::{Pattern, Slot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub slot: Option<Slot>,
    pub count: usize,
}

pub fn row_runs(pattern: &Pattern, row: usize) -> Vec<Run> {
    let row_beads = &pattern.beads()[pattern.grid().row_indices(row)];
    let mut runs: Vec<Run> = row_beads
        .chunk_by(|a, b| a == b)
        .map(|run| Run {
            slot: run[0],
            count: run.len(),
        })
        .collect();
    while runs.last().is_some_and(|run| run.slot.is_none()) {
        runs.pop();
    }
    if runs.first().is_some_and(|run| run.slot.is_none()) {
        runs.remove(0);
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bead::find_in_catalog;
    use crate::weave::{Grid, Technique};

    fn one_row(beads: Vec<Option<Slot>>) -> Pattern {
        let grid = Grid::new(Technique::Loom, beads.len(), 2).unwrap();
        let palette = ["DB0200", "DB0010"]
            .map(|code| find_in_catalog(code).unwrap().clone())
            .to_vec();
        let blank = vec![None; beads.len()];
        Pattern::new(grid, palette, [beads, blank].concat()).unwrap()
    }

    #[test]
    fn consecutive_beads_are_grouped_and_margins_dropped() {
        let pattern = one_row(vec![None, Some(0), Some(0), None, Some(1), Some(1), None]);
        let runs: Vec<_> = row_runs(&pattern, 0)
            .into_iter()
            .map(|run| (run.slot, run.count))
            .collect();
        assert_eq!(runs, [(Some(0), 2), (None, 1), (Some(1), 2)]);
        assert!(row_runs(&pattern, 1).is_empty());
    }
}
