mod assign;
mod palette;
mod sampling;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::bead::Bead;
use crate::color::{Lab, Rgb, delta_e};
use crate::pattern::{InvalidPattern, Pattern, Slot};
use crate::stitchable::make_stitchable;
use crate::weave::{Grid, Technique};

pub const MAX_COLORS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    Faithful,
    Simplified,
    Outlines,
    Custom,
}

impl Style {
    pub const PRESETS: [Self; 3] = [Self::Faithful, Self::Simplified, Self::Outlines];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tuning {
    pub smoothing: f32,
    pub outlines: f32,
    pub dithering: f32,
}

impl Tuning {
    pub fn preset(style: Style) -> Self {
        let (smoothing, outlines) = match style {
            Style::Faithful | Style::Custom => (0.8, 0.35),
            Style::Simplified => (6.0, 0.2),
            Style::Outlines => (3.5, 1.0),
        };
        Self {
            smoothing,
            outlines,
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
}

impl Recipe {
    pub fn preset(style: Style, max_colors: usize) -> Self {
        Self {
            style,
            tuning: Tuning::preset(style),
            max_colors,
            background: None,
        }
    }

    fn color_budget(&self) -> usize {
        let budget = match self.style {
            Style::Simplified => self.max_colors.div_ceil(2).max(3).min(self.max_colors),
            _ => self.max_colors,
        };
        budget.clamp(1, MAX_COLORS)
    }

    fn smallest_gain(&self) -> f32 {
        match self.style {
            Style::Faithful | Style::Custom => 0.05,
            Style::Outlines => 0.2,
            Style::Simplified => 0.4,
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
    let samples = sampling::sample(image, &grid);
    let colors = sampling::target_colors(&grid, &samples, recipe.tuning.outlines);
    let targets: Vec<Option<Lab>> = samples
        .iter()
        .zip(colors)
        .map(|(sample, color)| (sample.coverage >= 0.5).then_some(color))
        .collect();
    let calm = assign::flatten(&grid, &targets, recipe.tuning.smoothing);
    let visible: Vec<Lab> = calm.iter().flatten().copied().collect();
    if visible.is_empty() {
        return Err(ConversionError::EmptyImage);
    }

    let candidates: Vec<Lab> = available.iter().map(|bead| bead.color.to_lab()).collect();
    let needs_background = grid.technique() == Technique::Loom && visible.len() < targets.len();
    let background = needs_background.then(|| {
        recipe.background.clone().unwrap_or_else(|| {
            available[nearest(Rgb::new(255, 255, 255).to_lab(), &candidates)].clone()
        })
    });
    let budget = recipe.color_budget();
    let budget = (budget - usize::from(needs_background)).max(1);
    let chosen = palette::choose(&visible, &candidates, budget, recipe.smallest_gain());
    let chosen_labs: Vec<Lab> = chosen.iter().map(|&index| candidates[index]).collect();

    let mut slots = if recipe.tuning.dithering > 0.0 {
        assign::dither(&grid, &calm, &chosen_labs, recipe.tuning.dithering)
    } else {
        assign::smooth(&grid, &calm, &chosen_labs, recipe.tuning.smoothing)
    };
    make_stitchable(&grid, &mut slots);
    let color_gap = average_gap(&targets, &slots, &chosen_labs);

    let mut beads: Vec<Bead> = chosen
        .iter()
        .map(|&index| available[index].clone())
        .collect();
    if let Some(background) = background {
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
