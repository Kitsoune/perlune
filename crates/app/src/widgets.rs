use egui::{
    Align, Align2, Button, Color32, CursorIcon, FontFamily, FontId, Frame, Layout, Margin,
    Response, RichText, Role, Sense, Slider, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use crate::theme::{self, CONTROL_HEIGHT, RADIUS};

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut widgets.inactive, theme::GARNET),
            (&mut widgets.hovered, theme::GARNET_DEEP),
            (&mut widgets.active, theme::GARNET_DEEP),
        ] {
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
        }
        ui.add_enabled(
            enabled,
            Button::new(theme::strong(text).color(Color32::WHITE))
                .min_size(vec2(0.0, CONTROL_HEIGHT)),
        )
    })
    .inner
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    ui.add(Button::new(text).min_size(vec2(0.0, CONTROL_HEIGHT)))
}

pub fn quiet_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(text)
            .frame_when_inactive(false)
            .min_size(vec2(0.0, CONTROL_HEIGHT)),
    )
}

pub fn icon_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> Response {
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = vec2(11.0, 8.0);
            ui.add_enabled(
                enabled,
                Button::new(RichText::new(icon).size(22.0))
                    .frame_when_inactive(false)
                    .min_size(vec2(CONTROL_HEIGHT, CONTROL_HEIGHT)),
            )
        })
        .inner;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response.on_hover_text(label)
}

pub fn tool_button(ui: &mut Ui, icon: &str, label: &str, hint: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(84.0, 68.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    let (fill, ink) = match (selected, response.hovered()) {
        (true, _) => (theme::NIGHT, Color32::WHITE),
        (false, true) => (theme::MAT, theme::INK),
        (false, false) => (Color32::TRANSPARENT, theme::INK),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, fill);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    painter.text(
        rect.center_top() + vec2(0.0, 23.0),
        Align2::CENTER_CENTER,
        icon,
        FontId::new(26.0, FontFamily::Proportional),
        ink,
    );
    painter.text(
        rect.center_bottom() - vec2(0.0, 15.0),
        Align2::CENTER_CENTER,
        label,
        FontId::new(15.0, theme::semibold()),
        ink,
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(hint)
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let selected = *checked;
    ui.scope(|ui| {
        mark_colors(ui, selected);
        let label = RichText::new(label).color(theme::INK);
        ui.checkbox(checked, label)
    })
    .inner
}

pub fn radio<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: &str) -> Response {
    let selected = *current == value;
    ui.scope(|ui| {
        mark_colors(ui, selected);
        let label = RichText::new(label).color(theme::INK);
        ui.radio_value(current, value, label)
    })
    .inner
}

fn mark_colors(ui: &mut Ui, selected: bool) {
    let (fill, border) = if selected {
        (theme::GARNET, theme::GARNET)
    } else {
        (theme::SURFACE, theme::INK_SOFT)
    };
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        state.bg_fill = fill;
        state.bg_stroke = Stroke::new(1.5, border);
        state.fg_stroke = Stroke::new(2.5, theme::SURFACE);
        state.corner_radius = egui::CornerRadius::same(6);
    }
}

pub fn dialog(ui: &Ui, name: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::unique(name))
        .frame(Frame::popup(ui.style()).inner_margin(Margin::same(24)))
}

pub fn focus_ring(ui: &Ui, rect: egui::Rect) {
    ui.painter().rect_stroke(
        rect.shrink(1.0),
        RADIUS,
        Stroke::new(2.5, theme::GARNET),
        StrokeKind::Inside,
    );
}

pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, current: &mut T, options: &[(T, &str)]) {
    let gap = 8.0;
    let width = (ui.available_width() - gap * (options.len() - 1) as f32) / options.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for &(value, label) in options {
            ui.allocate_ui(vec2(width, CONTROL_HEIGHT), |ui| {
                let selected = *current == value;
                let response = choice_card(ui, label, selected, CONTROL_HEIGHT, |ui| {
                    ui.centered_and_justified(|ui| ui.label(theme::strong(label).size(16.0)));
                });
                if response.clicked() {
                    *current = value;
                }
            });
        }
    });
}

pub fn choice_card(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    height: f32,
    contents: impl FnOnce(&mut Ui),
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, label));
    let (fill, border) = match (selected, response.hovered()) {
        (true, _) => (theme::GARNET_TINT, Stroke::new(2.5, theme::GARNET)),
        (false, true) => (theme::SURFACE, Stroke::new(1.5, theme::INK_SOFT)),
        (false, false) => (theme::SURFACE, Stroke::new(1.0, theme::LINE)),
    };
    ui.painter()
        .rect(rect, RADIUS, fill, border, StrokeKind::Inside);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(12.0, (height * 0.14).min(12.0))))
            .layout(Layout::left_to_right(Align::Center)),
    );
    inner.style_mut().interaction.selectable_labels = false;
    contents(&mut inner);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn labeled_slider(ui: &mut Ui, label: &str, value_text: &str, slider: Slider<'_>) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let name = ui
            .horizontal(|ui| {
                let name = ui.label(label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::strong(value_text));
                });
                name
            })
            .inner;
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(slider.show_value(false)).labelled_by(name.id)
    })
    .inner
}

pub fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

pub fn steps(ui: &mut Ui, names: &[&str], current: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (position, name) in names.iter().enumerate() {
            if position > 0 {
                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 2.0), Sense::hover());
                let color = if position <= current {
                    theme::GARNET
                } else {
                    theme::LINE
                };
                ui.painter().rect_filled(rect, 1.0, color);
            }
            if step(ui, position, name, current).clicked() && position < current {
                clicked = Some(position);
            }
        }
    });
    clicked
}

fn step(ui: &mut Ui, position: usize, name: &str, current: usize) -> Response {
    let font = FontId::new(17.0, theme::semibold());
    let ink = if position == current {
        theme::INK
    } else {
        theme::INK_SOFT
    };
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font.clone(), ink);
    let size = vec2(galley.size().x + 44.0, 36.0);
    let sense = if position < current {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    let center = pos2(rect.left() + 16.0, rect.center().y);
    let reached = position <= current;
    let fill = if reached { theme::GARNET } else { theme::MAT };
    let painter = ui.painter();
    painter.circle_filled(center, 15.0, fill);
    let number = if position < current {
        egui_phosphor::regular::CHECK.to_owned()
    } else {
        (position + 1).to_string()
    };
    let number_ink = if reached { Color32::WHITE } else { theme::INK };
    painter.text(center, Align2::CENTER_CENTER, number, font, number_ink);
    painter.galley(
        pos2(rect.left() + 40.0, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    if position < current {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}
