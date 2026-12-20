use crate::bead::Bead;
use crate::pattern::{InvalidPattern, Pattern};
use crate::weave::{Grid, InvalidGridSize, Technique};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    Centered,
    Repeated { gap: usize },
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BandError {
    #[error(transparent)]
    Size(#[from] InvalidGridSize),
    #[error(transparent)]
    Pattern(#[from] InvalidPattern),
}

pub fn compose(
    motif: &Pattern,
    rows: usize,
    arrangement: Arrangement,
    background: &Bead,
) -> Result<Pattern, BandError> {
    let source = motif.grid();
    let rows = rows.max(source.rows());
    let grid = Grid::new(source.technique(), source.columns(), rows)?;
    let mut palette = motif.palette().to_vec();
    let known = palette
        .iter()
        .position(|bead| bead.code == background.code && bead.color == background.color);
    let filler = known.unwrap_or_else(|| {
        palette.push(background.clone());
        palette.len() - 1
    }) as u16;
    let mut beads = vec![Some(filler); grid.len()];
    for start in starts(source.technique(), source.rows(), rows, arrangement) {
        for row in 0..source.rows() {
            let target = grid.row_indices(start + row);
            for (index, slot) in target.zip(&motif.beads()[source.row_indices(row)]) {
                beads[index] = slot.or(Some(filler));
            }
        }
    }
    Ok(Pattern::new(grid, palette, beads)?)
}

fn starts(
    technique: Technique,
    motif_rows: usize,
    rows: usize,
    arrangement: Arrangement,
) -> Vec<usize> {
    let align = |start: usize| match technique {
        Technique::BrickStitch => start - start % 2,
        Technique::Loom => start,
    };
    let gap = match arrangement {
        Arrangement::Centered => return vec![align((rows - motif_rows) / 2)],
        Arrangement::Repeated { gap } => gap,
    };
    let step = match technique {
        Technique::BrickStitch => (motif_rows + gap).next_multiple_of(2),
        Technique::Loom => motif_rows + gap,
    };
    let count = (rows + step - motif_rows) / step;
    let used = (count - 1) * step + motif_rows;
    let margin = align((rows - used) / 2);
    (0..count)
        .map(|position| margin + position * step)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bead::find_in_catalog;
    use crate::weave::Cell;

    const TECHNIQUES: [Technique; 2] = [Technique::BrickStitch, Technique::Loom];

    fn motif(technique: Technique, rows: usize) -> Pattern {
        let grid = Grid::new(technique, 7, rows).unwrap();
        let beads = (0..grid.len())
            .map(|index| (index != 3).then_some((index % 2) as u16))
            .collect();
        let palette = ["DB0010", "DB0723"].map(|code| find_in_catalog(code).unwrap().clone());
        Pattern::new(grid, palette.to_vec(), beads).unwrap()
    }

    fn white() -> Bead {
        find_in_catalog("DB0200").unwrap().clone()
    }

    #[test]
    fn repeated_motifs_are_identical_and_leave_no_hole() {
        for technique in TECHNIQUES {
            for motif_rows in [8, 9] {
                let motif = motif(technique, motif_rows);
                let band = compose(&motif, 60, Arrangement::Repeated { gap: 3 }, &white()).unwrap();
                assert_eq!(band.bead_count(), band.grid().len());
                let starts = starts(technique, motif_rows, 60, Arrangement::Repeated { gap: 3 });
                assert!(starts.len() >= 4);
                for start in starts {
                    for cell in motif.grid().cells() {
                        let placed = band.slot_at(Cell::new(start + cell.row, cell.column));
                        if motif.slot_at(cell).is_some() {
                            assert_eq!(placed, motif.slot_at(cell), "{technique:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn margins_are_balanced() {
        for technique in TECHNIQUES {
            for rows in 40..70 {
                for arrangement in [Arrangement::Centered, Arrangement::Repeated { gap: 4 }] {
                    let starts = starts(technique, 9, rows, arrangement);
                    let before = starts[0];
                    let after = rows - (starts[starts.len() - 1] + 9);
                    assert!(before.abs_diff(after) <= 3, "{before} {after}");
                }
            }
        }
    }

    #[test]
    fn short_bands_still_hold_the_whole_motif() {
        let motif = motif(Technique::Loom, 12);
        let band = compose(&motif, 4, Arrangement::Centered, &white()).unwrap();
        assert_eq!(band.grid().rows(), 12);
    }
}
