use std::sync::Arc;

use egui::epaint::Shadow;
use egui::style::ScrollStyle;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    RichText, Stroke, TextStyle, Theme, Vec2, Visuals, vec2,
};
use perlune_core::color::Rgb;

pub const INK: Color32 = Color32::from_rgb(0x1D, 0x21, 0x38);
pub const INK_SOFT: Color32 = Color32::from_rgb(0x55, 0x5B, 0x73);
pub const SURFACE: Color32 = Color32::WHITE;
pub const PANEL: Color32 = Color32::from_rgb(0xF4, 0xF5, 0xF8);
pub const MAT: Color32 = Color32::from_rgb(0xDD, 0xE0, 0xE6);
pub const LINE: Color32 = Color32::from_rgb(0xC6, 0xCB, 0xD6);
pub const NIGHT: Color32 = Color32::from_rgb(0x20, 0x26, 0x48);
pub const GARNET: Color32 = Color32::from_rgb(0x9A, 0x1B, 0x43);
pub const GARNET_DEEP: Color32 = Color32::from_rgb(0x7D, 0x12, 0x35);
pub const GARNET_TINT: Color32 = Color32::from_rgb(0xF5, 0xE4, 0xEA);
pub const NOTICE: Color32 = Color32::from_rgb(0xFF, 0xF1, 0xD6);

pub const RADIUS: CornerRadius = CornerRadius::same(8);
pub const CONTROL_HEIGHT: f32 = 44.0;

const SEMIBOLD: &str = "semibold";
const BOLD: &str = "bold";

pub fn semibold() -> FontFamily {
    FontFamily::Name(SEMIBOLD.into())
}

fn bold() -> FontFamily {
    FontFamily::Name(BOLD.into())
}

pub fn color(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.r, rgb.g, rgb.b)
}

pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(30.0, bold()))
}

pub fn heading(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(20.0, semibold()))
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(17.0, semibold()))
}

pub fn soft(text: impl Into<String>) -> RichText {
    RichText::new(text).color(INK_SOFT)
}

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Light);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(20.0, semibold())),
            (TextStyle::Body, FontId::new(17.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(17.0, semibold())),
            (
                TextStyle::Small,
                FontId::new(15.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(16.0, FontFamily::Proportional),
            ),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 10.0);
        style.spacing.button_padding = vec2(16.0, 8.0);
        style.spacing.interact_size = Vec2::new(44.0, 36.0);
        style.spacing.slider_rail_height = 6.0;
        style.spacing.icon_width = 24.0;
        style.spacing.icon_width_inner = 14.0;
        style.spacing.icon_spacing = 10.0;
        style.spacing.menu_margin = Margin::same(12);
        style.spacing.scroll = ScrollStyle::solid();
        style.spacing.scroll.bar_width = 12.0;
        style.visuals = visuals();
    });
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::light();
    visuals.override_text_color = None;
    visuals.panel_fill = PANEL;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_shadow = Shadow {
        offset: [0, 12],
        blur: 40,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0x1D, 0x21, 0x38, 60),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0x1D, 0x21, 0x38, 40),
    };
    visuals.extreme_bg_color = SURFACE;
    visuals.faint_bg_color = PANEL;
    visuals.selection.bg_fill = GARNET;
    visuals.selection.stroke = Stroke::new(1.5, SURFACE);
    visuals.slider_trailing_fill = true;
    visuals.handle_shape = egui::style::HandleShape::Circle;
    visuals.weak_text_color = Some(INK_SOFT);

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK);
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for (state, fill, border) in [
        (&mut widgets.inactive, SURFACE, LINE),
        (&mut widgets.hovered, PANEL, INK_SOFT),
        (&mut widgets.active, MAT, INK),
        (&mut widgets.open, PANEL, INK_SOFT),
    ] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, border);
        state.fg_stroke = Stroke::new(1.5, INK);
        state.corner_radius = RADIUS;
        state.expansion = 0.0;
    }
    widgets.inactive.bg_fill = LINE;
    visuals
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let faces = [
        ("regular", perlune_export::FONT_REGULAR),
        (SEMIBOLD, perlune_export::FONT_SEMIBOLD),
        (BOLD, perlune_export::FONT_BOLD),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    fonts
        .families
        .insert(FontFamily::Proportional, vec!["regular".to_owned()]);
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    for name in [SEMIBOLD, BOLD] {
        fonts.families.insert(
            FontFamily::Name(name.into()),
            vec![name.to_owned(), "phosphor".to_owned()],
        );
    }
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(FontFamily::Monospace, proportional);
    fonts
}
