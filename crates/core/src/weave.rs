use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Technique {
    BrickStitch,
    Loom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeadSize {
    pub diameter_mm: f32,
    pub length_mm: f32,
    pub beads_per_gram: f32,
}

pub const DELICA_11: BeadSize = BeadSize {
    diameter_mm: 1.6,
    length_mm: 1.3,
    beads_per_gram: 193.0,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
}

impl Cell {
    pub const fn new(row: usize, column: usize) -> Self {
        Self { row, column }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectMm {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectMm {
    pub fn center(self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error(
    "a pattern must be between {MIN_SIDE} and {MAX_SIDE} beads on each side, got {columns} x {rows}"
)]
pub struct InvalidGridSize {
    pub columns: usize,
    pub rows: usize,
}

pub const MIN_SIDE: usize = 2;
pub const MAX_SIDE: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "GridSize", into = "GridSize")]
pub struct Grid {
    technique: Technique,
    columns: usize,
    rows: usize,
}

#[derive(Serialize, Deserialize)]
struct GridSize {
    technique: Technique,
    columns: usize,
    rows: usize,
}

impl TryFrom<GridSize> for Grid {
    type Error = InvalidGridSize;

    fn try_from(size: GridSize) -> Result<Self, Self::Error> {
        Self::new(size.technique, size.columns, size.rows)
    }
}

impl From<Grid> for GridSize {
    fn from(grid: Grid) -> Self {
        Self {
            technique: grid.technique,
            columns: grid.columns,
            rows: grid.rows,
        }
    }
}

impl Grid {
    pub fn new(technique: Technique, columns: usize, rows: usize) -> Result<Self, InvalidGridSize> {
        let valid = MIN_SIDE..=MAX_SIDE;
        if valid.contains(&columns) && valid.contains(&rows) {
            Ok(Self {
                technique,
                columns,
                rows,
            })
        } else {
            Err(InvalidGridSize { columns, rows })
        }
    }

    pub fn technique(&self) -> Technique {
        self.technique
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn row_len(&self, row: usize) -> usize {
        self.columns - usize::from(self.is_shifted(row))
    }

    pub fn is_shifted(&self, row: usize) -> bool {
        self.technique == Technique::BrickStitch && row % 2 == 1
    }

    pub fn len(&self) -> usize {
        self.row_start(self.rows)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn row_start(&self, row: usize) -> usize {
        let shifted_rows = match self.technique {
            Technique::BrickStitch => row / 2,
            Technique::Loom => 0,
        };
        row * self.columns - shifted_rows
    }

    pub fn index(&self, cell: Cell) -> Option<usize> {
        (cell.row < self.rows && cell.column < self.row_len(cell.row))
            .then(|| self.row_start(cell.row) + cell.column)
    }

    pub fn row_indices(&self, row: usize) -> std::ops::Range<usize> {
        let start = self.row_start(row);
        start..start + self.row_len(row)
    }

    pub fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.rows)
            .flat_map(|row| (0..self.row_len(row)).map(move |column| Cell::new(row, column)))
    }

    pub fn pitch_mm(&self) -> (f32, f32) {
        pitch_mm(self.technique)
    }

    pub fn size_mm(&self) -> (f32, f32) {
        let (column_pitch, row_pitch) = self.pitch_mm();
        (
            self.columns as f32 * column_pitch,
            self.rows as f32 * row_pitch,
        )
    }

    pub fn bead_rect_mm(&self, cell: Cell) -> RectMm {
        let (column_pitch, row_pitch) = self.pitch_mm();
        RectMm {
            x: (cell.column as f32 + self.row_shift(cell.row)) * column_pitch,
            y: cell.row as f32 * row_pitch,
            width: column_pitch,
            height: row_pitch,
        }
    }

    fn row_shift(&self, row: usize) -> f32 {
        if self.is_shifted(row) { 0.5 } else { 0.0 }
    }

    pub fn cell_at_mm(&self, x: f32, y: f32) -> Option<Cell> {
        let (column_pitch, row_pitch) = self.pitch_mm();
        let row = (y / row_pitch).floor();
        if row < 0.0 || row >= self.rows as f32 {
            return None;
        }
        let row = row as usize;
        let column = (x / column_pitch - self.row_shift(row)).floor();
        (column >= 0.0 && column < self.row_len(row) as f32)
            .then(|| Cell::new(row, column as usize))
    }

    pub fn neighbors(&self, cell: Cell) -> impl Iterator<Item = Cell> + '_ {
        let shift = self.is_shifted(cell.row) as isize;
        let offsets: &'static [(isize, isize)] = match self.technique {
            Technique::BrickStitch => &[(0, -1), (0, 1), (-1, -1), (-1, 0), (1, -1), (1, 0)],
            Technique::Loom => &[(0, -1), (0, 1), (-1, 0), (1, 0)],
        };
        offsets.iter().filter_map(move |&(row_step, column_step)| {
            let column_shift = if row_step == 0 { 0 } else { shift };
            let row = cell.row.checked_add_signed(row_step)?;
            let column = cell.column.checked_add_signed(column_step + column_shift)?;
            let neighbor = Cell::new(row, column);
            self.index(neighbor).map(|_| neighbor)
        })
    }
}

pub fn pitch_mm(technique: Technique) -> (f32, f32) {
    match technique {
        Technique::BrickStitch => (DELICA_11.diameter_mm, DELICA_11.length_mm),
        Technique::Loom => (DELICA_11.length_mm, DELICA_11.diameter_mm),
    }
}

pub fn rows_for_columns(technique: Technique, columns: usize, width_over_height: f32) -> usize {
    let (column_pitch, row_pitch) = pitch_mm(technique);
    let height_mm = columns as f32 * column_pitch / width_over_height.max(f32::EPSILON);
    ((height_mm / row_pitch).round() as usize).clamp(MIN_SIDE, MAX_SIDE)
}

pub fn columns_for_rows(technique: Technique, rows: usize, width_over_height: f32) -> usize {
    let (column_pitch, row_pitch) = pitch_mm(technique);
    let width_mm = rows as f32 * row_pitch * width_over_height;
    ((width_mm / column_pitch).round() as usize).clamp(MIN_SIDE, MAX_SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brick(columns: usize, rows: usize) -> Grid {
        Grid::new(Technique::BrickStitch, columns, rows).unwrap()
    }

    fn loom(columns: usize, rows: usize) -> Grid {
        Grid::new(Technique::Loom, columns, rows).unwrap()
    }

    #[test]
    fn brick_rows_alternate_full_and_one_bead_shorter() {
        let grid = brick(5, 4);
        let lengths: Vec<_> = (0..4).map(|row| grid.row_len(row)).collect();
        assert_eq!(lengths, [5, 4, 5, 4]);
        assert_eq!(grid.len(), 18);
    }

    #[test]
    fn loom_rows_are_all_equal() {
        let grid = loom(5, 4);
        assert!((0..4).all(|row| grid.row_len(row) == 5));
        assert_eq!(grid.len(), 20);
    }

    #[test]
    fn brick_beads_sit_exactly_between_two_beads_of_the_previous_row() {
        let grid = brick(6, 3);
        for column in 0..grid.row_len(1) {
            let (x, _) = grid.bead_rect_mm(Cell::new(1, column)).center();
            let (left, _) = grid.bead_rect_mm(Cell::new(0, column)).center();
            let (right, _) = grid.bead_rect_mm(Cell::new(0, column + 1)).center();
            assert!((x - (left + right) / 2.0).abs() < 1e-4);
        }
    }

    #[test]
    fn loom_beads_share_column_and_row_axes() {
        let grid = loom(6, 5);
        for cell in grid.cells() {
            let (x, y) = grid.bead_rect_mm(cell).center();
            let (column_x, _) = grid.bead_rect_mm(Cell::new(0, cell.column)).center();
            let (_, row_y) = grid.bead_rect_mm(Cell::new(cell.row, 0)).center();
            assert_eq!((x, y), (column_x, row_y));
        }
    }

    #[test]
    fn techniques_turn_the_bead_by_a_quarter() {
        let standing = brick(4, 4).bead_rect_mm(Cell::new(0, 0));
        let lying = loom(4, 4).bead_rect_mm(Cell::new(0, 0));
        assert_eq!((standing.width, standing.height), (1.6, 1.3));
        assert_eq!((lying.width, lying.height), (1.3, 1.6));
    }

    #[test]
    fn beads_never_overlap_and_stay_inside_the_work() {
        for grid in [brick(7, 6), loom(7, 6)] {
            let (width, height) = grid.size_mm();
            let rects: Vec<_> = grid.cells().map(|cell| grid.bead_rect_mm(cell)).collect();
            for (i, a) in rects.iter().enumerate() {
                assert!(a.x >= 0.0 && a.x + a.width <= width + 1e-3);
                assert!(a.y >= 0.0 && a.y + a.height <= height + 1e-3);
                for b in &rects[i + 1..] {
                    let apart_x = a.x + a.width <= b.x + 1e-3 || b.x + b.width <= a.x + 1e-3;
                    let apart_y = a.y + a.height <= b.y + 1e-3 || b.y + b.height <= a.y + 1e-3;
                    assert!(apart_x || apart_y);
                }
            }
        }
    }

    #[test]
    fn every_bead_center_maps_back_to_its_cell_and_index() {
        for grid in [brick(9, 8), loom(9, 8)] {
            for (expected_index, cell) in grid.cells().enumerate() {
                let (x, y) = grid.bead_rect_mm(cell).center();
                assert_eq!(grid.cell_at_mm(x, y), Some(cell));
                assert_eq!(grid.index(cell), Some(expected_index));
            }
            assert_eq!(grid.cells().count(), grid.len());
        }
    }

    #[test]
    fn half_bead_notches_at_brick_edges_are_empty() {
        let grid = brick(4, 2);
        let (_, row_pitch) = grid.pitch_mm();
        assert_eq!(grid.cell_at_mm(0.2, row_pitch * 1.5), None);
        assert_eq!(grid.cell_at_mm(4.0 * 1.6 - 0.2, row_pitch * 1.5), None);
        assert_eq!(grid.cell_at_mm(-0.1, 0.1), None);
    }

    #[test]
    fn neighbors_are_symmetric_and_match_each_technique() {
        for (grid, inner_count) in [(brick(6, 6), 6), (loom(6, 6), 4)] {
            assert_eq!(grid.neighbors(Cell::new(2, 2)).count(), inner_count);
            for cell in grid.cells() {
                for neighbor in grid.neighbors(cell) {
                    assert!(grid.neighbors(neighbor).any(|back| back == cell));
                }
            }
        }
    }

    #[test]
    fn square_image_gives_square_work_in_both_techniques() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let rows = rows_for_columns(technique, 60, 1.0);
            let (width, height) = Grid::new(technique, 60, rows).unwrap().size_mm();
            assert!((width - height).abs() <= 1.6);
        }
        assert_eq!(rows_for_columns(Technique::BrickStitch, 60, 1.0), 74);
        assert_eq!(rows_for_columns(Technique::Loom, 60, 1.0), 49);
    }

    #[test]
    fn grid_size_is_bounded() {
        assert!(Grid::new(Technique::Loom, 1, 10).is_err());
        assert!(Grid::new(Technique::Loom, 10, MAX_SIDE + 1).is_err());
    }
}
