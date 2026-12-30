//! Selection anchor appearance. Hit testing intentionally uses the entire
//! selection perimeter independently of these display preferences.
use gpui::{Div, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Circle,
    Rounded,
    Square,
}

impl Shape {
    pub fn radius(self, size: f32) -> f32 {
        match self {
            Self::Circle => size * 0.5,
            Self::Rounded => size * 0.26,
            Self::Square => 0.,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AnchorStyle {
    pub corners: bool,
    pub midpoints: bool,
    pub shape: Shape,
    pub fill: u32,
    pub outline: bool,
    pub outline_width: u8,
    pub outline_color: u32,
}

impl Default for AnchorStyle {
    fn default() -> Self {
        Self {
            corners: true,
            midpoints: false,
            shape: Shape::Circle,
            fill: 0xffffff,
            outline: true,
            outline_width: 2,
            outline_color: 0x008f7b,
        }
    }
}

impl AnchorStyle {
    pub fn visible(self, index: usize) -> bool {
        if index.is_multiple_of(2) {
            self.corners
        } else {
            self.midpoints
        }
    }

    pub fn max_width(size: u8) -> u8 {
        // Leave at least one pixel of fill on small handles.
        4.min(size.saturating_sub(1) / 2)
    }

    pub fn valid(self, size: u8) -> bool {
        self.fill <= 0xffffff
            && self.outline_color <= 0xffffff
            && (1..=Self::max_width(size)).contains(&self.outline_width)
    }

    pub fn marker(self, size: u8, (x, y): (f32, f32)) -> Div {
        let size = f32::from(size);
        div()
            .absolute()
            .left(px(x - size / 2.))
            .top(px(y - size / 2.))
            .size(px(size))
            .rounded(px(self.shape.radius(size)))
            .bg(rgb(self.fill))
            .when(self.outline, |node| {
                node.border(px(f32::from(self.outline_width)))
                    .border_color(rgb(self.outline_color))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{AnchorStyle, Shape};
    use crate::prefs::Prefs;
    #[test]
    fn legacy_size_and_corner_only_default() {
        let old: Prefs = serde_json::from_str(r#"{"handles":5}"#).unwrap();
        assert_eq!(old.handles, 5);
        assert_eq!(
            (0..8)
                .filter(|&i| old.anchors.visible(i))
                .collect::<Vec<_>>(),
            [0, 2, 4, 6]
        );
        assert!(old.checked().is_ok());
    }
    #[test]
    fn four_visibility_combinations_and_custom_style_round_trip() {
        for corners in [false, true] {
            for midpoints in [false, true] {
                let anchors = AnchorStyle {
                    corners,
                    midpoints,
                    shape: Shape::Rounded,
                    fill: 0xfee1c2,
                    outline: false,
                    outline_width: 4,
                    outline_color: 0xbd1122,
                };
                let p = Prefs {
                    anchors,
                    ..Default::default()
                };
                let saved: Prefs =
                    serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
                assert_eq!(saved.checked().unwrap().anchors, anchors);
                assert_eq!(anchors.visible(4), corners);
                assert_eq!(anchors.visible(5), midpoints);
            }
        }
    }
    #[test]
    fn malformed_anchor_import_is_rejected() {
        for json in [
            r#"{"anchors":{"outline_width":0}}"#,
            r#"{"handles":6,"anchors":{"outline_width":3}}"#,
            r#"{"anchors":{"fill":16777216}}"#,
            r#"{"anchors":{"outline_color":16777216}}"#,
        ] {
            assert!(
                serde_json::from_str::<Prefs>(json)
                    .unwrap()
                    .checked()
                    .is_err()
            );
        }
    }
}
