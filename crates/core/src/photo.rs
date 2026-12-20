use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::color::{Lab, Rgb};
use crate::mask::Mask;

pub const WORKING_SIDE: u32 = 1600;

#[derive(Debug, thiserror::Error)]
pub enum PhotoError {
    #[error("the image cannot be read: {0}")]
    Unreadable(#[from] image::ImageError),
    #[error("the image file cannot be opened: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pixels: RgbaImage,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Crop {
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Adjustments {
    pub crop: Crop,
    pub brightness: f32,
    pub contrast: f32,
}

impl Default for Adjustments {
    fn default() -> Self {
        Self {
            crop: Crop::FULL,
            brightness: 0.0,
            contrast: 0.0,
        }
    }
}

impl Photo {
    pub fn open(path: &Path) -> Result<Self, PhotoError> {
        Self::from_bytes(&std::fs::read(path)?)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PhotoError> {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        Ok(Self::from_pixels(image.into_rgba8()))
    }

    pub fn from_pixels(pixels: RgbaImage) -> Self {
        Self {
            pixels: shrink_to_fit(pixels, WORKING_SIDE),
        }
    }

    pub fn pixels(&self) -> &RgbaImage {
        &self.pixels
    }

    pub fn encode(&self) -> Result<Vec<u8>, PhotoError> {
        let mut bytes = Cursor::new(Vec::new());
        if self.pixels.pixels().all(|pixel| pixel[3] == 255) {
            let opaque = DynamicImage::ImageRgba8(self.pixels.clone()).into_rgb8();
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);
            opaque.write_with_encoder(encoder)?;
        } else {
            self.pixels.write_to(&mut bytes, ImageFormat::Png)?;
        }
        Ok(bytes.into_inner())
    }

    pub fn crop_size(&self, crop: Crop) -> (u32, u32) {
        let (_, _, width, height) = self.crop_pixels(crop);
        (width, height)
    }

    fn crop_pixels(&self, crop: Crop) -> (u32, u32, u32, u32) {
        let (width, height) = self.pixels.dimensions();
        let start =
            |offset: f32, side: u32| ((offset.clamp(0.0, 1.0) * side as f32) as u32).min(side - 1);
        let (x, y) = (start(crop.x, width), start(crop.y, height));
        let extent = |share: f32, side: u32, origin: u32| {
            ((share.clamp(0.0, 1.0) * side as f32).round() as u32).clamp(1, side - origin)
        };
        (
            x,
            y,
            extent(crop.width, width, x),
            extent(crop.height, height, y),
        )
    }

    pub fn plain_background_mask(&self, crop: Crop, tolerance: f32) -> Mask {
        let (left, top, width, height) = self.crop_pixels(crop);
        let mut cropped = imageops::crop_imm(&self.pixels, left, top, width, height).to_image();
        remove_background(&mut cropped, tolerance);
        Mask::from_fn(self.pixels.width(), self.pixels.height(), |x, y| {
            let inside = (left..left + width).contains(&x) && (top..top + height).contains(&y);
            !inside || cropped.get_pixel(x - left, y - top)[3] >= 128
        })
    }

    pub fn develop(&self, adjustments: &Adjustments, mask: Option<&Mask>) -> RgbaImage {
        let (x, y, width, height) = self.crop_pixels(adjustments.crop);
        let mut image = match mask {
            Some(mask) => {
                let mut masked = self.pixels.clone();
                mask.apply(&mut masked);
                imageops::crop_imm(&masked, x, y, width, height).to_image()
            }
            None => imageops::crop_imm(&self.pixels, x, y, width, height).to_image(),
        };
        adjust_light(&mut image, adjustments.brightness, adjustments.contrast);
        image
    }
}

pub fn trim(image: &RgbaImage) -> Option<RgbaImage> {
    let visible = image
        .enumerate_pixels()
        .filter(|(_, _, pixel)| pixel[3] >= 128)
        .map(|(x, y, _)| (x, y));
    let (left, top, right, bottom) = visible.fold(
        (u32::MAX, u32::MAX, 0, 0),
        |(left, top, right, bottom), (x, y)| (left.min(x), top.min(y), right.max(x), bottom.max(y)),
    );
    (left <= right && top <= bottom).then(|| {
        imageops::crop_imm(image, left, top, right - left + 1, bottom - top + 1).to_image()
    })
}

fn adjust_light(image: &mut RgbaImage, brightness: f32, contrast: f32) {
    if brightness == 0.0 && contrast == 0.0 {
        return;
    }
    let curve: [u8; 256] = std::array::from_fn(|value| {
        let centered = value as f32 / 255.0 - 0.5;
        let adjusted = centered * (1.0 + contrast) + 0.5 + brightness * 0.5;
        (adjusted.clamp(0.0, 1.0) * 255.0).round() as u8
    });
    for pixel in image.pixels_mut() {
        for channel in &mut pixel.0[..3] {
            *channel = curve[usize::from(*channel)];
        }
    }
}

pub(crate) fn shrink_to_fit(image: RgbaImage, longest_side: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest <= longest_side {
        return image;
    }
    let scaled = |side: u32| {
        ((f64::from(side) * f64::from(longest_side) / f64::from(longest)).round() as u32).max(1)
    };
    resize_keeping_alpha(image, scaled(width), scaled(height))
}

fn resize_keeping_alpha(mut image: RgbaImage, width: u32, height: u32) -> RgbaImage {
    let opaque = image.pixels().all(|pixel| pixel[3] == 255);
    if opaque {
        return imageops::resize(&image, width, height, FilterType::Triangle);
    }
    for pixel in image.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = (u16::from(*channel) * alpha / 255) as u8;
        }
    }
    let mut resized = imageops::resize(&image, width, height, FilterType::Triangle);
    for pixel in resized.pixels_mut() {
        let alpha = u16::from(pixel[3]).max(1);
        for channel in &mut pixel.0[..3] {
            *channel = (u16::from(*channel) * 255 / alpha).min(255) as u8;
        }
    }
    resized
}

fn remove_background(image: &mut RgbaImage, tolerance: f32) {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let labs: Vec<Option<Lab>> = image
        .as_raw()
        .par_chunks_exact(4)
        .map(|p| (p[3] >= 128).then(|| Rgb::new(p[0], p[1], p[2]).to_lab()))
        .collect();
    let border: Vec<usize> = (0..width)
        .flat_map(|x| [x, (height - 1) * width + x])
        .chain((0..height).flat_map(|y| [y * width, y * width + width - 1]))
        .collect();
    let references = dominant_colors(border.iter().filter_map(|&index| labs[index]), tolerance);
    let limit = tolerance * tolerance;
    let is_background = |index: usize| {
        labs[index].is_none_or(|lab| {
            references
                .iter()
                .any(|reference| reference.distance_squared(lab) <= limit)
        })
    };

    let mut visited = vec![false; width * height];
    let mut queue = VecDeque::new();
    let visit = |index: usize, visited: &mut Vec<bool>, queue: &mut VecDeque<usize>| {
        if !visited[index] && is_background(index) {
            visited[index] = true;
            queue.push_back(index);
        }
    };
    for index in border {
        visit(index, &mut visited, &mut queue);
    }
    while let Some(index) = queue.pop_front() {
        let (x, y) = (index % width, index / width);
        if x > 0 {
            visit(index - 1, &mut visited, &mut queue);
        }
        if x + 1 < width {
            visit(index + 1, &mut visited, &mut queue);
        }
        if y > 0 {
            visit(index - width, &mut visited, &mut queue);
        }
        if y + 1 < height {
            visit(index + width, &mut visited, &mut queue);
        }
    }
    for (pixel, background) in image.pixels_mut().zip(visited) {
        if background {
            *pixel = Rgba([0, 0, 0, 0]);
        }
    }
}

fn dominant_colors(colors: impl Iterator<Item = Lab>, tolerance: f32) -> Vec<Lab> {
    const SMALLEST_SHARE: f32 = 0.12;
    let mut groups: Vec<(Lab, f32)> = Vec::new();
    let mut total = 0.0;
    for color in colors {
        total += 1.0;
        let nearest = groups
            .iter_mut()
            .find(|(center, _)| center.distance_squared(color) <= tolerance * tolerance);
        match nearest {
            Some((center, count)) => {
                *count += 1.0;
                let drift = color.plus(*center, -1.0);
                *center = center.plus(drift, 1.0 / *count);
            }
            None => groups.push((color, 1.0)),
        }
    }
    groups.retain(|&(_, count)| count >= total * SMALLEST_SHARE);
    groups.into_iter().map(|(center, _)| center).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc_on(background: Rgba<u8>) -> Photo {
        Photo::from_pixels(RgbaImage::from_fn(60, 60, |x, y| {
            let distance = (x as f32 - 29.5).hypot(y as f32 - 29.5);
            if (6.0..20.0).contains(&distance) {
                Rgba([180, 20, 30, 255])
            } else {
                background
            }
        }))
    }

    #[test]
    fn background_removal_keeps_enclosed_areas_of_the_same_color() {
        let photo = disc_on(Rgba([250, 250, 250, 255]));
        let mask = photo.plain_background_mask(Crop::FULL, 12.0);
        let image = photo.develop(&Adjustments::default(), Some(&mask));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        assert_eq!(image.get_pixel(29, 15)[3], 255);
        assert_eq!(image.get_pixel(29, 29)[3], 255);
    }

    #[test]
    fn neutral_adjustments_change_nothing() {
        let photo = disc_on(Rgba([10, 200, 90, 255]));
        assert_eq!(
            &photo.develop(&Adjustments::default(), None),
            photo.pixels()
        );
    }

    #[test]
    fn crop_never_leaves_the_image() {
        let photo = disc_on(Rgba([255, 255, 255, 255]));
        let crops = [
            (0.0, 0.0, 1.0, 1.0),
            (0.99, 0.99, 1.0, 1.0),
            (-2.0, 3.0, 5.0, 0.0),
        ];
        for (x, y, width, height) in crops {
            let crop = Crop {
                x,
                y,
                width,
                height,
            };
            let developed = photo.develop(
                &Adjustments {
                    crop,
                    ..Adjustments::default()
                },
                None,
            );
            assert!(developed.width() >= 1 && developed.height() >= 1);
            assert_eq!(developed.dimensions(), photo.crop_size(crop));
        }
    }

    #[test]
    fn large_images_are_reduced_and_transparent_colors_do_not_bleed() {
        let large = RgbaImage::from_fn(3200, 800, |x, _| {
            if x < 1601 {
                Rgba([0, 255, 0, 0])
            } else {
                Rgba([200, 0, 0, 255])
            }
        });
        let photo = Photo::from_pixels(large);
        assert_eq!(photo.pixels().dimensions(), (1600, 400));
        let mut visible = photo.pixels().pixels().filter(|pixel| pixel[3] > 32);
        assert!(visible.all(|pixel| pixel[1] < 10));
    }

    #[test]
    fn encoding_round_trips_dimensions_and_transparency() {
        let mut pixels = disc_on(Rgba([255, 255, 255, 255])).pixels;
        let opaque = Photo::from_bytes(&Photo::from_pixels(pixels.clone()).encode().unwrap());
        assert_eq!(opaque.unwrap().pixels().dimensions(), (60, 60));
        pixels.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        let photo = Photo::from_pixels(pixels);
        assert_eq!(Photo::from_bytes(&photo.encode().unwrap()).unwrap(), photo);
    }

    #[test]
    fn unreadable_files_report_an_error() {
        assert!(Photo::from_bytes(b"not an image").is_err());
        assert!(Photo::open(Path::new("missing.png")).is_err());
    }
}
