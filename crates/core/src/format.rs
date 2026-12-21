use serde::{Deserialize, Serialize};

use crate::weave::{MAX_SIDE, MIN_SIDE, Technique, pitch_mm};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Creation {
    Earrings,
    Bracelet,
    Brooch,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    Small,
    Classic,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub creation: Creation,
    pub size: Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub columns: usize,
    pub rows: usize,
    pub colors: usize,
}

pub const SHORTEST_BAND_MM: f32 = 120.0;
pub const LONGEST_BAND_MM: f32 = 240.0;
pub const USUAL_BAND_MM: f32 = 160.0;

impl Creation {
    pub const ALL: [Self; 4] = [Self::Earrings, Self::Bracelet, Self::Brooch, Self::Custom];

    pub fn sizes(self) -> &'static [Size] {
        match self {
            Self::Earrings | Self::Custom => &[Size::Classic],
            Self::Bracelet | Self::Brooch => &[Size::Small, Size::Classic, Size::Large],
        }
    }

    pub fn usual_size(self) -> Size {
        match self {
            Self::Brooch => Size::Small,
            Self::Earrings | Self::Bracelet | Self::Custom => Size::Classic,
        }
    }

    pub fn usual_technique(self) -> Technique {
        match self {
            Self::Bracelet => Technique::Loom,
            Self::Earrings | Self::Brooch | Self::Custom => Technique::BrickStitch,
        }
    }
}

impl Format {
    pub const fn new(creation: Creation, size: Size) -> Self {
        Self { creation, size }
    }

    pub fn is_band(self) -> bool {
        self.creation == Creation::Bracelet
    }

    pub fn limits(self, technique: Technique) -> Limits {
        let (columns, rows, colors) = match (self.creation, self.size) {
            (Creation::Earrings, _) => (15, 30, 6),
            (Creation::Brooch, Size::Small) => (20, 26, 7),
            (Creation::Brooch, Size::Classic) => (30, 38, 9),
            (Creation::Brooch, Size::Large) => (44, 56, 12),
            (Creation::Bracelet, size) => {
                let (width_mm, colors) = match size {
                    Size::Small => (9.5, 4),
                    Size::Classic => (17.0, 6),
                    Size::Large => (32.0, 8),
                };
                let (column_pitch, _) = pitch_mm(technique);
                ((width_mm / column_pitch).round() as usize, 60, colors)
            }
            (Creation::Custom, _) => (MAX_SIDE, MAX_SIDE, 12),
        };
        Limits {
            columns,
            rows,
            colors,
        }
    }

    pub fn suggest(
        self,
        technique: Technique,
        width_over_height: f32,
        proportions: f32,
    ) -> (usize, usize) {
        const FREE_SIZE: (usize, usize) = (15, 40);
        let limits = self.limits(technique);
        let aspect = soften(width_over_height, proportions);
        match self.creation {
            Creation::Custom => fit(technique, aspect, FREE_SIZE.0, FREE_SIZE.1),
            Creation::Bracelet => {
                let rows = rows_for(technique, limits.columns, aspect);
                (limits.columns, rows.clamp(MIN_SIDE, limits.rows))
            }
            Creation::Earrings | Creation::Brooch => {
                fit(technique, aspect, limits.columns, limits.rows)
            }
        }
    }
}

pub fn band_rows(technique: Technique, length_mm: f32) -> usize {
    let (_, row_pitch) = pitch_mm(technique);
    let length = length_mm.clamp(SHORTEST_BAND_MM, LONGEST_BAND_MM);
    (length / row_pitch).round() as usize
}

pub fn soften(width_over_height: f32, proportions: f32) -> f32 {
    const STRONGEST: f32 = 0.45;
    width_over_height
        .max(f32::EPSILON)
        .powf(1.0 - STRONGEST * proportions.clamp(0.0, 1.0))
}

pub fn rows_for(technique: Technique, columns: usize, width_over_height: f32) -> usize {
    crate::weave::rows_for_columns(technique, columns, width_over_height)
}

pub fn fit(
    technique: Technique,
    width_over_height: f32,
    max_columns: usize,
    max_rows: usize,
) -> (usize, usize) {
    let rows = rows_for(technique, max_columns, width_over_height);
    if rows <= max_rows {
        return (max_columns, rows);
    }
    let columns = crate::weave::columns_for_rows(technique, max_rows, width_over_height);
    (columns.min(max_columns), max_rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TECHNIQUES: [Technique; 2] = [Technique::BrickStitch, Technique::Loom];

    #[test]
    fn suggestions_never_exceed_the_limits() {
        for creation in Creation::ALL {
            for &size in creation.sizes() {
                for technique in TECHNIQUES {
                    let format = Format::new(creation, size);
                    let limits = format.limits(technique);
                    for aspect in [0.02, 0.25, 0.7, 1.0, 1.6, 40.0] {
                        for proportions in [0.0, 0.7, 1.0] {
                            let (columns, rows) = format.suggest(technique, aspect, proportions);
                            assert!((MIN_SIDE..=limits.columns).contains(&columns));
                            assert!((MIN_SIDE..=limits.rows).contains(&rows));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn earrings_stay_within_15_by_30() {
        let limits = Format::new(Creation::Earrings, Size::Classic).limits(Technique::BrickStitch);
        assert_eq!((limits.columns, limits.rows), (15, 30));
    }

    #[test]
    fn first_suggestions_stay_at_handmade_sizes() {
        for creation in [Creation::Custom, Creation::Brooch] {
            let format = Format::new(creation, creation.usual_size());
            let (columns, rows) = format.suggest(Technique::BrickStitch, 1.0, 0.7);
            assert!(
                columns <= 20 && columns * rows <= 520,
                "{creation:?} {columns}x{rows}"
            );
        }
    }

    #[test]
    fn slim_subjects_gain_width() {
        let format = Format::new(Creation::Earrings, Size::Classic);
        let (strict, _) = format.suggest(Technique::BrickStitch, 0.25, 0.0);
        let (adapted, rows) = format.suggest(Technique::BrickStitch, 0.25, 0.7);
        assert_eq!(rows, 30);
        assert!(
            strict <= 6 && (9..=11).contains(&adapted),
            "{strict} {adapted}"
        );
    }

    #[test]
    fn bracelets_keep_their_width_whatever_the_technique() {
        for size in [Size::Small, Size::Classic, Size::Large] {
            let widths = TECHNIQUES.map(|technique| {
                let limits = Format::new(Creation::Bracelet, size).limits(technique);
                limits.columns as f32 * pitch_mm(technique).0
            });
            assert!((widths[0] - widths[1]).abs() < 1.6, "{widths:?}");
        }
        assert_eq!(band_rows(Technique::Loom, USUAL_BAND_MM), 100);
        assert_eq!(band_rows(Technique::BrickStitch, USUAL_BAND_MM), 123);
    }
}
