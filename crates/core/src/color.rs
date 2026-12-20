use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid color: {0}")]
pub struct InvalidColor(String);

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_lab(self) -> Lab {
        Lab::from_linear(self.to_linear())
    }

    pub fn to_linear(self) -> [f32; 3] {
        [self.r, self.g, self.b].map(|channel| srgb_to_linear(f32::from(channel) / 255.0))
    }

    pub fn from_linear(linear: [f32; 3]) -> Self {
        let [r, g, b] =
            linear.map(|value| (linear_to_srgb(value.clamp(0.0, 1.0)) * 255.0).round() as u8);
        Self { r, g, b }
    }

    pub fn is_light(self) -> bool {
        self.to_lab().l > 58.0
    }

    pub fn mix(self, other: Self, amount: f32) -> Self {
        let blend =
            |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
        Self::new(
            blend(self.r, other.r),
            blend(self.g, other.g),
            blend(self.b, other.b),
        )
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

impl FromStr for Rgb {
    type Err = InvalidColor;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidColor(text.to_owned());
        let digits = text.trim().trim_start_matches('#');
        if digits.len() != 6 || !digits.is_ascii() {
            return Err(invalid());
        }
        let value = u32::from_str_radix(digits, 16).map_err(|_| invalid())?;
        let [_, r, g, b] = value.to_be_bytes();
        Ok(Self { r, g, b })
    }
}

impl TryFrom<String> for Rgb {
    type Error = InvalidColor;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Rgb> for String {
    fn from(color: Rgb) -> Self {
        color.to_string()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

impl Lab {
    pub const fn new(l: f32, a: f32, b: f32) -> Self {
        Self { l, a, b }
    }

    pub fn from_linear([r, g, b]: [f32; 3]) -> Self {
        let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47;
        let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b;
        let z = (0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b) / 1.088_83;
        let [fx, fy, fz] = [x, y, z].map(lab_curve);
        Self {
            l: 116.0 * fy - 16.0,
            a: 500.0 * (fx - fy),
            b: 200.0 * (fy - fz),
        }
    }

    pub fn distance_squared(self, other: Self) -> f32 {
        (self.l - other.l).powi(2) + (self.a - other.a).powi(2) + (self.b - other.b).powi(2)
    }

    pub fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }

    pub fn hue_gap(self, other: Self) -> f32 {
        let gap = (self.b.atan2(self.a) - other.b.atan2(other.a)).to_degrees();
        let gap = gap.rem_euclid(360.0);
        gap.min(360.0 - gap)
    }

    pub fn plus(self, other: Self, scale: f32) -> Self {
        Self {
            l: self.l + other.l * scale,
            a: self.a + other.a * scale,
            b: self.b + other.b * scale,
        }
    }
}

fn lab_curve(value: f32) -> f32 {
    const EPSILON: f32 = 216.0 / 24389.0;
    const KAPPA: f32 = 24389.0 / 27.0;
    if value > EPSILON {
        value.cbrt()
    } else {
        (KAPPA * value + 16.0) / 116.0
    }
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

pub fn delta_e(first: Lab, second: Lab) -> f32 {
    let pow7 = |value: f32| value.powi(7);
    let chroma_weight = |chroma: f32| (pow7(chroma) / (pow7(chroma) + pow7(25.0))).sqrt();

    let mean_chroma = (first.a.hypot(first.b) + second.a.hypot(second.b)) / 2.0;
    let stretch = 1.0 + 0.5 * (1.0 - chroma_weight(mean_chroma));
    let (a1, a2) = (first.a * stretch, second.a * stretch);
    let (c1, c2) = (a1.hypot(first.b), a2.hypot(second.b));
    let (h1, h2) = (hue_degrees(a1, first.b), hue_degrees(a2, second.b));
    let has_hue = c1 * c2 > f32::EPSILON;

    let raw_hue_gap = h2 - h1;
    let hue_gap = match raw_hue_gap {
        _ if !has_hue => 0.0,
        gap if gap > 180.0 => gap - 360.0,
        gap if gap < -180.0 => gap + 360.0,
        gap => gap,
    };
    let mean_hue = match h1 + h2 {
        sum if !has_hue => sum,
        sum if raw_hue_gap.abs() <= 180.0 => sum / 2.0,
        sum if sum < 360.0 => (sum + 360.0) / 2.0,
        sum => (sum - 360.0) / 2.0,
    };

    let lightness_gap = second.l - first.l;
    let chroma_gap = c2 - c1;
    let hue_distance = 2.0 * (c1 * c2).sqrt() * (hue_gap / 2.0).to_radians().sin();

    let lightness_offset = ((first.l + second.l) / 2.0 - 50.0).powi(2);
    let mean_c = (c1 + c2) / 2.0;
    let hue_term = 1.0 - 0.17 * (mean_hue - 30.0).to_radians().cos()
        + 0.24 * (2.0 * mean_hue).to_radians().cos()
        + 0.32 * (3.0 * mean_hue + 6.0).to_radians().cos()
        - 0.20 * (4.0 * mean_hue - 63.0).to_radians().cos();
    let lightness_scale = 1.0 + 0.015 * lightness_offset / (20.0 + lightness_offset).sqrt();
    let chroma_scale = 1.0 + 0.045 * mean_c;
    let hue_scale = 1.0 + 0.015 * mean_c * hue_term;
    let rotation_angle = 60.0 * (-((mean_hue - 275.0) / 25.0).powi(2)).exp();
    let rotation = -2.0 * chroma_weight(mean_c) * rotation_angle.to_radians().sin();

    let lightness = lightness_gap / lightness_scale;
    let chroma = chroma_gap / chroma_scale;
    let hue = hue_distance / hue_scale;
    (lightness * lightness + chroma * chroma + hue * hue + rotation * chroma * hue)
        .max(0.0)
        .sqrt()
}

fn hue_degrees(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        0.0
    } else {
        b.atan2(a).to_degrees().rem_euclid(360.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_e_matches_published_ciede2000_pairs() {
        let pairs = [
            ((50.0, 2.6772, -79.7751), (50.0, 0.0, -82.7485), 2.0425),
            ((50.0, 3.1571, -77.2803), (50.0, 0.0, -82.7485), 2.8615),
            ((50.0, -1.3802, -84.2814), (50.0, 0.0, -82.7485), 1.0),
            ((50.0, 2.5, 0.0), (50.0, 0.0, -2.5), 4.3065),
            ((50.0, 2.5, 0.0), (73.0, 25.0, -18.0), 27.1492),
            (
                (60.2574, -34.0099, 36.2677),
                (60.4626, -34.1751, 39.4387),
                1.2644,
            ),
            ((2.0776, 0.0795, -1.135), (0.9033, -0.0636, -0.5514), 0.9082),
        ];
        for (first, second, expected) in pairs {
            let first = Lab::new(first.0, first.1, first.2);
            let second = Lab::new(second.0, second.1, second.2);
            assert!((delta_e(first, second) - expected).abs() < 0.001);
            assert!((delta_e(second, first) - expected).abs() < 0.001);
        }
    }

    #[test]
    fn srgb_round_trips_through_linear_light() {
        for value in 0..=255 {
            let color = Rgb::new(value, 255 - value, value / 2);
            assert_eq!(Rgb::from_linear(color.to_linear()), color);
        }
    }

    #[test]
    fn white_and_black_have_expected_lightness() {
        assert!((Rgb::new(255, 255, 255).to_lab().l - 100.0).abs() < 0.01);
        assert!(Rgb::new(0, 0, 0).to_lab().l.abs() < 0.01);
    }

    #[test]
    fn hex_parsing_rejects_malformed_text() {
        assert_eq!("#EBE9ED".parse(), Ok(Rgb::new(235, 233, 237)));
        for text in ["", "#12345", "#GG0000", "éé00"] {
            assert!(text.parse::<Rgb>().is_err());
        }
    }
}
