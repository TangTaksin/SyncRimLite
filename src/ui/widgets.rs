use std::ops::RangeInclusive;
use std::sync::Arc;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

// Dark obsidian palette
pub const BG_APP: Color32 = Color32::from_rgb(11, 13, 20);
pub const BG_CARD: Color32 = Color32::from_rgb(19, 22, 34);
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(26, 31, 48);
pub const BG_INPUT: Color32 = Color32::from_rgb(25, 29, 44);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(37, 42, 61);
pub const BORDER_FOCUS: Color32 = Color32::from_rgb(59, 130, 246);

pub const ACCENT: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(59, 130, 246);
pub const SUCCESS: Color32 = Color32::from_rgb(34, 197, 94);
pub const WARNING: Color32 = Color32::from_rgb(245, 158, 11);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);

pub fn apply_modern_theme(ctx: &egui::Context) {
    // Load Windows Segoe UI font if available for crisp native typography
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".to_owned());
        ctx.set_fonts(fonts);
    }

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0_f32, 8.0_f32);
    style.spacing.button_padding = Vec2::new(10.0_f32, 6.0_f32);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.combo_height = 240.0_f32;
    style.spacing.scroll = egui::style::ScrollStyle::floating();

    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.window_fill = BG_APP;
    visuals.panel_fill = BG_APP;
    visuals.faint_bg_color = Color32::from_rgb(15, 18, 28);
    visuals.extreme_bg_color = Color32::from_rgb(9, 11, 17);
    visuals.code_bg_color = BG_INPUT;

    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);

    visuals.selection.bg_fill = ACCENT_BLUE;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_INPUT;
    visuals.widgets.inactive.weak_bg_fill = BG_INPUT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(33, 39, 58);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(33, 39, 58);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(66, 78, 112));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT_BLUE;
    visuals.widgets.active.weak_bg_fill = ACCENT_BLUE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = Color32::from_rgb(30, 36, 54);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(30, 36, 54);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_FOCUS);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn draw_brand_icon(ui: &mut egui::Ui, size: f32) {
    let (rect, _resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let outer_r = size * 0.44_f32;
    let segments = 24usize;

    // Soft outer ambient glow
    painter.circle_filled(
        center,
        size * 0.50_f32,
        Color32::from_rgba_unmultiplied(56, 189, 248, 22),
    );

    // Inner dark bezel
    painter.circle_filled(center, outer_r, Color32::from_rgb(16, 19, 30));

    // Smooth cyan-to-violet ring arc
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * std::f32::consts::TAU;
        let t = i as f32 / segments as f32;
        let r = (56.0_f32 + t * 140.0_f32).clamp(0.0_f32, 255.0_f32) as u8;
        let g = (189.0_f32 * (1.0_f32 - t * 0.55_f32)).clamp(70.0_f32, 255.0_f32) as u8;
        let b = (248.0_f32 - t * 24.0_f32).clamp(140.0_f32, 255.0_f32) as u8;
        let p0 = Pos2::new(
            center.x + a0.cos() * outer_r * 0.78_f32,
            center.y + a0.sin() * outer_r * 0.78_f32,
        );
        let p1 = Pos2::new(
            center.x + a1.cos() * outer_r * 0.78_f32,
            center.y + a1.sin() * outer_r * 0.78_f32,
        );
        painter.line_segment(
            [p0, p1],
            Stroke::new(size * 0.14_f32, Color32::from_rgb(r, g, b)),
        );
    }
}

pub fn section_card<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title.to_uppercase())
                    .size(11.5_f32)
                    .strong()
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(8.0_f32);
            add_contents(ui)
        })
        .inner
}

pub fn status_pill(ui: &mut egui::Ui, dot_color: Color32, text: &str) {
    let tint = Color32::from_rgba_unmultiplied(dot_color.r(), dot_color.g(), dot_color.b(), 26);
    let border = Color32::from_rgba_unmultiplied(dot_color.r(), dot_color.g(), dot_color.b(), 80);
    Frame::new()
        .fill(tint)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0_f32;
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0_f32), Sense::hover());
                let painter = ui.painter_at(dot_rect);
                painter.circle_filled(
                    dot_rect.center(),
                    4.0_f32,
                    Color32::from_rgba_unmultiplied(
                        dot_color.r(),
                        dot_color.g(),
                        dot_color.b(),
                        70,
                    ),
                );
                painter.circle_filled(dot_rect.center(), 2.8_f32, dot_color);
                ui.label(RichText::new(text).size(11.5_f32).strong().color(dot_color));
            });
        });
}

pub fn value_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0_f32).strong().color(color));
        });
}

pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired = Vec2::new(38.0_f32, 20.0_f32);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool(response.id, *on);
        let bg_off = Color32::from_rgb(42, 48, 69);
        let bg = lerp_color(bg_off, ACCENT_BLUE, how_on);
        let radius = rect.height() * 0.5_f32;
        let stroke_color = if response.hovered() {
            Color32::from_rgb(96, 165, 250)
        } else {
            lerp_color(BORDER_SUBTLE, ACCENT_BLUE, how_on)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(radius.round() as u8),
            bg,
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );

        let knob_r = radius - 3.0_f32;
        let cx = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        painter.circle_filled(Pos2::new(cx, rect.center().y), knob_r, Color32::WHITE);
    }

    response
}

pub fn toggle_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.5_f32;
            ui.label(RichText::new(title).size(13.0_f32).color(TEXT_PRIMARY));
            if let Some(sub) = subtitle {
                ui.label(RichText::new(sub).size(11.5_f32).color(TEXT_MUTED));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if toggle_switch(ui, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

pub fn modern_slider_f64(
    ui: &mut egui::Ui,
    label: &str,
    value_text: String,
    value: &mut f64,
    range: RangeInclusive<f64>,
    accent: Color32,
) -> bool {
    let mut changed = false;
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f64::EPSILON);

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0_f32;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(13.0_f32).color(TEXT_PRIMARY));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                value_pill(ui, &value_text, accent);
            });
        });

        let desired = Vec2::new(ui.available_width(), 22.0_f32);
        let (rect, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
        let handle_pad = 8.0_f32;
        let rail_left = rect.left() + handle_pad;
        let rail_right = (rect.right() - handle_pad).max(rail_left + 1.0_f32);
        let rail_w = rail_right - rail_left;

        if response.clicked() || response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let t = ((pos.x - rail_left) / rail_w).clamp(0.0_f32, 1.0_f32) as f64;
                let new_val = (min + t * span).clamp(min, max);
                if (new_val - *value).abs() > f64::EPSILON {
                    *value = new_val;
                    changed = true;
                }
            }
        }

        if ui.is_rect_visible(rect) {
            let t = ((*value - min) / span).clamp(0.0, 1.0) as f32;
            let knob_x = rail_left + t * rail_w;
            let cy = rect.center().y;
            let rail_h = 5.0_f32;

            let painter = ui.painter();
            let track_rect = Rect::from_min_max(
                Pos2::new(rail_left, cy - rail_h * 0.5_f32),
                Pos2::new(rail_right, cy + rail_h * 0.5_f32),
            );
            painter.rect_filled(
                track_rect,
                CornerRadius::same(3),
                Color32::from_rgb(36, 41, 59),
            );

            let fill_rect = Rect::from_min_max(
                Pos2::new(rail_left, cy - rail_h * 0.5_f32),
                Pos2::new(knob_x, cy + rail_h * 0.5_f32),
            );
            painter.rect_filled(fill_rect, CornerRadius::same(3), accent);

            let active = response.hovered() || response.dragged();
            if active {
                painter.circle_filled(
                    Pos2::new(knob_x, cy),
                    11.0_f32,
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 50),
                );
            }
            let knob_r = if active { 7.5_f32 } else { 6.5_f32 };
            painter.circle_filled(Pos2::new(knob_x, cy), knob_r, Color32::WHITE);
            painter.circle_stroke(Pos2::new(knob_x, cy), knob_r, Stroke::new(1.5_f32, accent));
        }
    });

    changed
}

pub fn modern_slider_i32(
    ui: &mut egui::Ui,
    label: &str,
    value_text: String,
    value: &mut i32,
    range: RangeInclusive<i32>,
    accent: Color32,
) -> bool {
    let mut f = *value as f64;
    let f_range = (*range.start() as f64)..=(*range.end() as f64);
    if modern_slider_f64(ui, label, value_text, &mut f, f_range, accent) {
        let rounded = f.round().clamp(*range.start() as f64, *range.end() as f64) as i32;
        if rounded != *value {
            *value = rounded;
            return true;
        }
    }
    false
}

pub fn modern_slider_u8(
    ui: &mut egui::Ui,
    label: &str,
    value_text: String,
    value: &mut u8,
    range: RangeInclusive<u8>,
    accent: Color32,
) -> bool {
    let mut f = *value as f64;
    let f_range = (*range.start() as f64)..=(*range.end() as f64);
    if modern_slider_f64(ui, label, value_text, &mut f, f_range, accent) {
        let rounded = f.round().clamp(*range.start() as f64, *range.end() as f64) as u8;
        if rounded != *value {
            *value = rounded;
            return true;
        }
    }
    false
}

pub fn selectable_card(
    ui: &mut egui::Ui,
    selected: bool,
    accent: Color32,
    title: &str,
    subtitle: &str,
) -> bool {
    let desired_w = ui.available_width();
    let desired_h = 58.0_f32;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(desired_w, desired_h), Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if selected {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28)
        } else if hovered {
            BG_CARD_HOVER
        } else {
            Color32::from_rgb(15, 18, 28)
        };
        let border = if selected {
            accent
        } else if hovered {
            Color32::from_rgb(56, 65, 92)
        } else {
            BORDER_SUBTLE
        };

        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            CornerRadius::same(10),
            bg,
            Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, border),
            StrokeKind::Inside,
        );

        // Left accent vertical bar
        let bar_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 10.0_f32, rect.top() + 12.0_f32),
            Pos2::new(rect.left() + 14.0_f32, rect.bottom() - 12.0_f32),
        );
        let bar_color = if selected {
            accent
        } else {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 145)
        };
        painter.rect_filled(bar_rect, CornerRadius::same(2), bar_color);

        let text_x = rect.left() + 24.0_f32;
        painter.text(
            Pos2::new(text_x, rect.center().y - 9.0_f32),
            egui::Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.5_f32),
            if selected {
                Color32::WHITE
            } else {
                TEXT_PRIMARY
            },
        );
        painter.text(
            Pos2::new(text_x, rect.center().y + 10.0_f32),
            egui::Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(11.5_f32),
            TEXT_SECONDARY,
        );

        if selected {
            let dot_pos = Pos2::new(rect.right() - 16.0_f32, rect.center().y);
            painter.circle_filled(
                dot_pos,
                7.0_f32,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65),
            );
            painter.circle_filled(dot_pos, 3.5_f32, accent);
        }
    }

    response.clicked()
}

pub fn preset_color_chip(ui: &mut egui::Ui, name: &str, rgb: [u8; 3], selected: bool) -> bool {
    let swatch = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let desired = Vec2::new(ui.available_width(), 40.0_f32);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if selected {
            Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 32)
        } else if hovered {
            BG_CARD_HOVER
        } else {
            Color32::from_rgb(15, 18, 28)
        };
        let border = if selected {
            swatch
        } else if hovered {
            Color32::from_rgb(56, 65, 92)
        } else {
            BORDER_SUBTLE
        };

        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            CornerRadius::same(10),
            bg,
            Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, border),
            StrokeKind::Inside,
        );

        let dot_pos = Pos2::new(rect.left() + 20.0_f32, rect.center().y);
        painter.circle_filled(
            dot_pos,
            11.0_f32,
            Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], if selected { 75 } else { 40 }),
        );
        painter.circle_filled(dot_pos, 7.5_f32, swatch);
        painter.circle_stroke(
            dot_pos,
            7.5_f32,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 65)),
        );

        painter.text(
            Pos2::new(rect.left() + 38.0_f32, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            FontId::proportional(13.0_f32),
            if selected {
                Color32::WHITE
            } else {
                TEXT_PRIMARY
            },
        );

        let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        painter.text(
            Pos2::new(rect.right() - 12.0_f32, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            hex,
            FontId::monospace(10.5_f32),
            TEXT_MUTED,
        );
    }

    response.clicked()
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0_f32, 1.0_f32);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}
