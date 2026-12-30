//! A mask or redaction is flattened *before* the picture reaches this editor.
//! Drafts never dereference paths; see draft.rs for the versioned file format.
mod draft;
mod model;
mod view;
use crate::{
    Capture, Command, Core,
    document::{Document, Pos, unique_id},
    history::{History, Kind},
    input::TextInput,
    pin,
    ui::*,
};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{prelude::*, *};
use model::{Align, Board, COLORS, Mode, Piece};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Default)]
struct State {
    board: Board,
    index: usize,
    serial: u64,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Stack,
    Sources,
    Drafts,
}
enum Panel {
    File(Entity<TextInput>),
    Leave { quit: bool },
}
struct Drag {
    index: usize,
    press: Point<Pixels>,
    start: State,
    fit: view::Fit,
    snap: model::Guides,
    moved: bool,
    resize: bool,
}
struct Studio {
    focus: FocusHandle,
    checker: Arc<RenderImage>,
    state: State,
    past: Vec<State>,
    future: Vec<State>,
    saved: u64,
    page: Page,
    stack_scroll: ScrollHandle,
    last_active: Option<usize>,
    recent: Vec<PathBuf>,
    panel: Option<Panel>,
    drag: Option<Drag>,
    note: String,
    problem: bool,
    loading: bool,
    suspended: bool,
    images: HashMap<(u64, u8), Arc<RenderImage>>,
    thumbs: HashMap<u64, Arc<RenderImage>>,
}
fn file_pieces(paths: &[PathBuf]) -> Result<Vec<Piece>> {
    ensure!(
        !paths.is_empty() && paths.len() <= model::MAX,
        "请一次添加 1 到 32 张图片"
    );
    let mut bytes = 0;
    let mut out = vec![];
    for path in paths {
        ensure!(
            crate::cards::files::is_image(path),
            "请添加本地图片，或单独打开 .npix 草稿"
        );
        let label = path.file_name().unwrap_or_default().to_string_lossy();
        let pixels = crate::read_image(path).with_context(|| format!("无法读取 {label}"))?;
        bytes += pixels.len();
        ensure!(bytes <= model::BUDGET, "图片解码后超过 160 MiB");
        out.push(Piece::new(label, Arc::new(pixels), false));
    }
    Ok(out)
}
/// A command can address the open collage, even when it has been temporarily
/// hidden to take a new screenshot. Never hide it for an unrelated capture.
pub fn resume(cx: &mut App) {
    if let Some(studio) = crate::find_window::<Studio>(cx) {
        let _ = studio.update(cx, |s, w, cx| {
            if s.suspended {
                s.suspended = false;
                let d = &cx.global::<Core>().desktop;
                let _ = d.visible(native_id(w), true);
                w.activate_window();
                d.focus(native_id(w));
                cx.notify()
            }
        });
    }
}
pub fn start(paths: Vec<PathBuf>, cx: &mut App) {
    if let Err(e) = open(vec![], paths, cx) {
        crate::report(e.to_string(), cx)
    }
}
pub fn push(label: &str, pixels: Arc<image::RgbaImage>, private: bool, cx: &mut App) -> Result<()> {
    open(vec![Piece::new(label, pixels, private)], vec![], cx)
}
pub fn pins(items: Vec<WindowHandle<pin::Pin>>, cx: &mut App) -> Result<()> {
    let mut extras = vec![];
    for handle in items {
        let pin = handle.read(cx)?;
        extras.push(Piece::new("贴图", pin.doc.flat(), pin.doc.meta.private));
    }
    ensure!(!extras.is_empty(), "请先选择贴图");
    open(extras, vec![], cx)
}
pub fn confirm_exit(cx: &mut App) -> bool {
    let Some(studio) = crate::find_window::<Studio>(cx) else {
        return false;
    };
    studio
        .update(cx, |s, w, cx| {
            if s.suspended {
                return true;
            }
            if s.close_allowed(cx) {
                return false;
            }
            s.focus.focus(w, cx);
            if !s.loading {
                s.panel = Some(Panel::Leave { quit: true });
            }
            w.activate_window();
            cx.global::<Core>().desktop.focus(native_id(w));
            cx.notify();
            true
        })
        .unwrap_or(false)
}
pub fn tracked(
    label: &str,
    pixels: Arc<image::RgbaImage>,
    private: bool,
    cx: &mut App,
) -> Result<Option<async_channel::Receiver<Result<()>>>> {
    if crate::find_window::<Studio>(cx).is_some() {
        push(label, pixels, private, cx)?;
        return Ok(None);
    }
    let (tx, rx) = async_channel::bounded(1);
    launch(
        vec![Piece::new(label, pixels, private)],
        vec![],
        Some(tx),
        cx,
    )?;
    Ok(Some(rx))
}
fn open(extras: Vec<Piece>, paths: Vec<PathBuf>, cx: &mut App) -> Result<()> {
    launch(extras, paths, None, cx)
}
fn launch(
    extras: Vec<Piece>,
    paths: Vec<PathBuf>,
    result: Option<async_channel::Sender<Result<()>>>,
    cx: &mut App,
) -> Result<()> {
    if let Some(studio) = crate::find_window::<Studio>(cx) {
        return studio.update(cx, |s, w, cx| {
            if !extras.is_empty() {
                s.add(extras, cx)?
            }
            if !s.suspended {
                w.activate_window();
            }
            if !paths.is_empty() {
                s.load(paths, w, cx)
            }
            Ok(())
        })?;
    }
    let mut state = State::default();
    if !extras.is_empty() {
        state.board.append(extras)?;
        state.index = state.board.pieces.len() - 1;
        state.serial = unique_id();
    }
    let d = cx.active_display().map(|d| d.id());
    let mut opts = options(Bounds::centered(d, size(px(1024.), px(678.)), cx), false);
    opts.window_min_size = Some(size(px(668.), px(456.)));
    let opening = cx.open_window(opts, move |w, cx| {
        w.set_window_title("拼图 · NekoPix");
        place(w, cx, 1024., 678.);
        cx.new(|cx: &mut Context<Studio>| {
            float_while_active(w, cx);
            let focus = cx.focus_handle();
            focus.focus(w, cx);
            cx.on_release(|s, cx| {
                cx.drop_image(s.checker.clone(), None);
                for t in s
                    .images
                    .drain()
                    .map(|(_, v)| v)
                    .chain(s.thumbs.drain().map(|(_, v)| v))
                {
                    cx.drop_image(t, None)
                }
            })
            .detach();
            let mut grid = image::RgbaImage::new(680, 420);
            checker(&mut grid);
            let mut s = Studio {
                focus,
                checker: texture(grid),
                state,
                past: vec![],
                future: vec![],
                saved: 0,
                page: Page::Stack,
                stack_scroll: ScrollHandle::new(),
                last_active: None,
                recent: vec![],
                panel: None,
                drag: None,
                note: String::new(),
                problem: false,
                loading: false,
                suspended: false,
                images: HashMap::new(),
                thumbs: HashMap::new(),
            };
            s.guard(w, cx);
            if !paths.is_empty() {
                s.load(paths, w, cx)
            }
            s
        })
    });
    cx.spawn(async move |cx| {
        let done = opening.await.map(|_| ());
        if let Some(tx) = result {
            let _ = tx.try_send(done);
        } else if let Err(e) = done {
            cx.update(|cx| crate::report(format!("无法打开拼图  {e}"), cx))
        }
    })
    .detach();
    Ok(())
}
impl Studio {
    fn status(&mut self, msg: impl Into<String>, err: bool, cx: &mut Context<Self>) {
        self.note = msg.into();
        self.problem = err;
        cx.notify()
    }
    fn add(&mut self, extras: Vec<Piece>, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!self.loading, "请等待当前拼图任务结束");
        let mut state = self.state.clone();
        state.board.append(extras)?;
        state.index = state.board.pieces.len() - 1;
        self.commit(state, cx);
        self.page = Page::Stack;
        self.panel = None;
        Ok(())
    }
    fn commit(&mut self, mut next: State, cx: &mut Context<Self>) {
        if !next.board.pieces.is_empty()
            && let Err(e) = next.board.layout()
        {
            return self.status(e.to_string(), true, cx);
        }
        next.serial = unique_id();
        self.future.clear();
        self.past.push(std::mem::replace(&mut self.state, next));
        let mut total = 0;
        let mut seen = HashSet::new();
        let mut keep: usize = 0;
        for s in std::iter::once(&self.state).chain(self.past.iter().rev()) {
            for pic in &s.board.pieces {
                if seen.insert(Arc::as_ptr(&pic.src)) {
                    total += pic.src.len()
                }
            }
            if total > 224 * 1024 * 1024 || keep >= 41 {
                break;
            }
            keep += 1;
        }
        self.past
            .drain(..self.past.len().saturating_sub(keep.saturating_sub(1)));
        self.status("", false, cx)
    }
    fn load(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || paths.is_empty() {
            return;
        }
        self.loading = true;
        self.panel = None;
        self.focus.focus(w, cx);
        self.status("正在读取素材…", false, cx);
        cx.spawn(async move |weak, cx| {
            enum Source {
                Draft(Board),
                Files(Vec<Piece>),
            }
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    if paths.len() == 1 && draft::is_project(&paths[0]) {
                        draft::read(&paths[0]).map(Source::Draft)
                    } else {
                        file_pieces(&paths).map(Source::Files)
                    }
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                s.loading = false;
                match loaded {
                    Ok(Source::Files(pics)) => {
                        if let Err(e) = s.add(pics, cx) {
                            s.status(e.to_string(), true, cx)
                        }
                    }
                    Ok(Source::Draft(board)) => {
                        s.commit(
                            State {
                                board,
                                ..Default::default()
                            },
                            cx,
                        );
                        s.saved = s.state.serial;
                        s.page = Page::Stack;
                        s.status("已恢复草稿  ·  撤销可返回之前的画布", false, cx)
                    }
                    Err(e) => s.status(format!("{e:#}"), true, cx),
                }
            });
        })
        .detach()
    }
    fn paste(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let Some(pix) = crate::clipboard_image::read(cx, model::BUDGET)? else {
            let paths = cx
                .global_mut::<Core>()
                .clip
                .get()
                .file_list()
                .context("请复制图片或本地图片文件")?;
            ensure!(!paths.is_empty(), "请复制图片或本地图片文件");
            self.load(paths, w, cx);
            return Ok(());
        };
        self.add(vec![Piece::new("剪贴板", Arc::new(pix), false)], cx)
    }
    fn capture(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!crate::editor::busy(cx), "请先结束当前采集");
        cx.global::<Core>().desktop.visible(native_id(w), false)?;
        self.suspended = true;
        let spec = Capture {
            joining: true,
            private: self.state.board.private(),
            ..Default::default()
        };
        if cx
            .global::<Core>()
            .commands
            .try_send(Command::Custom(spec))
            .is_err()
        {
            self.suspended = false;
            cx.global::<Core>().desktop.visible(native_id(w), true)?;
            bail!("暂时无法开始截图")
        }
        Ok(())
    }
    fn save(&mut self, action: &'static str, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let data = self.state.board.clone();
        data.layout()?;
        if action == "draft" {
            ensure!(!data.private(), "含有私密图片，已禁用保存草稿")
        }
        self.loading = true;
        self.status(
            if action == "draft" {
                "正在写入独立草稿…"
            } else {
                "按原始分辨率合成…"
            },
            false,
            cx,
        );
        let options = cx
            .global::<crate::prefs::Prefs>()
            .for_action(crate::routes::Route::Shot);
        let private = data.private();
        cx.spawn_in(w, async move |weak, cx| {
            enum Finished {
                Draft(PathBuf),
                Saved(PathBuf),
                Image(image::RgbaImage),
            }
            let out = cx
                .background_executor()
                .spawn(async move {
                    if action == "draft" {
                        return draft::save(&data).map(Finished::Draft);
                    }
                    let image = data.bake()?;
                    if action == "save" {
                        options
                            .save(&image, image.dimensions())
                            .map(Finished::Saved)
                    } else {
                        Ok(Finished::Image(image))
                    }
                })
                .await;
            let _ = weak.update_in(cx, |s, w, cx| {
                s.loading = false;
                match out {
                    Ok(Finished::Draft(path)) => {
                        s.saved = s.state.serial;
                        s.recent = draft::recent();
                        s.status(
                            format!(
                                "已存草稿  {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ),
                            false,
                            cx,
                        );
                        if matches!(s.panel, Some(Panel::Leave { .. })) {
                            s.leave(w, cx);
                        }
                    }
                    Ok(Finished::Saved(path)) => {
                        s.status(format!("已保存  {}", path.display()), false, cx)
                    }
                    Ok(Finished::Image(img)) => match action {
                        "copy" => match crate::copy_image(img, cx) {
                            Ok(()) => s.status("已复制拼图", false, cx),
                            Err(e) => s.status(e.to_string(), true, cx),
                        },
                        "pin" => {
                            let mut doc = Document::new(img);
                            doc.meta.private = private;
                            pin::open(doc, None, cx);
                            s.status("已贴到桌面  ·  按空格继续标注", false, cx)
                        }
                        _ => {
                            crate::save_as::open(img, cx);
                            s.status("", false, cx)
                        }
                    },
                    Err(e) => {
                        s.panel = None;
                        s.status(e.to_string(), true, cx)
                    }
                }
            });
        })
        .detach();
        Ok(())
    }
    fn leave(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let quit = matches!(self.panel, Some(Panel::Leave { quit: true }));
        w.remove_window();
        if quit {
            cx.defer(|cx| {
                let _ = cx.global::<Core>().commands.try_send(Command::Quit);
            });
        }
    }
    fn act(&mut self, key: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        if let Err(e) = self.try_act(key, w, cx) {
            self.status(format!("{e:#}"), true, cx)
        }
    }
    fn try_act(&mut self, key: &'static str, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.focus.focus(w, cx);
        self.note.clear();
        self.problem = false;
        cx.notify();
        match key {
            "discard" => self.leave(w, cx),
            "close" if self.saved == self.state.serial || self.state.board.pieces.is_empty() => {
                w.remove_window()
            }
            "close" => self.panel = Some(Panel::Leave { quit: false }),
            "cancel" => self.panel = None,
            "draft" | "save-as" | "save" | "copy" | "pin" => self.save(key, w, cx)?,
            "paste" => self.paste(w, cx)?,
            "capture" => self.capture(w, cx)?,
            "file" => {
                let request = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: true,
                    prompt: Some("加入拼图".into()),
                });
                cx.spawn_in(w, async move |weak, cx| {
                    let picked = request.await;
                    let _ = weak.update_in(cx, |s, w, cx| match picked {
                        Ok(Ok(Some(paths))) => s.load(paths, w, cx),
                        Ok(Ok(None)) => s.focus.focus(w, cx),
                        _ => s.act("path", w, cx),
                    });
                })
                .detach()
            }
            "path" => {
                let field = cx.new(|cx| TextInput::new(String::new(), cx));
                field.update(cx, |f, cx| f.focus(w, cx));
                self.panel = Some(Panel::File(field))
            }
            "open-file" => {
                if let Some(Panel::File(f)) = &self.panel {
                    let path = crate::export::directory(f.read(cx).text().trim())?;
                    self.load(vec![path], w, cx)
                }
            }
            "stack" => self.page = Page::Stack,
            "sources" => {
                self.page = Page::Sources;
                self.fetch_thumbs(cx)
            }
            "drafts" => {
                self.page = Page::Drafts;
                self.recent = draft::recent()
            }
            "undo" | "redo" => {
                let (to, from) = if key == "undo" {
                    (&mut self.future, &mut self.past)
                } else {
                    (&mut self.past, &mut self.future)
                };
                if let Some(state) = from.pop() {
                    to.push(std::mem::replace(&mut self.state, state))
                }
                self.page = Page::Stack
            }
            _ => {
                let mut next = self.state.clone();
                let index = next.index;
                let board = &mut next.board;
                let adjust = |v: u16, step: i32| (v as i32 + step).clamp(0, 256) as u16;
                match key {
                    "row" => board.set_mode(Mode::Row),
                    "column" => board.set_mode(Mode::Column),
                    "free" => board.set_mode(Mode::Free),
                    "start" => board.style.align = Align::Start,
                    "center" => board.style.align = Align::Center,
                    "end" => board.style.align = Align::End,
                    "pad-up" => board.style.pad = adjust(board.style.pad, 4),
                    "pad-down" => board.style.pad = adjust(board.style.pad, -4),
                    "gap-up" => board.style.gap = adjust(board.style.gap, 2),
                    "gap-down" => board.style.gap = adjust(board.style.gap, -2),
                    "reset" => board.style = Default::default(),
                    "clear" => {
                        board.pieces.clear();
                        next.index = 0
                    }
                    _ => {
                        ensure!(!board.pieces.is_empty(), "先添加一张图片");
                        let pic = &mut board.pieces[index];
                        match key {
                            "rotate" => pic.item.turn = (pic.item.turn + 1) % 4,
                            "plus" => pic.scale_by(10),
                            "minus" => pic.scale_by(-10),
                            "actual" => pic.item.zoom = 100,
                            "previous" if index > 0 => {
                                board.pieces.swap(index - 1, index);
                                next.index -= 1
                            }
                            "next" if index + 1 < board.pieces.len() => {
                                board.pieces.swap(index, index + 1);
                                next.index += 1
                            }
                            "delete" => {
                                board.pieces.remove(index);
                                next.index = index.min(board.pieces.len().saturating_sub(1));
                            }
                            _ => return Ok(()),
                        }
                    }
                }
                self.commit(next, cx)
            }
        }
        Ok(())
    }
    fn fetch_thumbs(&mut self, cx: &mut Context<Self>) {
        let rows = cx
            .global::<History>()
            .entries
            .iter()
            .filter(|r| r.kind != Kind::Area)
            .take(24)
            .cloned()
            .collect::<Vec<_>>();
        self.thumbs.retain(|id, img| {
            let keep = rows.iter().any(|r| r.id == *id);
            if !keep {
                cx.drop_image(img.clone(), None)
            }
            keep
        });
        let pending = rows
            .into_iter()
            .filter(|r| !self.thumbs.contains_key(&r.id))
            .collect::<Vec<_>>();
        if pending.is_empty() {
            return;
        }
        cx.spawn(async move |weak, cx| {
            for r in pending {
                let id = r.id;
                let Ok(thumb) = cx
                    .background_executor()
                    .spawn(async move { r.thumbnail() })
                    .await
                else {
                    continue;
                };
                if !matches!(
                    weak.update(cx, |s, cx| {
                        if s.page != Page::Sources {
                            return false;
                        }
                        s.thumbs.entry(id).or_insert_with(|| texture(thumb));
                        cx.notify();
                        true
                    }),
                    Ok(true)
                ) {
                    break;
                }
            }
        })
        .detach()
    }
}
