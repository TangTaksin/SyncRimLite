use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2,
    ViewportCommand,
};

use crate::capture::list_monitors;
use crate::ipc::{IpcClient, UiStateSnapshot};
use crate::models::{
    AppConfig, AppInfo, AudioVisualizerKind, CustomEffectKind, LightMode, RgbColor,
};
use crate::ui::led_preview::draw_led_preview;
use crate::ui::tray::create_icon_rgba;
use crate::ui::widgets::{
    apply_modern_theme, draw_brand_icon, modern_slider_f64, modern_slider_i32, modern_slider_u8,
    preset_color_chip, section_card, selectable_card, status_pill, toggle_row, value_pill, ACCENT,
    ACCENT_BLUE, BG_APP, BG_CARD, BG_INPUT, BORDER_SUBTLE, SUCCESS, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    ScreenSync,
    StaticColor,
    Effects,
    AudioReactive,
    Settings,
}

const STATIC_PRESETS: [(&str, [u8; 3]); 10] = [
    ("Warm Lamp", [255, 175, 85]),
    ("Sunset", [255, 95, 20]),
    ("Cyber Cyan", [0, 215, 255]),
    ("Sakura", [255, 105, 180]),
    ("Neon Violet", [155, 65, 255]),
    ("Gaming Red", [255, 30, 50]),
    ("Emerald", [25, 220, 110]),
    ("Ocean", [35, 110, 255]),
    ("Soft Gold", [255, 215, 110]),
    ("Daylight", [255, 255, 255]),
];

const WIRE_MAPS: [&str; 6] = ["RGB", "RBG", "GRB", "GBR", "BRG", "BGR"];

struct SyncRimApp {
    ipc: IpcClient,
    state: UiStateSnapshot,
    last_poll: Instant,
    last_mode: LightMode,
    active_tab: ActiveTab,
    monitors: Vec<String>,
    should_exit: bool,
}

impl SyncRimApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        ipc: IpcClient,
        initial_state: UiStateSnapshot,
    ) -> Self {
        apply_modern_theme(&cc.egui_ctx);
        let initial_mode = initial_state.config.mode;
        let initial_tab = match initial_mode {
            LightMode::StaticColor => ActiveTab::StaticColor,
            LightMode::Effect => ActiveTab::Effects,
            LightMode::AudioReactive => ActiveTab::AudioReactive,
            _ => ActiveTab::ScreenSync,
        };

        Self {
            ipc,
            state: initial_state,
            last_poll: Instant::now(),
            last_mode: initial_mode,
            active_tab: initial_tab,
            monitors: list_monitors(),
            should_exit: false,
        }
    }

    fn apply_config_change(&mut self, reset_schedule: bool, mutator: impl FnOnce(&mut AppConfig)) {
        mutator(&mut self.state.config);
        if self.state.config.mode != LightMode::Off {
            self.state.config.last_active_mode = self.state.config.mode;
        }
        self.last_mode = self.state.config.mode;
        let _ = self.ipc.update_config(&self.state.config, reset_schedule);
    }
}

impl eframe::App for SyncRimApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [
            BG_APP.r() as f32 / 255.0_f32,
            BG_APP.g() as f32 / 255.0_f32,
            BG_APP.b() as f32 / 255.0_f32,
            1.0_f32,
        ]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.should_exit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        if self.last_poll.elapsed() >= Duration::from_millis(50) {
            self.last_poll = Instant::now();
            match self.ipc.get_state() {
                Some(snap) => {
                    if snap.should_close_ui {
                        self.should_exit = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        return;
                    }
                    let new_mode = snap.config.mode;
                    if new_mode != self.last_mode {
                        self.last_mode = new_mode;
                        if self.active_tab != ActiveTab::Settings {
                            match new_mode {
                                LightMode::ScreenSync => self.active_tab = ActiveTab::ScreenSync,
                                LightMode::StaticColor => self.active_tab = ActiveTab::StaticColor,
                                LightMode::Effect => self.active_tab = ActiveTab::Effects,
                                LightMode::AudioReactive => {
                                    self.active_tab = ActiveTab::AudioReactive
                                }
                                LightMode::Off => {}
                            }
                        }
                    }
                    self.state = snap;
                }
                None => {
                    self.should_exit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    return;
                }
            }
        }

        ctx.request_repaint_after(Duration::from_millis(50));

        let cfg = self.state.config.clone();
        let connected = self.state.connected;
        let firmware_version = self.state.firmware_version.clone();
        let preview_leds: Vec<RgbColor> = self
            .state
            .preview_leds
            .iter()
            .map(|&[r, g, b]| RgbColor::new(r, g, b))
            .collect();
        let fps = self.state.fps;
        let sleeping = self.state.sleeping;
        let sched_off = self.state.schedule_off;
        let using_dxgi = self.state.using_dxgi;

        egui::CentralPanel::default()
            .frame(
                Frame::central_panel(&ctx.style())
                    .fill(BG_APP)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                // Header Bar
                ui.horizontal(|ui| {
                    draw_brand_icon(ui, 28.0_f32);
                    ui.add_space(2.0_f32);
                    ui.label(
                        RichText::new(AppInfo::APP_NAME)
                            .size(19.0_f32)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    value_pill(ui, &AppInfo::display_version(), TEXT_SECONDARY);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let is_on = cfg.mode != LightMode::Off && !sleeping && !sched_off;
                        let power_bg = if is_on {
                            SUCCESS
                        } else {
                            Color32::from_rgb(51, 60, 82)
                        };
                        let power_stroke = if is_on {
                            Stroke::new(1.0_f32, Color32::from_rgb(74, 222, 128))
                        } else {
                            Stroke::new(1.0_f32, BORDER_SUBTLE)
                        };
                        let power_btn = egui::Button::new(
                            RichText::new(if is_on { "Power ON" } else { "Power OFF" })
                                .size(12.0_f32)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(power_bg)
                        .stroke(power_stroke)
                        .corner_radius(CornerRadius::same(20))
                        .min_size(Vec2::new(88.0_f32, 28.0_f32));
                        if ui.add(power_btn).clicked() {
                            let _ = self.ipc.toggle_power();
                        }

                        if connected {
                            let fw = firmware_version
                                .as_ref()
                                .map(|v| format!("Connected • FW {v}"))
                                .unwrap_or_else(|| "Connected".to_string());
                            status_pill(ui, ACCENT, &fw);
                        } else {
                            status_pill(ui, WARNING, "Searching USB HID...");
                        }
                    });
                });

                ui.add_space(12.0_f32);

                // Live LED Monitor Preview
                let (title, subtitle) = if sleeping {
                    (
                        "Auto Sleep".to_string(),
                        "Display off / session locked".to_string(),
                    )
                } else if sched_off {
                    (
                        "Schedule Off".to_string(),
                        format!(
                            "Active {:02}:{:02} - {:02}:{:02}",
                            cfg.schedule_start_hour,
                            cfg.schedule_start_minute,
                            cfg.schedule_end_hour,
                            cfg.schedule_end_minute
                        ),
                    )
                } else {
                    match cfg.mode {
                        LightMode::Off => ("Lights Off".to_string(), "Idle (~0% CPU)".to_string()),
                        LightMode::ScreenSync => (
                            "Screen Sync".to_string(),
                            format!(
                                "{} • {:.1} fps • {} LEDs",
                                if using_dxgi { "DXGI" } else { "GDI" },
                                fps,
                                cfg.total_leds()
                            ),
                        ),
                        LightMode::StaticColor => (
                            "Static Color".to_string(),
                            format!(
                                "#{:02X}{:02X}{:02X}",
                                cfg.static_r, cfg.static_g, cfg.static_b
                            ),
                        ),
                        LightMode::Effect => (
                            effect_label(cfg.effect_kind).to_string(),
                            format!("Effect • {:.1} fps", fps),
                        ),
                        LightMode::AudioReactive => (
                            audio_label(cfg.audio_kind).to_string(),
                            format!("WASAPI Loopback • {:.1} fps", fps),
                        ),
                    }
                };
                draw_led_preview(ui, &preview_leds, &cfg, &title, &subtitle);

                ui.add_space(12.0_f32);

                // Segmented Navigation Bar (5 equal-width segments)
                Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        let tabs = [
                            (
                                ActiveTab::ScreenSync,
                                "Screen Sync",
                                Some(LightMode::ScreenSync),
                            ),
                            (
                                ActiveTab::StaticColor,
                                "Static",
                                Some(LightMode::StaticColor),
                            ),
                            (ActiveTab::Effects, "Effects", Some(LightMode::Effect)),
                            (
                                ActiveTab::AudioReactive,
                                "Audio",
                                Some(LightMode::AudioReactive),
                            ),
                            (ActiveTab::Settings, "Settings", None),
                        ];
                        let gap = 4.0_f32;
                        let count = tabs.len() as f32;
                        let seg_w = ((ui.available_width() - gap * (count - 1.0_f32)) / count)
                            .max(60.0_f32);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (tab, label, mode_opt) in tabs {
                                let selected = self.active_tab == tab;
                                let btn = egui::Button::new(
                                    RichText::new(label).size(12.5_f32).strong().color(
                                        if selected {
                                            Color32::WHITE
                                        } else {
                                            TEXT_SECONDARY
                                        },
                                    ),
                                )
                                .fill(if selected {
                                    ACCENT_BLUE
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::new(seg_w, 32.0_f32));
                                if ui.add(btn).clicked() {
                                    self.active_tab = tab;
                                    if let Some(m) = mode_opt {
                                        self.apply_config_change(false, |c| c.mode = m);
                                    }
                                }
                            }
                        });
                    });

                ui.add_space(12.0_f32);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.active_tab {
                            ActiveTab::ScreenSync => self.render_screen_sync_tab(ui, &cfg),
                            ActiveTab::StaticColor => self.render_static_color_tab(ui, &cfg),
                            ActiveTab::Effects => self.render_effects_tab(ui, &cfg),
                            ActiveTab::AudioReactive => self.render_audio_tab(ui, &cfg),
                            ActiveTab::Settings => self.render_settings_tab(ui, &cfg),
                        }
                        ui.add_space(8.0_f32);
                    });
            });
    }
}

impl SyncRimApp {
    fn render_screen_sync_tab(&mut self, ui: &mut egui::Ui, cfg: &AppConfig) {
        section_card(ui, "Display & Capture", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Monitor").size(13.0_f32).color(TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Refresh").size(12.0_f32))
                                .min_size(Vec2::new(68.0_f32, 26.0_f32)),
                        )
                        .clicked()
                    {
                        self.monitors = list_monitors();
                    }

                    let current_label = self
                        .monitors
                        .get(cfg.monitor_index.max(0) as usize)
                        .cloned()
                        .unwrap_or_else(|| format!("Display {}", cfg.monitor_index + 1));
                    let mut selected_idx = cfg.monitor_index.max(0) as usize;
                    let mut new_monitor: Option<i32> = None;
                    egui::ComboBox::from_id_salt("monitor_combo")
                        .width(240.0_f32)
                        .selected_text(current_label)
                        .show_ui(ui, |ui| {
                            for (i, label) in self.monitors.iter().enumerate() {
                                if ui.selectable_value(&mut selected_idx, i, label).clicked() {
                                    new_monitor = Some(i as i32);
                                }
                            }
                        });
                    if let Some(m) = new_monitor {
                        self.apply_config_change(false, |c| c.monitor_index = m);
                    }
                });
            });

            ui.add_space(10.0_f32);

            let mut target_fps = cfg.target_fps;
            if modern_slider_i32(
                ui,
                "Target FPS",
                format!("{target_fps} fps"),
                &mut target_fps,
                15..=60,
                ACCENT,
            ) {
                self.apply_config_change(false, |c| c.target_fps = target_fps);
            }

            ui.add_space(8.0_f32);
            ui.separator();
            ui.add_space(6.0_f32);

            let mut black_bars = cfg.black_bar_detection;
            if toggle_row(
                ui,
                "Auto Black Bar Detection",
                Some("Automatically crops letterbox / pillarbox bars in movies"),
                &mut black_bars,
            ) {
                self.apply_config_change(false, |c| c.black_bar_detection = black_bars);
            }
        });

        ui.add_space(10.0_f32);

        section_card(ui, "Color & Responsiveness", |ui| {
            let mut brightness = cfg.brightness;
            if modern_slider_i32(
                ui,
                "Brightness",
                format!("{brightness}%"),
                &mut brightness,
                0..=100,
                ACCENT,
            ) {
                self.apply_config_change(false, |c| c.brightness = brightness);
            }

            ui.add_space(6.0_f32);
            let mut smoothing = cfg.smoothing;
            if modern_slider_f64(
                ui,
                "Smoothing (higher = snappier)",
                format!("{smoothing:.2}"),
                &mut smoothing,
                0.05..=1.0,
                ACCENT_BLUE,
            ) {
                self.apply_config_change(false, |c| c.smoothing = smoothing);
            }

            ui.add_space(6.0_f32);
            let mut saturation = cfg.saturation;
            if modern_slider_f64(
                ui,
                "Saturation",
                format!("{saturation:.2}x"),
                &mut saturation,
                0.5..=3.0,
                Color32::from_rgb(168, 85, 247),
            ) {
                self.apply_config_change(false, |c| c.saturation = saturation);
            }

            ui.add_space(6.0_f32);
            let mut gamma = cfg.gamma;
            if modern_slider_f64(
                ui,
                "Gamma",
                format!("{gamma:.2}"),
                &mut gamma,
                1.0..=3.0,
                Color32::from_rgb(99, 102, 241),
            ) {
                self.apply_config_change(false, |c| c.gamma = gamma);
            }

            ui.add_space(6.0_f32);
            let mut depth = cfg.sample_depth_percent;
            if modern_slider_f64(
                ui,
                "Edge Sample Depth",
                format!("{depth:.0}%"),
                &mut depth,
                5.0..=30.0,
                Color32::from_rgb(20, 184, 166),
            ) {
                self.apply_config_change(false, |c| c.sample_depth_percent = depth);
            }

            ui.add_space(6.0_f32);
            let mut black_thresh = cfg.black_threshold;
            if modern_slider_i32(
                ui,
                "Black Cutoff Threshold",
                format!("{black_thresh}"),
                &mut black_thresh,
                0..=40,
                TEXT_SECONDARY,
            ) {
                self.apply_config_change(false, |c| c.black_threshold = black_thresh);
            }
        });
    }

    fn render_static_color_tab(&mut self, ui: &mut egui::Ui, cfg: &AppConfig) {
        let mut rgb = [cfg.static_r, cfg.static_g, cfg.static_b];
        let swatch = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);

        section_card(ui, "Custom Color", |ui| {
            // Live wide color banner
            let banner_h = 38.0_f32;
            let (banner_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), banner_h),
                egui::Sense::hover(),
            );
            let painter = ui.painter_at(banner_rect);
            painter.rect(
                banner_rect,
                CornerRadius::same(10),
                swatch,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                egui::StrokeKind::Inside,
            );
            let luma =
                0.299_f32 * rgb[0] as f32 + 0.587_f32 * rgb[1] as f32 + 0.114_f32 * rgb[2] as f32;
            let text_col = if luma > 150.0_f32 {
                Color32::from_rgb(15, 18, 28)
            } else {
                Color32::WHITE
            };
            painter.text(
                banner_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                egui::FontId::monospace(14.0_f32),
                text_col,
            );

            ui.add_space(6.0_f32);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Color Picker")
                        .size(13.0_f32)
                        .color(TEXT_PRIMARY),
                );
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    self.apply_config_change(false, |c| {
                        c.mode = LightMode::StaticColor;
                        c.static_r = rgb[0];
                        c.static_g = rgb[1];
                        c.static_b = rgb[2];
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    value_pill(
                        ui,
                        &format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                        TEXT_PRIMARY,
                    );
                });
            });

            ui.add_space(8.0_f32);
            let mut changed = false;
            changed |= modern_slider_u8(
                ui,
                "Red",
                format!("{}", rgb[0]),
                &mut rgb[0],
                0..=255,
                Color32::from_rgb(239, 68, 68),
            );
            ui.add_space(4.0_f32);
            changed |= modern_slider_u8(
                ui,
                "Green",
                format!("{}", rgb[1]),
                &mut rgb[1],
                0..=255,
                SUCCESS,
            );
            ui.add_space(4.0_f32);
            changed |= modern_slider_u8(
                ui,
                "Blue",
                format!("{}", rgb[2]),
                &mut rgb[2],
                0..=255,
                ACCENT_BLUE,
            );
            if changed {
                self.apply_config_change(false, |c| {
                    c.mode = LightMode::StaticColor;
                    c.static_r = rgb[0];
                    c.static_g = rgb[1];
                    c.static_b = rgb[2];
                });
            }

            ui.add_space(6.0_f32);
            let mut brightness = cfg.brightness;
            if modern_slider_i32(
                ui,
                "Brightness",
                format!("{brightness}%"),
                &mut brightness,
                0..=100,
                ACCENT,
            ) {
                self.apply_config_change(false, |c| c.brightness = brightness);
            }
        });

        ui.add_space(10.0_f32);

        section_card(ui, "Ambient Presets", |ui| {
            let gap = 8.0_f32;
            let col_w = ((ui.available_width() - gap) * 0.5_f32).max(120.0_f32);
            egui::Grid::new("presets_grid")
                .num_columns(2)
                .spacing(Vec2::new(gap, gap))
                .min_col_width(col_w)
                .max_col_width(col_w)
                .show(ui, |ui| {
                    for (idx, (name, [r, g, b])) in STATIC_PRESETS.iter().enumerate() {
                        let is_selected = cfg.mode == LightMode::StaticColor
                            && cfg.static_r == *r
                            && cfg.static_g == *g
                            && cfg.static_b == *b;
                        if ui
                            .allocate_ui(Vec2::new(col_w, 40.0_f32), |ui| {
                                preset_color_chip(ui, name, [*r, *g, *b], is_selected)
                            })
                            .inner
                        {
                            self.apply_config_change(false, |c| {
                                c.mode = LightMode::StaticColor;
                                c.static_r = *r;
                                c.static_g = *g;
                                c.static_b = *b;
                            });
                        }
                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
        });
    }

    fn render_effects_tab(&mut self, ui: &mut egui::Ui, cfg: &AppConfig) {
        let effects = [
            (
                CustomEffectKind::RainbowWave,
                "Rainbow Wave",
                "Flowing full-spectrum gradient",
                Color32::from_rgb(56, 189, 248),
            ),
            (
                CustomEffectKind::Breathing,
                "Breathing",
                "Calm fade in & out cycle",
                Color32::from_rgb(168, 85, 247),
            ),
            (
                CustomEffectKind::SunsetGlow,
                "Sunset Glow",
                "Warm amber & coral horizon",
                Color32::from_rgb(251, 146, 60),
            ),
            (
                CustomEffectKind::CyberNeon,
                "Cyber Neon",
                "Cyan & hot-pink synth pulse",
                Color32::from_rgb(236, 72, 153),
            ),
            (
                CustomEffectKind::WarmFire,
                "Warm Fire",
                "Cozy flickering fireplace glow",
                Color32::from_rgb(245, 158, 11),
            ),
            (
                CustomEffectKind::OceanPulse,
                "Ocean Pulse",
                "Deep teal & blue ambient tide",
                Color32::from_rgb(20, 184, 166),
            ),
        ];

        section_card(ui, "Procedural Animations", |ui| {
            let gap = 8.0_f32;
            let col_w = ((ui.available_width() - gap) * 0.5_f32).max(140.0_f32);
            egui::Grid::new("effects_grid")
                .num_columns(2)
                .spacing(Vec2::new(gap, gap))
                .min_col_width(col_w)
                .max_col_width(col_w)
                .show(ui, |ui| {
                    for (idx, (kind, name, desc, accent)) in effects.iter().enumerate() {
                        let selected = cfg.effect_kind == *kind;
                        if ui
                            .allocate_ui(Vec2::new(col_w, 58.0_f32), |ui| {
                                selectable_card(ui, selected, *accent, name, desc)
                            })
                            .inner
                        {
                            self.apply_config_change(false, |c| {
                                c.mode = LightMode::Effect;
                                c.effect_kind = *kind;
                            });
                        }
                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
        });

        ui.add_space(10.0_f32);

        section_card(ui, "Playback & Brightness", |ui| {
            let mut speed = cfg.effect_speed;
            if modern_slider_i32(
                ui,
                "Animation Speed",
                format!("{speed}%"),
                &mut speed,
                1..=100,
                Color32::from_rgb(168, 85, 247),
            ) {
                self.apply_config_change(false, |c| c.effect_speed = speed);
            }

            ui.add_space(6.0_f32);
            let mut brightness = cfg.brightness;
            if modern_slider_i32(
                ui,
                "Brightness",
                format!("{brightness}%"),
                &mut brightness,
                0..=100,
                ACCENT,
            ) {
                self.apply_config_change(false, |c| c.brightness = brightness);
            }
        });
    }

    fn render_audio_tab(&mut self, ui: &mut egui::Ui, cfg: &AppConfig) {
        let modes = [
            (
                AudioVisualizerKind::SpectrumEdge,
                "Spectrum Edge (32-Band FFT)",
                "Mirrored frequency spectrum radiating from center outward",
                ACCENT,
            ),
            (
                AudioVisualizerKind::BassPulse,
                "Bass Pulse Glow",
                "Full-strip ambient pulse driven by real-time bass energy",
                Color32::from_rgb(236, 72, 153),
            ),
            (
                AudioVisualizerKind::SymmetricVu,
                "Symmetric VU Meter",
                "Rises smoothly from both bottom edges toward top center",
                SUCCESS,
            ),
        ];

        section_card(ui, "WASAPI Loopback Visualizer", |ui| {
            for (idx, (kind, name, desc, accent)) in modes.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(8.0_f32);
                }
                let selected = cfg.audio_kind == *kind;
                if selectable_card(ui, selected, *accent, name, desc) {
                    self.apply_config_change(false, |c| {
                        c.mode = LightMode::AudioReactive;
                        c.audio_kind = *kind;
                    });
                }
            }
        });

        ui.add_space(10.0_f32);

        section_card(ui, "Sensitivity & Output", |ui| {
            let mut sens = cfg.audio_sensitivity;
            if modern_slider_f64(
                ui,
                "Audio Sensitivity",
                format!("{sens:.2}x"),
                &mut sens,
                0.5..=5.0,
                Color32::from_rgb(236, 72, 153),
            ) {
                self.apply_config_change(false, |c| c.audio_sensitivity = sens);
            }

            ui.add_space(6.0_f32);
            let mut brightness = cfg.brightness;
            if modern_slider_i32(
                ui,
                "Brightness",
                format!("{brightness}%"),
                &mut brightness,
                0..=100,
                ACCENT,
            ) {
                self.apply_config_change(false, |c| c.brightness = brightness);
            }
        });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, cfg: &AppConfig) {
        section_card(ui, "LED Strip Layout", |ui| {
            let mut left = cfg.left_leds;
            let mut top = cfg.top_leds;
            let mut right = cfg.right_leds;
            let mut bottom = cfg.bottom_leds;
            let mut layout_changed = false;

            let gap = 8.0_f32;
            let col_w = ((ui.available_width() - gap * 3.0_f32) * 0.25_f32).max(60.0_f32);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (label, val) in [
                    ("Left", &mut left),
                    ("Top", &mut top),
                    ("Right", &mut right),
                    ("Bottom", &mut bottom),
                ] {
                    Frame::new()
                        .fill(BG_INPUT)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width((col_w - 18.0_f32).max(40.0_f32));
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0_f32;
                                ui.label(RichText::new(label).size(11.0_f32).color(TEXT_MUTED));
                                layout_changed |=
                                    ui.add(egui::DragValue::new(val).range(0..=254)).changed();
                            });
                        });
                }
            });

            if layout_changed {
                self.apply_config_change(false, |c| {
                    c.left_leds = left;
                    c.top_leds = top;
                    c.right_leds = right;
                    c.bottom_leds = bottom;
                });
            }

            ui.add_space(6.0_f32);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Total Addressable LEDs")
                        .size(12.5_f32)
                        .color(TEXT_SECONDARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    value_pill(ui, &format!("{} LEDs", cfg.total_leds()), ACCENT);
                });
            });

            ui.add_space(8.0_f32);
            ui.separator();
            ui.add_space(6.0_f32);

            let mut ccw = cfg.counter_clockwise;
            if toggle_row(
                ui,
                "Counter-Clockwise Direction",
                Some("Right → Top → Left strip orientation"),
                &mut ccw,
            ) {
                self.apply_config_change(false, |c| c.counter_clockwise = ccw);
            }

            ui.add_space(8.0_f32);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("RGB Wire Order")
                        .size(13.0_f32)
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut selected_wire = cfg.wire_map.clone();
                    egui::ComboBox::from_id_salt("wire_map_combo")
                        .width(96.0_f32)
                        .selected_text(&selected_wire)
                        .show_ui(ui, |ui| {
                            for wm in WIRE_MAPS {
                                if ui
                                    .selectable_value(&mut selected_wire, wm.to_string(), wm)
                                    .clicked()
                                {
                                    self.apply_config_change(false, |c| {
                                        c.wire_map = wm.to_string()
                                    });
                                }
                            }
                        });
                });
            });

            ui.add_space(8.0_f32);
            let mut limiter = cfg.light_compression;
            if toggle_row(
                ui,
                "USB 500mA Power Limiter",
                Some("Caps R + G + B sum at 255 to protect standard USB ports"),
                &mut limiter,
            ) {
                self.apply_config_change(false, |c| c.light_compression = limiter);
            }
        });

        ui.add_space(10.0_f32);

        section_card(ui, "Auto Schedule", |ui| {
            let mut sched_en = cfg.schedule_enabled;
            if toggle_row(
                ui,
                "Enable Daily Auto Schedule",
                Some("Turns lights on/off automatically within the chosen time window"),
                &mut sched_en,
            ) {
                self.apply_config_change(true, |c| c.schedule_enabled = sched_en);
            }

            ui.add_space(8.0_f32);
            let mut sh = cfg.schedule_start_hour;
            let mut sm = cfg.schedule_start_minute;
            let mut eh = cfg.schedule_end_hour;
            let mut em = cfg.schedule_end_minute;
            let mut sched_changed = false;

            ui.horizontal(|ui| {
                Frame::new()
                    .fill(BG_INPUT)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("ON at")
                                .size(12.0_f32)
                                .color(SUCCESS)
                                .strong(),
                        );
                        sched_changed |= ui
                            .add(
                                egui::DragValue::new(&mut sh)
                                    .range(0..=23)
                                    .custom_formatter(|n, _| format!("{:02}", n as i32)),
                            )
                            .changed();
                        ui.label(RichText::new(":").strong().color(TEXT_SECONDARY));
                        sched_changed |= ui
                            .add(
                                egui::DragValue::new(&mut sm)
                                    .range(0..=59)
                                    .custom_formatter(|n, _| format!("{:02}", n as i32)),
                            )
                            .changed();
                    });

                ui.label(RichText::new("→").size(14.0_f32).color(TEXT_MUTED));

                Frame::new()
                    .fill(BG_INPUT)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("OFF at")
                                .size(12.0_f32)
                                .color(WARNING)
                                .strong(),
                        );
                        sched_changed |= ui
                            .add(
                                egui::DragValue::new(&mut eh)
                                    .range(0..=23)
                                    .custom_formatter(|n, _| format!("{:02}", n as i32)),
                            )
                            .changed();
                        ui.label(RichText::new(":").strong().color(TEXT_SECONDARY));
                        sched_changed |= ui
                            .add(
                                egui::DragValue::new(&mut em)
                                    .range(0..=59)
                                    .custom_formatter(|n, _| format!("{:02}", n as i32)),
                            )
                            .changed();
                    });
            });

            if sched_changed {
                self.apply_config_change(true, |c| {
                    c.schedule_start_hour = sh;
                    c.schedule_start_minute = sm;
                    c.schedule_end_hour = eh;
                    c.schedule_end_minute = em;
                });
            }
        });

        ui.add_space(10.0_f32);

        section_card(ui, "Windows Integration", |ui| {
            let mut auto_sleep = cfg.auto_sleep;
            if toggle_row(
                ui,
                "Auto Sleep",
                Some("Turns off LEDs when display sleeps, locks, or suspends"),
                &mut auto_sleep,
            ) {
                self.apply_config_change(false, |c| c.auto_sleep = auto_sleep);
            }

            ui.add_space(8.0_f32);
            let mut hotkeys = cfg.enable_hotkeys;
            if toggle_row(
                ui,
                "Global Hotkeys",
                Some("Ctrl+Alt+L (Power) • Ctrl+Alt+S (Sync) • Ctrl+Alt+A (Audio)"),
                &mut hotkeys,
            ) {
                self.apply_config_change(false, |c| c.enable_hotkeys = hotkeys);
            }

            ui.add_space(8.0_f32);
            let mut run_startup = self.state.run_at_startup;
            if toggle_row(
                ui,
                "Run at Windows Startup",
                Some("Launches automatically in the System Tray (--minimized)"),
                &mut run_startup,
            ) {
                self.state.run_at_startup = run_startup;
                self.state.config.run_at_startup = run_startup;
                let _ = self.ipc.set_run_at_startup(run_startup);
            }

            ui.add_space(8.0_f32);
            let mut start_min = cfg.start_minimized;
            if toggle_row(
                ui,
                "Start Minimized to System Tray",
                Some("Keep main window hidden on launch"),
                &mut start_min,
            ) {
                self.apply_config_change(false, |c| c.start_minimized = start_min);
            }
        });
    }
}

fn effect_label(kind: CustomEffectKind) -> &'static str {
    match kind {
        CustomEffectKind::RainbowWave => "Rainbow Wave",
        CustomEffectKind::Breathing => "Breathing",
        CustomEffectKind::SunsetGlow => "Sunset Glow",
        CustomEffectKind::CyberNeon => "Cyber Neon",
        CustomEffectKind::WarmFire => "Warm Fire",
        CustomEffectKind::OceanPulse => "Ocean Pulse",
    }
}

fn audio_label(kind: AudioVisualizerKind) -> &'static str {
    match kind {
        AudioVisualizerKind::SpectrumEdge => "Spectrum Edge",
        AudioVisualizerKind::BassPulse => "Bass Pulse Glow",
        AudioVisualizerKind::SymmetricVu => "Symmetric VU Meter",
    }
}

pub fn run_ui(ipc_port: u16) -> eframe::Result<()> {
    let Some(mut ipc) = IpcClient::connect(ipc_port) else {
        return Ok(());
    };
    let Some(initial_state) = ipc.get_state() else {
        return Ok(());
    };
    if initial_state.should_close_ui {
        return Ok(());
    }

    let (rgba, w, h) = create_icon_rgba();
    let icon = egui::IconData {
        rgba,
        width: w,
        height: h,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(AppInfo::name_with_version())
            .with_inner_size([600.0_f32, 740.0_f32])
            .with_min_inner_size([520.0_f32, 600.0_f32])
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        AppInfo::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(SyncRimApp::new(cc, ipc, initial_state)))),
    )
}
