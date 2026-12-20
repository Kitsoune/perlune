use std::sync::LazyLock;

use ttf_parser::{Face, GlyphId};

use crate::{FONT_BOLD, FONT_REGULAR, FONT_SEMIBOLD};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Weight {
    Regular,
    SemiBold,
    Bold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Align {
    Start,
    Middle,
    End,
}

const FALLBACK_CAP_HEIGHT: f32 = 0.7;

static FACES: LazyLock<[Face<'static>; 3]> = LazyLock::new(|| {
    [FONT_REGULAR, FONT_SEMIBOLD, FONT_BOLD]
        .map(|bytes| Face::parse(bytes, 0).expect("the embedded fonts are valid TrueType files"))
});

pub(crate) fn face(weight: Weight) -> &'static Face<'static> {
    &FACES[weight as usize]
}

pub(crate) struct PlacedGlyph {
    pub glyph: GlyphId,
    pub offset: f32,
}

pub(crate) struct Layout {
    pub glyphs: Vec<PlacedGlyph>,
    pub width: f32,
}

pub(crate) fn layout(weight: Weight, text: &str, size: f32) -> Layout {
    let face = face(weight);
    let unit = size / f32::from(face.units_per_em());
    let mut offset = 0.0;
    let mut glyphs = Vec::new();
    for glyph in text.chars().filter_map(|letter| face.glyph_index(letter)) {
        glyphs.push(PlacedGlyph { glyph, offset });
        offset += f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * unit;
    }
    Layout {
        glyphs,
        width: offset,
    }
}

pub(crate) fn text_width(weight: Weight, text: &str, size: f32) -> f32 {
    layout(weight, text, size).width
}

pub(crate) fn cap_height(weight: Weight, size: f32) -> f32 {
    let face = face(weight);
    let units = face.capital_height().map_or(
        FALLBACK_CAP_HEIGHT * f32::from(face.units_per_em()),
        f32::from,
    );
    units / f32::from(face.units_per_em()) * size
}

pub(crate) fn baseline_centered_on(center: f32, weight: Weight, size: f32) -> f32 {
    center + cap_height(weight, size) / 2.0
}

pub(crate) fn aligned_start(weight: Weight, text: &str, size: f32, align: Align, x: f32) -> f32 {
    match align {
        Align::Start => x,
        Align::Middle => x - text_width(weight, text, size) / 2.0,
        Align::End => x - text_width(weight, text, size),
    }
}
