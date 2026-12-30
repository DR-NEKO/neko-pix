//! Pick from source pixels. Rendering a dim overlay never changes a color.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Hsv,
    Point,
    Custom,
}
pub const FORMATS: [Format; 6] = [
    Format::Hex,
    Format::Rgb,
    Format::Hsl,
    Format::Hsv,
    Format::Point,
    Format::Custom,
];
impl Format {
    pub fn step(self, d: i32) -> Self {
        let pos = FORMATS.iter().position(|v| *v == self).unwrap_or(0) as i32;
        FORMATS[(pos + d).rem_euclid(FORMATS.len() as i32) as usize]
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
            Self::Hsv => "HSV",
            Self::Point => "坐标",
            Self::Custom => "模板",
        }
    }
    pub fn value(self, rgb: [u8; 3], (x, y): (i32, i32), template: &str) -> String {
        let [r, g, b] = rgb;
        match self {
            Self::Hex => format!("#{r:02X}{g:02X}{b:02X}"),
            Self::Rgb => format!("rgb({r}, {g}, {b})"),
            Self::Point => format!("{x}, {y}"),
            Self::Custom => template
                .replace("{hex}", &format!("{r:02X}{g:02X}{b:02X}"))
                .replace("{r}", &r.to_string())
                .replace("{g}", &g.to_string())
                .replace("{b}", &b.to_string())
                .replace("{x}", &x.to_string())
                .replace("{y}", &y.to_string()),
            Self::Hsl | Self::Hsv => {
                let [r, g, b] = rgb.map(|n| n as f64 / 255.);
                let max = r.max(g).max(b);
                let min = r.min(g).min(b);
                let delta = max - min;
                let hue = if delta == 0. {
                    0.
                } else if max == r {
                    ((g - b) / delta).rem_euclid(6.)
                } else if max == g {
                    2. + (b - r) / delta
                } else {
                    4. + (r - g) / delta
                };
                let h = (hue * 60.).round() as i32 % 360;
                let pct = |v: f64| (100. * v).round() as u32;
                if self == Self::Hsv {
                    let s = if max == 0. { 0. } else { delta / max };
                    format!("hsv({h}, {}%, {}%)", pct(s), pct(max))
                } else {
                    let l = (max + min) / 2.;
                    let s = if delta == 0. {
                        0.
                    } else {
                        delta / (1. - (2. * l - 1.).abs())
                    };
                    format!("hsl({h}, {}%, {}%)", pct(s), pct(l))
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::Format::*;
    #[test]
    fn primary_colors_and_grayscale() {
        let convert = |fmt: super::Format, color| fmt.value(color, (3, 5), "0x{hex} @ {x}/{y}");
        assert_eq!(convert(Hex, [1, 2, 10]), "#01020A");
        assert_eq!(convert(Hsl, [255, 0, 0]), "hsl(0, 100%, 50%)");
        assert_eq!(convert(Hsv, [0, 255, 0]), "hsv(120, 100%, 100%)");
        assert_eq!(convert(Hsl, [0, 0, 255]), "hsl(240, 100%, 50%)");
        assert_eq!(convert(Hsv, [0; 3]), "hsv(0, 0%, 0%)");
        assert_eq!(convert(Hsl, [255; 3]), "hsl(0, 0%, 100%)");
        assert_eq!(convert(Custom, [0, 255, 10]), "0x00FF0A @ 3/5");
        assert_eq!(Hex.step(-1), Custom);
    }
}
