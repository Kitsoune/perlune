use image::RgbaImage;
use rayon::prelude::*;

use super::palette::{self, Selection};
use crate::color::{Lab, Rgb, delta_e};
use crate::photo::shrink_to_fit;

const WORKING_SIDE: u32 = 320;
const NEUTRAL_CHROMA: f32 = 12.0;
const DARK: f32 = 34.0;
const LIGHT: f32 = 70.0;

pub(super) type Label = u8;

#[derive(Clone, Copy, Debug)]
pub(super) struct LabelOptions {
    pub max_colors: usize,
    pub vividness: f32,
    pub rare_color_boost: f32,
    pub separation: f32,
    pub calming_rounds: usize,
}

#[derive(Clone, Debug)]
pub(super) struct LabelMap {
    pub width: usize,
    pub height: usize,
    pub labels: Vec<Option<Label>>,
    pub beads: Vec<usize>,
    pub colors: Vec<Lab>,
}

#[derive(Clone, Debug)]
pub(super) struct Region {
    pub label: Label,
    pub area: usize,
    pub center: (f32, f32),
    pub contrast: f32,
    pub solidity: f32,
}

impl LabelMap {
    pub fn new(image: &RgbaImage, candidates: &[Lab], options: &LabelOptions) -> Option<Self> {
        let image = shrink_to_fit(image.clone(), WORKING_SIDE);
        let (width, height) = (image.width() as usize, image.height() as usize);
        let pixels: Vec<Option<Lab>> = image
            .as_raw()
            .par_chunks_exact(4)
            .map(|pixel| {
                (pixel[3] >= 128).then(|| {
                    let lab = Rgb::new(pixel[0], pixel[1], pixel[2]).to_lab();
                    clarify(lab, options.vividness)
                })
            })
            .collect();
        let visible: Vec<Lab> = pixels.iter().flatten().copied().collect();
        if visible.is_empty() {
            return None;
        }
        let beads = palette::choose(
            &visible,
            candidates,
            &Selection {
                max_colors: options.max_colors,
                smallest_gain: 0.25,
                rare_color_boost: options.rare_color_boost,
                separation: options.separation,
                group_size: 5.0,
            },
        );
        let colors: Vec<Lab> = beads.iter().map(|&bead| candidates[bead]).collect();
        let labels = pixels
            .par_iter()
            .map(|pixel| pixel.map(|color| nearest_label(color, &colors)))
            .collect();
        let mut map = Self {
            width,
            height,
            labels,
            beads,
            colors,
        };
        for _ in 0..options.calming_rounds {
            map.calm();
        }
        Some(map)
    }

    pub fn at(&self, x: isize, y: isize) -> Option<Label> {
        let inside =
            (0..self.width as isize).contains(&x) && (0..self.height as isize).contains(&y);
        if inside {
            self.labels[y as usize * self.width + x as usize]
        } else {
            None
        }
    }

    fn calm(&mut self) {
        let calmed = (0..self.labels.len())
            .into_par_iter()
            .map(|index| {
                let label = self.labels[index]?;
                let (x, y) = ((index % self.width) as isize, (index / self.width) as isize);
                let mut votes = vec![0_u8; self.colors.len()];
                for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                    if let Some(near) = self.at(x + dx, y + dy) {
                        votes[usize::from(near)] += 1;
                    }
                }
                let strongest = votes.iter().copied().max().unwrap_or_default();
                if votes[usize::from(label)] == strongest {
                    Some(label)
                } else {
                    votes
                        .iter()
                        .position(|&count| count == strongest)
                        .map(|position| position as Label)
                }
            })
            .collect();
        self.labels = calmed;
    }

    pub fn regions(&self) -> Vec<Region> {
        let mut seen = vec![false; self.labels.len()];
        let mut regions = Vec::new();
        for start in 0..self.labels.len() {
            if seen[start] {
                continue;
            }
            if let Some(label) = self.labels[start] {
                regions.push(self.region_from(start, label, &mut seen));
            }
        }
        regions
    }

    fn region_from(&self, start: usize, label: Label, seen: &mut [bool]) -> Region {
        let mut pending = vec![start];
        seen[start] = true;
        let (mut area, mut sum_x, mut sum_y) = (0, 0.0, 0.0);
        let (mut border_gap, mut border, mut inner) = (0.0, 0.0, 0.0);
        while let Some(index) = pending.pop() {
            let (x, y) = (index % self.width, index / self.width);
            area += 1;
            sum_x += x as f32 + 0.5;
            sum_y += y as f32 + 0.5;
            let is_inner = (-1..=1).all(|dy| {
                (-1..=1).all(|dx| self.at(x as isize + dx, y as isize + dy) == Some(label))
            });
            inner += f32::from(u8::from(is_inner));
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (near_x, near_y) = (x as isize + dx, y as isize + dy);
                let Some(near) = self.at(near_x, near_y) else {
                    continue;
                };
                let position = near_y as usize * self.width + near_x as usize;
                if near != label {
                    let colors = (
                        self.colors[usize::from(label)],
                        self.colors[usize::from(near)],
                    );
                    border_gap += delta_e(colors.0, colors.1);
                    border += 1.0;
                } else if !seen[position] {
                    seen[position] = true;
                    pending.push(position);
                }
            }
        }
        Region {
            label,
            area,
            center: (sum_x / area as f32, sum_y / area as f32),
            contrast: if border > 0.0 {
                border_gap / border
            } else {
                0.0
            },
            solidity: inner / area as f32,
        }
    }
}

fn nearest_label(color: Lab, colors: &[Lab]) -> Label {
    (0..)
        .zip(colors)
        .min_by(|a, b| delta_e(color, *a.1).total_cmp(&delta_e(color, *b.1)))
        .map(|(label, _)| label)
        .unwrap_or_default()
}

fn clarify(color: Lab, vividness: f32) -> Lab {
    let chroma = color.a.hypot(color.b);
    let darkness = (DARK - color.l).max(0.0);
    if chroma < NEUTRAL_CHROMA + darkness * 0.4 * vividness {
        let lightness = if color.l < DARK {
            color.l * (1.0 - 0.8 * vividness)
        } else if color.l > LIGHT {
            100.0 - (100.0 - color.l) * (1.0 - 0.7 * vividness)
        } else {
            color.l
        };
        let fading = 1.0 - vividness * 0.8;
        return Lab::new(lightness, color.a * fading, color.b * fading);
    }
    let boost = 1.0 + 0.3 * vividness;
    Lab::new(color.l, color.a * boost, color.b * boost)
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    fn options(max_colors: usize) -> LabelOptions {
        LabelOptions {
            max_colors,
            vividness: 0.0,
            rare_color_boost: 0.6,
            separation: 0.0,
            calming_rounds: 1,
        }
    }

    fn candidates() -> Vec<Lab> {
        [(0, 0, 0), (255, 255, 255), (200, 20, 30)]
            .map(|(r, g, b)| Rgb::new(r, g, b).to_lab())
            .to_vec()
    }

    fn eye_on_white() -> RgbaImage {
        RgbaImage::from_fn(60, 60, |x, y| {
            let distance = (x as f32 - 20.0).hypot(y as f32 - 30.0);
            if distance < 5.0 {
                Rgba([0, 0, 0, 255])
            } else if x < 4 {
                Rgba([0, 0, 0, 0])
            } else {
                Rgba([255, 255, 255, 255])
            }
        })
    }

    #[test]
    fn regions_report_place_size_and_contrast() {
        let map = LabelMap::new(&eye_on_white(), &candidates(), &options(3)).unwrap();
        let regions = map.regions();
        assert_eq!(regions.len(), 2);
        let eye = regions.iter().min_by_key(|region| region.area).unwrap();
        assert!((eye.center.0 - 20.5).abs() < 1.0 && (eye.center.1 - 30.5).abs() < 1.0);
        assert!((60..95).contains(&eye.area));
        assert!(eye.contrast > 80.0 && eye.solidity > 0.3);
        assert_eq!(map.at(0, 0), None);
        assert_eq!(map.at(-1, 400), None);
    }

    #[test]
    fn calming_erases_single_pixels() {
        let mut image = RgbaImage::from_pixel(30, 30, Rgba([255, 255, 255, 255]));
        image.put_pixel(10, 10, Rgba([0, 0, 0, 255]));
        for x in 0..30 {
            image.put_pixel(x, 29, Rgba([0, 0, 0, 255]));
            image.put_pixel(x, 28, Rgba([0, 0, 0, 255]));
        }
        let map = LabelMap::new(&image, &candidates(), &options(2)).unwrap();
        assert_eq!(map.at(10, 10), map.at(5, 5));
        assert_ne!(map.at(10, 29), map.at(5, 5));
    }

    #[test]
    fn vividness_separates_dull_colors_and_cleans_neutrals() {
        let dull_red = Lab::new(45.0, 40.0, 20.0);
        assert!(clarify(dull_red, 1.0).a > 50.0);
        let light_gray = Lab::new(80.0, 2.0, 3.0);
        let cleaned = clarify(light_gray, 1.0);
        assert!(cleaned.l > 84.0 && cleaned.b.abs() < 1.5);
        assert_eq!(clarify(dull_red, 0.0), dull_red);
    }

    #[test]
    fn invisible_images_have_no_map() {
        assert!(LabelMap::new(&RgbaImage::new(8, 8), &candidates(), &options(3)).is_none());
    }
}
