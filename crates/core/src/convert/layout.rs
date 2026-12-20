use super::face::Face;
use super::labels::LabelMap;

const MIRROR_THRESHOLD: f32 = 0.68;
const NARROWEST_SHARE: f32 = 0.55;
const WIDEST_SHARE: f32 = 1.9;

#[derive(Clone, Debug)]
pub(super) struct Axis {
    start: f32,
    positions: Vec<f32>,
}

impl Axis {
    fn new(start: f32, importance: &[f32], strength: f32) -> Self {
        let average = importance.iter().sum::<f32>() / importance.len() as f32;
        let mut total = 0.0;
        let mut positions = vec![0.0];
        for &value in importance {
            let relative = if average > 0.0 { value / average } else { 1.0 };
            let share = 1.0 + strength * (relative.clamp(NARROWEST_SHARE, WIDEST_SHARE) - 1.0);
            total += share;
            positions.push(total);
        }
        for position in &mut positions {
            *position /= total;
        }
        Self { start, positions }
    }

    pub fn to_source(&self, position: f32) -> f32 {
        let last = self.positions.len() - 1;
        if position <= 0.0 {
            return self.start + position * last as f32;
        }
        if position >= 1.0 {
            return self.start + last as f32 * position;
        }
        let after = self.positions.partition_point(|&known| known <= position);
        let (low, high) = (self.positions[after - 1], self.positions[after]);
        self.start + (after - 1) as f32 + (position - low) / (high - low)
    }

    pub fn to_grid(&self, source: f32) -> f32 {
        let local = (source - self.start).clamp(0.0, (self.positions.len() - 1) as f32);
        let index = (local as usize).min(self.positions.len() - 2);
        let fraction = local - index as f32;
        self.positions[index] + (self.positions[index + 1] - self.positions[index]) * fraction
    }
}

#[derive(Clone, Debug)]
pub(super) struct Layout {
    pub across: Axis,
    pub down: Axis,
    pub mirror: Option<f32>,
}

impl Layout {
    pub fn new(
        map: &LabelMap,
        proportions: f32,
        allow_symmetry: bool,
        face: Option<&Face>,
    ) -> Self {
        let mirror = allow_symmetry.then(|| mirror_axis(map)).flatten();
        let (start, span) = match mirror {
            Some(axis) => {
                let half = axis.max(map.width as f32 - axis).ceil();
                (axis - half, (half * 2.0) as usize)
            }
            None => (0.0, map.width),
        };
        let mut columns = spread(&changes_across(map, start, span));
        let mut rows = spread(&changes_down(map));
        if let Some(face) = face {
            let ((x, y), unit) = (face.center(), face.eye_distance());
            favor(&mut columns, x - start - unit * 1.1, x - start + unit * 1.1);
            favor(&mut rows, y - unit * 0.6, y + unit * 1.1);
        }
        if mirror.is_some() {
            make_even(&mut columns);
        }
        Self {
            across: Axis::new(start, &columns, proportions),
            down: Axis::new(0.0, &rows, proportions),
            mirror,
        }
    }
}

fn changes_down(map: &LabelMap) -> Vec<f32> {
    (0..map.height)
        .map(|y| {
            let changed = (0..map.width)
                .filter(|&x| map.at(x as isize, y as isize) != map.at(x as isize, y as isize - 1))
                .count();
            changed as f32
        })
        .collect()
}

fn changes_across(map: &LabelMap, start: f32, span: usize) -> Vec<f32> {
    (0..span)
        .map(|offset| {
            let x = (start + offset as f32).round() as isize;
            let changed = (0..map.height)
                .filter(|&y| map.at(x, y as isize) != map.at(x - 1, y as isize))
                .count();
            changed as f32
        })
        .collect()
}

fn favor(values: &mut [f32], from: f32, to: f32) {
    const FACE_BONUS: f32 = 1.25;
    let average = values.iter().sum::<f32>() / values.len() as f32;
    for (index, value) in values.iter_mut().enumerate() {
        if (from..to).contains(&(index as f32)) {
            *value = value.max(average) * FACE_BONUS;
        }
    }
}

fn make_even(values: &mut [f32]) {
    let last = values.len() - 1;
    for index in 0..values.len() / 2 {
        let average = (values[index] + values[last - index]) / 2.0;
        values[index] = average;
        values[last - index] = average;
    }
}

fn spread(values: &[f32]) -> Vec<f32> {
    let reach = (values.len() / 16).max(1);
    (0..values.len())
        .map(|index| {
            let from = index.saturating_sub(reach);
            let to = (index + reach + 1).min(values.len());
            values[from..to].iter().sum::<f32>() / (to - from) as f32
        })
        .collect()
}

fn mirror_axis(map: &LabelMap) -> Option<f32> {
    let middle = map.width as f32 / 2.0;
    let reach = (map.width as f32 * 0.24).ceil() as i32;
    (-reach..=reach)
        .map(|shift| {
            let axis = middle + shift as f32 / 2.0;
            (axis, mirror_score(map, axis))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|&(_, score)| score >= MIRROR_THRESHOLD)
        .map(|(axis, _)| axis)
}

fn mirror_score(map: &LabelMap, axis: f32) -> f32 {
    let (mut agreeing, mut compared) = (0_usize, 0_usize);
    for y in (0..map.height).step_by(2) {
        for x in 0..map.width {
            let label = map.at(x as isize, y as isize);
            if label.is_none() {
                continue;
            }
            let mirrored = (2.0 * axis - 1.0 - x as f32).round() as isize;
            compared += 1;
            agreeing += usize::from(map.at(mirrored, y as isize) == label);
        }
    }
    agreeing as f32 / compared.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(drawing: &[&str]) -> LabelMap {
        LabelMap {
            width: drawing[0].len(),
            height: drawing.len(),
            labels: drawing
                .iter()
                .flat_map(|row| row.bytes())
                .map(|mark| (mark != b'.').then(|| mark - b'a'))
                .collect(),
            beads: Vec::new(),
            colors: Vec::new(),
            outlined: None,
            flat: Vec::new(),
            weights: Vec::new(),
            limbs: Vec::new(),
        }
    }

    #[test]
    fn axes_convert_both_ways() {
        let importance: Vec<f32> = (0..100).map(|index| (index % 17) as f32).collect();
        for strength in [0.0, 0.6, 1.0] {
            let axis = Axis::new(-5.0, &importance, strength);
            for step in 0..=20 {
                let position = step as f32 / 20.0;
                let source = axis.to_source(position);
                assert!((axis.to_grid(source) - position).abs() < 1e-3);
            }
            assert!((axis.to_source(0.0) + 5.0).abs() < 1e-3);
            assert!((axis.to_source(1.0) - 95.0).abs() < 1e-3);
        }
    }

    #[test]
    fn busy_rows_receive_more_beads_than_plain_ones() {
        let mut drawing = ["abababab", "babababa"].repeat(10);
        drawing.extend(vec!["aaaaaaaa"; 60]);
        let map = map(&drawing);
        let plain = Layout::new(&map, 0.0, false, None).down.to_grid(20.0);
        let adapted = Layout::new(&map, 1.0, false, None).down.to_grid(20.0);
        assert!((plain - 0.25).abs() < 0.01);
        assert!(adapted > 0.38, "{adapted}");
    }

    #[test]
    fn symmetry_is_found_even_off_center() {
        let symmetric = map(&["..abba....", "..aaaa....", ".baaaab...", "..b..b...."].repeat(5));
        let axis = Layout::new(&symmetric, 0.0, true, None).mirror;
        assert!((axis.unwrap() - 4.0).abs() < 0.3, "{axis:?}");
        let lopsided = map(&["aaabbbbbbb", "aaaabbbbbb", "aabbbbbbbb"].repeat(5));
        assert_eq!(Layout::new(&lopsided, 0.0, true, None).mirror, None);
        assert_eq!(Layout::new(&symmetric, 0.0, false, None).mirror, None);
    }
}
