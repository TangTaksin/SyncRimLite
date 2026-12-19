use crate::models::{AppConfig, RgbColor};

pub struct ScreenColorProcessor {
    ema_r: [f64; 254],
    ema_g: [f64; 254],
    ema_b: [f64; 254],
    ema_initialized: bool,

    last_gamma: f64,
    gamma_lut: [u8; 256],

    bar_top: f64,
    bar_bottom: f64,
    bar_left: f64,
    bar_right: f64,
}

impl Default for ScreenColorProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl ScreenColorProcessor {
    pub fn new() -> Self {
        Self {
            ema_r: [0.0; 254],
            ema_g: [0.0; 254],
            ema_b: [0.0; 254],
            ema_initialized: false,
            last_gamma: -1.0,
            gamma_lut: [0u8; 256],
            bar_top: 0.0,
            bar_bottom: 0.0,
            bar_left: 0.0,
            bar_right: 0.0,
        }
    }

    pub fn reset_smoothing(&mut self) {
        self.ema_initialized = false;
        self.bar_top = 0.0;
        self.bar_bottom = 0.0;
        self.bar_left = 0.0;
        self.bar_right = 0.0;
    }

    fn ensure_gamma_lut(&mut self, gamma: f64) {
        if (self.last_gamma - gamma).abs() < 0.001 {
            return;
        }
        self.last_gamma = gamma;
        for (i, slot) in self.gamma_lut.iter_mut().enumerate() {
            let norm = i as f64 / 255.0;
            *slot = (norm.powf(gamma) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// # Safety
    /// `bgra` must point to a valid BGRA buffer of at least `height * row_pitch` bytes.
    pub unsafe fn sample_screen_to_leds(
        &mut self,
        bgra: *const u8,
        width: usize,
        height: usize,
        row_pitch: usize,
        cfg: &AppConfig,
        raw_target_out: &mut [RgbColor],
    ) {
        let (top_margin, bottom_margin, left_margin, right_margin) = if cfg.black_bar_detection {
            let (det_top, det_bottom, det_left, det_right) =
                detect_black_bars(bgra, width, height, row_pitch, cfg.black_threshold);
            const BAR_ALPHA: f64 = 0.2;
            self.bar_top += (det_top as f64 - self.bar_top) * BAR_ALPHA;
            self.bar_bottom += (det_bottom as f64 - self.bar_bottom) * BAR_ALPHA;
            self.bar_left += (det_left as f64 - self.bar_left) * BAR_ALPHA;
            self.bar_right += (det_right as f64 - self.bar_right) * BAR_ALPHA;
            (
                self.bar_top as usize,
                self.bar_bottom as usize,
                self.bar_left as usize,
                self.bar_right as usize,
            )
        } else {
            self.bar_top = 0.0;
            self.bar_bottom = 0.0;
            self.bar_left = 0.0;
            self.bar_right = 0.0;
            (0, 0, 0, 0)
        };

        let active_left = left_margin.min(width / 3);
        let active_right = width
            .saturating_sub(right_margin)
            .clamp(width * 2 / 3, width);
        let active_top = top_margin.min(height / 3);
        let active_bottom = height
            .saturating_sub(bottom_margin)
            .clamp(height * 2 / 3, height);

        let active_w = active_right.saturating_sub(active_left).max(16);
        let active_h = active_bottom.saturating_sub(active_top).max(16);

        let depth_frac = (cfg.sample_depth_percent / 100.0).clamp(0.04, 0.35);
        let depth_x = ((active_w as f64 * depth_frac) as usize).max(8);
        let depth_y = ((active_h as f64 * depth_frac) as usize).max(8);

        let mut led_idx = 0usize;
        let max_leds = raw_target_out.len();

        if cfg.counter_clockwise {
            sample_edge_vertical(
                bgra,
                row_pitch,
                active_right.saturating_sub(depth_x),
                active_right,
                active_bottom,
                active_top,
                cfg.right_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
            sample_edge_horizontal(
                bgra,
                row_pitch,
                active_right,
                active_left,
                active_top,
                (active_top + depth_y).min(height),
                cfg.top_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
            sample_edge_vertical(
                bgra,
                row_pitch,
                active_left,
                (active_left + depth_x).min(width),
                active_top,
                active_bottom,
                cfg.left_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
            sample_edge_horizontal(
                bgra,
                row_pitch,
                active_left,
                active_right,
                active_bottom.saturating_sub(depth_y),
                active_bottom,
                cfg.bottom_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
        } else {
            sample_edge_vertical(
                bgra,
                row_pitch,
                active_left,
                (active_left + depth_x).min(width),
                active_bottom,
                active_top,
                cfg.left_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
            sample_edge_horizontal(
                bgra,
                row_pitch,
                active_left,
                active_right,
                active_top,
                (active_top + depth_y).min(height),
                cfg.top_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
            sample_edge_vertical(
                bgra,
                row_pitch,
                active_right.saturating_sub(depth_x),
                active_right,
                active_top,
                active_bottom,
                cfg.right_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
            sample_edge_horizontal(
                bgra,
                row_pitch,
                active_right,
                active_left,
                active_bottom.saturating_sub(depth_y),
                active_bottom,
                cfg.bottom_leds.max(0) as usize,
                raw_target_out,
                &mut led_idx,
                max_leds,
            );
        }
    }

    pub fn apply_color_pipeline(
        &mut self,
        raw_target: &[RgbColor],
        cfg: &AppConfig,
        preview_out: &mut [RgbColor],
        wire_out: &mut [RgbColor],
    ) -> bool {
        self.ensure_gamma_lut(cfg.gamma.clamp(0.8, 3.5));

        let count = raw_target
            .len()
            .min(preview_out.len())
            .min(wire_out.len())
            .min(254);
        let alpha = cfg.smoothing.clamp(0.05, 1.0);
        let sat = cfg.saturation.clamp(0.5, 3.0);
        let bright = (cfg.brightness as f64 / 100.0).clamp(0.0, 1.0);
        let black_cutoff = cfg.black_threshold.clamp(0, 40) as f64;

        let mut any_activity = !self.ema_initialized;

        if !self.ema_initialized {
            for i in 0..count {
                self.ema_r[i] = raw_target[i].r as f64;
                self.ema_g[i] = raw_target[i].g as f64;
                self.ema_b[i] = raw_target[i].b as f64;
            }
            self.ema_initialized = true;
        }

        for i in 0..count {
            self.ema_r[i] += (raw_target[i].r as f64 - self.ema_r[i]) * alpha;
            self.ema_g[i] += (raw_target[i].g as f64 - self.ema_g[i]) * alpha;
            self.ema_b[i] += (raw_target[i].b as f64 - self.ema_b[i]) * alpha;

            if (raw_target[i].r as f64 - self.ema_r[i]).abs() > 0.35
                || (raw_target[i].g as f64 - self.ema_g[i]).abs() > 0.35
                || (raw_target[i].b as f64 - self.ema_b[i]).abs() > 0.35
            {
                any_activity = true;
            }

            let mut r = self.ema_r[i];
            let mut g = self.ema_g[i];
            let mut b = self.ema_b[i];

            if r < black_cutoff && g < black_cutoff && b < black_cutoff {
                if wire_out[i] != RgbColor::BLACK {
                    any_activity = true;
                }
                preview_out[i] = RgbColor::BLACK;
                wire_out[i] = RgbColor::BLACK;
                continue;
            }

            if (sat - 1.0).abs() > 0.01 {
                let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                r = (luma + (r - luma) * sat).clamp(0.0, 255.0);
                g = (luma + (g - luma) * sat).clamp(0.0, 255.0);
                b = (luma + (b - luma) * sat).clamp(0.0, 255.0);
            }

            let gr = self.gamma_lut[r.round().clamp(0.0, 255.0) as usize];
            let gg = self.gamma_lut[g.round().clamp(0.0, 255.0) as usize];
            let gb = self.gamma_lut[b.round().clamp(0.0, 255.0) as usize];

            let scaled = RgbColor::new(gr, gg, gb).scale(bright);
            preview_out[i] = scaled;

            let wire = scaled
                .apply_light_compression(cfg.light_compression)
                .reorder(&cfg.wire_map);
            if wire_out[i] != wire {
                any_activity = true;
            }
            wire_out[i] = wire;
        }

        any_activity
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn sample_edge_horizontal(
    bgra: *const u8,
    row_pitch: usize,
    x_start: usize,
    x_end: usize,
    y0: usize,
    y1: usize,
    led_count: usize,
    output: &mut [RgbColor],
    led_idx: &mut usize,
    max_leds: usize,
) {
    if led_count == 0 {
        return;
    }
    let step_y = (y1.saturating_sub(y0) / 10).max(2);
    let seg_w = (x_end as f64 - x_start as f64) / led_count as f64;

    for i in 0..led_count {
        if *led_idx >= max_leds {
            break;
        }
        let a = (x_start as f64 + i as f64 * seg_w).round().max(0.0) as usize;
        let b = (x_start as f64 + (i + 1) as f64 * seg_w).round().max(0.0) as usize;
        let x0 = a.min(b);
        let x1 = a.max(b);
        let step_x = (x1.saturating_sub(x0) / 10).max(2);

        output[*led_idx] = average_region(bgra, row_pitch, x0, x1, y0, y1, step_x, step_y);
        *led_idx += 1;
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn sample_edge_vertical(
    bgra: *const u8,
    row_pitch: usize,
    x0: usize,
    x1: usize,
    y_start: usize,
    y_end: usize,
    led_count: usize,
    output: &mut [RgbColor],
    led_idx: &mut usize,
    max_leds: usize,
) {
    if led_count == 0 {
        return;
    }
    let step_x = (x1.saturating_sub(x0) / 10).max(2);
    let seg_h = (y_end as f64 - y_start as f64) / led_count as f64;

    for i in 0..led_count {
        if *led_idx >= max_leds {
            break;
        }
        let a = (y_start as f64 + i as f64 * seg_h).round().max(0.0) as usize;
        let b = (y_start as f64 + (i + 1) as f64 * seg_h).round().max(0.0) as usize;
        let y0 = a.min(b);
        let y1 = a.max(b);
        let step_y = (y1.saturating_sub(y0) / 10).max(2);

        output[*led_idx] = average_region(bgra, row_pitch, x0, x1, y0, y1, step_x, step_y);
        *led_idx += 1;
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn average_region(
    bgra: *const u8,
    row_pitch: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    step_x: usize,
    step_y: usize,
) -> RgbColor {
    let mut r_sum: u64 = 0;
    let mut g_sum: u64 = 0;
    let mut b_sum: u64 = 0;
    let mut count: u64 = 0;

    let mut y = y0;
    while y < y1 {
        let row = bgra.add(y * row_pitch);
        let mut x = x0;
        while x < x1 {
            let px = row.add(x * 4);
            b_sum += *px as u64;
            g_sum += *px.add(1) as u64;
            r_sum += *px.add(2) as u64;
            count += 1;
            x += step_x;
        }
        y += step_y;
    }

    if count == 0 {
        return RgbColor::BLACK;
    }
    RgbColor::new(
        (r_sum / count) as u8,
        (g_sum / count) as u8,
        (b_sum / count) as u8,
    )
}

unsafe fn detect_black_bars(
    bgra: *const u8,
    width: usize,
    height: usize,
    row_pitch: usize,
    threshold: i32,
) -> (usize, usize, usize, usize) {
    let max_v = height / 4;
    let max_h = width / 4;
    let scan_step = 4usize;
    let sample_cols = 16usize;
    let sample_rows = 12usize;
    let thresh = threshold.max(10) as u8;

    let mut top_bar = 0usize;
    let mut y = 0usize;
    while y < max_v {
        if !is_row_black(bgra, row_pitch, y, width, sample_cols, thresh) {
            break;
        }
        top_bar = y;
        y += scan_step;
    }

    let mut bottom_bar = 0usize;
    y = 0;
    while y < max_v {
        if !is_row_black(bgra, row_pitch, height - 1 - y, width, sample_cols, thresh) {
            break;
        }
        bottom_bar = y;
        y += scan_step;
    }

    if (top_bar as f64 - bottom_bar as f64).abs() > height as f64 * 0.08
        || (top_bar < 16 && bottom_bar < 16)
    {
        top_bar = 0;
        bottom_bar = 0;
    }

    let mut left_bar = 0usize;
    let mut x = 0usize;
    while x < max_h {
        if !is_col_black(bgra, row_pitch, x, height, sample_rows, thresh) {
            break;
        }
        left_bar = x;
        x += scan_step;
    }

    let mut right_bar = 0usize;
    x = 0;
    while x < max_h {
        if !is_col_black(bgra, row_pitch, width - 1 - x, height, sample_rows, thresh) {
            break;
        }
        right_bar = x;
        x += scan_step;
    }

    if (left_bar as f64 - right_bar as f64).abs() > width as f64 * 0.08
        || (left_bar < 16 && right_bar < 16)
    {
        left_bar = 0;
        right_bar = 0;
    }

    (top_bar, bottom_bar, left_bar, right_bar)
}

unsafe fn is_row_black(
    bgra: *const u8,
    row_pitch: usize,
    y: usize,
    width: usize,
    samples: usize,
    threshold: u8,
) -> bool {
    let row = bgra.add(y * row_pitch);
    let step = (width / samples).max(1);
    let mut x = step / 2;
    while x < width {
        let px = row.add(x * 4);
        if *px > threshold || *px.add(1) > threshold || *px.add(2) > threshold {
            return false;
        }
        x += step;
    }
    true
}

unsafe fn is_col_black(
    bgra: *const u8,
    row_pitch: usize,
    x: usize,
    height: usize,
    samples: usize,
    threshold: u8,
) -> bool {
    let step = (height / samples).max(1);
    let mut y = step / 2;
    while y < height {
        let px = bgra.add(y * row_pitch + x * 4);
        if *px > threshold || *px.add(1) > threshold || *px.add(2) > threshold {
            return false;
        }
        y += step;
    }
    true
}
