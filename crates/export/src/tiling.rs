use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tile {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
}

pub(crate) fn tiles(
    rows: usize,
    columns: usize,
    rows_per_tile: usize,
    columns_per_tile: usize,
) -> Vec<Tile> {
    let spans = |total: usize, step: usize| -> Vec<Range<usize>> {
        (0..total)
            .step_by(step)
            .map(|start| start..(start + step).min(total))
            .collect()
    };
    let column_spans = spans(columns, columns_per_tile);
    spans(rows, rows_per_tile)
        .into_iter()
        .flat_map(|rows| {
            column_spans.iter().map(move |columns| Tile {
                rows: rows.clone(),
                columns: columns.clone(),
            })
        })
        .collect()
}

pub(crate) fn paginate(
    heights: &[f32],
    first_capacity: f32,
    next_capacity: f32,
) -> Vec<Range<usize>> {
    let mut pages = Vec::new();
    let (mut start, mut capacity, mut used) = (0, first_capacity, 0.0);
    for (index, height) in heights.iter().enumerate() {
        if used + height > capacity {
            pages.push(start..index);
            (start, capacity, used) = (index, next_capacity, 0.0);
        }
        used += height;
    }
    pages.push(start..heights.len());
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use perlune_core::weave::{Grid, Technique};

    #[test]
    fn tiles_cover_every_cell_exactly_once() {
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let grid = Grid::new(technique, 23, 31).unwrap();
            let tiles = tiles(grid.rows(), grid.columns(), 7, 5);
            for cell in grid.cells() {
                let holders = tiles
                    .iter()
                    .filter(|tile| {
                        tile.rows.contains(&cell.row) && tile.columns.contains(&cell.column)
                    })
                    .count();
                assert_eq!(holders, 1, "{cell:?}");
            }
        }
    }

    #[test]
    fn tile_count_rounds_up_in_both_directions() {
        assert_eq!(tiles(10, 10, 5, 5).len(), 4);
        assert_eq!(tiles(11, 10, 5, 5).len(), 6);
        assert_eq!(
            tiles(2, 2, 50, 50),
            [Tile {
                rows: 0..2,
                columns: 0..2
            }]
        );
    }

    #[test]
    fn pagination_keeps_order_and_respects_capacity() {
        let heights = [4.0; 10];
        let pages = paginate(&heights, 10.0, 20.0);
        assert_eq!(pages, [0..2, 2..7, 7..10]);
    }

    #[test]
    fn pagination_without_rows_gives_one_empty_page() {
        let pages = paginate(&[], 10.0, 20.0);
        assert_eq!(pages.len(), 1);
        assert!(pages[0].is_empty());
    }

    #[test]
    fn a_first_page_without_room_stays_empty() {
        assert_eq!(paginate(&[8.0, 8.0], 5.0, 20.0), [0..0, 0..2]);
    }
}
