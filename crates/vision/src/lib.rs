use std::collections::BTreeMap;
use std::sync::OnceLock;

use image::imageops::{self, FilterType};
use image::{GrayImage, Luma, RgbImage, RgbaImage};
use perlune_core::mask::Mask;
use tract_onnx::prelude::*;

const MODEL: &[u8] = include_bytes!("../model/u2netp.onnx");
const SIDE: u32 = 320;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DEVIATION: [f32; 3] = [0.229, 0.224, 0.225];
const SMALLEST_SUBJECT: f32 = 0.002;

type Network = Arc<TypedRunnableModel>;

#[derive(Debug, thiserror::Error)]
pub enum VisionError {
    #[error("the subject detection failed: {0}")]
    Network(String),
    #[error("no clear subject was found")]
    NoSubject,
}

impl From<TractError> for VisionError {
    fn from(error: TractError) -> Self {
        Self::Network(error.to_string())
    }
}

pub fn find_subject(image: &RgbaImage) -> Result<Mask, VisionError> {
    let confidence = confidence(image)?;
    let (width, height) = image.dimensions();
    let full_size = imageops::resize(&confidence, width, height, FilterType::Triangle);
    let mask = Mask::from_fn(width, height, |x, y| {
        full_size.get_pixel(x, y)[0] >= 128 && image.get_pixel(x, y)[3] >= 128
    });
    let smallest = (width * height) as f32 * SMALLEST_SUBJECT;
    if (mask.kept_count() as f32) < smallest {
        return Err(VisionError::NoSubject);
    }
    Ok(fill_small_holes(&join_stacked_pieces(&mask)))
}

fn fill_small_holes(mask: &Mask) -> Mask {
    const LARGEST_SHARE: usize = 30;
    let (width, height) = mask.dimensions();
    let largest = mask.kept_count() / LARGEST_SHARE;
    let removed = Mask::from_fn(width, height, |x, y| !mask.is_kept(x, y));
    let is_inner = |column: u32| column > 0 && column + 1 < width;
    let holes: Vec<Piece> = pieces(&removed)
        .into_iter()
        .filter(|piece| {
            let is_enclosed = piece.top > 0
                && piece
                    .columns
                    .iter()
                    .all(|(&column, &(_, bottom))| is_inner(column) && bottom + 1 < height);
            is_enclosed && piece.area <= largest
        })
        .collect();
    Mask::from_fn(width, height, |x, y| {
        mask.is_kept(x, y)
            || holes.iter().any(|hole| {
                hole.columns
                    .get(&x)
                    .is_some_and(|&(top, bottom)| (top..=bottom).contains(&y))
            })
    })
}

struct Piece {
    area: usize,
    top: u32,
    columns: BTreeMap<u32, (u32, u32)>,
}

fn join_stacked_pieces(mask: &Mask) -> Mask {
    const SMALLEST_SHARE: usize = 25;
    let (width, height) = mask.dimensions();
    let smallest = mask.kept_count() / SMALLEST_SHARE;
    let mut pieces: Vec<Piece> = pieces(mask)
        .into_iter()
        .filter(|piece| piece.area >= smallest)
        .collect();
    pieces.sort_by_key(|piece| piece.top);
    let mut bridges: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
    for (position, upper) in pieces.iter().enumerate() {
        for lower in &pieces[position + 1..] {
            for (column, span) in bridge(upper, lower, height) {
                bridges.entry(column).or_default().push(span);
            }
        }
    }
    Mask::from_fn(width, height, |x, y| {
        let is_bridged = bridges
            .get(&x)
            .is_some_and(|spans| spans.iter().any(|&(from, to)| (from..=to).contains(&y)));
        mask.is_kept(x, y) || is_bridged
    })
}

fn bridge(upper: &Piece, lower: &Piece, height: u32) -> Vec<(u32, (u32, u32))> {
    const LARGEST_GAP: f32 = 0.16;
    let spans: Vec<(u32, (u32, u32))> = upper
        .columns
        .iter()
        .filter_map(|(&column, &(_, bottom))| {
            let &(top, _) = lower.columns.get(&column)?;
            (top > bottom && (top - bottom) as f32 <= height as f32 * LARGEST_GAP)
                .then_some((column, (bottom, top)))
        })
        .collect();
    let narrowest = upper.columns.len().min(lower.columns.len());
    if spans.len() * 2 >= narrowest {
        spans
    } else {
        Vec::new()
    }
}

fn pieces(mask: &Mask) -> Vec<Piece> {
    let (width, height) = mask.dimensions();
    let mut seen = vec![false; (width * height) as usize];
    let mut pieces = Vec::new();
    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
        let index = (y * width + x) as usize;
        if seen[index] || !mask.is_kept(x, y) {
            continue;
        }
        seen[index] = true;
        let mut pending = vec![(x, y)];
        let mut piece = Piece {
            area: 0,
            top: y,
            columns: BTreeMap::new(),
        };
        while let Some((x, y)) = pending.pop() {
            piece.area += 1;
            let span = piece.columns.entry(x).or_insert((y, y));
            *span = (span.0.min(y), span.1.max(y));
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let near = x.checked_add_signed(dx).zip(y.checked_add_signed(dy));
                let Some((near_x, near_y)) = near.filter(|&(x, y)| mask.is_kept(x, y)) else {
                    continue;
                };
                let index = (near_y * width + near_x) as usize;
                if !seen[index] {
                    seen[index] = true;
                    pending.push((near_x, near_y));
                }
            }
        }
        pieces.push(piece);
    }
    pieces
}

fn network() -> Result<&'static Network, VisionError> {
    static NETWORK: OnceLock<Network> = OnceLock::new();
    if let Some(network) = NETWORK.get() {
        return Ok(network);
    }
    let side = SIDE as usize;
    let network = tract_onnx::onnx()
        .model_for_read(&mut &MODEL[..])?
        .with_input_fact(0, f32::fact([1, 3, side, side]).into())?
        .into_optimized()?
        .into_runnable()?;
    Ok(NETWORK.get_or_init(|| network))
}

fn confidence(image: &RgbaImage) -> Result<GrayImage, VisionError> {
    let small = imageops::resize(&on_white(image), SIDE, SIDE, FilterType::Triangle);
    let brightest = f32::from(small.iter().copied().max().unwrap_or(255).max(1));
    let side = SIDE as usize;
    let input: Tensor =
        tract_ndarray::Array4::from_shape_fn((1, 3, side, side), |(_, channel, y, x)| {
            let value = small.get_pixel(x as u32, y as u32)[channel];
            (f32::from(value) / brightest - MEAN[channel]) / DEVIATION[channel]
        })
        .into();
    let outputs = network()?.run(tvec!(input.into()))?;
    let scores = outputs[0].to_plain_array_view::<f32>()?;
    let (lowest, highest) = scores
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), &score| {
            (low.min(score), high.max(score))
        });
    let range = (highest - lowest).max(f32::EPSILON);
    Ok(GrayImage::from_fn(SIDE, SIDE, |x, y| {
        let score = scores[[0, 0, y as usize, x as usize]];
        Luma([((score - lowest) / range * 255.0) as u8])
    }))
}

fn on_white(image: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let pixel = image.get_pixel(x, y);
        let alpha = u16::from(pixel[3]);
        let blend = |channel: u8| ((u16::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
        image::Rgb([blend(pixel[0]), blend(pixel[1]), blend(pixel[2])])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_enclosed_holes_are_filled_but_openings_remain() {
        let mask = Mask::from_fn(100, 100, |x, y| {
            let body = (10..90).contains(&x) && (10..90).contains(&y);
            let eye = (30..36).contains(&x) && (30..36).contains(&y);
            let window = (50..80).contains(&x) && (50..80).contains(&y);
            let notch = (40..46).contains(&x) && y < 20;
            body && !eye && !window && !notch
        });
        let filled = fill_small_holes(&mask);
        assert!(filled.is_kept(33, 33));
        assert!(!filled.is_kept(65, 65) && !filled.is_kept(43, 15));
    }

    #[test]
    fn stacked_pieces_are_joined_but_neighbors_stay_apart() {
        let mask = Mask::from_fn(100, 100, |x, y| {
            let hat = (10..40).contains(&x) && (10..30).contains(&y);
            let body = (8..42).contains(&x) && (38..80).contains(&y);
            let twin = (55..90).contains(&x) && (10..80).contains(&y);
            hat || body || twin
        });
        let joined = join_stacked_pieces(&mask);
        assert!(joined.is_kept(25, 34));
        assert!(!joined.is_kept(47, 34) && !joined.is_kept(47, 60));
        assert_eq!(pieces(&joined).len(), 2);
    }

    #[test]
    fn the_poppy_is_separated_from_its_meadow() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/samples/poppy.jpg");
        let photo = image::open(path).unwrap().into_rgba8();
        let mask = find_subject(&photo).unwrap();
        let (width, height) = photo.dimensions();
        let at =
            |x: f32, y: f32| mask.is_kept((x * width as f32) as u32, (y * height as f32) as u32);
        assert!(at(0.6, 0.45) && at(0.3, 0.45) && at(0.5, 0.7));
        assert!(!at(0.05, 0.05) && !at(0.95, 0.95) && !at(0.95, 0.1));
        let share = mask.kept_count() as f32 / (width * height) as f32;
        assert!((0.15..0.5).contains(&share), "{share}");
    }
}
