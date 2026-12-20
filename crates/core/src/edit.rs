use std::collections::HashSet;

use crate::bead::Bead;
use crate::pattern::{Pattern, Slot};
use crate::weave::{Cell, Grid};

const HISTORY_LIMIT: usize = 500;

#[derive(Clone, Copy, Debug)]
struct Change {
    index: usize,
    before: Option<Slot>,
    after: Option<Slot>,
}

#[derive(Clone, Debug)]
pub struct Editor {
    pattern: Pattern,
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    stroke: Option<Vec<Change>>,
    revision: u64,
}

impl Editor {
    pub fn new(pattern: Pattern) -> Self {
        Self {
            pattern,
            undo: Vec::new(),
            redo: Vec::new(),
            stroke: None,
            revision: 0,
        }
    }

    pub fn pattern(&self) -> &Pattern {
        &self.pattern
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn slot_for(&mut self, bead: &Bead) -> Slot {
        self.pattern.slot_for(bead)
    }

    pub fn begin_stroke(&mut self) {
        self.end_stroke();
        self.stroke = Some(Vec::new());
    }

    pub fn end_stroke(&mut self) {
        if let Some(changes) = self.stroke.take()
            && !changes.is_empty()
        {
            self.undo.push(changes);
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.remove(0);
            }
        }
    }

    pub fn paint(&mut self, cells: impl IntoIterator<Item = Cell>, slot: Option<Slot>) {
        let grid = *self.pattern.grid();
        let changes: Vec<Change> = cells
            .into_iter()
            .filter_map(|cell| {
                let index = grid.index(cell)?;
                let before = self.pattern.beads()[index];
                (before != slot).then_some(Change {
                    index,
                    before,
                    after: slot,
                })
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        for change in &changes {
            self.pattern.set_index(change.index, change.after);
        }
        self.redo.clear();
        self.revision += 1;
        match &mut self.stroke {
            Some(stroke) => stroke.extend(changes),
            None => {
                self.stroke = Some(changes);
                self.end_stroke();
            }
        }
    }

    pub fn fill(&mut self, start: Cell, slot: Option<Slot>) {
        let area = connected_area(&self.pattern, start);
        self.paint(area, slot);
    }

    pub fn replace(&mut self, from: Slot, to: Slot) {
        let cells: Vec<Cell> = self
            .pattern
            .grid()
            .cells()
            .zip(self.pattern.beads())
            .filter_map(|(cell, &slot)| (slot == Some(from)).then_some(cell))
            .collect();
        self.paint(cells, Some(to));
    }

    pub fn undo(&mut self) {
        self.end_stroke();
        if let Some(changes) = self.undo.pop() {
            for change in changes.iter().rev() {
                self.pattern.set_index(change.index, change.before);
            }
            self.redo.push(changes);
            self.revision += 1;
        }
    }

    pub fn redo(&mut self) {
        self.end_stroke();
        if let Some(changes) = self.redo.pop() {
            for change in &changes {
                self.pattern.set_index(change.index, change.after);
            }
            self.undo.push(changes);
            self.revision += 1;
        }
    }
}

fn connected_area(pattern: &Pattern, start: Cell) -> Vec<Cell> {
    let grid = pattern.grid();
    if grid.index(start).is_none() {
        return Vec::new();
    }
    let wanted = pattern.slot_at(start);
    let mut seen = HashSet::from([start]);
    let mut pending = vec![start];
    let mut area = Vec::new();
    while let Some(cell) = pending.pop() {
        area.push(cell);
        for neighbor in grid.neighbors(cell) {
            if pattern.slot_at(neighbor) == wanted && seen.insert(neighbor) {
                pending.push(neighbor);
            }
        }
    }
    area
}

pub fn line_between(grid: &Grid, from: Cell, to: Cell) -> Vec<Cell> {
    let (x0, y0) = grid.bead_rect_mm(from).center();
    let (x1, y1) = grid.bead_rect_mm(to).center();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let shortest = column_pitch.min(row_pitch) / 2.0;
    let steps = ((x1 - x0).hypot(y1 - y0) / shortest).ceil().max(1.0) as usize;
    let mut cells: Vec<Cell> = (0..=steps)
        .filter_map(|step| {
            let progress = step as f32 / steps as f32;
            grid.cell_at_mm(x0 + (x1 - x0) * progress, y0 + (y1 - y0) * progress)
        })
        .collect();
    cells.dedup();
    cells
}

pub fn cells_in_rect_mm(grid: &Grid, from: (f32, f32), to: (f32, f32)) -> Vec<Cell> {
    let (left, right) = (from.0.min(to.0), from.0.max(to.0));
    let (top, bottom) = (from.1.min(to.1), from.1.max(to.1));
    grid.cells()
        .filter(|&cell| {
            let (x, y) = grid.bead_rect_mm(cell).center();
            (left..=right).contains(&x) && (top..=bottom).contains(&y)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bead::find_in_catalog;
    use crate::weave::Technique;

    fn editor(technique: Technique) -> Editor {
        let grid = Grid::new(technique, 6, 6).unwrap();
        let palette = ["DB0200", "DB0010", "DB0723"]
            .map(|code| find_in_catalog(code).unwrap().clone())
            .to_vec();
        Editor::new(Pattern::new(grid, palette, vec![Some(0); grid.len()]).unwrap())
    }

    #[test]
    fn a_whole_stroke_is_undone_at_once() {
        let mut editor = editor(Technique::BrickStitch);
        let original = editor.pattern().clone();
        editor.begin_stroke();
        for column in 0..4 {
            editor.paint([Cell::new(2, column)], Some(1));
        }
        editor.paint([Cell::new(2, 0)], Some(2));
        editor.end_stroke();
        let painted = editor.pattern().clone();
        editor.undo();
        assert_eq!(editor.pattern(), &original);
        assert!(!editor.can_undo() && editor.can_redo());
        editor.redo();
        assert_eq!(editor.pattern(), &painted);
    }

    #[test]
    fn painting_after_undo_drops_the_redo_history() {
        let mut editor = editor(Technique::Loom);
        editor.paint([Cell::new(0, 0)], Some(1));
        editor.undo();
        editor.paint([Cell::new(1, 1)], Some(2));
        assert!(!editor.can_redo());
    }

    #[test]
    fn repainting_the_same_color_leaves_no_history() {
        let mut editor = editor(Technique::Loom);
        editor.paint([Cell::new(0, 0)], Some(0));
        editor.paint([Cell::new(90, 90)], Some(1));
        assert!(!editor.can_undo());
        assert_eq!(editor.revision(), 0);
    }

    #[test]
    fn filling_stops_at_other_colors() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let mut editor = editor(technique);
            let wall: Vec<_> = (0..6).map(|column| Cell::new(2, column)).collect();
            editor.paint(wall, Some(1));
            editor.fill(Cell::new(0, 0), Some(2));
            assert_eq!(editor.pattern().slot_at(Cell::new(1, 3)), Some(2));
            assert_eq!(editor.pattern().slot_at(Cell::new(2, 3)), Some(1));
            assert_eq!(editor.pattern().slot_at(Cell::new(3, 3)), Some(0));
        }
    }

    #[test]
    fn replacing_a_color_updates_the_quantities() {
        let mut editor = editor(Technique::Loom);
        editor.paint([Cell::new(0, 0), Cell::new(5, 5)], Some(1));
        editor.replace(0, 2);
        let usage = editor.pattern().usage();
        assert_eq!((usage[0].slot, usage[0].count), (2, 34));
        assert_eq!((usage[1].slot, usage[1].count), (1, 2));
    }

    #[test]
    fn fast_strokes_have_no_gap() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let grid = Grid::new(technique, 20, 20).unwrap();
            let line = line_between(&grid, Cell::new(0, 0), Cell::new(15, 12));
            assert_eq!(line.first(), Some(&Cell::new(0, 0)));
            assert_eq!(line.last(), Some(&Cell::new(15, 12)));
            let rows: HashSet<_> = line.iter().map(|cell| cell.row).collect();
            assert_eq!(rows.len(), 16);
        }
    }

    #[test]
    fn rectangle_selection_uses_bead_centers() {
        let grid = Grid::new(Technique::Loom, 10, 10).unwrap();
        let cells = cells_in_rect_mm(&grid, (2.7, 3.3), (0.0, 0.0));
        assert_eq!(cells.len(), 4);
    }
}
