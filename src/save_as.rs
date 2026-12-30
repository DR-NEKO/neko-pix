//! Save a flattened image without replacing an existing file. The dialog and
//! the directory picker share one GPUI focus scope on X11.
mod folders;
mod view;

use crate::{
    export::{self, Format, Options, Stamp},
    prefs::{self, Prefs},
    ui::*,
};
use anyhow::{Context as _, Result};
use gpui::{prelude::*, *};
use image::RgbaImage;
use std::{path::PathBuf, sync::Arc};

pub enum Event {
    Cancel,
    Saved(PathBuf),
}
struct PathPreview {
    requested: PathBuf,
    path: Result<PathBuf>,
    _check: Task<()>,
}
pub struct Form {
    focus: FocusHandle,
    fields: Fields,
    source: Arc<RgbaImage>,
    route: crate::routes::Route,
    thumb: Arc<RenderImage>,
    options: Options,
    default_dir: String,
    places: folders::Places,
    locked: bool,
    remember: bool,
    standalone: bool,
    quick: bool,
    busy: bool,
    stamp: Stamp,
    notice: String,
    samples: Vec<String>,
    last_values: [String; 5],
    preview: Option<PathPreview>,
    path_view: view::PathView,
    scroll: ScrollHandle,
    browser: Option<folders::Browser>,
}
impl EventEmitter<Event> for Form {}
fn display_dir(path: &std::path::Path) -> String {
    if let Some(d) = directories::BaseDirs::new()
        && let Ok(relative) = path.strip_prefix(d.home_dir())
    {
        if relative.as_os_str().is_empty() {
            return "~".to_owned();
        }
        return format!("~/{}", relative.display());
    }
    path.display().to_string()
}
const SHEET_WIDTH: f32 = 582.;
const SHEET_HEIGHT: f32 = 586.;

impl Form {
    pub fn new(
        source: Arc<RgbaImage>,
        quick: bool,
        standalone: bool,
        route: crate::routes::Route,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if standalone {
            float_while_active(win, cx);
        }
        let options = cx.global::<Prefs>().for_action(route);
        // XDG user directories may live on a network home. Resolve them once
        // for this dialog, never during layout or while typing a filename.
        let default_dir = display_dir(&crate::pictures_dir());
        let (w, h) = source.dimensions();
        let fields = Fields::new(
            [
                options.template.clone(),
                if options.dir.is_empty() {
                    default_dir.clone()
                } else {
                    options.dir.clone()
                },
                w.to_string(),
                h.to_string(),
                options.quality.to_string(),
            ],
            cx,
        );
        let last_values = std::array::from_fn(|i| fields.text(i, cx));
        for (i, field) in fields.0.iter().enumerate() {
            cx.observe(field, move |s, _, cx| {
                let input = s.fields.text(i, cx);
                if s.last_values[i] == input {
                    return;
                }
                s.last_values[i] = input;
                s.notice.clear();
                if i == 2 || i == 3 {
                    s.samples.clear();
                    if !s.locked {
                        cx.notify();
                        return;
                    }
                    let (w, h) = s.source.dimensions();
                    if let Ok(n) = s.fields.text(i, cx).parse::<u32>()
                        && n > 0
                        && n <= 120_000
                    {
                        let other = if i == 2 {
                            (n as f64 * h as f64 / w as f64).round()
                        } else {
                            (n as f64 * w as f64 / h as f64).round()
                        };
                        let other = other.max(1.) as u32;
                        // Only write a dependent value once. Rounding can make the reverse
                        // conversion differ by a pixel, especially for very narrow strips.
                        if s.fields.text(5 - i, cx) != other.to_string() {
                            s.last_values[5 - i] = other.to_string();
                            s.fields.set(5 - i, other.to_string(), cx)
                        }
                    }
                }
                cx.notify()
            })
            .detach();
        }
        let focus = cx.focus_handle();
        let ratio = (210. / w as f32).min(148. / h as f32).min(1.);
        let mut preview = image::imageops::thumbnail(
            &*source,
            (w as f32 * ratio).max(1.) as u32,
            (h as f32 * ratio).max(1.) as u32,
        );
        checker(&mut preview);
        let thumb = texture(preview);
        cx.on_release(|s, cx| cx.drop_image(s.thumb.clone(), None))
            .detach();
        let mut form = Self {
            focus,
            fields,
            source,
            route,
            thumb,
            options,
            default_dir,
            places: folders::places(),
            locked: true,
            remember: false,
            standalone,
            quick,
            busy: false,
            stamp: Stamp::now(),
            notice: String::new(),
            samples: vec![],
            last_values,
            preview: None,
            path_view: view::PathView::default(),
            scroll: ScrollHandle::new(),
            browser: None,
        };
        if quick {
            form.focus.focus(win, cx);
            form.start(false, win, cx)
        } else {
            form.fields.focus(0, win, cx)
        }
        form
    }
    fn destination(&self, cx: &App) -> Options {
        let mut cfg = self.options.clone();
        cfg.template = self.fields.text(0, cx);
        cfg.dir = self.fields.text(1, cx);
        if cfg.dir.is_empty() {
            cfg.dir.clone_from(&self.default_dir);
        }
        cfg
    }

    fn refresh_preview(&mut self, dims: (u32, u32), cx: &mut Context<Self>) {
        let Ok((dir, stem)) = self.destination(cx).target(dims, self.stamp) else {
            self.preview = None;
            return;
        };
        let ext = self.options.format.ext();
        let requested = dir.join(format!("{stem}.{ext}"));
        if self
            .preview
            .as_ref()
            .is_none_or(|p| p.requested != requested)
        {
            // Debounce edits. Dropping the old task also discards its response if
            // a slow filesystem finishes after a different template was entered.
            let check = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(130))
                    .await;
                let result = cx
                    .background_executor()
                    .spawn(async move { export::preview_path(&dir, &stem, ext) })
                    .await;
                let _ = this.update(cx, |form, cx| {
                    if let Some(p) = &mut form.preview
                        && !result.as_ref().is_ok_and(|path| *path == p.requested)
                    {
                        p.path = result;
                        cx.notify();
                    }
                });
            });
            self.preview = Some(PathPreview {
                path: Ok(requested.clone()),
                requested,
                _check: check,
            });
        }
    }

    fn plan(&self, cx: &App) -> Result<(Options, (u32, u32))> {
        let mut cfg = self.destination(cx);
        if cfg.format.lossy() {
            cfg.quality = self
                .fields
                .text(4, cx)
                .parse()
                .context("画质应为 1 至 100 的整数")?;
            anyhow::ensure!((1..=100).contains(&cfg.quality), "画质应为 1 至 100 的整数");
        }
        let w = self
            .fields
            .text(2, cx)
            .parse()
            .context("请填写有效的宽度")?;
        let h = self
            .fields
            .text(3, cx)
            .parse()
            .context("请填写有效的高度")?;
        export::check_size(w, h)?;
        cfg.validate()?;
        Ok((cfg, (w, h)))
    }
    fn finish(&self, event: Event, win: &mut Window, cx: &mut Context<Self>) {
        if self.standalone {
            if let Event::Saved(path) = &event {
                cx.global_mut::<crate::Core>().info = format!("已保存  {}", path.display());
            }
            win.remove_window();
        } else {
            cx.emit(event)
        }
    }
    fn start(&mut self, measure: bool, win: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.fields.composing(cx) || self.browser.is_some() {
            return;
        }
        let (mut options, dims) = match self.plan(cx) {
            Ok(plan) => plan,
            Err(e) => {
                self.notice = e.to_string();
                self.quick = false;
                self.scroll.scroll_to_item(7);
                cx.notify();
                return;
            }
        };
        if options.dir == self.default_dir {
            // Keep following XDG when this user later changes the Pictures folder.
            options.dir.clear();
        }
        self.busy = true;
        self.notice = if measure {
            "正在估算文件大小…"
        } else {
            "正在保存…"
        }
        .to_owned();
        self.focus.focus(win, cx);
        cx.notify();
        let image = self.source.clone();
        let when = self.stamp;
        let job = options.clone();
        let route = self.route;
        let policy = if self.quick && route.automatic() {
            cx.global::<Prefs>()
                .routes
                .get(&route)
                .map(|r| r.keep)
                .unwrap_or_default()
        } else {
            crate::routes::Keep::All
        };
        cx.spawn_in(win, async move |this, cx| {
            let result: Result<(usize, Option<PathBuf>)> = cx
                .background_executor()
                .spawn(async move {
                    let bytes = job.encode(&image, dims)?;
                    if measure {
                        return Ok((bytes.len(), None));
                    }
                    let (dir, name) = job.target(dims, when)?;
                    let saved = export::commit(&dir, &name, job.format.ext(), &bytes)?;
                    crate::routes::record(route, policy, &saved);
                    Ok((bytes.len(), Some(saved)))
                })
                .await;
            let _ = this.update_in(cx, |form, win, cx| {
                form.busy = false;
                form.quick = false;
                form.notice.clear();
                match result {
                    Ok((_, Some(path))) => {
                        if form.remember
                            && let Err(e) = prefs::update(cx, |p| p.output = options)
                        {
                            form.notice = format!("图片已保存，默认设置未写入  {e}");
                        } else {
                            form.finish(Event::Saved(path), win, cx)
                        }
                    }
                    Ok((n, None)) => {
                        let quality = if options.format.lossy() {
                            format!(" {}", options.quality)
                        } else {
                            String::new()
                        };
                        let size = if n < 1024 * 1024 {
                            format!("{:.1} KB", n as f64 / 1024.)
                        } else {
                            format!("{:.2} MB", n as f64 / 1048576.)
                        };
                        let sample = format!("{}{quality}  {size}", options.format.name());
                        if form.samples.last() != Some(&sample) {
                            form.samples.push(sample)
                        }
                        if form.samples.len() > 2 {
                            form.samples.remove(0);
                        }
                    }
                    Err(e) => form.notice = format!("保存失败  {e:#}"),
                }
                form.scroll.scroll_to_item(7);
                cx.notify();
            });
        })
        .detach()
    }
    fn key(&mut self, e: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
        if self.fields.composing(cx) || self.busy {
            return;
        }
        let k = &e.keystroke;
        if self.browser.is_some() {
            return self.browser_key(k, win, cx);
        }
        match k.key.as_str() {
            "l" if k.modifiers.control => self.open_picker(win, cx),
            "q" if k.modifiers.alt && self.options.format.lossy() => {
                self.fields.focus(4, win, cx);
                self.scroll.scroll_to_item(3);
            }
            "escape" => self.finish(Event::Cancel, win, cx),
            "enter" => self.start(k.modifiers.shift, win, cx),
            "s" if k.modifiers.control => self.start(false, win, cx),
            "tab" => {
                let n = if self.options.format.lossy() { 5 } else { 4 };
                let from = self.fields.0[..n]
                    .iter()
                    .position(|f| f.read(cx).focus_handle(cx).is_focused(win))
                    .unwrap_or(n - 1);
                let next = (from + if k.modifiers.shift { n - 1 } else { 1 }) % n;
                self.fields.focus(next, win, cx);
                self.scroll.scroll_to_item([0, 1, 4, 4, 3][next]);
            }
            _ => {}
        }
    }
}

pub fn open(image: RgbaImage, cx: &mut App) {
    standalone(Arc::new(image), None, cx)
}
pub fn pdf(image: Arc<RgbaImage>, message: String, cx: &mut App) {
    standalone(image, Some(message), cx)
}
fn standalone(image: Arc<RgbaImage>, pdf: Option<String>, cx: &mut App) {
    let display = cx.active_display().map(|d| d.id());
    let (w, h) = (SHEET_WIDTH, SHEET_HEIGHT);
    let mut options = options(Bounds::centered(display, size(px(w), px(h)), cx), false);
    options.window_min_size = Some(size(px(300.), px(245.)));
    let opened = cx.open_window(options, move |win, cx| {
        win.set_window_title("另存为 · NekoPix");
        place(win, cx, w, h);
        cx.new(move |cx| {
            let mut form = Form::new(image, false, true, crate::routes::Route::Pin, win, cx);
            if let Some(message) = pdf {
                form.options.format = Format::Pdf;
                form.notice = message;
            }
            form
        })
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opened.await {
            cx.update(|cx| crate::report(format!("另存窗口打开失败  {e}"), cx))
        }
    })
    .detach()
}
