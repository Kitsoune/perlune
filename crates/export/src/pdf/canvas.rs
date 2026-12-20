use image::RgbaImage;
use krilla::Data;
use krilla::Document;
use krilla::geom::{PathBuilder, Point, Size, Transform};
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use perlune_core::color::Rgb;

use crate::font::Weight;
use crate::shape::{Canvas, FlatBead, Rect, Segment, TextRun, rounded_outline, shrunk};
use crate::{FONT_BOLD, FONT_REGULAR, FONT_SEMIBOLD};

const POINTS_PER_MM: f32 = 72.0 / 25.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageSize {
    pub width: f32,
    pub height: f32,
}

pub(crate) const PORTRAIT: PageSize = PageSize {
    width: 210.0,
    height: 297.0,
};

pub(crate) const LANDSCAPE: PageSize = PageSize {
    width: 297.0,
    height: 210.0,
};

pub(crate) struct Fonts {
    regular: Font,
    semibold: Font,
    bold: Font,
}

impl Fonts {
    pub(crate) fn new() -> Self {
        let load = |bytes: &'static [u8]| {
            Font::new(Data::from(bytes), 0).expect("the embedded fonts are valid TrueType files")
        };
        Self {
            regular: load(FONT_REGULAR),
            semibold: load(FONT_SEMIBOLD),
            bold: load(FONT_BOLD),
        }
    }

    fn get(&self, weight: Weight) -> Font {
        match weight {
            Weight::Regular => self.regular.clone(),
            Weight::SemiBold => self.semibold.clone(),
            Weight::Bold => self.bold.clone(),
        }
    }
}

pub(crate) struct PdfCanvas<'page, 'fonts> {
    surface: Surface<'page>,
    fonts: &'fonts Fonts,
}

fn paint(color: Rgb) -> krilla::color::rgb::Color {
    krilla::color::rgb::Color::new(color.r, color.g, color.b)
}

fn solid_fill(color: Rgb) -> Fill {
    Fill {
        paint: paint(color).into(),
        ..Fill::default()
    }
}

fn solid_stroke(color: Rgb, width: f32) -> Stroke {
    Stroke {
        paint: paint(color).into(),
        width,
        ..Stroke::default()
    }
}

impl PdfCanvas<'_, '_> {
    pub(crate) fn rect(&mut self, rect: Rect, fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        let Some(area) = krilla::geom::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
        else {
            return;
        };
        let mut builder = PathBuilder::new();
        builder.push_rect(area);
        if let Some(path) = builder.finish() {
            self.surface.set_fill(fill.map(solid_fill));
            self.surface
                .set_stroke(stroke.map(|(color, width)| solid_stroke(color, width)));
            self.surface.draw_path(&path);
        }
    }

    pub(crate) fn image(&mut self, image: &RgbaImage, area: Rect) {
        let Some(size) = Size::from_wh(area.width, area.height) else {
            return;
        };
        let picture =
            krilla::image::Image::from_rgba8(image.as_raw().clone(), image.width(), image.height());
        self.surface
            .push_transform(&Transform::from_translate(area.x, area.y));
        self.surface.draw_image(picture, size);
        self.surface.pop();
    }
}

impl Canvas for PdfCanvas<'_, '_> {
    fn bead(&mut self, bead: &FlatBead) {
        let mut builder = PathBuilder::new();
        for segment in rounded_outline(shrunk(bead.rect, bead.outline_width / 2.0)) {
            match segment {
                Segment::Move(x, y) => builder.move_to(x, y),
                Segment::Line(x, y) => builder.line_to(x, y),
                Segment::Quad(cx, cy, x, y) => builder.quad_to(cx, cy, x, y),
                Segment::Close => builder.close(),
            }
        }
        if let Some(path) = builder.finish() {
            self.surface.set_fill(Some(solid_fill(bead.fill)));
            self.surface
                .set_stroke(Some(solid_stroke(bead.outline, bead.outline_width)));
            self.surface.draw_path(&path);
        }
    }

    fn text(&mut self, run: &TextRun<'_>) {
        self.surface.set_stroke(None);
        self.surface.set_fill(Some(solid_fill(run.color)));
        self.surface.draw_text(
            Point::from_xy(run.x, run.baseline),
            self.fonts.get(run.weight),
            run.size,
            run.text,
            false,
            TextDirection::LeftToRight,
        );
    }
}

pub(crate) fn add_page(
    document: &mut Document,
    fonts: &Fonts,
    size: PageSize,
    draw: impl FnOnce(&mut PdfCanvas<'_, '_>),
) {
    let settings = PageSettings::from_wh(size.width * POINTS_PER_MM, size.height * POINTS_PER_MM)
        .expect("page sizes are positive");
    let mut page = document.start_page_with(settings);
    {
        let mut surface = page.surface();
        surface.push_transform(&Transform::from_scale(POINTS_PER_MM, POINTS_PER_MM));
        let mut canvas = PdfCanvas { surface, fonts };
        draw(&mut canvas);
        canvas.surface.pop();
        canvas.surface.finish();
    }
    page.finish();
}
