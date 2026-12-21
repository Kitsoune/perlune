use std::collections::HashMap;

use super::labels::{Label, LabelMap, Region};
use crate::color::{Lab, delta_e};

const DARKEST_SKIN: f32 = 42.0;
const LOWEST_EYE_TOP: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Face {
    pub label: Label,
    pub left: (f32, f32),
    pub right: (f32, f32),
    pub eye_area: f32,
}

impl Face {
    pub fn find(map: &LabelMap, regions: &[Region], bead_area: f32) -> Option<Self> {
        let eyes: Vec<&Region> = regions
            .iter()
            .filter(|region| looks_like_an_eye(map, region, bead_area))
            .collect();
        let mut best: Option<(f32, Self)> = None;
        for (index, first) in eyes.iter().enumerate() {
            for second in &eyes[index + 1..] {
                let Some(score) = resemblance(map, first, second) else {
                    continue;
                };
                if best.as_ref().is_some_and(|(known, _)| *known >= score) {
                    continue;
                }
                let (left, right) = if first.center.0 < second.center.0 {
                    (first, second)
                } else {
                    (second, first)
                };
                let face = Self {
                    label: left.label,
                    left: left.center,
                    right: right.center,
                    eye_area: (left.area + right.area) as f32 / 2.0,
                };
                best = Some((score, face));
            }
        }
        best.map(|(_, face)| face)
    }

    pub fn eye_distance(&self) -> f32 {
        self.right.0 - self.left.0
    }

    pub fn center(&self) -> (f32, f32) {
        (
            (self.left.0 + self.right.0) / 2.0,
            (self.left.1 + self.right.1) / 2.0,
        )
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        let (center, unit) = (self.center(), self.eye_distance());
        (x - center.0).abs() < unit * 1.3 && (-0.8 * unit..1.3 * unit).contains(&(y - center.1))
    }

    pub fn is_on_axis(&self, x: f32) -> bool {
        (x - self.center().0).abs() < self.eye_distance() * 0.35
    }
}

fn looks_like_an_eye(map: &LabelMap, region: &Region, bead_area: f32) -> bool {
    let size = region.area as f32 / bead_area;
    let (width, height) = region.extent();
    let fullness = region.area as f32 / (width * height);
    (0.06..7.0).contains(&size)
        && map.colors[usize::from(region.label)].l < DARKEST_SKIN
        && region.contrast > 25.0
        && region.solidity > 0.1
        && fullness > 0.45
        && (0.35..2.4).contains(&(width / height))
}

fn resemblance(map: &LabelMap, first: &Region, second: &Region) -> Option<f32> {
    if first.label != second.label {
        return None;
    }
    let (small, large) = (first.area.min(second.area), first.area.max(second.area));
    let likeness = small as f32 / large as f32;
    let apart = (first.center.0 - second.center.0).abs();
    let slope = (first.center.1 - second.center.1).abs() / apart.max(1.0);
    let height = (first.center.1 + second.center.1) / 2.0 / map.height as f32;
    let room = apart / (large as f32).sqrt();
    let is_plausible = likeness > 0.45
        && slope < 0.3
        && (LOWEST_EYE_TOP..0.62).contains(&height)
        && room > 1.5
        && apart < map.width as f32 * 0.65;
    is_plausible.then(|| {
        let contrast = first.contrast.min(second.contrast) / 60.0;
        contrast + likeness - slope * 2.0 - height - room / 20.0
    })
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    pub color: Lab,
    pub center: (f32, f32),
    pub width: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Marks {
    pub nose: Option<Mark>,
    pub mouth: Option<Mark>,
    pub cheeks: Option<(Mark, Mark)>,
}

impl Marks {
    pub fn colors(&self) -> Vec<Lab> {
        let cheeks = self.cheeks.map(|(left, _)| left);
        [self.nose, self.mouth, cheeks]
            .into_iter()
            .flatten()
            .map(|mark| mark.color)
            .collect()
    }
}

struct Zone {
    area: usize,
    sum: (f32, f32),
    left: usize,
    right: usize,
    color: Lab,
}

impl Zone {
    fn center(&self) -> (f32, f32) {
        (self.sum.0 / self.area as f32, self.sum.1 / self.area as f32)
    }

    fn mark(&self) -> Mark {
        Mark {
            color: self.color,
            center: self.center(),
            width: (self.right - self.left + 1) as f32,
        }
    }
}

impl Face {
    pub fn marks(&self, map: &LabelMap, bead_area: f32) -> Marks {
        const DISTINCT: f32 = 12.0;
        let Some((zones_of_pixel, _)) = &map.outlined else {
            return Marks::default();
        };
        let unit = self.eye_distance();
        let color_at = |(x, y): (f32, f32)| {
            let (x, y) = (x as usize, y as usize);
            (x < map.width && y < map.height)
                .then(|| map.flat[y * map.width + x])
                .flatten()
        };
        let Some(skin) = color_at((self.left.0, self.left.1 + unit * 0.4)) else {
            return Marks::default();
        };
        let eye = map.colors[usize::from(self.label)];
        let mut zones: HashMap<u32, Zone> = HashMap::new();
        for (index, zone) in zones_of_pixel.iter().enumerate() {
            let (Some(zone), Some(color)) = (zone, map.flat[index]) else {
                continue;
            };
            let (x, y) = (index % map.width, index / map.width);
            let entry = zones.entry(*zone).or_insert(Zone {
                area: 0,
                sum: (0.0, 0.0),
                left: x,
                right: x,
                color,
            });
            entry.area += 1;
            entry.sum.0 += x as f32 + 0.5;
            entry.sum.1 += y as f32 + 0.5;
            entry.left = entry.left.min(x);
            entry.right = entry.right.max(x);
        }
        let (center_x, center_y) = self.center();
        let candidates: Vec<&Zone> = zones
            .values()
            .filter(|zone| {
                let size = zone.area as f32 / bead_area;
                (0.05..3.5).contains(&size)
                    && delta_e(zone.color, skin) > DISTINCT
                    && delta_e(zone.color, eye) > DISTINCT
                    && self.contains(zone.center())
            })
            .collect();
        let below = |zone: &Zone, from: f32, to: f32| {
            (center_y + unit * from..center_y + unit * to).contains(&zone.center().1)
        };
        let largest = |zones: Vec<&&Zone>| {
            zones
                .into_iter()
                .max_by_key(|zone| zone.area)
                .map(|zone| zone.mark())
        };
        let nose = largest(
            candidates
                .iter()
                .filter(|zone| {
                    (zone.center().0 - center_x).abs() < unit * 0.3 && below(zone, 0.1, 0.85)
                })
                .collect(),
        );
        let mouth_top = nose.map_or(0.4, |nose| (nose.center.1 - center_y) / unit + 0.1);
        let mouth = largest(
            candidates
                .iter()
                .filter(|zone| {
                    (zone.center().0 - center_x).abs() < unit * 0.4
                        && below(zone, mouth_top, 1.6)
                        && (zone.color.l < 55.0 || zone.color.a > 25.0)
                })
                .collect(),
        );
        let sides: Vec<&&Zone> = candidates
            .iter()
            .filter(|zone| {
                let apart = (zone.center().0 - center_x).abs();
                (unit * 0.35..unit * 1.2).contains(&apart) && below(zone, 0.0, 0.9)
            })
            .collect();
        let mut cheeks: Option<(usize, (Mark, Mark))> = None;
        for left in sides.iter().filter(|zone| zone.center().0 < center_x) {
            for right in sides.iter().filter(|zone| zone.center().0 > center_x) {
                let likeness = left.area.min(right.area) as f32 / left.area.max(right.area) as f32;
                let is_pair = delta_e(left.color, right.color) < 10.0
                    && (left.center().1 - right.center().1).abs() < unit * 0.25
                    && likeness > 0.4;
                let total = left.area + right.area;
                if is_pair && cheeks.is_none_or(|(known, _)| total > known) {
                    cheeks = Some((total, (left.mark(), right.mark())));
                }
            }
        }
        Marks {
            nose,
            mouth,
            cheeks: cheeks.map(|(_, pair)| pair),
        }
    }
}
