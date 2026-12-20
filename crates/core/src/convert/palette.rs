use std::collections::HashMap;

use rayon::prelude::*;

use crate::color::{Lab, delta_e};

const REFINEMENT_ROUNDS: usize = 3;

#[derive(Clone, Copy, Debug)]
pub(super) struct Selection {
    pub max_colors: usize,
    pub smallest_gain: f32,
    pub rare_color_boost: f32,
    pub separation: f32,
    pub group_size: f32,
}

struct Costs<'a> {
    candidates: &'a [Lab],
    separation: f32,
    weights: Vec<f32>,
    by_candidate: Vec<Vec<f32>>,
}

impl<'a> Costs<'a> {
    fn new(targets: &[(Lab, f32)], candidates: &'a [Lab], selection: &Selection) -> Self {
        let groups = group_similar(targets, selection);
        let by_candidate = candidates
            .par_iter()
            .map(|&candidate| {
                groups
                    .iter()
                    .map(|&(color, _)| mismatch(color, candidate).powi(2))
                    .collect()
            })
            .collect();
        Self {
            candidates,
            separation: selection.separation,
            weights: groups.into_iter().map(|(_, weight)| weight).collect(),
            by_candidate,
        }
    }

    fn total_with(&self, current: &[f32], candidate: usize) -> f32 {
        self.by_candidate[candidate]
            .iter()
            .zip(current)
            .zip(&self.weights)
            .map(|((&cost, &best), &weight)| cost.min(best) * weight)
            .sum()
    }

    fn best_addition(&self, current: &[f32], chosen: &[usize]) -> Option<(usize, f32)> {
        (0..self.by_candidate.len())
            .into_par_iter()
            .filter(|&candidate| self.is_distinct(candidate, chosen))
            .map(|candidate| (candidate, self.total_with(current, candidate)))
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
    }

    fn is_distinct(&self, candidate: usize, chosen: &[usize]) -> bool {
        chosen.iter().all(|&other| {
            other != candidate
                && (self.separation <= 0.0
                    || delta_e(self.candidates[other], self.candidates[candidate])
                        >= self.separation)
        })
    }

    fn nearest_costs(&self, chosen: impl Iterator<Item = usize>) -> Vec<f32> {
        let mut best = vec![f32::MAX; self.weights.len()];
        for candidate in chosen {
            for (best, &cost) in best.iter_mut().zip(&self.by_candidate[candidate]) {
                *best = best.min(cost);
            }
        }
        best
    }

    fn average_gap(&self, total: f32) -> f32 {
        (total / self.weights.iter().sum::<f32>()).sqrt()
    }
}

pub(super) fn mismatch(target: Lab, bead: Lab) -> f32 {
    const HUE_WEIGHT: f32 = 0.5;
    const LARGEST_HUE_GAP: f32 = 40.0;
    let vividness = (target.chroma().min(bead.chroma()) / 60.0).min(1.0);
    let hue_gap = target.hue_gap(bead).min(LARGEST_HUE_GAP);
    delta_e(target, bead) + hue_gap * vividness * HUE_WEIGHT
}

fn group_similar(targets: &[(Lab, f32)], selection: &Selection) -> Vec<(Lab, f32)> {
    let mut groups: HashMap<[i32; 3], (Lab, f32)> = HashMap::new();
    for &(target, weight) in targets {
        let key = [target.l, target.a, target.b]
            .map(|value| (value / selection.group_size).round() as i32);
        let (sum, count) = groups.entry(key).or_default();
        *sum = sum.plus(target, weight);
        *count += weight;
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_unstable_by_key(|&(key, _)| key);
    groups
        .into_iter()
        .map(|(_, (sum, count))| {
            (
                Lab::default().plus(sum, 1.0 / count),
                count.powf(selection.rare_color_boost),
            )
        })
        .collect()
}

pub(super) fn choose(targets: &[Lab], candidates: &[Lab], selection: &Selection) -> Vec<usize> {
    let weighted: Vec<(Lab, f32)> = targets.iter().map(|&target| (target, 1.0)).collect();
    choose_weighted(&weighted, candidates, selection)
}

pub(super) fn choose_weighted(
    targets: &[(Lab, f32)],
    candidates: &[Lab],
    selection: &Selection,
) -> Vec<usize> {
    if targets.is_empty() || candidates.is_empty() || selection.max_colors == 0 {
        return Vec::new();
    }
    let costs = Costs::new(targets, candidates, selection);
    let mut chosen = Vec::new();
    let mut current = vec![f32::MAX; costs.weights.len()];
    let mut gap = f32::MAX;
    while chosen.len() < selection.max_colors {
        let Some((candidate, total)) = costs.best_addition(&current, &chosen) else {
            break;
        };
        let new_gap = costs.average_gap(total);
        if !chosen.is_empty() && gap - new_gap < selection.smallest_gain {
            break;
        }
        gap = new_gap;
        chosen.push(candidate);
        current = costs.nearest_costs(chosen.iter().copied());
    }
    refine(&costs, &mut chosen);
    chosen
}

fn refine(costs: &Costs<'_>, chosen: &mut [usize]) {
    for _ in 0..REFINEMENT_ROUNDS {
        let mut improved = false;
        for position in 0..chosen.len() {
            let others: Vec<usize> = chosen
                .iter()
                .enumerate()
                .filter(|&(other, _)| other != position)
                .map(|(_, &candidate)| candidate)
                .collect();
            let without = costs.nearest_costs(others.iter().copied());
            let total = costs.total_with(&without, chosen[position]);
            if let Some((candidate, better)) = costs.best_addition(&without, &others)
                && better < total * 0.999
            {
                chosen[position] = candidate;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;

    fn selection(max_colors: usize, smallest_gain: f32) -> Selection {
        Selection {
            max_colors,
            smallest_gain,
            rare_color_boost: 0.7,
            separation: 0.0,
            group_size: 3.0,
        }
    }

    fn labs(colors: &[(u8, u8, u8)]) -> Vec<Lab> {
        colors
            .iter()
            .map(|&(r, g, b)| Rgb::new(r, g, b).to_lab())
            .collect()
    }

    #[test]
    fn picks_exactly_the_beads_present_in_the_image() {
        let candidates = labs(&[
            (0, 0, 0),
            (255, 255, 255),
            (200, 0, 0),
            (0, 160, 0),
            (0, 0, 200),
            (128, 128, 128),
        ]);
        let targets = [vec![candidates[2]; 40], vec![candidates[4]; 5]].concat();
        let mut chosen = choose(&targets, &candidates, &selection(6, 0.1));
        chosen.sort_unstable();
        assert_eq!(chosen, [2, 4]);
    }

    #[test]
    fn respects_the_color_budget() {
        let candidates: Vec<_> = (0..40)
            .map(|step| Rgb::new(step * 6, 255 - step * 6, 120).to_lab())
            .collect();
        for budget in 1..=8 {
            let chosen = choose(&candidates, &candidates, &selection(budget, 0.0));
            assert_eq!(chosen.len(), budget);
        }
        assert!(choose(&candidates, &candidates, &selection(0, 0.0)).is_empty());
        assert!(choose(&candidates, &[], &selection(5, 0.0)).is_empty());
        assert!(choose(&[], &candidates, &selection(5, 0.0)).is_empty());
    }

    #[test]
    fn small_contrasting_details_are_kept_among_large_gradients() {
        let candidates: Vec<_> = (0..=25)
            .map(|step| Rgb::new(step * 10, step * 10, step * 10).to_lab())
            .chain([Rgb::new(220, 20, 30).to_lab()])
            .collect();
        let mut targets: Vec<_> = (0..4000)
            .map(|index| {
                let gray = (index / 16) as u8;
                Rgb::new(gray, gray, gray).to_lab()
            })
            .collect();
        targets.extend(vec![Rgb::new(215, 25, 35).to_lab(); 20]);
        assert!(choose(&targets, &candidates, &selection(6, 0.0)).contains(&26));
    }

    #[test]
    fn separation_keeps_chosen_beads_clearly_different() {
        let candidates: Vec<_> = (0..=25)
            .map(|step| Rgb::new(step * 10, step * 10, step * 10).to_lab())
            .collect();
        let strict = Selection {
            separation: 20.0,
            ..selection(8, 0.0)
        };
        let chosen = choose(&candidates, &candidates, &strict);
        assert!(chosen.len() >= 3);
        for (position, &first) in chosen.iter().enumerate() {
            for &second in &chosen[position + 1..] {
                assert!(delta_e(candidates[first], candidates[second]) >= 20.0);
            }
        }
    }
}
