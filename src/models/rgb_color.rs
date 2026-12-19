#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    #[allow(dead_code)]
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    #[inline]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hsv(h: f64, s: f64, v: f64) -> Self {
        let h = ((h % 360.0) + 360.0) % 360.0;
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);

        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Self {
            r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }

    #[inline]
    pub fn reorder(self, wire_map: &str) -> Self {
        match wire_map {
            "RBG" => Self::new(self.r, self.b, self.g),
            "GRB" => Self::new(self.g, self.r, self.b),
            "GBR" => Self::new(self.g, self.b, self.r),
            "BRG" => Self::new(self.b, self.r, self.g),
            "BGR" => Self::new(self.b, self.g, self.r),
            _ => self,
        }
    }

    #[inline]
    pub fn apply_light_compression(self, enabled: bool) -> Self {
        if !enabled {
            return self;
        }
        let sum = self.r as u32 + self.g as u32 + self.b as u32;
        if sum <= 255 {
            return self;
        }
        let scale = 255.0 / sum as f64;
        Self {
            r: (self.r as f64 * scale) as u8,
            g: (self.g as f64 * scale) as u8,
            b: (self.b as f64 * scale) as u8,
        }
    }

    #[inline]
    pub fn scale(self, factor: f64) -> Self {
        let factor = factor.clamp(0.0, 1.0);
        Self {
            r: (self.r as f64 * factor).round().clamp(0.0, 255.0) as u8,
            g: (self.g as f64 * factor).round().clamp(0.0, 255.0) as u8,
            b: (self.b as f64 * factor).round().clamp(0.0, 255.0) as u8,
        }
    }
}
