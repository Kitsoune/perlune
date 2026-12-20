use image::RgbaImage;
use perlune_core::bead::Sheen;
use perlune_core::color::Rgb;
use perlune_core::pattern::Pattern;
use perlune_core::weave::Technique;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, Shader,
    SpreadMode, Transform,
};
use ttf_parser::OutlineBuilder;

use crate::PngOptions;
use crate::chart::{ChartView, Gutter, draw_chart, gutter, visible_marks};
use crate::error::{ExportError, MAX_PNG_SIDE};
use crate::font::{face, layout};
use crate::shape::{Canvas, FlatBead, Rect, Segment, TextRun, inset_bead, rounded_outline, shrunk};

const PNG_MARGIN_MM: f32 = 2.0;
const MIN_MARK_SIDE_PX: f32 = 12.0;
const NUMBER_SIZE_RATIO: f32 = 0.9;
const NUMBER_SIZE_RANGE_PX: (f32, f32) = (8.0, 40.0);
const SHADING_STOPS: usize = 17;

pub(crate) struct PixmapCanvas {
    pixmap: Pixmap,
}

fn solid(color: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, 255);
    paint.anti_alias = true;
    paint
}

fn skia_path(segments: &[Segment]) -> Option<Path> {
    let mut builder = PathBuilder::new();
    for segment in segments {
        match *segment {
            Segment::Move(x, y) => builder.move_to(x, y),
            Segment::Line(x, y) => builder.line_to(x, y),
            Segment::Quad(cx, cy, x, y) => builder.quad_to(cx, cy, x, y),
            Segment::Close => builder.close(),
        }
    }
    builder.finish()
}

struct GlyphOutline {
    builder: PathBuilder,
    origin: (f32, f32),
    unit: f32,
}

impl GlyphOutline {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.origin.0 + x * self.unit, self.origin.1 - y * self.unit)
    }
}

impl OutlineBuilder for GlyphOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.builder.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.builder.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.point(x1, y1), self.point(x, y));
        self.builder.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) =
            (self.point(x1, y1), self.point(x2, y2), self.point(x, y));
        self.builder.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

impl Canvas for PixmapCanvas {
    fn bead(&mut self, bead: &FlatBead) {
        self.fill(bead.rect, bead.outline);
        self.fill(shrunk(bead.rect, bead.outline_width), bead.fill);
    }

    fn text(&mut self, run: &TextRun<'_>) {
        let face = face(run.weight);
        let mut outline = GlyphOutline {
            builder: PathBuilder::new(),
            origin: (0.0, run.baseline),
            unit: run.size / f32::from(face.units_per_em()),
        };
        for placed in layout(run.weight, run.text, run.size).glyphs {
            outline.origin.0 = run.x + placed.offset;
            face.outline_glyph(placed.glyph, &mut outline);
        }
        if let Some(path) = outline.builder.finish() {
            self.pixmap.fill_path(
                &path,
                &solid(run.color),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

impl PixmapCanvas {
    fn fill(&mut self, rect: Rect, color: Rgb) {
        if let Some(path) = skia_path(&rounded_outline(rect)) {
            self.pixmap.fill_path(
                &path,
                &solid(color),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

fn pixel_count(millimetres: f32, pixels_per_mm: f32) -> u64 {
    (f64::from(millimetres) * f64::from(pixels_per_mm)).ceil() as u64
}

fn new_pixmap(width: u64, height: u64) -> Result<Pixmap, ExportError> {
    let limit = u64::from(MAX_PNG_SIDE);
    if width > limit || height > limit {
        return Err(ExportError::ImageTooLarge { width, height });
    }
    let side = |pixels: u64| u32::try_from(pixels).expect("sides are below the limit");
    Pixmap::new(side(width.max(1)), side(height.max(1)))
        .ok_or(ExportError::ImageTooLarge { width, height })
}

fn check_scale(pixels_per_mm: f32) -> Result<(), ExportError> {
    if pixels_per_mm.is_finite() && pixels_per_mm > 0.0 {
        Ok(())
    } else {
        Err(ExportError::InvalidScale)
    }
}

pub(crate) fn png(pattern: &Pattern, options: &PngOptions) -> Result<Vec<u8>, ExportError> {
    check_scale(options.pixels_per_mm)?;
    let scale = options.pixels_per_mm;
    let grid = pattern.grid();
    let (width_mm, height_mm) = grid.size_mm();
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let bead_side = column_pitch.min(row_pitch) * scale;
    let number_size = options.numbers.then(|| {
        (NUMBER_SIZE_RATIO * bead_side).clamp(NUMBER_SIZE_RANGE_PX.0, NUMBER_SIZE_RANGE_PX.1)
    });
    let margin = PNG_MARGIN_MM * scale;
    let numbers_gutter = number_size.map_or(
        Gutter {
            left: 0.0,
            top: 0.0,
        },
        |size| gutter(grid, size),
    );
    let origin = (margin + numbers_gutter.left, margin + numbers_gutter.top);
    let width = pixel_count(width_mm, scale) + (origin.0 + margin).ceil() as u64;
    let height = pixel_count(height_mm, scale) + (origin.1 + margin).ceil() as u64;
    let mut canvas = PixmapCanvas {
        pixmap: new_pixmap(width, height)?,
    };
    canvas.pixmap.fill(Color::WHITE);
    draw_chart(
        &mut canvas,
        pattern,
        &ChartView {
            rows: 0..grid.rows(),
            columns: 0..grid.columns(),
            origin,
            scale,
            marks: visible_marks(options.marks, bead_side, MIN_MARK_SIDE_PX),
            number_size,
        },
    );
    canvas
        .pixmap
        .encode_png()
        .map_err(|error| ExportError::Encode(error.to_string()))
}

fn gaussian(t: f32, center: f32, spread: f32) -> f32 {
    (-((t - center) / spread).powi(2) / 2.0).exp()
}

fn shade_at(sheen: Sheen, t: f32) -> f32 {
    let edge = (2.0 * t - 1.0).powi(2);
    match sheen {
        Sheen::Matte => -0.05 * edge,
        Sheen::Glossy => {
            -0.3 * edge + 0.55 * gaussian(t, 0.3, 0.08) + 0.12 * gaussian(t, 0.78, 0.12)
        }
        Sheen::Metallic => {
            -0.45 * edge + 0.65 * gaussian(t, 0.32, 0.12) - 0.25 * gaussian(t, 0.68, 0.1)
                + 0.25 * gaussian(t, 0.9, 0.05)
        }
    }
}

fn shaded(color: Rgb, shade: f32) -> [f32; 3] {
    let target = if shade >= 0.0 { 255.0 } else { 0.0 };
    let amount = shade.abs().min(1.0);
    [color.r, color.g, color.b].map(|channel| {
        let channel = f32::from(channel);
        channel + (target - channel) * amount
    })
}

fn shading_colors(color: Rgb, sheen: Sheen) -> Vec<[f32; 3]> {
    let last = (SHADING_STOPS - 1) as f32;
    let mut colors: Vec<_> = (0..SHADING_STOPS)
        .map(|index| shaded(color, shade_at(sheen, index as f32 / last)))
        .collect();
    for channel in 0..3 {
        let inner: f32 = colors[1..SHADING_STOPS - 1]
            .iter()
            .map(|c| c[channel])
            .sum();
        let mean = (inner + (colors[0][channel] + colors[SHADING_STOPS - 1][channel]) / 2.0) / last;
        let reference = [color.r, color.g, color.b].map(f32::from)[channel];
        for stop in &mut colors {
            stop[channel] = (stop[channel] + reference - mean).clamp(0.0, 255.0);
        }
    }
    colors
}

fn gradient_stops(color: Rgb, sheen: Sheen) -> Vec<GradientStop> {
    shading_colors(color, sheen)
        .into_iter()
        .enumerate()
        .map(|(index, [r, g, b])| {
            let t = index as f32 / (SHADING_STOPS - 1) as f32;
            let tint = Color::from_rgba8(r.round() as u8, g.round() as u8, b.round() as u8, 255);
            GradientStop::new(t, tint)
        })
        .collect()
}

fn shading(stops: &[GradientStop], rect: Rect, technique: Technique) -> Option<Shader<'static>> {
    let (center_x, center_y) = rect.center();
    let (start, end) = match technique {
        Technique::BrickStitch => (
            Point::from_xy(rect.x, center_y),
            Point::from_xy(rect.x + rect.width, center_y),
        ),
        Technique::Loom => (
            Point::from_xy(center_x, rect.y),
            Point::from_xy(center_x, rect.y + rect.height),
        ),
    };
    LinearGradient::new(
        start,
        end,
        stops.to_vec(),
        SpreadMode::Pad,
        Transform::identity(),
    )
}

pub(crate) fn render_beads(
    pattern: &Pattern,
    pixels_per_mm: f32,
) -> Result<RgbaImage, ExportError> {
    check_scale(pixels_per_mm)?;
    let grid = pattern.grid();
    let (width_mm, height_mm) = grid.size_mm();
    let mut pixmap = new_pixmap(
        pixel_count(width_mm, pixels_per_mm),
        pixel_count(height_mm, pixels_per_mm),
    )?;
    let gradients: Vec<_> = pattern
        .palette()
        .iter()
        .map(|bead| gradient_stops(bead.color, bead.sheen()))
        .collect();
    for cell in grid.cells() {
        let Some(slot) = pattern.slot_at(cell) else {
            continue;
        };
        let rect = scaled(inset_bead(grid.bead_rect_mm(cell)), pixels_per_mm);
        let Some(path) = skia_path(&rounded_outline(rect)) else {
            continue;
        };
        let Some(shader) = shading(&gradients[usize::from(slot)], rect, grid.technique()) else {
            continue;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    Ok(to_image(&pixmap))
}

fn scaled(rect: Rect, factor: f32) -> Rect {
    Rect {
        x: rect.x * factor,
        y: rect.y * factor,
        width: rect.width * factor,
        height: rect.height * factor,
    }
}

fn to_image(pixmap: &Pixmap) -> RgbaImage {
    let data = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let straight = pixel.demultiply();
            [
                straight.red(),
                straight.green(),
                straight.blue(),
                straight.alpha(),
            ]
        })
        .collect();
    RgbaImage::from_raw(pixmap.width(), pixmap.height(), data)
        .expect("the buffer holds exactly four bytes per pixel")
}
