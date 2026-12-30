//! Pick from source pixels. Rendering a dim overlay never changes a color.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Hsv,
    Rgba,
    Cmyk,
    HexLower,
    Hex0x,
    Point,
    Custom,
}
pub const DEFAULT_PAIR: [Format; 2] = [Format::Hex, Format::Rgb];
pub const FORMATS: [Format; 10] = [
    Format::Hex,
    Format::Rgb,
    Format::Hsl,
    Format::Hsv,
    Format::Rgba,
    Format::Cmyk,
    Format::HexLower,
    Format::Hex0x,
    Format::Point,
    Format::Custom,
];
/// Keep the flat JSON keys used by 0.9.11. Only older files with no
/// groups need their standalone format converted to a first slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredGroups")]
pub struct Groups {
    #[serde(rename = "color_pairs")]
    pub pairs: Vec<[Format; 2]>,
    #[serde(rename = "active_color_pair")]
    pub active: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StoredGroups {
    color_pairs: Option<Vec<[Format; 2]>>,
    active_color_pair: usize,
    color_format: Option<Format>,
}

impl From<StoredGroups> for Groups {
    fn from(stored: StoredGroups) -> Self {
        let pairs = stored.color_pairs.unwrap_or_else(|| {
            let first = stored.color_format.unwrap_or(DEFAULT_PAIR[0]);
            vec![[first, first.quick_toggle(DEFAULT_PAIR)]]
        });
        Self {
            pairs,
            active: stored.active_color_pair,
        }
    }
}
impl Default for Groups {
    fn default() -> Self {
        StoredGroups::default().into()
    }
}

impl Format {
    /// A Shift tap is a two-way shortcut. Tab and the wheel still walk all formats.
    pub fn quick_toggle(self, [first, second]: [Self; 2]) -> Self {
        if self == first { second } else { first }
    }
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
            Self::Rgba => "RGBA",
            Self::Cmyk => "CMYK",
            Self::HexLower => "hex",
            Self::Hex0x => "0x",
            Self::Point => "坐标",
            Self::Custom => "模板",
        }
    }
    pub fn value(self, rgb: [u8; 3], (x, y): (i32, i32), template: &str) -> String {
        let [r, g, b] = rgb;
        match self {
            Self::Hex => format!("#{r:02X}{g:02X}{b:02X}"),
            Self::HexLower => format!("#{r:02x}{g:02x}{b:02x}"),
            Self::Hex0x => format!("0x{r:02X}{g:02X}{b:02X}"),
            Self::Rgb => format!("rgb({r}, {g}, {b})"),
            // The desktop is composited. The sampled pixel is opaque.
            Self::Rgba => format!("rgba({r}, {g}, {b}, 1)"),
            Self::Cmyk => {
                // Generic approximation without a printer profile.
                let max = u32::from(r.max(g).max(b));
                let [c, m, y] =
                    rgb.map(|channel| ((max - u32::from(channel)) * 100 + max / 2) / max.max(1));
                let k = ((255 - max) * 100 + 127) / 255;
                format!("cmyk({c}%, {m}%, {y}%, {k}%)")
            }
            Self::Point => format!("{x}, {y}"),
            Self::Custom => template
                .replace("{hex}", &format!("{r:02X}{g:02X}{b:02X}"))
                .replace("{hex_lower}", &format!("{r:02x}{g:02x}{b:02x}"))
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
    #[test]
    fn shift_taps_only_alternate_the_active_pair() {
        assert_eq!(super::DEFAULT_PAIR, [Hex, Rgb]);
        for a in super::FORMATS {
            for b in super::FORMATS {
                if a == b {
                    continue;
                }
                for format in super::FORMATS {
                    let first = format.quick_toggle([a, b]);
                    assert_eq!(first, if format == a { b } else { a });
                    assert_eq!(first.quick_toggle([a, b]).quick_toggle([a, b]), first);
                }
            }
        }
        assert_eq!(Rgb.step(1), Hsl);
    }

    #[test]
    fn picker_formats_round_trip_and_cycle() {
        use super::FORMATS;
        for (i, fmt) in FORMATS.into_iter().enumerate() {
            assert_eq!(Hex.step(i as i32), fmt);
            assert_eq!(fmt.step(1).step(-1), fmt);
            let serialized = serde_json::to_string(&fmt).unwrap();
            assert_eq!(
                serde_json::from_str::<super::Format>(&serialized).unwrap(),
                fmt
            );
        }
        assert_eq!(Custom.step(1), Hex);
    }

    #[test]
    fn channel_order_padding_and_templates() {
        let value =
            |fmt: super::Format| fmt.value([7, 171, 240], (3, 5), "#{hex_lower} {r},{g},{b}");
        assert_eq!(value(HexLower), "#07abf0");
        assert_eq!(value(Hex0x), "0x07ABF0");
        assert_eq!(value(Rgba), "rgba(7, 171, 240, 1)");
        assert_eq!(value(Custom), "#07abf0 7,171,240");
    }

    #[test]
    fn cmyk_handles_pure_black_and_rounds_channels() {
        let cmyk = |rgb| Cmyk.value(rgb, (0, 0), "");
        assert_eq!(cmyk([0; 3]), "cmyk(0%, 0%, 0%, 100%)");
        assert_eq!(cmyk([255; 3]), "cmyk(0%, 0%, 0%, 0%)");
        assert_eq!(cmyk([255, 0, 0]), "cmyk(0%, 100%, 100%, 0%)");
        assert_eq!(cmyk([0, 64, 128]), "cmyk(100%, 50%, 0%, 50%)");
    }
}
