//! Only pins the user explicitly chose to restore survive process exit.
//! No undo buffers, clipboard sources or window titles are persisted.
use super::*;
use crate::{
    document::{Rect, unique_id},
    history::{self, History},
    prefs::{self, Prefs},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub struct Groups {
    pub names: Vec<String>,
    pub current: String,
    pub quitting: bool,
}
impl Global for Groups {}
impl Default for Groups {
    fn default() -> Self {
        Self {
            names: vec!["默认".into()],
            current: "默认".into(),
            quitting: false,
        }
    }
}
impl Groups {
    pub fn add(&mut self, group: &str) -> Result<()> {
        let name = group.trim();
        ensure!(
            !name.is_empty() && name.chars().count() <= 18 && !name.chars().any(char::is_control),
            "分组名应为 1 到 18 个字符"
        );
        ensure!(!self.names.iter().any(|g| g == name), "已有同名分组");
        ensure!(self.names.len() < 32, "最多可建 32 个分组");
        self.names.push(name.to_owned());
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Saved {
    pub id: u64,
    pub family: u64,
    pub pos: Pos,
    pub zoom: f32,
    #[serde(default)]
    pub center: Option<super::viewport::Center>,
    pub opacity: i32,
    pub above: bool,
    pub locked: bool,
    pub hidden: bool,
    pub group: String,
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    groups: Vec<String>,
    current: String,
    pins: Vec<Saved>,
}
pub fn all(cx: &App) -> Vec<WindowHandle<Pin>> {
    cx.windows()
        .into_iter()
        .filter_map(|w| w.downcast::<Pin>())
        .collect()
}
pub fn toggle(cx: &mut App) {
    super::menu::close(cx);
    let windows = all(cx);
    let show = !windows.iter().any(|w| w.read(cx).is_ok_and(|p| !p.hidden));
    for p in windows {
        let _ = p.update(cx, |p, w, cx| p.visible(show, w, cx));
    }
}
pub fn switch(name: String, cx: &mut App) {
    if !cx.global::<Groups>().names.contains(&name) {
        return;
    }
    super::menu::close(cx);
    cx.global_mut::<Groups>().current = name.clone();
    for p in all(cx) {
        let _ = p.update(cx, |p, w, cx| p.visible(p.group == name, w, cx));
    }
    cx.refresh_windows()
}
pub fn fit(rect: Rect, screens: &[Rect], (sw, sh): (i32, i32)) -> Rect {
    let all = Rect::new(0, 0, sw, sh);
    let mut bounds = all;
    if !screens.is_empty()
        && !screens.iter().any(|s| {
            s.intersect(rect)
                .is_some_and(|r| r.w >= rect.w.min(60) && r.h >= rect.h.min(40))
        })
    {
        bounds = screens[0]
    }
    let w = rect.w.clamp(1, bounds.w.max(1));
    let h = rect.h.clamp(1, bounds.h.max(1));
    Rect::new(
        rect.x
            .clamp(bounds.x, (bounds.x + bounds.w - w).max(bounds.x)),
        rect.y
            .clamp(bounds.y, (bounds.y + bounds.h - h).max(bounds.y)),
        w,
        h,
    )
}
pub fn recover(cx: &mut App) {
    let desktop = &cx.global::<Core>().desktop;
    let screens = desktop.monitors();
    let size = desktop.size();
    for pin in all(cx) {
        if let Ok(p) = pin.read(cx)
            && !p.hidden
            && let Some(rect) = desktop.bounds(p.id)
        {
            let new = fit(rect, &screens, size);
            if new != rect {
                desktop.position(p.id, new.x, new.y, new.w as u32, new.h as u32)
            }
        }
    }
}

fn clear(dir: &Path) -> Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    for file in fs::read_dir(dir)? {
        let f = file?;
        if f.file_type()?.is_file() {
            let path = f.path();
            if path.file_name().is_some_and(|s| s == "layout.json")
                || (path.extension().is_some_and(|s| s == "png")
                    && path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .is_some())
            {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}
fn save(dir: &Path, cx: &App) -> Result<()> {
    let enabled = cx.global::<Prefs>().restore_pins;
    clear(dir)?;
    if !enabled {
        return Ok(());
    }
    let g = cx.global::<Groups>();
    let mut state = Manifest {
        groups: g.names.clone(),
        current: g.current.clone(),
        pins: vec![],
    };
    let desktop = &cx.global::<Core>().desktop;
    let mut bytes = 0usize;
    for win in all(cx) {
        let Ok(p) = win.read(cx) else { continue };
        if p.doc.meta.private || !p.persist || p.discard {
            continue;
        }
        bytes += p.doc.base.len();
        if state.pins.len() >= 60 || bytes > 512 * 1024 * 1024 {
            eprintln!("贴图恢复容量已满，后续贴图没有写入");
            break;
        }
        let id = unique_id();
        history::png(&dir.join(format!("{id}.png")), &p.doc.flat())?;
        let pos = if p.hidden {
            p.last_position
        } else {
            desktop
                .bounds(p.id)
                .map(|r| (r.x, r.y))
                .unwrap_or(p.last_position)
        };
        state.pins.push(Saved {
            id,
            family: p.doc.meta.family,
            pos,
            zoom: p.zoom,
            center: Some(p.center),
            opacity: p.opacity,
            above: p.above,
            locked: p.locked,
            hidden: p.hidden,
            group: p.group.clone(),
        });
    }
    prefs::atomic_write(&dir.join("layout.json"), &serde_json::to_vec(&state)?)
}
fn restore(dir: &Path, cx: &mut App) -> Result<()> {
    let path = dir.join("layout.json");
    if !cx.global::<Prefs>().restore_pins || !path.try_exists()? {
        return clear(dir);
    }
    ensure!(fs::metadata(&path)?.len() < 128 * 1024, "布局文件过大");
    let state: Manifest = serde_json::from_slice(&fs::read(path)?)?;
    let groups = cx.global_mut::<Groups>();
    for name in state.groups {
        let _ = groups.add(&name);
    }
    if groups.names.contains(&state.current) {
        groups.current = state.current;
    }
    let mut bytes = 0usize;
    for saved in state.pins.into_iter().take(60) {
        if !saved.zoom.is_finite() || !cx.global::<Groups>().names.contains(&saved.group) {
            continue;
        }
        let path = dir.join(format!("{}.png", saved.id));
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            continue;
        }
        match crate::read_image(&path) {
            Ok(image) => {
                bytes += image.len();
                if bytes > 512 * 1024 * 1024 {
                    break;
                }
                let mut doc = Document::new(image);
                doc.meta.family = saved.family;
                open_in(doc, Some(saved.pos), Some(saved), cx);
            }
            Err(e) => cx.global_mut::<Core>().info = format!("一张贴图无法恢复  {e}"),
        }
    }
    // Consume the files so a later clear, opt-out or permanent deletion also
    // works if this run terminates unexpectedly.
    clear(dir)
}
pub fn init(cx: &mut App) {
    cx.set_global(Groups::default());
    let dir = history::storage().join("pins-v1");
    if let Err(e) = restore(&dir, cx) {
        cx.global_mut::<Core>().info = format!("贴图恢复失败  {e}")
    }
    cx.on_app_quit(move |cx| {
        cx.global_mut::<Groups>().quitting = true;
        if let Err(e) = save(&dir, cx) {
            eprintln!("保存贴图布局失败  {e:#}")
        }
        cx.global_mut::<History>().flush();
        std::future::ready(())
    })
    .detach();
    let mut previous = cx.global::<Core>().desktop.monitors();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(3))
                .await;
            cx.update(|cx| {
                crate::ui::sync_theme(cx);
                let now = cx.global::<Core>().desktop.monitors();
                if now != previous {
                    previous = now;
                    recover(cx)
                }
                cx.global_mut::<History>().trim();
            })
        }
    })
    .detach()
}
#[cfg(test)]
mod tests {
    use super::{Groups, Rect, fit};
    #[test]
    fn reposition_after_removing_a_monitor() {
        let small = Rect::new(0, 0, 1280, 720);
        let second = Rect::new(1280, 0, 1280, 720);
        let p = Rect::new(1970, 105, 420, 585);
        assert_eq!(fit(p, &[small, second], (2560, 720)), p);
        assert_eq!(fit(p, &[small], (1280, 720)), Rect::new(860, 105, 420, 585));
        assert_eq!(
            fit(Rect::new(100, 100, 6000, 4000), &[small], (1280, 720)),
            small
        )
    }
    #[test]
    fn group_names_validated() {
        let mut g = Groups::default();
        assert!(g.add("  ").is_err());
        g.add("推理").unwrap();
        assert!(g.add("推理 ").is_err());
    }
}
