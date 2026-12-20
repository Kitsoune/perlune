mod chart;
mod csv;
mod error;
mod font;
mod pdf;
mod raster;
mod shape;
mod texts;
mod tiling;

use image::RgbaImage;
use perlune_core::language::Language;
use perlune_core::pattern::Pattern;

pub use error::{ExportError, MAX_PNG_SIDE};

pub const FONT_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf");
pub const FONT_SEMIBOLD: &[u8] =
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf");
pub const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Bold.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marks {
    None,
    Letters,
    References,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PngOptions {
    pub pixels_per_mm: f32,
    pub marks: Marks,
    pub numbers: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartScale {
    FitPage,
    Comfortable,
    ActualSize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PdfOptions {
    pub title: String,
    pub language: Language,
    pub marks: Marks,
    pub scale: ChartScale,
    pub row_by_row: bool,
}

pub fn png(pattern: &Pattern, options: &PngOptions) -> Result<Vec<u8>, ExportError> {
    raster::png(pattern, options)
}

pub fn pdf(pattern: &Pattern, options: &PdfOptions) -> Result<Vec<u8>, ExportError> {
    pdf::pdf(pattern, options)
}

pub fn bead_list_csv(pattern: &Pattern, language: Language) -> String {
    csv::bead_list(pattern, language)
}

pub fn render_beads(pattern: &Pattern, pixels_per_mm: f32) -> Result<RgbaImage, ExportError> {
    raster::render_beads(pattern, pixels_per_mm)
}
