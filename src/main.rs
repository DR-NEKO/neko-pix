//! Single process per user and X11 display. The process owns clipboard data and
//! hotkeys even when the last visible window has been dismissed.
mod annotations;
mod cards;
mod clipboard_image;
mod codes;
mod codes_view;
mod collage;
mod color;
mod countdown;
mod cutout;
mod desktop;
mod document;
mod editor;
mod export;
mod formula;
mod frame;
mod history;
mod home;
mod input;
mod launcher;
mod library;
mod media;
mod ocr;
mod ocr_view;
mod paper;
mod pin;
mod prefs;
mod ranges;
mod record;
mod redact;
mod routes;
mod save_as;
mod scroll;
mod settings;
mod shortcuts;
mod stitch;
mod tray;
mod ui;
mod workflow;
mod xdesktop;

use anyhow::{Context as _, Result, bail, ensure};
use arboard::{Clipboard, ImageData};
use document::{Document, Rect};
use gpui::{prelude::*, *};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    fs,
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    time::Duration,
};

const HELP: &str = concat!(
    "NekoPix ",
    env!("CARGO_PKG_VERSION"),
    " · Ubuntu X11\n\n",
    "neko-pix [命令]\n\n",
    "show        显示控制面板（默认）\n",
    "background  后台运行，保留托盘、快捷键与剪贴板\n",
    "capture     截图 [--delay 0..60] [--cursor | --no-cursor] [--private]\n",
    "                 [--screen | --last | --preset | --rect x,y,w,h]\n",
    "pick-color  屏幕取色，滚轮或 Tab 切换格式，单击复制色值\n",
    "record      录屏选项，或直接录制 --screen | --rect x,y,w,h [--fps 30] [--delay 3]\n",
    "            [--no-cursor] [--system] [--mic] [--edit] [--private] [--setup]\n",
    "            [--mic-source ID] [--system-source ID] [--encoder auto|cpu|jetson]\n",
    "            [--camera /dev/video0] [--camera-size 10..50] [--corner tl|tr|bl|br]\n",
    "            [--camera-rect] [--no-mirror] [--clicks] [--modifiers]\n",
    "pause / resume / stop / restart / discard   录屏控制，重录与放弃需在界面确认\n",
    "recover     找回未导出的录屏\n",
    "media       检查媒体设备与工具 [check | install]，install 从 Ubuntu 软件源下载\n",
    "cancel      取消定时截图，也可再次按截图快捷键\n",
    "pin         贴剪贴板内容，或指定一个图片或文件路径\n",
    "open        将选中的本地图片分别贴到桌面，其他文件合成一张文件卡片\n",
    "desktop     文件管理器右键贴图 [status | enable | disable]\n",
    "read        本地识别文件 FILE [--lang jpn] [--code | --sparse] [--json]\n",
    "                 [--merge] [--smart-space | --remove-space]\n",
    "                 [--zh-punctuation | --en-punctuation]\n",
    "scan        读取文件中的二维码和条码 FILE [--json]\n",
    "models      离线识别包 [install 文件.traineddata | remove 语言代号]\n",
    "collage     拼图  [图片路径 ... | 草稿.npix]\n",
    "formula     输入 LaTeX 制作透明公式贴图  [表达式] [--out 文件.png]\n",
    "qr          将剪贴板里的文字生成为二维码贴图\n",
    "files       将一个或多个本地路径贴为文件卡片\n",
    "restore     恢复上一张关闭的贴图\n",
    "toggle      隐藏或显示贴图\n",
    "release     解除全部贴图穿透\n",
    "pins        管理贴图和分组\n",
    "history     查看截图与最近关闭的贴图\n",
    "run         [--profile 1..4 | --do copy,save,pin,collage,text] [--file 图片 ...]\n",
    "            未指定文件时截图，支持 capture 的参数。固定范围加 --now 立即执行\n",
    "actions     配置组合动作、顺序与快捷键\n",
    "bar         悬浮条  [show | hide | toggle | compact | reset | settings]\n",
    "settings    打开偏好设置\n",
    "quit        退出后台进程"
);
#[derive(Debug, Clone, Serialize, Deserialize)]
enum Command {
    #[serde(skip)]
    CanDrag(std::sync::mpsc::SyncSender<bool>),
    Show,
    Background,
    Launcher(launcher::Action),
    Workflow(workflow::Request),
    Actions,
    Cancel,
    Settings,
    Capture,
    Record(media::Request),
    Control(media::Control),
    Recover,
    Custom(Capture),
    Qr,
    Formula(Option<String>),
    Collage(Vec<PathBuf>),
    Pin(Option<PathBuf>),
    Files(Vec<PathBuf>),
    Open(Vec<PathBuf>),
    Restore,
    Release,
    Toggle,
    Library(bool),
    RemovedModel(ocr::Language),
    Quit,
}
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize)]
struct Capture {
    #[serde(skip)]
    gesture: bool,
    #[serde(skip)]
    joining: bool,
    #[serde(skip)]
    plan: Option<workflow::Plan>,
    #[serde(skip)]
    immediate: bool,
    delay: u8,
    initial: Option<Rect>,
    private: bool,
    pointer: Option<bool>,
    repeat: bool,
    preset: bool,
    screen: bool,
    #[serde(default)]
    pub pick_color: bool,
}
impl Capture {
    fn color_picker() -> Self {
        // Never sample the cursor, even when it is enabled for screenshots.
        Self {
            pick_color: true,
            pointer: Some(false),
            ..Self::default()
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Settings {
    keys: [String; 3],
}
const DEFAULT_KEYS: [&str; 3] = ["ctrl-1", "ctrl-alt-p", "ctrl-alt-r"];
const PIX_KEYS: [&str; 3] = ["ctrl-1", "ctrl-2", "ctrl-3"];

const KEY_COUNT: usize = 3 + workflow::COUNT;
struct Core {
    desktop: xdesktop::Desktop,
    clip: Clipboard,
    clipboard_version: u64,
    keys: [String; 3],
    flow_keys: [String; workflow::COUNT],
    bindings: Option<xdesktop::KeyBindings>,
    key_errors: [Option<String>; KEY_COUNT],
    drag: Option<xdesktop::Hotkeys>,
    commands: async_channel::Sender<Command>,
    font: SharedString,
    info: String,
    screenshot_pending: bool,
    panel_closed_at: Option<std::time::Instant>,
    #[cfg(target_env = "gnu")]
    release_pages: Option<Task<()>>,
}
impl Global for Core {}
impl Core {
    fn bind(
        &mut self,
        keys: [String; 3],
        flow_keys: [String; workflow::COUNT],
        restore: bool,
        persist: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if self.bindings.is_none() {
            let tx = self.commands.clone();
            self.bindings = Some(xdesktop::KeyBindings::new(move |n| {
                let _ = tx.try_send(match n {
                    0 => Command::Capture,
                    1 => Command::Pin(None),
                    2 => Command::Restore,
                    _ => Command::Workflow(workflow::Request::slot(n - 3)),
                });
            })?);
        }
        let combined: [&str; KEY_COUNT] = std::array::from_fn(|i| {
            if i < 3 {
                keys[i].as_str()
            } else {
                flow_keys[i - 3].as_str()
            }
        });
        let optional = std::array::from_fn(|i| {
            let old = if i < 3 {
                &self.keys[i]
            } else {
                &self.flow_keys[i - 3]
            };
            restore || (self.key_errors[i].is_some() && combined[i] == old)
        });
        self.key_errors = self
            .bindings
            .as_mut()
            .unwrap()
            .update(combined, optional, persist)?;
        self.keys = keys;
        self.flow_keys = flow_keys;
        Ok(())
    }
}

fn config_dir() -> PathBuf {
    directories::BaseDirs::new()
        .expect("未找到用户目录")
        .config_dir()
        .join("neko-pix")
}
fn pictures_dir() -> PathBuf {
    directories::UserDirs::new()
        .map(|d| {
            d.picture_dir()
                .map(Path::to_owned)
                .unwrap_or_else(|| d.home_dir().join("Pictures"))
        })
        .unwrap_or_else(config_dir)
        .join("NekoPix")
}
fn copy_image(img: RgbaImage, cx: &mut App) -> Result<()> {
    copy_image_ref(&img, cx)
}
fn copy_image_ref(img: &RgbaImage, cx: &mut App) -> Result<()> {
    let bytes = img.len();
    cx.global_mut::<Core>().clip.set_image(ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: Cow::Borrowed(img.as_raw()),
    })?;
    clipboard_image::copied(bytes);
    cx.global_mut::<Core>().clipboard_version += 1;
    Ok(())
}
fn copy_text(text: String, cx: &mut App) -> Result<()> {
    cx.global_mut::<Core>().clip.set_text(text)?;
    cx.global_mut::<Core>().clipboard_version += 1;
    Ok(())
}
fn read_image(path: &Path) -> Result<RgbaImage> {
    let meta = fs::metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= 512 * 1024 * 1024,
        "图片无效或超过大小限制"
    );
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits.max_image_width = Some(120000);
    limits.max_image_height = Some(120000);
    reader.limits(limits);
    let decoded = reader.decode()?;
    export::check_size(decoded.width(), decoded.height())?;
    Ok(decoded.into_rgba8())
}
fn load_pin(path: Option<PathBuf>, cx: &mut App) -> Result<Document> {
    if let Some(path) = path {
        if !cards::files::is_image(&path) {
            return cards::files::card(&[path]);
        }
        Ok(pin::from_image(&path, read_image(&path)?))
    } else {
        if let Some(img) = clipboard_image::read(cx, 192 * 1024 * 1024)? {
            return Ok(Document::new(img));
        }
        let clip = &mut cx.global_mut::<Core>().clip;
        if let Ok(paths) = clip.get().file_list()
            && !paths.is_empty()
        {
            if paths.len() == 1
                && cards::files::is_image(&paths[0])
                && let Ok(data) = read_image(&paths[0])
            {
                return Ok(pin::from_image(&paths[0], data));
            }
            return cards::files::card(&paths);
        }
        if let Ok(html) = clip.get().html()
            && html.contains('<')
            && let Ok((pixels, plain)) = cards::rich::render(&html)
        {
            let mut doc = Document::new(pixels);
            doc.meta.original = Some(plain.into());
            return Ok(doc);
        }
        let content = clip.get_text().context("剪贴板里没有图片或可贴的文字")?;
        let mut doc = Document::new(cards::render(&content)?);
        doc.meta.original = Some(content.into());
        Ok(doc)
    }
}
fn report(s: impl Into<String>, cx: &mut App) {
    cx.global_mut::<Core>().info = s.into();
    home::open(cx)
}
fn find_window<V: Render + 'static>(cx: &App) -> Option<WindowHandle<V>> {
    cx.windows().into_iter().find_map(|w| w.downcast::<V>())
}
fn command(cmd: Command, cx: &mut App) {
    if matches!(cmd, Command::Quit) && collage::confirm_exit(cx) {
        return;
    }
    if media::intercept(&cmd, cx) {
        return;
    }
    match cmd {
        Command::CanDrag(tx) => {
            let _ = tx.try_send(
                cx.global::<Core>().drag.is_some()
                    && !editor::busy(cx)
                    && find_window::<countdown::Countdown>(cx).is_none(),
            );
        }
        Command::Control(_) => (),
        Command::Record(spec) => media::request(spec, false, cx),
        Command::Recover => media::request(media::Request::studio(), true, cx),
        Command::Show => home::open(cx),
        Command::Background => (),
        Command::Cancel => {
            if !countdown::cancel(cx) {
                workflow::cancel(cx);
            }
        }
        Command::Collage(paths) => collage::start(paths, cx),
        Command::Settings => settings::open(cx),
        Command::Launcher(op) => launcher::run(op, cx),
        Command::Actions => settings::actions(cx),
        Command::Workflow(req) => {
            if let Err(e) = workflow::request(req, cx) {
                report(format!("{e:#}"), cx)
            }
        }
        Command::Formula(source) => formula::open(source, false, cx),
        Command::Quit => cx.quit(),
        Command::RemovedModel(language) => {
            let prefs = cx.global_mut::<prefs::Prefs>();
            if prefs.ocr_lang == language && !language.imported() {
                prefs.ocr_lang = ocr::Language::Mixed;
                cx.refresh_windows();
            }
        }
        Command::Library(pins) => library::open(pins, cx),
        Command::Toggle => pin::session::toggle(cx),
        Command::Release => {
            for w in cx
                .windows()
                .into_iter()
                .filter_map(|w| w.downcast::<pin::Pin>())
            {
                let _ = w.update(cx, |p, win, cx| p.release(win, cx));
            }
        }
        Command::Capture | Command::Custom(_) => {
            if countdown::cancel(cx) && matches!(cmd, Command::Capture) {
                return;
            }
            let mut spec = match cmd {
                Command::Custom(s) => s,
                _ => Capture::default(),
            };
            if spec.repeat {
                spec.initial = cx.global::<history::History>().last_area()
            }
            if spec.preset {
                spec.initial = cx.global::<prefs::Prefs>().preset
            }
            if (spec.preset || spec.repeat) && spec.initial.is_none() {
                return report("暂无可复用的选区，先截图或在尺寸面板中存为预设", cx);
            }
            if editor::busy(cx) {
                return;
            }
            cx.global_mut::<Core>().screenshot_pending = true;
            let palette =
                launcher::suspend(cx) | workflow::hide_feedback(cx) | pin::prepare_capture(cx);
            let library = if let Some(w) = find_window::<library::Library>(cx) {
                let _ = w.update(cx, |_, win, _| win.remove_window());
                true
            } else {
                false
            };
            let hide = if let Some(w) = find_window::<home::Home>(cx) {
                let _ = w.update(cx, |_, win, _| win.remove_window());
                true
            } else {
                false
            };
            if spec.delay > 0 {
                countdown::open(spec, cx)
            } else {
                capture_after_hide(
                    spec,
                    hide || library || palette || spec.joining || spec.gesture,
                    cx,
                )
            }
        }
        Command::Open(paths) => cards::files::open(paths, cx),
        Command::Files(paths) => match cards::files::card(&paths) {
            Ok(doc) => pin::open(doc, None, cx),
            Err(e) => report(format!("{e}"), cx),
        },
        Command::Qr => {
            let content = cx
                .global_mut::<Core>()
                .clip
                .get_text()
                .context("请先复制一段文字");
            match content.and_then(|t| Ok((codes::card(&t)?, t))) {
                Ok((image, text)) => {
                    let mut doc = Document::new(image);
                    doc.meta.original = Some(text.into());
                    pin::open(doc, None, cx)
                }
                Err(e) => report(e.to_string(), cx),
            }
        }
        Command::Pin(path) => match load_pin(path, cx) {
            Ok(doc) => pin::open(doc, None, cx),
            Err(e) => report(format!("{e:#}"), cx),
        },
        Command::Restore => match cx.global_mut::<history::History>().restore() {
            Ok(doc) => pin::open(doc, None, cx),
            Err(e) => report(e.to_string(), cx),
        },
    }
}

fn capture_after_hide(spec: Capture, refresh: bool, cx: &mut App) {
    // X11 UnmapNotify only acknowledges the client. A reparenting WM
    // still has to remove its frame and expose the underlying windows.
    // Esc and a capture hotkey can arrive in the same event burst. In
    // that case the panel is already gone from GPUI but still on X11.
    let core = cx.global::<Core>();
    let elapsed = if refresh {
        Duration::ZERO
    } else {
        core.panel_closed_at.map_or(Duration::MAX, |t| t.elapsed())
    };
    let delay = if elapsed >= Duration::from_millis(140) {
        Duration::ZERO
    } else {
        let settle = if core.desktop.composited() { 140 } else { 48 };
        Duration::from_millis(settle).saturating_sub(elapsed)
    };
    cx.spawn(async move |cx| {
        if !delay.is_zero() {
            cx.background_executor().timer(delay).await;
        }
        cx.update(|cx| {
            let with_cursor = spec.pointer.unwrap_or(cx.global::<prefs::Prefs>().pointer);
            if let Err(e) = editor::open(spec, with_cursor, cx) {
                cx.global_mut::<Core>().screenshot_pending = false;
                if spec.joining {
                    collage::resume(cx)
                }
                report(format!("{e:#}"), cx)
            }
        })
    })
    .detach();
}

fn parse_capture(args: &[String]) -> Result<Capture> {
    let mut spec = Capture::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--delay" => {
                spec.delay = rest.next().context("请输入延时秒数")?.parse()?;
                ensure!(spec.delay <= 60, "延时上限为 60 秒");
            }
            "--cursor" => spec.pointer = Some(true),
            "--no-cursor" => spec.pointer = Some(false),
            "--private" => spec.private = true,
            "--last" => spec.repeat = true,
            "--preset" => spec.preset = true,
            "--screen" => spec.screen = true,
            "--rect" => {
                let ns = rest
                    .next()
                    .context("请提供 x,y,w,h")?
                    .split(',')
                    .map(|v| v.trim().parse::<i32>())
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                ensure!(ns.len() == 4, "选区参数应为 x,y,w,h");
                let r = Rect::new(ns[0], ns[1], ns[2], ns[3]);
                ensure!(r.valid(), "选区超出可用范围");
                spec.initial = Some(r)
            }
            _ => bail!("未知截图参数 {arg}"),
        }
    }
    ensure!(
        [
            spec.repeat,
            spec.preset,
            spec.initial.is_some(),
            spec.screen
        ]
        .iter()
        .filter(|b| **b)
        .count()
            <= 1,
        "请选择一种初始范围"
    );
    Ok(spec)
}

fn parse(args: &[String]) -> Result<Option<Command>> {
    let cmd = match args.first().map(String::as_str).unwrap_or("show") {
        "--help" | "-h" => {
            println!("{HELP}");
            return Ok(None);
        }
        "--version" | "-V" => {
            println!(
                "neko-pix {} ({})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::ARCH
            );
            return Ok(None);
        }
        "show" => Command::Show,
        "record" => return Ok(Some(Command::Record(media::Request::parse(&args[1..])?))),
        "media" => {
            record::runtime::cli(&args[1..])?;
            return Ok(None);
        }
        "recover" => Command::Recover,
        "pause" => Command::Control(media::Control::Pause),
        "resume" => Command::Control(media::Control::Resume),
        "stop" => Command::Control(media::Control::Stop),
        "restart" => Command::Control(media::Control::Restart),
        "discard" => Command::Control(media::Control::Discard),
        "read" | "scan" => {
            ocr::cli(&args[1..], args[0] == "scan")?;
            return Ok(None);
        }
        "desktop" => {
            desktop::cli(&args[1..])?;
            return Ok(None);
        }
        "open" => {
            ensure!((2..=81).contains(&args.len()), "请选择 1 至 80 个本地文件");
            let paths = args[1..]
                .iter()
                .map(fs::canonicalize)
                .collect::<std::io::Result<Vec<_>>>()?;
            return Ok(Some(Command::Open(paths)));
        }
        "models" => {
            ocr::language::cli(&args[1..])?;
            return Ok(None);
        }
        "background" => Command::Background,
        "cancel" => Command::Cancel,
        "settings" => Command::Settings,
        "actions" => Command::Actions,
        "run" => {
            return Ok(Some(Command::Workflow(workflow::Request::parse(
                &args[1..],
            )?)));
        }
        "bar" => {
            return Ok(Some(Command::Launcher(launcher::Action::parse(
                &args[1..],
            )?)));
        }
        "capture" if args.len() <= 1 => Command::Capture,
        "capture" => return parse_capture(&args[1..]).map(|spec| Some(Command::Custom(spec))),
        "pick-color" => Command::Custom(Capture::color_picker()),
        "restore" => Command::Restore,
        "files" | "pin" if args.len() > 2 || (args[0] == "files" && args.len() == 2) => {
            let files = args[1..]
                .iter()
                .map(fs::canonicalize)
                .collect::<std::io::Result<Vec<_>>>()?;
            ensure!(files.len() <= 80, "一次最多 80 个文件");
            return Ok(Some(Command::Files(files)));
        }
        "collage" => {
            ensure!(args.len() <= 33, "最多可添加 32 张图片");
            let paths = args[1..]
                .iter()
                .map(fs::canonicalize)
                .collect::<std::io::Result<Vec<_>>>()?;
            return Ok(Some(Command::Collage(paths)));
        }
        "formula" if args.len() == 4 && args[2] == "--out" => {
            formula::file(&args[1], &args[3])?;
            return Ok(None);
        }
        "formula" if args.len() <= 2 => {
            ensure!(args.get(1).is_none_or(|s| s.len() <= 8192), "公式过长");
            return Ok(Some(Command::Formula(args.get(1).cloned())));
        }
        "qr" => Command::Qr,
        "pin" => Command::Pin(args.get(1).map(fs::canonicalize).transpose()?),
        "release" => Command::Release,
        "history" => Command::Library(false),
        "pins" => Command::Library(true),
        "toggle" => Command::Toggle,
        "quit" => Command::Quit,
        _ => bail!("{HELP}"),
    };
    ensure!(
        args.len() <= if matches!(cmd, Command::Pin(_)) { 2 } else { 1 },
        "{HELP}"
    );
    Ok(Some(cmd))
}

const IPC_LIMIT: usize = 192 * 1024;
// Keep all IPC inside a private, per-user directory. Commands carry no pixels.
fn primary(cmd: &Command) -> Result<Option<UnixDatagram>> {
    let base = directories::BaseDirs::new().context("未找到运行目录")?;
    let directory = base
        .runtime_dir()
        .unwrap_or(base.cache_dir())
        .join("neko-pix");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    ensure!(fs::symlink_metadata(&directory)?.is_dir(), "无效的运行目录");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    let display = std::env::var("DISPLAY").context("需要 X11 桌面和 DISPLAY")?;
    let path = directory.join(format!("x-{}.sock", display.replace('/', "_")));
    // Serialize startup, including cleanup of stale sockets after an exit.
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    let socket = UnixDatagram::unbound()?;
    match socket.connect(&path) {
        Ok(()) => {
            let bytes = serde_json::to_vec(cmd)?;
            ensure!(bytes.len() <= IPC_LIMIT, "参数过长，请分批提交文件");
            ensure!(socket.send(&bytes)? == bytes.len(), "后台命令发送不完整");
            return Ok(None);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            use std::os::unix::fs::FileTypeExt;
            ensure!(
                fs::symlink_metadata(&path)?.file_type().is_socket(),
                "命令通道被其他文件占用"
            );
            fs::remove_file(&path)?;
        }
        Err(e) => return Err(e.into()),
    }
    if matches!(
        cmd,
        Command::Quit
            | Command::Release
            | Command::Toggle
            | Command::Cancel
            | Command::Control(_)
            | Command::RemovedModel(_)
    ) {
        return Ok(None);
    }

    Ok(Some(UnixDatagram::bind(path)?))
}

// Debounce bursts of screenshot/pin windows. Dropping the task cancels
// the pending trim, and the UI thread never walks allocator arenas itself.
#[cfg(target_env = "gnu")]
fn reclaim_after_idle(cx: &mut App) {
    let pause = cx.background_executor().timer(Duration::from_millis(480));
    let task = cx.spawn(async move |cx| {
        pause.await;
        while let Some(job) = cx.update(|cx| {
            if cx.windows().is_empty() {
                cx.global::<history::History>().compact_candidate()
            } else {
                None
            }
        }) {
            let (image, bytes) = cx
                .background_executor()
                .spawn(async move { job.run() })
                .await;
            cx.update(|cx| cx.global_mut::<history::History>().compact(&image, bytes));
        }
        cx.background_executor()
            .spawn(async move {
                // SAFETY: glibc only releases free allocator pages and is thread-safe.
                unsafe {
                    libc::malloc_trim(0);
                }
            })
            .await;
    });
    cx.global_mut::<Core>().release_pages = Some(task);
}

struct Diagnostics;
impl log::Log for Diagnostics {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::max_level()
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{} {}  {}", record.level(), record.target(), record.args())
        }
    }
    fn flush(&self) {}
}
fn main() -> Result<()> {
    let _ = log::set_logger(&Diagnostics);
    log::set_max_level(if std::env::var_os("NEKOPIX_DEBUG").is_some() {
        log::LevelFilter::Info
    } else {
        log::LevelFilter::Warn
    });
    let args = std::env::args_os()
        .skip(1)
        .map(|s| {
            s.into_string()
                .map_err(|_| anyhow::anyhow!("路径或参数不是有效的 UTF-8"))
        })
        .collect::<Result<Vec<_>>>()?;
    let Some(first) = parse(&args)? else {
        return Ok(());
    };
    let Some(listener) = primary(&first)? else {
        return Ok(());
    };
    // Large, short-lived screenshot and renderer buffers should not raise
    // glibc's adaptive heap threshold for the rest of this desktop session.
    // Preserve explicit allocator tuning by the user or distribution.
    #[cfg(target_env = "gnu")]
    if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_none()
        && std::env::var_os("GLIBC_TUNABLES").is_none()
    {
        // SAFETY: a supported process-local glibc option before worker startup.
        unsafe {
            libc::mallopt(libc::M_MMAP_THRESHOLD, 1024 * 1024);
        }
    }
    let desktop = xdesktop::Desktop::open()?;
    let clip = Clipboard::new()?;
    let (tx, rx) = async_channel::bounded(24);
    tray::start(tx.clone());
    let bus = tx.clone();
    std::thread::spawn(move || {
        let mut buf = vec![0; IPC_LIMIT + 1];
        while let Ok(n) = listener.recv(&mut buf) {
            if n <= IPC_LIMIT
                && let Ok(cmd) = serde_json::from_slice::<Command>(&buf[..n])
                && bus.send_blocking(cmd).is_err()
            {
                break;
            }
        }
    });
    gpui_platform::application()
        .with_assets(ui::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            input::init(cx);
            let fonts = cx.text_system().all_font_names();
            let font = [
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "WenQuanYi Micro Hei",
                "DejaVu Sans",
            ]
            .into_iter()
            .find(|f| fonts.iter().any(|n| n == f))
            .unwrap_or(".SystemUIFont");
            let mut core = Core {
                desktop,
                clip,
                clipboard_version: 0,
                keys: DEFAULT_KEYS.map(String::from),
                bindings: None,
                key_errors: Default::default(),
                drag: None,
                flow_keys: Default::default(),
                commands: tx,
                font: font.into(),
                info: String::new(),
                screenshot_pending: false,
                panel_closed_at: None,
                #[cfg(target_env = "gnu")]
                release_pages: None,
            };
            let keys = fs::read(config_dir().join("settings.json"))
                .ok()
                .and_then(|v| serde_json::from_slice::<Settings>(&v).ok())
                .map(|s| s.keys)
                .unwrap_or_else(|| core.keys.clone());
            core.keys = keys.clone();
            let mut preferences = prefs::Prefs::load().unwrap_or_else(|e| {
                core.info = format!("读取偏好失败  {e}");
                prefs::Prefs::default()
            });
            core.flow_keys = workflow::keys(&preferences.profiles);
            if let Err(e) = core.bind(keys, core.flow_keys.clone(), true, || Ok(())) {
                core.info = format!("{e}，请检查快捷键")
            }
            if preferences.drag_to_capture {
                match xdesktop::drag::bind(core.commands.clone()) {
                    Ok(guard) => core.drag = Some(guard),
                    Err(e) => {
                        preferences.drag_to_capture = false;
                        core.info = format!("{e}，已停用全局拖选");
                    }
                }
            }
            cx.set_global(history::History::init(&preferences));
            ui::set_theme(preferences.theme, cx);
            cx.set_global(preferences);
            cx.set_global(core);
            #[cfg(target_env = "gnu")]
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    reclaim_after_idle(cx)
                }
            })
            .detach();
            pin::session::init(cx);
            cx.spawn(async move |cx| {
                while let Ok(cmd) = rx.recv().await {
                    cx.update(|cx| command(cmd, cx));
                }
            })
            .detach();
            command(first, cx);
            if cx.global::<prefs::Prefs>().launcher.enabled {
                launcher::sync(cx);
            }
        });
    Ok(())
}
