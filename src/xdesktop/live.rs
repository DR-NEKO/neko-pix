//! A live pin owns an isolated X connection. Redirect only the client selected
//! in the original snapshot, never the screen or an application behind it.
//! Closing the connection releases automatic redirection, damage and pixmaps.
use super::*;
use crate::document::{Pos, Rect};
use std::time::{Duration, Instant};
use x11rb::protocol::{
    composite::{ConnectionExt as _, Redirect},
    damage::{ConnectionExt as _, ReportLevel},
};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum State {
    Playing,
    Minimized,
    Small,
    Closed,
    Lost,
}
pub struct Update {
    pub state: State,
    pub image: Option<RgbaImage>,
}
pub struct Feed {
    desk: Desktop,
    client: Window,
    visual: Visualid,
    crop: Rect,
    damage: Option<u32>,
    pixmap: Option<Pixmap>,
    border: i32,
    dirty: bool,
    last_check: Instant,
    last_frame: Instant,
    state: State,
    failures: u8,
    pub title: String,
    pub interval: Duration,
}

fn region(selection: Rect, client: Rect) -> Result<(Rect, Pos)> {
    let overlap = selection
        .intersect(client)
        .context("请选取源窗口的内容区域")?;
    let local = Rect::new(
        overlap.x - client.x,
        overlap.y - client.y,
        overlap.w,
        overlap.h,
    );
    ensure!(
        local.valid() && local.w >= 2 && local.h >= 2,
        "窗口内容区域太小，请重新框选"
    );
    ensure!(
        i64::from(local.w) * i64::from(local.h) <= 16_777_216,
        "实时区域超过 1600 万像素，请缩小选区"
    );
    Ok((local, (overlap.x, overlap.y)))
}

impl Desktop {
    /// Use the WM's client list to skip title bars, shadows and resize handles.
    /// Never silently switch to another client if the selected one disappeared.
    fn source(&self, frame: Window) -> Result<Window> {
        let clients = self
            .conn
            .get_property(
                false,
                self.root(),
                self.atoms._NET_CLIENT_LIST,
                AtomEnum::WINDOW,
                0,
                8192,
            )?
            .reply()?;
        if let Some(list) = clients.value32() {
            for id in list {
                if id == frame || self.frame(id).ok() == Some(frame) {
                    return Ok(id);
                }
            }
            bail!("找不到源应用，请将选区中心放在普通窗口内")
        }
        if self
            .property(frame, self.atoms.WM_STATE, AtomEnum::ANY)
            .is_some()
        {
            return Ok(frame);
        }
        for child in self.conn.query_tree(frame)?.reply()?.children {
            if self
                .property(child, self.atoms.WM_STATE, AtomEnum::ANY)
                .is_some()
            {
                return Ok(child);
            }
        }
        let attrs = self.conn.get_window_attributes(frame)?.reply()?;
        ensure!(
            !attrs.override_redirect && frame != self.root(),
            "请选择普通应用窗口"
        );
        Ok(frame)
    }
    fn source_title(&self, win: Window) -> Option<String> {
        [self.atoms._NET_WM_NAME, AtomEnum::WM_NAME.into()]
            .into_iter()
            .find_map(|name| {
                let data = self
                    .conn
                    .get_property(false, win, name, AtomEnum::ANY, 0, 256)
                    .ok()?
                    .reply()
                    .ok()?;
                let value: String = String::from_utf8_lossy(&data.value)
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(100)
                    .collect();
                (!value.trim().is_empty()).then_some(value)
            })
    }
}

impl Feed {
    pub fn open(frame: Window, original: Rect, selected: Rect) -> Result<(Self, RgbaImage, Pos)> {
        let desk = Desktop::open()?;
        let c = &desk.conn;
        let version = c
            .composite_query_version(0, 4)
            .context("本桌面不支持 XComposite 窗口贴图")?
            .reply()?;
        ensure!(
            version.major_version > 0 || version.minor_version >= 2,
            "窗口贴图需要 XComposite 0.2 或更新版本"
        );
        let client = desk.source(frame)?;
        ensure!(
            client != desk.root() && !desk.is_ours(client),
            "请选择其他应用的窗口"
        );
        let ty = desk.property(client, desk.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        ensure!(
            ty != Some(desk.atoms._NET_WM_WINDOW_TYPE_DESKTOP)
                && ty != Some(desk.atoms._NET_WM_WINDOW_TYPE_DOCK),
            "桌面和任务栏无法用作窗口贴图"
        );
        let attr = c.get_window_attributes(client)?.reply()?;
        ensure!(
            attr.map_state == MapState::VIEWABLE && attr.class == WindowClass::INPUT_OUTPUT,
            "请先还原源窗口"
        );
        let geom = c.get_geometry(frame)?.reply()?;
        ensure!(
            i32::from(geom.x) == original.x
                && i32::from(geom.y) == original.y
                && i32::from(geom.width) + 2 * i32::from(geom.border_width) == original.w
                && i32::from(geom.height) + 2 * i32::from(geom.border_width) == original.h,
            "源窗口位置或尺寸已变，请刷新底图"
        );
        let bounds = desk.bounds(client).context("源窗口已经关闭")?;
        let (crop, pos) = region(selected, bounds)?;
        let title = desk
            .source_title(client)
            .unwrap_or_else(|| "应用窗口".into());
        c.change_window_attributes(
            client,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )?
        .check()?;
        c.composite_redirect_window(client, Redirect::AUTOMATIC)?
            .check()
            .context("无法取得源窗口画面")?;
        let damage = (|| -> Result<u32> {
            c.damage_query_version(1, 1)?.reply()?;
            let id = c.generate_id()?;
            c.damage_create(id, client, ReportLevel::NON_EMPTY)?
                .check()?;
            Ok(id)
        })()
        .ok();
        // Cap the foreground rate and bandwidth of larger regions on the NX.
        let interval =
            Duration::from_millis(((crop.w as u64 * crop.h as u64) / 18000).clamp(67, 900));
        let mut feed = Self {
            desk,
            client,
            visual: attr.visual,
            crop,
            damage,
            pixmap: None,
            border: 0,
            dirty: true,
            last_check: Instant::now(),
            last_frame: Instant::now(),
            state: State::Playing,
            failures: 0,
            title,
            interval,
        };
        let update = feed.read()?;
        Ok((feed, update.context("读取首帧失败，请还原窗口后重试")?, pos))
    }
    fn invalidate(&mut self) {
        if let Some(pixmap) = self.pixmap.take() {
            let _ = self.desk.conn.free_pixmap(pixmap);
        }
        self.dirty = true;
    }
    fn poll(&mut self) -> Result<()> {
        while let Some(event) = self.desk.conn.poll_for_event()? {
            match event {
                Event::DestroyNotify(e) if e.window == self.client => {
                    self.state = State::Closed;
                    break;
                }
                Event::UnmapNotify(_)
                | Event::MapNotify(_)
                | Event::ConfigureNotify(_)
                | Event::ReparentNotify(_) => self.invalidate(),
                Event::DamageNotify(_) => self.dirty = true,
                _ => {}
            }
        }
        Ok(())
    }
    fn read(&mut self) -> Result<Option<RgbaImage>> {
        self.poll()?;
        if self.state == State::Closed {
            return Ok(None);
        }
        // A parent may be unmapped instead of the client. Recheck the map
        // state even for a completely still window, without copying its pixels.
        if !self.dirty
            && self.last_check.elapsed() < Duration::from_millis(350)
            && self.damage.is_some()
        {
            return Ok(None);
        }
        self.last_check = Instant::now();
        let mapped = self
            .desk
            .conn
            .get_window_attributes(self.client)?
            .reply()?
            .map_state;
        // Mutter keeps minimized clients mapped for its overview. Respect
        // both ICCCM IconicState and the EWMH hidden state in that case.
        let a = &self.desk.atoms;
        if mapped != MapState::VIEWABLE
            || self.desk.property(self.client, a.WM_STATE, AtomEnum::ANY) == Some(3)
            || self
                .desk
                .conn
                .get_property(false, self.client, a._NET_WM_STATE, AtomEnum::ATOM, 0, 64)?
                .reply()?
                .value32()
                .is_some_and(|mut keys| keys.any(|k| k == a._NET_WM_STATE_HIDDEN))
        {
            self.invalidate();
            self.dirty = false;
            self.state = State::Minimized;
            return Ok(None);
        }
        if let Some(damage) = self.damage {
            if !self.dirty
                && self.state == State::Playing
                && self.last_frame.elapsed() < Duration::from_secs(3)
            {
                return Ok(None);
            }
            // Clear any outstanding damage also on the first frame after
            // restore, even if the notification arrived while minimized.
            self.desk.conn.damage_subtract(damage, 0u32, 0u32)?;
        }
        self.dirty = false;
        if self.pixmap.is_none() {
            let geo = self.desk.conn.get_geometry(self.client)?.reply()?;
            let extent = Rect::new(0, 0, geo.width.into(), geo.height.into());
            if self.crop.intersect(extent) != Some(self.crop) {
                self.state = State::Small;
                return Ok(None);
            }
            self.border = i32::from(geo.border_width);
            let id = self.desk.conn.generate_id()?;
            self.desk
                .conn
                .composite_name_window_pixmap(self.client, id)?
                .check()?;
            self.pixmap = Some(id);
        }
        let area = self.crop;
        let frame = self
            .desk
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.pixmap.unwrap(),
                (area.x + self.border).try_into()?,
                (area.y + self.border).try_into()?,
                area.w.try_into()?,
                area.h.try_into()?,
                u32::MAX,
            )?
            .reply()?;
        self.state = State::Playing;
        self.last_frame = Instant::now();
        Ok(Some(self.desk.decode(area, self.visual, frame)?))
    }
    pub fn sample(&mut self) -> Update {
        let image = match self.read() {
            Ok(current) => {
                self.failures = 0;
                current
            }
            Err(_) => {
                // Resize, unmap and destroy can all race GetImage. A bad
                // pixmap must be released before trying the same XID again.
                self.invalidate();
                self.failures += 1;
                let _ = self.poll();
                if self.state != State::Closed && self.failures >= 4 {
                    self.state = State::Lost;
                }
                None
            }
        };
        Update {
            state: self.state,
            image,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_selection_is_relative_to_client_not_root() {
        let sel = Rect::new(250, 20, 160, 120);
        assert_eq!(
            region(sel, Rect::new(210, 45, 150, 400)).unwrap(),
            (Rect::new(40, 0, 110, 95), (250, 45))
        );
        assert_eq!(
            region(sel, Rect::new(-80, -20, 500, 400)).unwrap(),
            (Rect::new(330, 40, 160, 120), (250, 20))
        );
        assert!(region(sel, Rect::new(410, 20, 300, 200)).is_err());
        assert!(region(Rect::new(0, 0, 6000, 4000), Rect::new(0, 0, 6000, 4000)).is_err());
    }
}
