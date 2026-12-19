pub fn create_icon_rgba() -> (Vec<u8>, u32, u32) {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let center = (size as f32 - 1.0_f32) / 2.0_f32;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;

            if (7.5_f32..=14.5_f32).contains(&dist) {
                let angle = dy.atan2(dx) + std::f32::consts::PI;
                let t = angle / (2.0_f32 * std::f32::consts::PI);
                let r = (56.0_f32 + t * 180.0_f32).min(255.0_f32) as u8;
                let g = (189.0_f32 * (1.0_f32 - t * 0.55_f32)).clamp(60.0_f32, 255.0_f32) as u8;
                let b = (248.0_f32 - t * 40.0_f32).clamp(120.0_f32, 255.0_f32) as u8;
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            } else if dist < 7.5_f32 {
                rgba[idx] = 20;
                rgba[idx + 1] = 22;
                rgba[idx + 2] = 32;
                rgba[idx + 3] = 255;
            }
        }
    }
    (rgba, size, size)
}
