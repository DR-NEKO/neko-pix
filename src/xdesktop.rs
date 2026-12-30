//! X11 desktop capture and passive key grabs. All geometry is in root pixels.
pub mod drag;
pub mod first_frame;
pub mod hints;
pub mod layout;
pub mod live;
pub mod paste;
mod targets;
use anyhow::{Context, Result, bail, ensure};
use image::RgbaImage;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
pub(crate) use targets::HitRegions;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    Atoms: AtomCookies {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        CLIPBOARD,
        _NET_WM_NAME,
        _NET_WM_WINDOW_TYPE_DOCK,
        WM_STATE,
        _NET_WORKAREA,
        _NET_CURRENT_DESKTOP,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_OPACITY,
        _GTK_FRAME_EXTENTS,
    }
}

fn connect() -> Result<(RustConnection, usize)> {
    ensure!(
        std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland")
            && std::env::var_os("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty()),
        "当前为 Wayland 会话，请选择 Ubuntu on Xorg 登录后重试"
    );
    let (conn, screen) = x11rb::connect(None).context("无法连接 X11 桌面")?;
    ensure!(
        !conn.query_extension(b"XWAYLAND")?.reply()?.present,
        "XWayland 无法捕获完整桌面，请使用原生 X11 会话"
    );
    Ok((conn, screen))
}

pub struct Desktop {
    conn: Arc<RustConnection>,
    screen: usize,
    atoms: Atoms,
}

type WindowRect = (Window, crate::document::Rect);

impl Desktop {
    pub fn open() -> Result<Self> {
        let (conn, screen) = connect()?;
        let atoms = Atoms::new(&conn)?.reply()?;
        Ok(Self {
            conn: Arc::new(conn),
            screen,
            atoms,
        })
    }

    fn root(&self) -> Window {
        self.conn.setup().roots[self.screen].root
    }

    pub fn grab(&self) -> Result<RgbaImage> {
        let root = self.root();
        // Setup dimensions can be stale after a RandR mode change.
        let geom = self.conn.get_geometry(root)?.reply()?;
        self.grab_area(crate::document::Rect::new(
            0,
            0,
            geom.width.into(),
            geom.height.into(),
        ))
    }

    pub fn grab_area(&self, area: crate::document::Rect) -> Result<RgbaImage> {
        let root = self.root();
        let frame = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                root,
                area.x.try_into()?,
                area.y.try_into()?,
                area.w.try_into()?,
                area.h.try_into()?,
                u32::MAX,
            )?
            .reply()
            .context("读取桌面失败，请检查显示器配置")?;
        self.decode(area, frame.visual, frame)
    }
    fn decode(
        &self,
        area: crate::document::Rect,
        visual_id: Visualid,
        mut frame: GetImageReply,
    ) -> Result<RgbaImage> {
        let setup = self.conn.setup();
        let visual = setup.roots[self.screen]
            .allowed_depths
            .iter()
            .flat_map(|depth| &depth.visuals)
            .find(|v| v.visual_id == visual_id)
            .context("无法确定桌面像素格式")?;
        let format = setup
            .pixmap_formats
            .iter()
            .find(|f| f.depth == frame.depth)
            .context("无法确定桌面位深")?;
        let (w, h) = (area.w as u32, area.h as u32);
        let masks = [visual.red_mask, visual.green_mask, visual.blue_mask];
        let lsb = setup.image_byte_order == ImageOrder::LSB_FIRST;
        if lsb && format.bits_per_pixel == 32 && masks == [0xff0000, 0xff00, 0xff] {
            // Reuse the X reply allocation for the common BGRX desktop format.
            for pixel in frame.data.as_chunks_mut::<4>().0 {
                *pixel = crate::ui::swap_red_blue(*pixel);
                pixel[3] = 255;
            }
            return RgbaImage::from_raw(w, h, frame.data).context("截图像素不完整");
        }
        ensure!(
            matches!(format.bits_per_pixel, 16 | 24 | 32) && !masks.contains(&0),
            "暂不支持当前 X11 像素格式"
        );
        let bytes = usize::from(format.bits_per_pixel) / 8;
        let pad = usize::from(format.scanline_pad) / 8;
        ensure!(pad != 0, "X11 扫描行对齐参数无效");
        let stride = (w as usize * bytes).div_ceil(pad) * pad;
        ensure!(frame.data.len() >= stride * h as usize, "截图像素不完整");
        Ok(RgbaImage::from_fn(w, h, |x, y| {
            let start = y as usize * stride + x as usize * bytes;
            let mut word = 0u32;
            for (i, &byte) in frame.data[start..start + bytes].iter().enumerate() {
                let shift = if lsb { i } else { bytes - 1 - i };
                word |= u32::from(byte) << (8 * shift);
            }
            let [r, g, b] = masks.map(|mask| {
                let shift = mask.trailing_zeros();
                (((word & mask) >> shift) * 255 / (mask >> shift)) as u8
            });
            image::Rgba([r, g, b, 255])
        }))
    }

    fn property(&self, id: Window, atom: Atom, kind: AtomEnum) -> Option<u32> {
        let prop = self
            .conn
            .get_property(false, id, atom, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        prop.value32()?.next()
    }

    fn is_ours(&self, id: Window) -> bool {
        self.owned_by_us(
            id,
            self.property(id, self.atoms._NET_WM_PID, AtomEnum::CARDINAL),
        )
    }
    fn owned_by_us(&self, id: Window, owner: Option<u32>) -> bool {
        let ours = Some(std::process::id());
        if let Some(owner) = owner {
            return Some(owner) == ours;
        }
        // Reparenting window managers often put the client inside a frame.
        let Ok(request) = self.conn.query_tree(id) else {
            return false;
        };
        let Ok(tree) = request.reply() else {
            return false;
        };
        // Some WMs attach a separate child for every frame decoration.
        // Queue bounded batches instead of waiting for each property.
        tree.children.chunks(128).any(|children| {
            let pending: Vec<_> = children
                .iter()
                .filter_map(|&child| {
                    self.conn
                        .get_property(
                            false,
                            child,
                            self.atoms._NET_WM_PID,
                            AtomEnum::CARDINAL,
                            0,
                            1,
                        )
                        .ok()
                })
                .collect();
            pending
                .into_iter()
                .any(|c| c.reply().ok().and_then(|p| p.value32()?.next()) == ours)
        })
    }

    fn visible_windows(&self) -> Vec<WindowRect> {
        let Some(tree) = self
            .conn
            .query_tree(self.root())
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            return Vec::new();
        };
        // QueryTree returns bottom to top. Ignore windows that disappeared
        // between the tree snapshot and our attribute or geometry requests.
        // Pipeline queries so that a long list of hidden windows doesn't
        // cost a synchronous X11 round trip per window on every hotkey.
        let pending: Vec<_> = tree
            .children
            .into_iter()
            .rev()
            .filter_map(|id| Some((id, self.conn.get_window_attributes(id).ok()?)))
            .collect();
        let visible: Vec<_> = pending
            .into_iter()
            .filter_map(|(id, request)| {
                let attrs = request.reply().ok()?;
                if attrs.map_state != MapState::VIEWABLE || attrs.class == WindowClass::INPUT_ONLY {
                    return None;
                }
                Some((
                    id,
                    self.conn.get_geometry(id).ok()?,
                    self.conn
                        .get_property(
                            false,
                            id,
                            self.atoms._NET_WM_WINDOW_OPACITY,
                            AtomEnum::CARDINAL,
                            0,
                            1,
                        )
                        .ok()?,
                    self.conn
                        .get_property(false, id, self.atoms._NET_WM_PID, AtomEnum::CARDINAL, 0, 1)
                        .ok()?,
                    self.conn
                        .get_property(
                            false,
                            id,
                            self.atoms._NET_WM_WINDOW_TYPE,
                            AtomEnum::ATOM,
                            0,
                            1,
                        )
                        .ok()?,
                ))
            })
            .collect();
        visible
            .into_iter()
            .filter_map(|(id, geometry, opacity, pid, kind)| {
                let g = geometry.reply().ok()?;
                let kind = kind.reply().ok().and_then(|p| p.value32()?.next());
                if g.width <= 1
                    || g.height <= 1
                    || kind == Some(self.atoms._NET_WM_WINDOW_TYPE_DESKTOP)
                    || opacity.reply().ok().and_then(|p| p.value32()?.next()) == Some(0)
                    || self.owned_by_us(id, pid.reply().ok().and_then(|p| p.value32()?.next()))
                {
                    return None;
                }
                let border = 2 * i32::from(g.border_width);
                Some((
                    id,
                    crate::document::Rect::new(
                        g.x.into(),
                        g.y.into(),
                        i32::from(g.width) + border,
                        i32::from(g.height) + border,
                    ),
                ))
            })
            .collect()
    }

    /// Return the reparenting frame containing a focused widget.
    fn frame(&self, mut win: Window) -> Result<Window> {
        for _ in 0..64 {
            let parent = self.conn.query_tree(win)?.reply()?.parent;
            if parent == self.root() {
                return Ok(win);
            }
            win = parent;
        }
        bail!("无法验证窗口焦点")
    }

    /// Fail closed. The direction is the *only* synthetic event: never move
    /// the pointer, click a window, take focus or follow a newly exposed client.
    pub fn scroll_guard(
        &self,
        target: Window,
        area: crate::document::Rect,
        wheel: Option<bool>,
    ) -> Result<()> {
        use crate::document::Rect;
        use x11rb::protocol::xtest::ConnectionExt as _;
        let root = self.root();
        let focus = self.conn.get_input_focus()?.reply()?.focus;
        let focus = if focus == root || focus == 1 {
            self.property(root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)
                .context("请先激活目标窗口")?
        } else {
            focus
        };
        ensure!(
            focus > 1 && self.frame(focus)? == target,
            "目标窗口失去焦点"
        );
        let mut visible = false;
        for id in self
            .conn
            .query_tree(root)?
            .reply()?
            .children
            .into_iter()
            .rev()
        {
            let attrs = self.conn.get_window_attributes(id)?.reply()?;
            if attrs.map_state != MapState::VIEWABLE || attrs.class == WindowClass::INPUT_ONLY {
                continue;
            }
            let g = self.conn.get_geometry(id)?.reply()?;
            let border = 2 * i32::from(g.border_width);
            let bounds = Rect::new(
                g.x.into(),
                g.y.into(),
                i32::from(g.width) + border,
                i32::from(g.height) + border,
            );
            if id == target {
                visible = area.intersect(bounds) == Some(area);
                break;
            }
            ensure!(area.intersect(bounds).is_none(), "选区被其他窗口遮挡");
        }
        ensure!(visible, "目标窗口已移动或关闭");
        let p = self.conn.query_pointer(root)?.reply()?;
        ensure!(
            p.same_screen && p.child == target && area.contains((p.root_x.into(), p.root_y.into())),
            "鼠标已离开选区"
        );
        ensure!(
            u16::from(p.mask) & !u16::from(KeyButMask::LOCK | KeyButMask::MOD2) == 0,
            "请松开按键或鼠标按钮"
        );
        if let Some(horizontal) = wheel {
            let button = if horizontal { 7 } else { 5 };
            let press = self
                .conn
                .xtest_fake_input(BUTTON_PRESS_EVENT, button, 0, root, 0, 0, 0)?;
            let release =
                self.conn
                    .xtest_fake_input(BUTTON_RELEASE_EVENT, button, 0, root, 0, 0, 0)?;
            self.conn.flush()?;
            press.check()?;
            release.check()?;
        }
        Ok(())
    }
    pub fn above(&self, window: u32, on: bool) {
        let event = ClientMessageEvent::new(
            32,
            window,
            self.atoms._NET_WM_STATE,
            [u32::from(on), self.atoms._NET_WM_STATE_ABOVE, 0, 1, 0],
        );
        let mask = EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT;
        let _ = self.conn.send_event(false, self.root(), mask, event);
        if on {
            let _ = self.conn.configure_window(
                window,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
        }
        let _ = self.conn.flush();
    }

    pub fn passthrough(&self, window: u32, on: bool) -> Result<()> {
        let version = self.conn.shape_query_version()?.reply()?;
        ensure!(
            (version.major_version, version.minor_version) >= (1, 1),
            "当前 X11 桌面不支持输入穿透"
        );
        if on {
            self.conn
                .shape_rectangles(
                    SO::SET,
                    SK::INPUT,
                    ClipOrdering::UNSORTED,
                    window,
                    0,
                    0,
                    &[],
                )?
                .check()?;
        } else {
            self.conn
                .shape_mask(SO::SET, SK::INPUT, window, 0, 0, x11rb::NONE)?
                .check()?;
        }
        Ok(())
    }

    pub fn position(&self, window: u32, x: i32, y: i32, w: u32, h: u32) {
        let geometry = ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .width(w.max(1))
            .height(h.max(1));
        let _ = self.conn.configure_window(window, &geometry);
        let _ = self.conn.flush();
    }
}

fn key_symbol(name: &str) -> Result<u32> {
    let code = match name {
        "print" | "printscreen" => 0xff61,
        "pause" => 0xff13,
        "space" => 0x20,
        "tab" => 0xff09,
        "enter" | "return" => 0xff0d,
        "esc" | "escape" => 0xff1b,
        "home" => 0xff50,
        "end" => 0xff57,
        "insert" => 0xff63,
        "delete" => 0xffff,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        key if key.len() == 1 && key.is_ascii() => u32::from(key.as_bytes()[0]),
        key if key.starts_with('f') => {
            let number: u32 = key[1..].parse().context("功能键编号无效")?;
            ensure!((1..=35).contains(&number), "功能键编号无效");
            0xffbd + number
        }
        _ => bail!("无法识别按键 {name}"),
    };
    Ok(code)
}

struct Keymap {
    first: Keycode,
    symbols: GetKeyboardMappingReply,
    locks: u16,
    alt: u16,
    meta: u16,
}

impl Keymap {
    fn read(conn: &RustConnection) -> Result<Self> {
        let first = conn.setup().min_keycode;
        let count = conn.setup().max_keycode - first + 1;
        let symbols = conn.get_keyboard_mapping(first, count)?.reply()?;
        let width = usize::from(symbols.keysyms_per_keycode);
        ensure!(width != 0, "X11 键盘映射为空");
        let mut map = Self {
            first,
            symbols,
            locks: 2,
            alt: 8,
            meta: 64,
        };
        let modifiers = conn.get_modifier_mapping()?.reply()?;
        let per_mod = modifiers.keycodes.len() / 8;
        if per_mod != 0 {
            for (slot, codes) in modifiers.keycodes.chunks_exact(per_mod).enumerate() {
                let mask = 1u16 << slot;
                for &code in codes.iter().filter(|&&c| c >= first) {
                    let i = usize::from(code - first) * width;
                    match map.symbols.keysyms.get(i).copied() {
                        Some(0xffe5 | 0xff7f | 0xff14) => map.locks |= mask, // Caps / Num / Scroll
                        Some(0xffe9) => map.alt = mask,
                        Some(0xffeb) => map.meta = mask,
                        _ => {}
                    }
                }
            }
        }
        Ok(map)
    }

    fn parse(&self, sequence: &str) -> Result<(Keycode, u16)> {
        let text = sequence.trim().to_ascii_lowercase();
        let mut parts = text.split(['-', '+']).map(str::trim);
        let symbol = key_symbol(parts.next_back().context("未设置按键")?)?;
        let mut mods = 0u16;
        for component in parts {
            mods |= match component {
                "ctrl" | "control" => 4,
                "shift" => 1,
                "alt" => self.alt,
                "super" | "meta" | "win" => self.meta,
                _ => bail!("无法识别修饰键 {component}"),
            };
        }
        ensure!(
            mods & !1 != 0 || matches!(symbol, 0xff61 | 0xff13 | 0xffbe..=0xffe0),
            "请加入 Ctrl、Alt 或 Super，功能键、Print、Pause 可单独使用"
        );
        let width = usize::from(self.symbols.keysyms_per_keycode);
        for (i, symbols) in self.symbols.keysyms.chunks_exact(width).enumerate() {
            if symbols[0] == symbol || symbols.get(1) == Some(&symbol) {
                if symbols[0] != symbol {
                    mods |= 1;
                }
                return Ok((self.first + i as u8, mods));
            }
        }
        bail!("当前键盘没有对应按键")
    }
}

/// Dropping this guard wakes the event thread and releases the passive grabs.
pub struct Hotkeys {
    conn: Arc<RustConnection>,
    wake: Window,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        let _ = self.conn.destroy_window(self.wake);
        let _ = self.conn.flush();
        if let Some(worker) = self.worker.take()
            && worker.thread().id() != thread::current().id()
        {
            let _ = worker.join();
        }
    }
}

/// The listener survives a settings change. Key grabs common to both
/// configurations stay owned throughout, even when actions swap keys.
type Grabs = std::collections::HashMap<(Keycode, u16), usize>;
pub struct KeyBindings {
    listener: Hotkeys,
    root: Window,
    active: Arc<std::sync::Mutex<Grabs>>,
}
impl KeyBindings {
    pub fn new(callback: impl Fn(usize) + Send + 'static) -> Result<Self> {
        let (conn, screen) = connect()?;
        let root = conn.setup().roots[screen].root;
        let active = Arc::new(std::sync::Mutex::new(Grabs::new()));
        let dispatch = Arc::clone(&active);
        let mut last_release = None;
        let listener = listener(conn, root, "neko-pix-hotkeys", move |event, _| {
            match event {
                Event::KeyRelease(e) => last_release = Some((e.detail, e.time)),
                Event::KeyPress(e) => {
                    // Auto-repeat pairs a release and press with one timestamp.
                    if last_release.take() == Some((e.detail, e.time)) {
                        return Ok(());
                    }
                    let key = (e.detail, u16::from(e.state) & 0xff);
                    let index = dispatch.lock().unwrap().get(&key).copied();
                    if let Some(index) = index {
                        callback(index);
                    }
                }
                _ => {}
            }
            Ok(())
        })?;
        Ok(Self {
            listener,
            root,
            active,
        })
    }

    /// Each shortcut is atomic across all lock states. Startup can skip
    /// unavailable shortcuts, but a newly configured shortcut is required.
    pub fn update<const N: usize>(
        &mut self,
        bindings: [&str; N],
        optional: [bool; N],
        persist: impl FnOnce() -> Result<()>,
    ) -> Result<[Option<String>; N]> {
        let conn = &self.listener.conn;
        let map = Keymap::read(conn)?;
        let mut active = self.active.lock().unwrap();
        let mut next = Grabs::new();
        let mut added = Vec::new();
        let release = |(code, state): (Keycode, u16)| {
            if let Ok(cookie) = conn.ungrab_key(code, self.root, ModMask::from(state)) {
                cookie.ignore_error();
            }
        };
        let mut errors = std::array::from_fn(|_| None);
        let staged = (|| {
            for (index, text) in bindings.into_iter().enumerate() {
                if text.trim().is_empty() {
                    continue;
                }
                let at = added.len();
                let result = (|| -> Result<()> {
                    let (code, mods) = map
                        .parse(text)
                        .with_context(|| format!("快捷键 {text} 无效"))?;
                    let mut variants = Vec::new();
                    let mut extra = map.locks;
                    loop {
                        let key = (code, mods | extra);
                        ensure!(!next.contains_key(&key), "快捷键 {text} 重复");
                        if !active.contains_key(&key) {
                            conn.grab_key(
                                false,
                                self.root,
                                ModMask::from(key.1),
                                code,
                                GrabMode::ASYNC,
                                GrabMode::ASYNC,
                            )?
                            .check()
                            .with_context(|| format!("快捷键 {text} 被占用或无法注册"))?;
                            added.push(key);
                        }
                        variants.push((key, index));
                        if extra == 0 {
                            break;
                        }
                        extra = (extra - 1) & map.locks;
                    }
                    next.extend(variants);
                    Ok(())
                })();
                if let Err(err) = result {
                    if !optional[index] {
                        return Err(err);
                    }
                    added.drain(at..).for_each(release);
                    errors[index] = Some(err.to_string());
                }
            }
            persist()
        })();
        if let Err(err) = staged {
            added.into_iter().for_each(release);
            let _ = conn.flush();
            return Err(err);
        }
        for key in active.keys().filter(|key| !next.contains_key(key)) {
            release(*key);
        }
        *active = next;
        conn.flush()?;
        Ok(errors)
    }
}

/// Temporary shortcuts (recording controls) require the complete set.
pub fn hotkeys<const N: usize>(
    bindings: [String; N],
    callback: impl Fn(usize) + Send + 'static,
) -> Result<Hotkeys> {
    let mut keys = KeyBindings::new(callback)?;
    keys.update(bindings.each_ref().map(String::as_str), [false; N], || {
        Ok(())
    })?;
    Ok(keys.listener)
}
fn listener(
    conn: RustConnection,
    root: Window,
    name: &str,
    mut handle: impl FnMut(Event, &RustConnection) -> Result<()> + Send + 'static,
) -> Result<Hotkeys> {
    // An unmapped, input-only window lets Drop wake wait_for_event without
    // periodic polling while the desktop tool is idle.
    let wake = conn.generate_id()?;
    conn.create_window(
        0,
        wake,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
    )?
    .check()?;
    let conn = Arc::new(conn);
    let events = Arc::clone(&conn);
    let worker = thread::Builder::new().name(name.into()).spawn(move || {
        while let Ok(event) = events.wait_for_event() {
            if matches!(event,Event::DestroyNotify(e) if e.window==wake) {
                break;
            }
            if let Err(e) = handle(event, &events) {
                log::warn!("X11 输入操作失败  {e}");
            }
        }
    })?;
    Ok(Hotkeys {
        conn,
        wake,
        worker: Some(worker),
    })
}

impl Desktop {
    // Override-redirect screenshot windows don't get keyboard focus from the WM.
    pub fn focused(&self) -> Option<u32> {
        self.conn
            .get_input_focus()
            .ok()?
            .reply()
            .ok()
            .map(|r| r.focus)
    }
    pub fn focus(&self, id: u32) {
        let _ = self
            .conn
            .set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME);
        let _ = self.conn.flush();
    }
    pub fn pointer(&self) -> (i32, i32) {
        self.conn
            .query_pointer(self.root())
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|p| (p.root_x.into(), p.root_y.into()))
            .unwrap_or_default()
    }
    pub fn size(&self) -> (i32, i32) {
        self.conn
            .get_geometry(self.root())
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|g| (g.width.into(), g.height.into()))
            .unwrap_or((1280, 720))
    }
    pub fn opacity(&self, id: u32, percent: u32) {
        use x11rb::wrapper::ConnectionExt as _;
        if let Ok(cookie) = self.conn.intern_atom(false, b"_NET_WM_WINDOW_OPACITY")
            && let Ok(atom) = cookie.reply()
        {
            let value = (u64::from(u32::MAX) * u64::from(percent.min(100)) / 100) as u32;
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                id,
                atom.atom,
                AtomEnum::CARDINAL,
                &[value],
            );
            let _ = self.conn.flush();
        }
    }
}

impl Desktop {
    // A small input island remains clickable, so the pin is recoverable even
    // when GNOME owns the requested global shortcut.
    pub fn pass_except_handle(&self, id: u32, w: u16, h: u16) -> Result<()> {
        self.conn
            .shape_rectangles(
                SO::SET,
                SK::INPUT,
                ClipOrdering::UNSORTED,
                id,
                0,
                0,
                &[Rectangle {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                }],
            )?
            .check()?;
        Ok(())
    }
    pub fn undecorate(&self, id: u32) {
        use x11rb::wrapper::ConnectionExt as _;
        if let Ok(cookie) = self.conn.intern_atom(false, b"_MOTIF_WM_HINTS")
            && let Ok(atom) = cookie.reply()
        {
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                id,
                atom.atom,
                atom.atom,
                &[2u32, 0, 0, 0, 0],
            );
            let _ = self.conn.flush();
        }
    }
}

impl Desktop {
    /// Respect panels and docks, then choose the monitor under the pointer.
    pub fn work_area(&self) -> crate::document::Rect {
        self.work_area_at(self.pointer())
    }
    pub fn work_area_at(&self, cursor: (i32, i32)) -> crate::document::Rect {
        use crate::document::Rect;
        let (w, h) = self.size();
        let root = Rect::new(0, 0, w, h);
        let monitor = self
            .monitors()
            .into_iter()
            .find(|m| m.contains(cursor))
            .and_then(|m| m.intersect(root))
            .unwrap_or(root);
        let property = |atom, offset, n| {
            self.conn
                .get_property(false, self.root(), atom, AtomEnum::CARDINAL, offset, n)
                .ok()?
                .reply()
                .ok()?
                .value32()
                .map(|it| it.collect::<Vec<_>>())
        };
        let area = || {
            let index = *property(self.atoms._NET_CURRENT_DESKTOP, 0, 1)?.first()?;
            let bounds = property(self.atoms._NET_WORKAREA, index.checked_mul(4)?, 4)?;
            let [x, y, w, h] = bounds.as_slice() else {
                return None;
            };
            let rect = Rect::new(*x as i32, *y as i32, *w as i32, *h as i32);
            if !rect.valid() {
                return None;
            }
            monitor.intersect(rect)
        };
        area().filter(|a| a.w > 200 && a.h > 200).unwrap_or(monitor)
    }

    /// XRandR outputs share the root's native pixel coordinate space.
    pub fn monitors(&self) -> Vec<crate::document::Rect> {
        self.layout().rectangles().collect()
    }

    /// Query the original top-level window directly. Querying the root here
    /// would find our own capture overlay. Single-surface toolkits may expose
    /// no children; edge-based selection is still available for those.
    pub fn child_bounds(&self, mut window: Window, p: (i32, i32)) -> Vec<crate::document::Rect> {
        use crate::document::Rect;
        let mut rects = Vec::new();
        let (Ok(x), Ok(y)) = (i16::try_from(p.0), i16::try_from(p.1)) else {
            return rects;
        };
        for _ in 0..16 {
            let Some(info) = self
                .conn
                .translate_coordinates(self.root(), window, x, y)
                .ok()
                .and_then(|c| c.reply().ok())
            else {
                break;
            };
            let Some(dim) = self
                .conn
                .get_geometry(window)
                .ok()
                .and_then(|c| c.reply().ok())
            else {
                break;
            };
            let r = Rect::new(
                p.0 - i32::from(info.dst_x),
                p.1 - i32::from(info.dst_y),
                dim.width.into(),
                dim.height.into(),
            );
            if r.w >= 8 && r.h >= 8 && r.contains(p) && rects.last() != Some(&r) {
                rects.push(r)
            }
            if info.child == 0 || info.child == window {
                break;
            }
            window = info.child;
        }
        rects
    }

    pub fn screenshot(&self, with_cursor: bool) -> Result<RgbaImage> {
        use x11rb::protocol::xfixes::ConnectionExt as _;
        if !with_cursor {
            return self.grab();
        }
        self.conn
            .xfixes_query_version(5, 0)?
            .reply()
            .context("当前 X11 服务不支持读取光标")?;
        let cursor = self.conn.xfixes_get_cursor_image()?;
        let mut img = self.grab()?;
        let c = cursor.reply().context("无法读取光标图像")?;
        let x = i32::from(c.x) - i32::from(c.xhot);
        let y = i32::from(c.y) - i32::from(c.yhot);
        if c.width > 0 {
            for (j, row) in c.cursor_image.chunks(c.width as usize).enumerate() {
                for (i, argb) in row.iter().enumerate() {
                    let [a, r, g, b] = argb.to_be_bytes();
                    if a == 0 {
                        continue;
                    }
                    if let Some(p) =
                        img.get_pixel_mut_checked((x + i as i32) as u32, (y + j as i32) as u32)
                    {
                        // XFixes uses premultiplied ARGB.
                        for (dst, src) in p.0[..3].iter_mut().zip([r, g, b]) {
                            *dst = src.saturating_add(
                                ((u16::from(*dst) * u16::from(255 - a) + 127) / 255) as u8,
                            )
                        }
                    }
                }
            }
        }
        Ok(img)
    }
}

impl Desktop {
    pub fn bounds(&self, id: u32) -> Option<crate::document::Rect> {
        let dims = self.conn.get_geometry(id).ok()?.reply().ok()?;
        let p = self
            .conn
            .translate_coordinates(id, self.root(), 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some(crate::document::Rect::new(
            p.dst_x.into(),
            p.dst_y.into(),
            dims.width.into(),
            dims.height.into(),
        ))
    }
    pub fn visible(&self, id: u32, visible: bool) -> Result<()> {
        if visible {
            self.conn.map_window(id)?.check()?
        } else {
            self.conn.unmap_window(id)?.check()?
        }
        self.conn.flush()?;
        Ok(())
    }
}

impl Desktop {
    pub fn composited(&self) -> bool {
        let key = format!("_NET_WM_CM_S{}", self.screen);
        self.conn
            .intern_atom(true, key.as_bytes())
            .ok()
            .and_then(|r| r.reply().ok())
            .filter(|r| r.atom != x11rb::NONE)
            .and_then(|a| self.conn.get_selection_owner(a.atom).ok()?.reply().ok())
            .is_some_and(|r| r.owner != x11rb::NONE)
    }
    pub fn outline(&self, id: u32, spans: Option<&[Rectangle]>, handle: u16) -> Result<()> {
        self.window_shape(id, spans, handle, SK::BOUNDING)
    }
    pub fn pin_shape(&self, id: u32, spans: Option<&[Rectangle]>, composited: bool) -> Result<()> {
        // On a composited desktop the ARGB surface defines the visual shape.
        // A second, binary bounding mask cuts off antialiased edges, and
        // Mutter can keep stale clips when the pointer enters a tiny pin.
        self.window_shape(
            id,
            spans,
            0,
            if composited { SK::INPUT } else { SK::BOUNDING },
        )
    }
    fn window_shape(
        &self,
        id: u32,
        spans: Option<&[Rectangle]>,
        handle: u16,
        kind: SK,
    ) -> Result<()> {
        if let Some(spans) = spans {
            self.conn
                .shape_rectangles(SO::SET, kind, ClipOrdering::UNSORTED, id, 0, 0, spans)?
                .check()?;
            if handle != 0 {
                self.conn
                    .shape_rectangles(
                        SO::UNION,
                        kind,
                        ClipOrdering::UNSORTED,
                        id,
                        0,
                        0,
                        &[Rectangle {
                            x: 0,
                            y: 0,
                            width: handle,
                            height: (handle as u32 * 32).div_ceil(100) as u16,
                        }],
                    )?
                    .check()?;
            }
        } else {
            self.conn
                .shape_mask(SO::SET, kind, id, 0, 0, x11rb::NONE)?
                .check()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_shortcuts_with_x11_modifier_layout() {
        let map = Keymap {
            first: 24,
            symbols: GetKeyboardMappingReply {
                keysyms_per_keycode: 2,
                keysyms: vec![97, 65, 49, 33, 0xffbe, 0, 0xff1b, 0],
                ..Default::default()
            },
            locks: 2 | 16,
            alt: 8,
            meta: 64,
        };
        assert_eq!(map.parse("ctrl-alt-a").unwrap(), (24, 12));
        assert_eq!(map.parse("Ctrl+1").unwrap(), (25, 4));
        assert_eq!(map.parse("f1").unwrap(), (26, 0));
        assert!(map.parse("a").is_err());
        assert!(map.parse("shift-a").is_err());
        assert!(map.parse("escape").is_err());
        assert_eq!(map.parse("alt-escape").unwrap(), (27, 8));
        assert!(map.parse("ctrl-alt-unknown").is_err());
    }
}
