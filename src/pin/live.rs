//! A source is chosen once, from the windows visible when editing began.
//! Reuse the normal pin, its scale, opacity and input shape when freezing it.
use super::*;
use crate::xdesktop::live::{Feed, State};
use anyhow::{Context as _, Result};
use std::time::Duration;

pub(super) struct View {
    pub(super) state: State,
    title: String,
}
fn source(windows: &[(u32, Rect)], sel: Rect) -> Result<(u32, Rect)> {
    let center = (sel.x + sel.w / 2, sel.y + sel.h / 2);
    windows
        .iter()
        .copied()
        .find(|(_, r)| r.contains(center))
        .context("请将选区中心放在要跟随的窗口内")
}
pub fn window_pin(windows: &[(u32, Rect)], sel: Rect, private: bool, cx: &mut App) -> Result<()> {
    let (id, bounds) = source(windows, sel)?;
    let (feed, image, pos) = Feed::open(id, bounds, sel)?;
    let mut doc = Document::new(image);
    doc.meta.private = private;
    launch(doc, Some(pos), None, None, Some(feed), cx);
    Ok(())
}

impl Pin {
    pub(super) fn init_live(mut feed: Feed, win: &mut Window, cx: &mut Context<Self>) -> View {
        let title = std::mem::take(&mut feed.title);
        cx.spawn_in(win, async move |weak, cx| {
            let mut interval = feed.interval;
            loop {
                cx.background_executor().timer(interval).await;
                let Ok(Some((hidden, source, effects))) = weak.update_in(cx, |s, _, _| {
                    s.live.as_ref().map(|_| {
                        (
                            s.hidden,
                            s.baseline.as_ref().unwrap_or(&s.doc).clone(),
                            s.effects,
                        )
                    })
                }) else {
                    break;
                };
                if hidden {
                    interval = Duration::from_millis(200);
                    continue;
                }
                // Only one read is outstanding. Compute transforms and swizzle
                // textures outside the GPUI thread, and skip unchanged pixels.
                let (next, state, frame) =
                    cx.background_executor()
                        .spawn(async move {
                            let update = feed.sample();
                            let output = update
                                .image
                                .filter(|img| img != source.base.as_ref())
                                .map(|img| {
                                    let mut src = source;
                                    src.base = Arc::new(img);
                                    let doc = effects.apply(&src);
                                    let preview = texture(doc.render());
                                    (src, doc, preview)
                                });
                            (feed, update.state, output)
                        })
                        .await;
                feed = next;
                interval = if state == State::Playing {
                    feed.interval
                } else {
                    Duration::from_millis(240)
                };
                let keep = weak.update_in(cx, |s, w, cx| {
                    let Some(live) = s.live.as_mut() else {
                        return false;
                    };
                    if live.state != state {
                        live.state = state;
                        cx.notify();
                    }
                    if let Some((src, doc, preview)) = frame
                        && !s.hidden
                    {
                        if s.effects != effects {
                            let doc = s.effects.apply(&src);
                            s.baseline = (s.effects != Default::default()).then_some(src);
                            s.display(doc, w, cx);
                        } else {
                            s.baseline = (effects != Default::default()).then_some(src);
                            s.doc = doc;
                            s.clear_tile(w);
                            let old = std::mem::replace(&mut s.preview, preview);
                            let _ = w.drop_image(old);
                            cx.notify();
                        }
                    }
                    !matches!(state, State::Closed | State::Lost)
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        View {
            state: State::Playing,
            title,
        }
    }
    pub(super) fn fix_live(&mut self, win: &mut Window) {
        if self.live.take().is_some() {
            self.persist = true;
            win.set_window_title("贴图 · NekoPix");
            self.status = "已固定当前画面 · 空格编辑".into();
        }
    }
    pub(super) fn live_key(
        &mut self,
        k: &Keystroke,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.live.is_none() || k.modifiers != Modifiers::default() {
            return false;
        }
        let op = match k.key.as_str() {
            "p" => "still",
            "1" => "rotate-right",
            "2" => "rotate",
            "3" => "flip",
            "4" => "flip-v",
            "0" => "reset",
            _ => return false,
        };
        // Explicitly assigned local keys take precedence over these aliases.
        if cx
            .global::<Prefs>()
            .shortcuts
            .iter()
            .any(|(name, key)| name.starts_with("pin.") && key == &k.key)
        {
            return false;
        }
        self.run(op, win, cx);
        true
    }
    pub(super) fn live_banner(&self, live: &View, sz: Size<Pixels>, cx: &Context<Self>) -> Div {
        let (color, text) = match live.state {
            State::Playing => (0x5ae1b4, "同步中"),
            State::Minimized => (0xffd185, "源窗口已最小化"),
            State::Small => (0xffd185, "请扩大源窗口"),
            State::Closed => (0xffafa2, "源窗口已关闭"),
            State::Lost => (0xffafa2, "连接中断，请重新选择"),
        };
        let info = if !self.tip().is_empty() {
            menu::hint(self.tip(), cx)
        } else if live.state == State::Playing && !self.status.is_empty() {
            self.status.clone()
        } else {
            live.title.clone()
        };
        let width = f32::from(sz.width);
        let mut banner = row()
            .absolute()
            .bottom(px(6.))
            .left(px(6.))
            .rounded(px(7.))
            .h(px(28.))
            .max_w(px((width - 12.).max(20.)))
            .px(px(8.))
            .gap(px(8.))
            .bg(rgba(0x10202df0))
            .text_color(rgb(WHITE))
            .text_size(px(12.))
            .child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(color)))
            .child(div().flex_none().text_color(rgb(color)).child(text));
        if width > 260. {
            banner = banner.child(div().min_w_0().truncate().child(info));
        }
        if width > 200. || (width > 120. && live.state == State::Playing) {
            banner = banner.child(
                row()
                    .id("fix")
                    .occlude()
                    .cursor_pointer()
                    .flex_none()
                    .rounded(px(4.))
                    .h(px(20.))
                    .px(px(5.))
                    .bg(rgb(0x354a5d))
                    .hover(|s| s.bg(rgb(0x08796c)))
                    .child(icon("image", WHITE, 16.))
                    .on_hover(Self::hint_for("still", cx))
                    .on_click(cx.listener(|s, _, w, cx| s.run("still", w, cx))),
            );
        }
        if width <= 260. && !self.tip().is_empty() {
            return banner.child(
                div()
                    .absolute()
                    .left_0()
                    .bottom(px(32.))
                    .px(px(6.))
                    .py(px(3.))
                    .bg(rgba(0x10202df0))
                    .rounded_md()
                    .max_w(px((width - 12.).max(40.)))
                    .truncate()
                    .child(menu::hint(self.tip(), cx)),
            );
        }
        banner
    }
}

#[cfg(test)]
mod tests {
    use super::{Rect, source};
    #[test]
    fn center_and_z_order_decide_the_source() {
        let windows = [
            (3, Rect::new(100, 20, 100, 80)),
            (4, Rect::new(5, 10, 180, 140)),
        ];
        assert_eq!(source(&windows, Rect::new(40, 0, 120, 90)).unwrap().0, 3);
        assert_eq!(source(&windows, Rect::new(40, 0, 119, 90)).unwrap().0, 4);
        assert!(source(&windows, Rect::new(340, 120, 20, 30)).is_err());
    }
}
