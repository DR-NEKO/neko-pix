//! Each pass uses one independent X connection off the UI thread. Automatic
//! mode waits for the previous scroll to settle before sending a single step.
use crate::{document::Rect, stitch::Stitcher, xdesktop::Desktop};
use anyhow::{Context, Result};
use image::RgbaImage;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Config {
    pub layout: crate::xdesktop::layout::Layout,
    pub area: Rect,
    pub right: bool,
    pub target: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Paused,
    Manual,
    Arm(Instant),
    Auto,
}
impl Mode {
    pub fn automatic(self) -> bool {
        matches!(self, Self::Arm(_) | Self::Auto)
    }
}
pub(super) struct Session {
    desk: Desktop,
    cfg: Config,
    pub strip: Stitcher,
    pub message: String,
    pub changed: bool,
    pub layout_changed: bool,
    pub mode: Mode,
    pub gain: u32,
    sent: Option<Instant>,
    still: Option<Vec<[u8; 3]>>,
    unstable: Option<Instant>,
}

fn fingerprint(img: &RgbaImage) -> Vec<[u8; 3]> {
    let (w, h) = img.dimensions();
    (0..40)
        .flat_map(|y| {
            (0..40).map(move |x| {
                let [r, g, b, _] = img[((2 * x + 1) * w / 80, (2 * y + 1) * h / 80)].0;
                [r, g, b]
            })
        })
        .collect()
}
fn stable(old: &[[u8; 3]], new: &[[u8; 3]]) -> bool {
    old.iter()
        .zip(new)
        .filter(|(a, b)| a.iter().zip(*b).any(|(p, q)| p.abs_diff(*q) > 12))
        .count()
        <= old.len() / 100
}

impl Session {
    pub fn begin(cfg: Config) -> Result<Self> {
        let desk = Desktop::open()?;
        anyhow::ensure!(cfg.layout == desk.layout(), "显示器布局已改变，请重新框选");
        let first = desk.grab_area(cfg.area)?;
        anyhow::ensure!(cfg.layout == desk.layout(), "显示器布局已改变，请重新框选");
        let strip = if cfg.right {
            Stitcher::horizontal(first)
        } else {
            Stitcher::new(first)
        };
        Ok(Self {
            desk,
            layout_changed: false,
            strip,
            changed: true,
            mode: Mode::Manual,
            message: if cfg.right {
                "请向右滚动"
            } else {
                "请向下滚动"
            }
            .into(),
            cfg,
            gain: 0,
            sent: None,
            still: None,
            unstable: None,
        })
    }
    pub fn reset_motion(&mut self) {
        self.sent = None;
        self.still = None;
        self.unstable = None;
    }
    pub fn advance(&mut self, cancel: &AtomicBool) {
        self.changed = false;
        if let Err(e) = self.capture(cancel) {
            if self.layout_changed {
                self.mode = Mode::Paused;
                self.reset_motion();
                self.message = "布局已变，已保留长图".into();
                return;
            }
            if let Some((amount, _)) = self.strip.reverse {
                self.mode = Mode::Paused;
                self.message = format!("检测到回滚 {amount} px");
                self.reset_motion();
                return;
            }
            self.message = e.to_string();
            if self.mode.automatic() {
                self.mode = Mode::Paused;
                self.reset_motion()
            }
        }
    }
    fn check_layout(&mut self) -> Result<()> {
        self.layout_changed = self.cfg.layout != self.desk.layout();
        anyhow::ensure!(!self.layout_changed, "显示器布局已改变");
        Ok(())
    }
    fn capture(&mut self, cancel: &AtomicBool) -> Result<()> {
        self.check_layout()?;
        let auto = self.mode.automatic();
        let area = self.cfg.area;
        if auto {
            let target = self.cfg.target.context("选区需完整位于同一个窗口内")?;
            if let Err(err) = self.desk.scroll_guard(target, area, None) {
                if let Mode::Arm(start) = self.mode
                    && start.elapsed() < Duration::from_secs(8)
                {
                    self.message = if area.contains(self.desk.pointer()) {
                        err.to_string()
                    } else {
                        "将鼠标移进选区".to_owned()
                    };
                    return Ok(());
                }
                return Err(err);
            }
            self.mode = Mode::Auto;
        }
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        let img = self.desk.grab_area(area);
        self.check_layout()?;
        let img = img?;
        if auto {
            let sample = fingerprint(&img);
            let is_stable = self.still.as_ref().is_some_and(|old| stable(old, &sample));
            self.still = Some(sample);
            if !is_stable {
                if self.unstable.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3)
                {
                    anyhow::bail!("画面仍在变化，等待稳定后重试")
                }
                return Ok(());
            }
            self.unstable = None;
        }
        let before = self.strip.height();
        let old_gain = self.gain;
        match self.strip.append(img) {
            Err(e)
                if auto
                    && self
                        .sent
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(820)) =>
            {
                self.message = format!("等待刷新　{e}");
                return Ok(());
            }
            Err(e) => return Err(anyhow::anyhow!(e)),
            Ok(true) => {
                self.gain = self.strip.height() - before;
                self.changed = true;
                self.message = format!("本次 +{} px", self.gain);
            }
            Ok(false) if auto && self.sent.is_some() => {
                if self.sent.unwrap().elapsed() >= Duration::from_millis(1600) {
                    self.mode = Mode::Paused;
                    self.message = "已到末尾或画面未滚动".into();
                    self.reset_motion();
                }
                return Ok(());
            }
            Ok(false) => {
                self.message = if auto {
                    "自动滚动中".to_string()
                } else if old_gain > 0 {
                    format!("本次 +{old_gain} px")
                } else if self.cfg.right {
                    "请向右滚动".into()
                } else {
                    "请向下滚动".into()
                };
            }
        }
        if auto && !cancel.load(Ordering::Acquire) {
            let target = self.cfg.target.context("尚未获取目标窗口")?;
            self.check_layout()?;
            self.desk.scroll_guard(target, area, Some(self.cfg.right))?;
            self.sent = Some(Instant::now());
            self.still = None;
        }
        Ok(())
    }
    pub fn miniature(&self) -> RgbaImage {
        let last = self.strip.cuts.len();
        let size = if self.cfg.right {
            self.cfg.area.w
        } else {
            self.cfg.area.h
        } as u32;
        let first = last.saturating_sub(size);
        let (w, h) = self.strip.dimensions(last - first);
        let ratio = (152. / w as f32).min(76. / h as f32).min(1.);
        self.strip.preview(first..last, ratio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tolerate_blinking_caret_but_wait_for_changed_content() {
        let a = RgbaImage::new(200, 200);
        let mut b = a.clone();
        for y in 0..30 {
            b[(2, y)] = image::Rgba([255; 4]);
        }
        assert!(stable(&fingerprint(&a), &fingerprint(&b)));
        for p in b.pixels_mut().take(2000) {
            p.0[0] = 40
        }
        assert!(!stable(&fingerprint(&a), &fingerprint(&b)));
    }
}
