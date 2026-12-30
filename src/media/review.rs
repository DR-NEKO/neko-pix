//! Video review and trimming. Dropping a normal window leaves a resumable
//! project. Only the explicit discard command removes original streams.
mod view;
use super::*;
use crate::ranges::Excerpts;
use record::{Format, Player};
use std::ops::Range;
const W: f32 = 910.;
const H: f32 = 644.;
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Seek,
    Select(u32),
}
struct Review {
    movie: Arc<Movie>,
    edit: Edit,
    cuts: Excerpts,
    focus: FocusHandle,
    texture: Option<Arc<RenderImage>>,
    player: Option<Player>,
    playing: bool,
    next_seek: Option<Instant>,
    sound: bool,
    selection: Option<Range<u32>>,
    drag: Option<Drag>,
    position: u32,
    busy: bool,
    progress: Arc<record::Progress>,
    percent: u32,
    note: String,
    hover: HoverHint,
    error: bool,
    confirm: bool,
    last: Option<(Edit, PathBuf)>,
}
pub(super) fn open(movie: Arc<Movie>, error: Option<String>, cx: &mut App) {
    let mut opts = options(Bounds::centered(None, size(px(W), px(H)), cx), false);
    opts.window_min_size = Some(size(px(624.), px(452.)));
    let opened = cx.open_window(opts, move |w, cx| {
        w.set_window_title("回放与剪辑 · NekoPix");
        crate::ui::place(w, cx, W, H);
        let edit = Edit::load(&movie);
        let cuts = Excerpts::restore(movie.duration, edit.spans.clone())
            .unwrap_or_else(|_| Excerpts::new(movie.duration));
        cx.new(|cx: &mut Context<Review>| {
            let focus = cx.focus_handle();
            focus.focus(w, cx);
            float_while_active(w, cx);
            let weak = cx.weak_entity();
            w.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |s, cx| s.can_close(cx)).unwrap_or(true)
            });
            cx.on_release(|s, cx| {
                s.player.take();
                if let Some(i) = s.texture.take() {
                    cx.drop_image(i, None)
                }
            })
            .detach();
            cx.spawn(async move |weak, cx| {
                loop {
                    let Ok(ms) = weak.update(cx, |s, cx| s.poll(cx)) else {
                        break;
                    };
                    cx.background_executor()
                        .timer(Duration::from_millis(ms))
                        .await;
                }
            })
            .detach();
            let err = error.is_some();
            let note = error.unwrap_or_else(|| {
                if movie.skipped > 0 {
                    format!("已跳过 {} 个损坏的片段，请核对画面", movie.skipped)
                } else {
                    String::new()
                }
            });
            let mut s = Review {
                movie,
                edit,
                cuts,
                focus,
                texture: None,
                player: None,
                playing: false,
                next_seek: None,
                sound: true,
                selection: None,
                drag: None,
                position: 0,
                busy: false,
                progress: Default::default(),
                percent: 0,
                note,
                hover: Default::default(),
                error: err,
                confirm: false,
                last: None,
            };
            s.play(false);
            s
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            cx.update(|cx| crate::report(format!("无法打开回放  {e}"), cx))
        }
    })
    .detach()
}
impl Review {
    fn warning(&mut self, message: impl Into<String>) {
        self.note = message.into();
        self.error = true
    }
    fn hint(&mut self, message: impl Into<String>) {
        self.note = message.into();
        self.error = false
    }
    fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.busy {
            self.warning("正在导出，请稍候");
            cx.notify();
            return false;
        }
        if self.movie.private() {
            self.confirm = true;
            self.player.take();
            self.playing = false;
            cx.notify();
            return false;
        }
        if let Err(e) = self.edit.store(&self.movie) {
            self.warning(format!("未保存剪辑点  {e}"));
            cx.notify();
            return false;
        }
        true
    }
    fn play(&mut self, live: bool) {
        self.stop();
        if live && self.position + 100 >= self.cuts.len() {
            self.position = 0
        }
        match Player::open(&self.movie, &self.edit, self.position, live, self.sound) {
            Ok(player) => {
                self.player = Some(player);
                self.playing = live
            }
            Err(e) => self.warning(format!("{e:#}")),
        }
    }
    fn stop(&mut self) {
        self.player.take();
        self.playing = false;
        self.next_seek = None
    }
    fn poll(&mut self, cx: &mut Context<Self>) -> u64 {
        if self.busy {
            let percent = self.progress.percent(self.edit.duration());
            if percent != self.percent {
                self.percent = percent;
                cx.notify()
            }
            return 110;
        }
        if self.next_seek.is_some_and(|d| Instant::now() >= d) {
            self.play(false)
        }
        let Some(player) = self.player.as_mut() else {
            return if self.next_seek.is_some() { 20 } else { 90 };
        };
        match player.poll() {
            Err(e) => {
                self.warning(e.to_string());
                self.stop();
                cx.notify()
            }
            Ok(update) => {
                if player.audio_error && self.sound {
                    self.warning("无法播放声音，预览已静音。导出音轨保留。");
                    self.sound = false;
                }
                if let Some(frame) = update.frame {
                    if let Some(old) = self.texture.replace(frame) {
                        cx.drop_image(old, None);
                    }
                    self.position = update.position.min(self.cuts.len());
                    cx.notify();
                }
                if update.done {
                    self.position = update.position.min(self.cuts.len());
                    self.stop();
                    cx.notify();
                }
            }
        }
        22
    }
    fn seek(&mut self, where_: u32) {
        self.stop();
        self.position = where_.min(self.cuts.len());
        self.next_seek = Some(Instant::now() + Duration::from_millis(60));
    }
    fn checkpoint(&mut self) {
        if let Err(e) = self.edit.store(&self.movie) {
            self.warning(format!("剪辑点暂未保存  {e}"));
        }
    }
    fn trim(&mut self, name: &str) -> Result<()> {
        let mut pos = self.position;
        match name {
            "undo" => {
                self.cuts.undo();
            }
            "redo" => {
                self.cuts.redo();
            }
            "reset" => {
                self.cuts = Excerpts::new(self.movie.duration);
                pos = 0
            }
            _ => {
                let span = self.selection.clone().context("请先从时间轴拖选一段")?;
                let keep = name == "keep";
                let left = if keep {
                    span.len()
                } else {
                    self.cuts.len() as usize - span.len()
                };
                ensure!(
                    left >= usize::max(100, 2000 / usize::from(self.movie.meta().fps)),
                    "请至少保留两帧且不少于 0.1 秒"
                );
                pos = if keep { 0 } else { span.start };
                self.cuts.edit(span, keep)?;
            }
        }
        self.selection = None;
        self.edit.spans = self.cuts.subslice(0..self.cuts.len());
        self.seek(pos);
        self.checkpoint();
        Ok(())
    }
    fn saved_path(&self) -> Option<&std::path::Path> {
        self.last
            .as_ref()
            .filter(|(edit, path)| edit == &self.edit && path.is_file())
            .map(|(_, p)| p.as_path())
    }
    fn save(&mut self, copy: bool, cx: &mut Context<Self>) {
        if self.selection.is_some() {
            self.warning("请先删除或保留选段，按 Esc 可清除选择");
            return;
        }
        if copy && let Some(p) = self.saved_path() {
            match copy_file(p, cx) {
                Ok(()) => self.hint("已复制文件，可粘贴到文件管理器"),
                Err(e) => self.warning(e.to_string()),
            }
            return;
        }
        self.stop();
        let movie = self.movie.clone();
        let edit = self.edit.clone();
        let prefs = cx
            .global::<crate::prefs::Prefs>()
            .for_action(crate::routes::Route::Movie);
        self.busy = true;
        self.percent = 0;
        self.progress = Default::default();
        let progress = self.progress.clone();
        self.hint(format!("正在导出 {}…", edit.format.label()));
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { edit.export(&movie, &prefs, progress) })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(path) => {
                        cx.global_mut::<Core>().info = format!("已保存  {}", path.display());
                        s.hint(format!(
                            "已保存  {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ));
                        if copy {
                            match copy_file(&path, cx) {
                                Ok(()) => s.hint("已导出并复制文件，可粘贴到文件管理器"),
                                Err(e) => s.warning(format!("已保存，复制失败  {e}")),
                            }
                        }
                        s.last = Some((s.edit.clone(), path));
                    }
                    Err(_) if s.progress.cancelled() => s.hint("已取消导出，原片和剪辑点保留"),
                    Err(e) => s.warning(format!("导出失败，可重试  {e:#}")),
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn action(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.hover.clear();
        if self.busy {
            if op == "cancel-export" {
                self.progress.cancel();
                self.hint("正在取消…");
                cx.notify()
            }
            return;
        }
        if self.confirm {
            if op == "destroy" {
                self.movie.discard();
                w.remove_window();
            }
            if matches!(op, "back" | "escape") {
                self.confirm = false;
                cx.notify()
            }
            return;
        }
        self.hint("");
        match op {
            "escape" if self.selection.is_some() => self.selection = None,
            "escape" | "close" => {
                if self.can_close(cx) {
                    w.remove_window()
                }
                return;
            }
            "delete-project" => {
                self.stop();
                self.confirm = true
            }
            "play" => {
                if self.playing {
                    self.stop()
                } else {
                    self.play(true)
                }
            }
            "mute" => {
                self.sound = !self.sound;
                if self.playing {
                    self.play(true)
                }
            }
            "undo" | "redo" | "keep" | "cut" | "reset" => {
                if let Err(e) = self.trim(op) {
                    self.warning(e.to_string())
                }
            }
            "export" | "copy" => self.save(op == "copy", cx),
            "folder" => {
                if let Some(path) = self.last.as_ref().and_then(|(_, p)| p.parent()) {
                    open_folder(path.to_owned())
                }
            }
            "clear" => self.selection = None,
            "in" => {
                let end = self
                    .selection
                    .as_ref()
                    .map(|p| p.end)
                    .unwrap_or(self.cuts.len());
                if self.position < end {
                    self.selection = Some(self.position..end)
                }
            }
            "out" => {
                let start = self.selection.as_ref().map(|p| p.start).unwrap_or(0);
                if self.position > start {
                    self.selection = Some(start..self.position)
                }
            }
            _ => {}
        }
        cx.notify();
    }
    fn keys(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let k = &e.keystroke;
        let ctrl = k.modifiers.control;
        let op = match k.key.as_str() {
            "escape" => "escape",
            "space" => "play",
            "m" => "mute",
            "i" => "in",
            "o" => "out",
            "delete" | "backspace" => "cut",
            "k" => "keep",
            "z" if ctrl && k.modifiers.shift => "redo",
            "z" if ctrl => "undo",
            "y" if ctrl => "redo",
            "s" if ctrl => "export",
            "c" if ctrl => "copy",
            "left" | "right" | "home" | "end" if !self.confirm => {
                let delta = if k.modifiers.shift {
                    1000
                } else {
                    1000_u32.div_ceil(u32::from(self.movie.meta().fps))
                };
                let pos = match k.key.as_str() {
                    "home" => 0,
                    "end" => self.cuts.len(),
                    "left" => self.position.saturating_sub(delta),
                    _ => self.position.saturating_add(delta),
                };
                self.seek(pos);
                cx.notify();
                return;
            }
            _ => return,
        };
        if !e.is_held {
            self.action(op, w, cx)
        }
    }
}
