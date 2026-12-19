use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2,
};

use crate::models::{AppConfig, RgbColor};
use crate::ui::widgets::{BG_CARD, BORDER_SUBTLE, TEXT_PRIMARY, TEXT_SECONDARY};

pub fn draw_led_preview(
    ui: &mut egui::Ui,
    leds: &[RgbColor],
    cfg: &AppConfig,
    title: &str,
    subtitle: &str,
) {
    let desired = Vec2::new(ui.available_width(), 172.0_f32);
    let (rect, _resp) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    // Outer rounded card with subtle top-edge sheen
    painter.rect(
        rect,
        CornerRadius::same(12),
        BG_CARD,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + 18.0_f32, rect.top() + 1.0_f32),
            Pos2::new(rect.right() - 18.0_f32, rect.top() + 1.0_f32),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );

    // Monitor silhouette sizing
    let has_bottom_leds = cfg.bottom_leds > 0;
    let max_w = (rect.width() - 96.0_f32).max(160.0_f32);
    let max_h = (rect.height() - if has_bottom_leds { 56.0_f32 } else { 64.0_f32 }).max(74.0_f32);
    let mon_h = max_h;
    let mon_w = max_w.min(mon_h * 2.2_f32);
    let center_y = if has_bottom_leds {
        rect.center().y
    } else {
        rect.center().y - 6.0_f32
    };
    let mon_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, center_y),
        Vec2::new(mon_w, mon_h),
    );

    // Monitor neck & stand silhouette when bottom has no LEDs
    if !has_bottom_leds {
        let neck = Rect::from_center_size(
            Pos2::new(mon_rect.center().x, mon_rect.bottom() + 9.0_f32),
            Vec2::new(22.0_f32, 18.0_f32),
        );
        painter.rect_filled(neck, CornerRadius::same(2), Color32::from_rgb(30, 35, 50));
        let base = Rect::from_center_size(
            Pos2::new(mon_rect.center().x, mon_rect.bottom() + 19.0_f32),
            Vec2::new(84.0_f32, 5.0_f32),
        );
        painter.rect(
            base,
            CornerRadius::same(3),
            Color32::from_rgb(38, 44, 62),
            Stroke::new(1.0_f32, Color32::from_rgb(60, 68, 92)),
            StrokeKind::Inside,
        );
    }

    // Draw diffused LED glow behind the monitor bezel
    if !leds.is_empty() {
        let mut idx = 0usize;
        if cfg.counter_clockwise {
            draw_edge_vertical(
                &painter,
                mon_rect.right() + 9.0_f32,
                mon_rect.bottom() - 4.0_f32,
                mon_rect.top() + 4.0_f32,
                cfg.right_leds.max(0) as usize,
                leds,
                &mut idx,
            );
            draw_edge_horizontal(
                &painter,
                mon_rect.right() - 4.0_f32,
                mon_rect.left() + 4.0_f32,
                mon_rect.top() - 9.0_f32,
                cfg.top_leds.max(0) as usize,
                leds,
                &mut idx,
            );
            draw_edge_vertical(
                &painter,
                mon_rect.left() - 9.0_f32,
                mon_rect.top() + 4.0_f32,
                mon_rect.bottom() - 4.0_f32,
                cfg.left_leds.max(0) as usize,
                leds,
                &mut idx,
            );
            draw_edge_horizontal(
                &painter,
                mon_rect.left() + 4.0_f32,
                mon_rect.right() - 4.0_f32,
                mon_rect.bottom() + 9.0_f32,
                cfg.bottom_leds.max(0) as usize,
                leds,
                &mut idx,
            );
        } else {
            draw_edge_vertical(
                &painter,
                mon_rect.left() - 9.0_f32,
                mon_rect.bottom() - 4.0_f32,
                mon_rect.top() + 4.0_f32,
                cfg.left_leds.max(0) as usize,
                leds,
                &mut idx,
            );
            draw_edge_horizontal(
                &painter,
                mon_rect.left() + 4.0_f32,
                mon_rect.right() - 4.0_f32,
                mon_rect.top() - 9.0_f32,
                cfg.top_leds.max(0) as usize,
                leds,
                &mut idx,
            );
            draw_edge_vertical(
                &painter,
                mon_rect.right() + 9.0_f32,
                mon_rect.top() + 4.0_f32,
                mon_rect.bottom() - 4.0_f32,
                cfg.right_leds.max(0) as usize,
                leds,
                &mut idx,
            );
            draw_edge_horizontal(
                &painter,
                mon_rect.right() - 4.0_f32,
                mon_rect.left() + 4.0_f32,
                mon_rect.bottom() + 9.0_f32,
                cfg.bottom_leds.max(0) as usize,
                leds,
                &mut idx,
            );
        }
    }

    // Monitor outer bezel & subtle glass screen surface
    painter.rect(
        mon_rect,
        CornerRadius::same(9),
        Color32::from_rgb(12, 14, 21),
        Stroke::new(1.5_f32, Color32::from_rgb(60, 68, 92)),
        StrokeKind::Inside,
    );
    let inner_screen = mon_rect.shrink(4.0_f32);
    painter.rect_filled(
        inner_screen,
        CornerRadius::same(6),
        Color32::from_rgb(15, 18, 28),
    );
    // Faint top highlight reflection inside screen
    painter.line_segment(
        [
            Pos2::new(inner_screen.left() + 10.0_f32, inner_screen.top() + 1.0_f32),
            Pos2::new(
                inner_screen.right() - 10.0_f32,
                inner_screen.top() + 1.0_f32,
            ),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );

    if subtitle.is_empty() {
        painter.text(
            mon_rect.center(),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(15.5_f32),
            TEXT_PRIMARY,
        );
    } else {
        painter.text(
            Pos2::new(mon_rect.center().x, mon_rect.center().y - 12.0_f32),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(15.5_f32),
            TEXT_PRIMARY,
        );

        let sub_galley = painter.layout_no_wrap(
            subtitle.to_string(),
            FontId::proportional(11.5_f32),
            TEXT_SECONDARY,
        );
        let pill_size = sub_galley.size() + Vec2::new(16.0_f32, 6.0_f32);
        let pill_rect = Rect::from_center_size(
            Pos2::new(mon_rect.center().x, mon_rect.center().y + 13.0_f32),
            pill_size,
        );
        painter.rect(
            pill_rect,
            CornerRadius::same(12),
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(
                pill_rect.center().x - sub_galley.size().x * 0.5_f32,
                pill_rect.center().y - sub_galley.size().y * 0.5_f32,
            ),
            sub_galley,
            TEXT_SECONDARY,
        );
    }
}

fn draw_edge_horizontal(
    painter: &egui::Painter,
    x_start: f32,
    x_end: f32,
    y: f32,
    count: usize,
    leds: &[RgbColor],
    idx: &mut usize,
) {
    if count == 0 {
        return;
    }
    for i in 0..count {
        if *idx >= leds.len() {
            break;
        }
        let t = (i as f32 + 0.5_f32) / count as f32;
        let x = x_start + (x_end - x_start) * t;
        draw_led_dot(painter, Pos2::new(x, y), leds[*idx]);
        *idx += 1;
    }
}

fn draw_edge_vertical(
    painter: &egui::Painter,
    x: f32,
    y_start: f32,
    y_end: f32,
    count: usize,
    leds: &[RgbColor],
    idx: &mut usize,
) {
    if count == 0 {
        return;
    }
    for i in 0..count {
        if *idx >= leds.len() {
            break;
        }
        let t = (i as f32 + 0.5_f32) / count as f32;
        let y = y_start + (y_end - y_start) * t;
        draw_led_dot(painter, Pos2::new(x, y), leds[*idx]);
        *idx += 1;
    }
}

fn draw_led_dot(painter: &egui::Painter, pos: Pos2, c: RgbColor) {
    let sum = c.r as u32 + c.g as u32 + c.b as u32;
    if sum > 10 {
        // 3-layer diffused ambient wall-wash glow
        painter.circle_filled(
            pos,
            18.0_f32,
            Color32::from_rgba_unmultiplied(c.r, c.g, c.b, 18),
        );
        painter.circle_filled(
            pos,
            11.5_f32,
            Color32::from_rgba_unmultiplied(c.r, c.g, c.b, 48),
        );
        painter.circle_filled(
            pos,
            6.5_f32,
            Color32::from_rgba_unmultiplied(c.r, c.g, c.b, 105),
        );
    }
    let core = if sum < 8 {
        Color32::from_rgb(38, 44, 60)
    } else {
        Color32::from_rgb(c.r, c.g, c.b)
    };
    painter.circle_filled(pos, 3.2_f32, core);
}
