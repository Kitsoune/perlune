mod assign;
mod face;
mod flatten;
mod labels;
mod layout;
mod miniature;
mod palette;
mod sampling;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use self::labels::LabelOptions;
use self::miniature::{Approach, miniature};
use self::palette::Selection;
use crate::bead::Bead;
use crate::color::{Lab, Rgb, delta_e};
use crate::pattern::{InvalidPattern, Pattern, Slot};
use crate::photo::{shrink_to_fit, trim};
use crate::stitchable::make_stitchable;
use crate::weave::{Grid, Technique};

pub(crate) use self::flatten::is_shadow;

pub const MAX_COLORS: usize = 60;
const SOFTNESS: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[serde(alias = "outlines")]
    Recognition,
    Silhouette,
    #[serde(alias = "simplified")]
    Colors,
    #[serde(rename = "faithful")]
    Detailed,
    Custom,
}

impl Style {
    pub const PRESETS: [Self; 3] = [Self::Recognition, Self::Silhouette, Self::Colors];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "TuningFile")]
pub struct Tuning {
    pub detail: f32,
    pub flatness: f32,
    pub proportions: f32,
    pub vividness: f32,
    pub symmetry: bool,
    pub dithering: f32,
}

#[derive(Deserialize)]
struct TuningFile {
    #[serde(alias = "outlines")]
    detail: Option<f32>,
    flatness: Option<f32>,
    smoothing: Option<f32>,
    proportions: Option<f32>,
    vividness: Option<f32>,
    symmetry: Option<bool>,
    dithering: Option<f32>,
}

impl From<TuningFile> for Tuning {
    fn from(file: TuningFile) -> Self {
        const OLD_SMOOTHING_RANGE: f32 = 8.0;
        let default = Self::preset(Style::Recognition);
        let old_flatness = file
            .smoothing
            .map(|smoothing| smoothing / OLD_SMOOTHING_RANGE);
        Self {
            detail: file.detail.unwrap_or(default.detail),
            flatness: file
                .flatness
                .or(old_flatness)
                .unwrap_or(default.flatness)
                .clamp(0.0, 1.0),
            proportions: file.proportions.unwrap_or(default.proportions),
            vividness: file.vividness.unwrap_or(default.vividness),
            symmetry: file.symmetry.unwrap_or(default.symmetry),
            dithering: file.dithering.unwrap_or(default.dithering),
        }
    }
}

impl Tuning {
    pub fn preset(style: Style) -> Self {
        let (detail, flatness, proportions, vividness) = match style {
            Style::Recognition | Style::Custom => (1.0, 0.35, 0.7, 0.6),
            Style::Silhouette => (0.0, 1.0, 0.0, 1.0),
            Style::Colors => (0.0, 0.8, 0.35, 0.8),
            Style::Detailed => (0.35, 0.1, 0.0, 0.0),
        };
        Self {
            detail,
            flatness,
            proportions,
            vividness,
            symmetry: style != Style::Detailed,
            dithering: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub style: Style,
    pub tuning: Tuning,
    pub max_colors: usize,
    pub background: Option<Bead>,
    pub fill_background: bool,
}

impl Recipe {
    pub fn preset(style: Style, max_colors: usize) -> Self {
        Self {
            style,
            tuning: Tuning::preset(style),
            max_colors,
            background: None,
            fill_background: false,
        }
    }

    fn color_budget(&self) -> usize {
        const SILHOUETTE_COLORS: usize = 4;
        match self.style {
            Style::Silhouette => self.max_colors.min(SILHOUETTE_COLORS),
            _ => self.max_colors,
        }
        .clamp(1, MAX_COLORS)
    }

    fn uses_miniature(&self) -> bool {
        match self.style {
            Style::Recognition | Style::Silhouette | Style::Colors => true,
            Style::Detailed => false,
            Style::Custom => self.tuning.dithering <= 0.0,
        }
    }

    fn approach(&self, max_colors: usize) -> Approach {
        let (rare_color_boost, separation, calming_rounds, occupancy, smallest_patch) =
            match self.style {
                Style::Silhouette => (1.0, 22.0, 4, 0.5, 5),
                Style::Colors => (0.9, 14.0, 3, 0.5, 4),
                _ => (0.75, 13.0, 1, 0.45, 2),
            };
        Approach {
            labels: LabelOptions {
                max_colors,
                vividness: self.tuning.vividness,
                rare_color_boost,
                separation,
                calming_rounds,
                softness: SOFTNESS,
                columns: 0,
            },
            proportions: self.tuning.proportions,
            symmetry: self.tuning.symmetry,
            detail: self.tuning.detail,
            flatness: self.tuning.flatness,
            occupancy,
            smallest_patch,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conversion {
    pub pattern: Pattern,
    pub color_gap: f32,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConversionError {
    #[error("no bead is available for this pattern")]
    NoBeads,
    #[error("the image has no visible part")]
    EmptyImage,
    #[error(transparent)]
    Inconsistent(#[from] InvalidPattern),
}

pub fn convert(
    image: &RgbaImage,
    grid: Grid,
    available: &[Bead],
    recipe: &Recipe,
) -> Result<Conversion, ConversionError> {
    if available.is_empty() {
        return Err(ConversionError::NoBeads);
    }
    let candidates: Vec<Lab> = available.iter().map(|bead| bead.color.to_lab()).collect();
    let fills = grid.technique() == Technique::Loom || recipe.fill_background;
    let budget = recipe.color_budget();
    let draft = if recipe.uses_miniature() {
        simplified(image, &grid, &candidates, recipe, budget, fills)
    } else {
        detailed(image, &grid, &candidates, recipe, budget, fills)
    };
    let Draft {
        mut slots,
        gaps,
        chosen,
        color_gap,
    } = draft.ok_or(ConversionError::EmptyImage)?;
    if !fills {
        make_stitchable(&grid, &mut slots, &gaps);
    }

    let mut beads: Vec<Bead> = chosen
        .iter()
        .map(|&index| available[index].clone())
        .collect();
    if fills && slots.contains(&None) {
        let background = recipe.background.clone().unwrap_or_else(|| {
            let white = Rgb::new(255, 255, 255).to_lab();
            available[nearest(white, &candidates)].clone()
        });
        let known = beads.iter().position(|bead| *bead == background);
        let slot = known.unwrap_or_else(|| {
            beads.push(background);
            beads.len() - 1
        }) as Slot;
        for empty in slots.iter_mut().filter(|slot| slot.is_none()) {
            *empty = Some(slot);
        }
    }
    let (beads, slots) = most_used_first(beads, slots);
    Ok(Conversion {
        pattern: Pattern::new(grid, beads, slots)?,
        color_gap,
    })
}

pub fn pick_beads(colors: &[Lab], available: &[Bead], max_colors: usize) -> Vec<usize> {
    let candidates: Vec<Lab> = available.iter().map(|bead| bead.color.to_lab()).collect();
    palette::choose(
        colors,
        &candidates,
        &Selection {
            max_colors,
            smallest_gain: 0.4,
            rare_color_boost: 0.6,
            separation: 12.0,
            group_size: 2.0,
        },
    )
}

struct Draft {
    slots: Vec<Option<Slot>>,
    gaps: Vec<usize>,
    chosen: Vec<usize>,
    color_gap: f32,
}

fn has_hidden_pixels(image: &RgbaImage) -> bool {
    image.pixels().any(|pixel| pixel[3] < 128)
}

const LARGEST_WORKING_SIDE: u32 = 640;

fn simplified(
    image: &RgbaImage,
    grid: &Grid,
    candidates: &[Lab],
    recipe: &Recipe,
    budget: usize,
    fills: bool,
) -> Option<Draft> {
    let image = trim(&shrink_to_fit(image.clone(), LARGEST_WORKING_SIDE))?;
    let needs_background = fills && has_hidden_pixels(&image);
    let budget = (budget - usize::from(needs_background && budget > 1)).max(1);
    let result = miniature(&image, grid, candidates, &recipe.approach(budget))?;
    Some(Draft {
        slots: result.slots,
        gaps: result.gaps,
        chosen: result.beads,
        color_gap: result.color_gap,
    })
}

fn detailed(
    image: &RgbaImage,
    grid: &Grid,
    candidates: &[Lab],
    recipe: &Recipe,
    budget: usize,
    fills: bool,
) -> Option<Draft> {
    const SMOOTHING_RANGE: f32 = 8.0;
    let smoothing = recipe.tuning.flatness * SMOOTHING_RANGE;
    let samples = sampling::sample(image, grid);
    let colors = sampling::target_colors(grid, &samples, recipe.tuning.detail);
    let targets: Vec<Option<Lab>> = samples
        .iter()
        .zip(colors)
        .map(|(sample, color)| (sample.coverage >= 0.5).then_some(color))
        .collect();
    let calm = assign::flatten(grid, &targets, smoothing);
    let visible: Vec<Lab> = calm.iter().flatten().copied().collect();
    if visible.is_empty() {
        return None;
    }
    let needs_background = fills && visible.len() < targets.len();
    let chosen = palette::choose(
        &visible,
        candidates,
        &Selection {
            max_colors: (budget - usize::from(needs_background)).max(1),
            smallest_gain: 0.05,
            rare_color_boost: 0.7,
            separation: 0.0,
            group_size: 3.0,
        },
    );
    let colors: Vec<Lab> = chosen.iter().map(|&index| candidates[index]).collect();
    let slots = if recipe.tuning.dithering > 0.0 {
        assign::dither(grid, &calm, &colors, recipe.tuning.dithering)
    } else {
        assign::smooth(grid, &calm, &colors, smoothing)
    };
    let color_gap = average_gap(&targets, &slots, &colors);
    Some(Draft {
        slots,
        gaps: Vec::new(),
        chosen,
        color_gap,
    })
}

fn nearest(target: Lab, candidates: &[Lab]) -> usize {
    (0..candidates.len())
        .min_by(|&a, &b| delta_e(target, candidates[a]).total_cmp(&delta_e(target, candidates[b])))
        .unwrap_or_default()
}

fn average_gap(targets: &[Option<Lab>], slots: &[Option<Slot>], palette: &[Lab]) -> f32 {
    let (sum, count) = targets
        .iter()
        .zip(slots)
        .filter_map(|(target, slot)| Some(delta_e((*target)?, palette[usize::from((*slot)?)])))
        .fold((0.0, 0.0), |(sum, count), gap| (sum + gap, count + 1.0));
    if count > 0.0 { sum / count } else { 0.0 }
}

fn most_used_first(beads: Vec<Bead>, slots: Vec<Option<Slot>>) -> (Vec<Bead>, Vec<Option<Slot>>) {
    let mut counts = vec![0_usize; beads.len()];
    for &slot in slots.iter().flatten() {
        counts[usize::from(slot)] += 1;
    }
    let mut order: Vec<usize> = (0..beads.len()).filter(|&slot| counts[slot] > 0).collect();
    order.sort_by_key(|&slot| std::cmp::Reverse(counts[slot]));
    let mut new_slots = vec![0; beads.len()];
    for (position, &slot) in (0..).zip(&order) {
        new_slots[slot] = position;
    }
    let slots = slots
        .into_iter()
        .map(|slot| slot.map(|slot| new_slots[usize::from(slot)]))
        .collect();
    let beads = order.into_iter().map(|slot| beads[slot].clone()).collect();
    (beads, slots)
}
