//! Private, bounded history. Persist only flattened pixels when the user
//! opts in. The writer serializes removes and encodes, so clearing while a
//! file is being encoded can't recreate it later.
use crate::{
    document::{Document, Meta, Rect, unique_id},
    prefs::{self, Prefs},
};
use anyhow::{Context, Result, ensure};
use gpui::{App, Global};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const MEMORY: usize = 144 * 1024 * 1024;
const DISK: u64 = 512 * 1024 * 1024;
fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn storage() -> PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.data_local_dir().to_owned())
        .unwrap_or_else(crate::config_dir)
        .join("neko-pix")
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Image,
    Area,
    Closed,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: u64,
    pub family: u64,
    pub kind: Kind,
    pub at: u64,
    pub favorite: bool,
    pub area: Option<Rect>,
    pub width: u32,
    pub height: u32,
    #[serde(skip)]
    flat: Option<Arc<RgbaImage>>,
    #[serde(skip)]
    packed: Option<Arc<Vec<u8>>>,
    #[serde(skip)]
    tried: bool,
    #[serde(skip)]
    disk: bool,
}
impl Record {
    fn new(kind: Kind, family: u64, area: Option<Rect>, flat: Option<Arc<RgbaImage>>) -> Self {
        let (width, height) = flat
            .as_ref()
            .map(|i| i.dimensions())
            .or_else(|| area.map(|r| (r.w as u32, r.h as u32)))
            .unwrap_or_default();
        Self {
            id: unique_id(),
            family,
            kind,
            at: epoch(),
            favorite: false,
            area,
            width,
            height,
            flat,
            packed: None,
            tried: false,
            disk: false,
        }
    }
    fn unpack(&self, bytes: &[u8]) -> Result<RgbaImage> {
        let size = self.width as usize * self.height as usize * 4;
        let mut rgba = Vec::with_capacity(size);
        flate2::read::ZlibDecoder::new(bytes)
            .take(size as u64 + 1)
            .read_to_end(&mut rgba)?;
        ensure!(rgba.len() == size, "历史像素长度错误");
        RgbaImage::from_raw(self.width, self.height, rgba).context("无法恢复历史像素")
    }
    pub fn thumbnail(&self) -> Result<RgbaImage> {
        if let Some(img) = &self.flat {
            return Ok(crate::ui::thumbnail(img, 164, 100));
        }
        if let Some(bytes) = &self.packed {
            return Ok(crate::ui::thumbnail(&self.unpack(bytes)?, 164, 100));
        }
        ensure!(self.disk && self.kind != Kind::Area, "无可用图像");
        let full = crate::read_image(&name(&storage().join("recent-v1"), self.id, "png"))?;
        Ok(crate::ui::thumbnail(&full, 164, 100))
    }
    pub fn age(&self) -> String {
        let age = epoch().saturating_sub(self.at);
        match age {
            0..=59 => "刚刚".into(),
            60..=3599 => format!("{} 分钟前", age / 60),
            3600..=86399 => format!("{} 小时前", age / 3600),
            _ => format!("{} 天前", age / 86400),
        }
    }
    fn expired(&self, days: u32) -> bool {
        days != 0 && epoch().saturating_sub(self.at) >= days as u64 * 86400
    }
}
// The on-disk file name is always generated from the numerical ID. No path
// from a manifest or a pasted file name is used for cleanup.
fn name(dir: &Path, id: u64, ext: &str) -> PathBuf {
    dir.join(format!("{id}.{ext}"))
}
fn erase(dir: &Path, id: u64) -> Result<()> {
    for ext in ["json", "png"] {
        let path = name(dir, id, ext);
        if let Err(e) = fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
    }
    Ok(())
}
pub fn png(path: &Path, img: &RgbaImage) -> Result<()> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)?;
    prefs::atomic_write(path, buf.get_ref())
}
fn write_record(dir: &Path, r: &Record) -> Result<()> {
    if let Some(img) = r.flat.as_ref() {
        png(&name(dir, r.id, "png"), img)?
    }
    if let Err(e) = prefs::atomic_write(&name(dir, r.id, "json"), &serde_json::to_vec(r)?) {
        let _ = erase(dir, r.id);
        return Err(e);
    }
    Ok(())
}
enum Job {
    Add(Record),
    Remove(u64),
    Wait(mpsc::Sender<()>),
}
struct Writer {
    send: mpsc::SyncSender<Job>,
    error: mpsc::Receiver<String>,
}
impl Writer {
    fn new(dir: PathBuf) -> Self {
        let (send, recv) = mpsc::sync_channel(5);
        let (notify, error) = mpsc::sync_channel(2);
        thread::spawn(move || {
            while let Ok(job) = recv.recv() {
                let result = match job {
                    Job::Add(r) => write_record(&dir, &r),
                    Job::Remove(id) => erase(&dir, id),
                    Job::Wait(tx) => {
                        let _ = tx.send(());
                        continue;
                    }
                };
                if let Err(e) = result {
                    let _ = notify.try_send(format!("历史文件操作失败  {e:#}"));
                }
            }
        });
        Self { send, error }
    }
    fn add(&self, job: Job) {
        let _ = self.send.send(job);
    }
    fn wait(&self) {
        let (tx, rx) = mpsc::channel();
        self.add(Job::Wait(tx));
        let _ = rx.recv();
    }
}

pub struct History {
    pub entries: VecDeque<Record>,
    last_pin: Option<(u64, Document)>,
    dir: PathBuf,
    writer: Writer,
    pub error: String,
    prefs: Prefs,
}
impl Global for History {}
impl Drop for History {
    fn drop(&mut self) {
        self.writer.wait()
    }
}
impl History {
    pub fn init(prefs: &Prefs) -> Self {
        let dir = storage().join("recent-v1");
        let mut me = Self::empty(dir, prefs);
        if let Err(e) = me.load() {
            me.error = format!("无法读取历史记录  {e:#}")
        }
        me
    }
    fn empty(dir: PathBuf, prefs: &Prefs) -> Self {
        Self {
            entries: VecDeque::new(),
            last_pin: None,
            writer: Writer::new(dir.clone()),
            dir,
            error: String::new(),
            prefs: prefs.clone(),
        }
    }
    fn load(&mut self) -> Result<()> {
        if !self.dir.try_exists()? {
            return Ok(());
        }
        let mut ids = std::collections::BTreeSet::new();
        for file in fs::read_dir(&self.dir)? {
            let f = file?;
            let p = f.path();
            if f.file_type()?.is_file()
                && matches!(p.extension().and_then(|s| s.to_str()), Some("png" | "json"))
                && let Some(id) = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.parse::<u64>().ok())
            {
                ids.insert(id);
            }
        }
        for &id in &ids {
            if self.prefs.persist_history
                && self.prefs.remember
                && let Ok(r) = self.read_record(id)
            {
                self.entries.push_front(r);
            } else {
                self.writer.add(Job::Remove(id))
            }
        }
        self.trim();
        Ok(())
    }
    fn read_record(&self, id: u64) -> Result<Record> {
        let path = name(&self.dir, id, "json");
        let meta = fs::symlink_metadata(&path)?;
        ensure!(meta.is_file() && meta.len() <= 4096, "历史索引无效");
        let mut r: Record = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(
            r.id == id && r.at <= epoch() + 86400 && r.area.is_none_or(Rect::valid),
            "无效的历史记录"
        );
        if r.kind == Kind::Area {
            ensure!(r.area.is_some(), "选区为空")
        } else {
            let image_path = name(&self.dir, id, "png");
            let m = fs::symlink_metadata(&image_path)?;
            ensure!(m.is_file() && m.len() <= DISK, "历史图片无效");
            crate::export::check_size(r.width, r.height)?;
        }
        r.disk = true;
        Ok(r)
    }
    pub fn flush(&mut self) {
        self.writer.wait();
        while let Ok(error) = self.writer.error.try_recv() {
            self.error = error;
        }
    }
    pub fn configure(&mut self, prefs: &Prefs) {
        let disable_disk = self.prefs.persist_history && !prefs.persist_history;
        self.prefs = prefs.clone();
        if !prefs.remember {
            self.clear();
            return;
        }
        if disable_disk {
            for r in &mut self.entries {
                if r.disk {
                    self.writer.add(Job::Remove(r.id));
                    r.disk = false;
                }
            }
            self.entries
                .retain(|r| r.flat.is_some() || r.packed.is_some() || r.kind == Kind::Area);
            // A disk-only record can have an editable undo snapshot. Once
            // its entry is gone, that snapshot is unreachable from restore().
            if self
                .last_pin
                .as_ref()
                .is_some_and(|(id, _)| !self.entries.iter().any(|r| r.id == *id))
            {
                self.last_pin = None;
            }
            self.flush();
        }
        self.trim();
    }
    pub fn last_area(&self) -> Option<Rect> {
        self.entries
            .iter()
            .find(|r| r.kind == Kind::Area && !r.expired(self.prefs.retention_days))
            .and_then(|r| r.area)
    }
    fn push(&mut self, mut r: Record) {
        if !self.prefs.remember {
            return;
        }
        if self.prefs.persist_history {
            r.disk = true;
            self.writer.add(Job::Add(r.clone()));
        }
        self.entries.push_front(r);
        self.trim()
    }

    // Alternate captures of several windows and recently closed pins often
    // have identical pixels. Share the allocation, never the record or its
    // metadata. Do not fetch evicted records from disk on the capture path.
    fn shared_pixels(&self, image: Arc<RgbaImage>) -> Arc<RgbaImage> {
        let resident = self.entries.iter().filter_map(|r| r.flat.as_ref());
        if resident.clone().any(|old| Arc::ptr_eq(old, &image)) {
            return image;
        }
        // Bound worst-case comparisons on near-identical frames. Samples
        // can reject a candidate, but only full equality can accept one.
        let comparisons = (16 * 1024 * 1024 / image.len().max(1)).clamp(1, 32);
        let pixels = image.as_chunks::<4>().0;
        let stride = (pixels.len() / 31).max(1);
        for old in resident
            .filter(|old| old.dimensions() == image.dimensions() && old.len() == image.len())
            .filter(|old| {
                let other = old.as_chunks::<4>().0;
                (0..pixels.len())
                    .step_by(stride)
                    .all(|i| pixels[i] == other[i])
            })
            .take(comparisons)
        {
            if old.as_ref() == image.as_ref() {
                return old.clone();
            }
        }
        image
    }

    pub fn capture(&mut self, meta: &Meta, area: Option<Rect>, flat: Option<Arc<RgbaImage>>) {
        if !self.prefs.remember || meta.private {
            return;
        }
        if let Some(area) = area {
            if let Some(id) = self
                .entries
                .iter()
                .find(|r| r.kind == Kind::Area && r.area == Some(area))
                .map(|r| r.id)
            {
                self.remove(id)
            }
            self.push(Record::new(Kind::Area, meta.family, Some(area), None));
        }
        if let Some(image) = flat {
            let image = self.shared_pixels(image);
            self.push(Record::new(Kind::Image, meta.family, area, Some(image)))
        }
    }
    pub fn closed(&mut self, doc: &Document) {
        if !self.prefs.remember || doc.meta.private {
            return;
        }
        let flat = self.shared_pixels(doc.flat());
        let mut editable = doc.clone();
        if editable.marks.is_empty() {
            editable.base = flat.clone();
        }
        let r = Record::new(Kind::Closed, doc.meta.family, None, Some(flat));
        self.last_pin = Some((r.id, editable));
        self.push(r)
    }
    pub fn restore(&mut self) -> Result<Document> {
        self.trim();
        let id = self
            .entries
            .iter()
            .find(|r| r.kind == Kind::Closed)
            .context("还没有可恢复的贴图")?
            .id;
        let doc = self.document(id)?;
        self.remove(id);
        Ok(doc)
    }
    pub fn document(&self, id: u64) -> Result<Document> {
        let r = self
            .entries
            .iter()
            .find(|r| r.id == id)
            .context("记录已清理")?;
        ensure!(!r.expired(self.prefs.retention_days), "记录已过期");
        if let Some((last, doc)) = &self.last_pin
            && *last == id
        {
            return Ok(doc.clone());
        }
        let flat = self.pixels(id)?;
        Ok(Document {
            base: flat,
            marks: Default::default(),
            meta: Meta {
                family: r.family,
                ..Default::default()
            },
        })
    }
    pub fn pixels(&self, id: u64) -> Result<Arc<RgbaImage>> {
        let r = self
            .entries
            .iter()
            .find(|r| r.id == id)
            .context("记录已清理")?;
        if let Some(flat) = &r.flat {
            return Ok(flat.clone());
        }
        if let Some(bytes) = &r.packed {
            return Ok(Arc::new(r.unpack(bytes)?));
        }
        ensure!(r.disk && r.kind != Kind::Area, "无可用的像素");
        self.writer.wait();
        let image = crate::read_image(&name(&self.dir, id, "png"))?;
        ensure!(
            image.dimensions() == (r.width, r.height),
            "历史图片尺寸不符"
        );
        Ok(Arc::new(image))
    }
    pub fn remove(&mut self, id: u64) {
        if let Some(i) = self.entries.iter().position(|r| r.id == id)
            && let Some(r) = self.entries.remove(i)
            && r.disk
        {
            self.writer.add(Job::Remove(r.id));
        }
        if self.last_pin.as_ref().is_some_and(|p| p.0 == id) {
            self.last_pin = None
        }
    }
    pub fn destroy(&mut self, family: u64) {
        let ids = self
            .entries
            .iter()
            .filter(|r| r.family == family)
            .map(|r| r.id)
            .collect::<Vec<_>>();
        for id in ids {
            self.remove(id)
        }
        self.flush()
    }
    pub fn clear(&mut self) {
        for r in self.entries.drain(..) {
            if r.disk {
                self.writer.add(Job::Remove(r.id))
            }
        }
        self.last_pin = None;
        self.flush()
    }
    pub fn favorite(&mut self, id: u64) {
        if let Some(r) = self.entries.iter_mut().find(|r| r.id == id) {
            r.favorite = !r.favorite;
            if r.disk {
                let mut metadata = r.clone();
                metadata.flat = None;
                metadata.packed = None;
                self.writer.add(Job::Add(metadata));
            }
        }
    }
    // Only retain one candidate outside History while a background job runs.
    // The editable restore snapshot still owns its base, so avoid compressing
    // that allocation until another pin replaces it.
    pub fn compact_candidate(&self) -> Option<CompactJob> {
        self.entries.iter().find_map(|r| {
            let flat = r.flat.as_ref()?;
            if r.tried
                || flat.len() < 512 * 1024
                || self
                    .last_pin
                    .as_ref()
                    .is_some_and(|(_, doc)| Arc::ptr_eq(&doc.base, flat))
            {
                return None;
            }
            let previous = self
                .entries
                .iter()
                .filter(|r| (r.width, r.height) == flat.dimensions())
                .filter_map(|r| r.packed.as_ref().map(Arc::downgrade))
                .collect();
            Some(CompactJob {
                image: flat.clone(),
                previous,
            })
        })
    }
    pub fn compact(&mut self, image: &Arc<RgbaImage>, packed: Option<Arc<Vec<u8>>>) {
        for record in &mut self.entries {
            if record
                .flat
                .as_ref()
                .is_some_and(|flat| Arc::ptr_eq(flat, image))
            {
                record.tried = true;
                if packed.is_some() {
                    record.flat = None;
                    record.packed = packed.clone();
                }
            }
        }
    }

    pub fn trim(&mut self) {
        let mut seen = [0usize; 3];
        let mut mem = 0usize;
        let mut counted = std::collections::HashSet::new();
        let mut disk = 0u64;
        let mut drop = Vec::new();
        for r in &mut self.entries {
            let i = r.kind as usize;
            seen[i] += 1;
            if seen[i] > self.prefs.history_limit || r.expired(self.prefs.retention_days) {
                drop.push(r.id);
                continue;
            }
            if r.disk && r.kind != Kind::Area {
                disk += r.width as u64 * r.height as u64 * 4;
                if disk > DISK {
                    drop.push(r.id);
                    continue;
                }
            }
            let allocation = r
                .flat
                .as_ref()
                .map(|image| (Arc::as_ptr(image) as usize, image.len()))
                .or_else(|| {
                    r.packed
                        .as_ref()
                        .map(|bytes| (Arc::as_ptr(bytes) as usize, bytes.capacity()))
                });
            if let Some((allocation, size)) = allocation {
                if counted.contains(&allocation) {
                    continue;
                }
                if mem + size > MEMORY && mem > 0 {
                    if r.disk {
                        r.flat = None;
                        r.packed = None
                    } else {
                        drop.push(r.id)
                    }
                } else {
                    counted.insert(allocation);
                    mem += size
                }
            }
        }
        for id in drop {
            self.remove(id)
        }
        while let Ok(error) = self.writer.error.try_recv() {
            self.error = error;
        }
    }
}
pub struct CompactJob {
    image: Arc<RgbaImage>,
    previous: Vec<std::sync::Weak<Vec<u8>>>,
}
impl CompactJob {
    pub fn run(self) -> (Arc<RgbaImage>, Option<Arc<Vec<u8>>>) {
        // Never decompress an older screenshot on the hotkey path. Compare
        // exact compressed streams on the worker, including repeated copies
        // made in separate sessions of the editor.
        let packed = pack(&self.image).map(|bytes| {
            self.previous
                .into_iter()
                .filter_map(|weak| weak.upgrade())
                .find(|old| old.as_slice() == bytes.as_slice())
                .unwrap_or_else(|| Arc::new(bytes))
        });
        (self.image, packed)
    }
}

// Stop early on photographic/noisy captures. Never allocate a second full
// desktop to compress it. The memory-only representation is never serialized.
fn pack(image: &RgbaImage) -> Option<Vec<u8>> {
    let limit = (image.len() / 2).min(8 * 1024 * 1024);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for chunk in image.as_raw().chunks(64 * 1024) {
        encoder.write_all(chunk).ok()?;
        if encoder.get_ref().len() > limit {
            return None;
        }
    }
    let mut bytes = encoder.finish().ok()?;
    if bytes.len() > limit {
        return None;
    }
    bytes.shrink_to_fit();
    Some(bytes)
}

pub fn configure(prefs: &Prefs, cx: &mut App) {
    cx.global_mut::<History>().configure(prefs)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shot() -> Document {
        let mut d = Document::new(RgbaImage::from_pixel(
            70,
            37,
            image::Rgba([111, 222, 10, 255]),
        ));
        d.meta.original = Some("source-text-never-on-disk".into());
        d.marks
            .begin(crate::annotations::Tool::Mask, (1, 1), [15, 25, 35, 255], 2);
        d.marks.finish((38, 28));
        d
    }
    #[test]
    fn compact_history_is_lossless_shared_and_does_not_revive_deleted_entries() {
        let dir = tempfile::tempdir().unwrap();
        let mut history = History::empty(dir.path().to_owned(), &Prefs::default());
        let img = Arc::new(RgbaImage::from_fn(640, 320, |x, y| {
            image::Rgba([x as u8, 9, 77, y as u8])
        }));
        for _ in 0..2 {
            history.capture(&Meta::default(), None, Some(img.clone()));
        }
        let (pending, bytes) = history.compact_candidate().unwrap().run();
        history.compact(&pending, bytes);
        history.capture(&Meta::default(), None, Some(Arc::new((*img).clone())));
        let (pending, bytes) = history.compact_candidate().unwrap().run();
        history.compact(&pending, bytes.clone());
        let a = &history.entries[0];
        let b = &history.entries[1];
        assert!(Arc::ptr_eq(
            a.packed.as_ref().unwrap(),
            b.packed.as_ref().unwrap()
        ));
        assert!(a.flat.is_none() && b.flat.is_none());
        assert_eq!(history.pixels(a.id).unwrap(), img);
        assert_eq!(a.thumbnail().unwrap(), crate::ui::thumbnail(&img, 164, 100));
        assert!(history.compact_candidate().is_none());
        history.clear();
        history.compact(&pending, bytes);
        assert!(history.entries.is_empty());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
    #[test]
    fn private_and_disabled_history_do_not_write_or_restore() {
        let dir = tempfile::tempdir().unwrap();
        let mut opts = Prefs {
            persist_history: true,
            ..Default::default()
        };
        let mut h = History::empty(dir.path().to_owned(), &opts);
        let mut doc = shot();
        doc.meta.private = true;
        h.closed(&doc);
        h.capture(&doc.meta, Some(Rect::of(&doc.base)), Some(doc.flat()));
        h.flush();
        assert!(h.entries.is_empty() && h.last_area().is_none() && h.restore().is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        doc.meta.private = false;
        opts.remember = false;
        h.configure(&opts);
        h.closed(&doc);
        h.capture(&doc.meta, Some(Rect::of(&doc.base)), Some(doc.flat()));
        assert!(h.entries.is_empty() && h.restore().is_err())
    }
    #[test]
    fn identical_captures_share_storage_without_linking_deletion() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = History::empty(tmp.path().to_owned(), &Prefs::default());
        let doc = shot();
        let a = doc.flat();
        h.capture(&doc.meta, None, Some(a.clone()));
        h.capture(&doc.meta, None, Some(Arc::new((*a).clone())));
        let mut b = (*a).clone();
        b.get_pixel_mut(0, 0)[0] ^= 1;
        h.capture(&doc.meta, None, Some(Arc::new(b)));
        assert_eq!(h.entries.len(), 3);
        let ids = h.entries.iter().map(|r| r.id).collect::<Vec<_>>();
        assert!(!Arc::ptr_eq(&h.pixels(ids[0]).unwrap(), &a));
        assert!(Arc::ptr_eq(&h.pixels(ids[1]).unwrap(), &a));
        h.remove(ids[2]);
        assert!(Arc::ptr_eq(&h.pixels(ids[1]).unwrap(), &a));
    }
    #[test]
    fn alternating_captures_compare_unsampled_pixels_and_keep_separate_families() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = History::empty(tmp.path().to_owned(), &Prefs::default());
        let original = shot();
        let first = original.flat();
        let mut second = (*first).clone();
        second.get_pixel_mut(1, 0)[3] ^= 1;
        let second = Arc::new(second);
        h.capture(&original.meta, None, Some(first.clone()));
        h.capture(&original.meta, None, Some(second.clone()));
        let other = Meta::default();
        h.capture(&other, None, Some(Arc::new((*first).clone())));
        assert!(Arc::ptr_eq(&h.pixels(h.entries[0].id).unwrap(), &first));
        assert!(Arc::ptr_eq(&h.pixels(h.entries[1].id).unwrap(), &second));
        h.destroy(original.meta.family);
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries[0].family, other.family);
        assert!(Arc::ptr_eq(&h.pixels(h.entries[0].id).unwrap(), &first));
    }

    #[test]
    fn closed_pins_reuse_pixels_without_flattening_the_editable_document() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = History::empty(tmp.path().to_owned(), &Prefs::default());
        let doc = shot();
        let flat = doc.flat();
        h.capture(&doc.meta, None, Some(flat.clone()));
        h.closed(&doc);
        assert!(Arc::ptr_eq(&h.pixels(h.entries[0].id).unwrap(), &flat));
        let restored = h.restore().unwrap();
        assert!(Arc::ptr_eq(&restored.base, &doc.base));
        assert_eq!(restored.marks.len(), 1);

        let plain = Document::new((*flat).clone());
        let original = Arc::downgrade(&plain.base);
        h.closed(&plain);
        drop(plain);
        assert!(original.upgrade().is_none());
        assert!(Arc::ptr_eq(&h.restore().unwrap().base, &flat));
    }

    #[test]
    fn disabling_persistence_releases_an_evicted_editable_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut opts = Prefs {
            persist_history: true,
            ..Default::default()
        };
        let mut h = History::empty(tmp.path().to_owned(), &opts);
        let doc = shot();
        let original = Arc::downgrade(&doc.base);
        h.closed(&doc);
        drop(doc);
        h.entries[0].flat = None; // Simulate the in-memory quota evicting this image.
        opts.persist_history = false;
        h.configure(&opts);
        assert!(h.entries.is_empty());
        assert!(original.upgrade().is_none());
    }

    #[test]
    fn flattened_history_recovers_and_clears_every_owned_file() {
        let dir = tempfile::tempdir().unwrap();
        let opts = Prefs {
            persist_history: true,
            ..Default::default()
        };
        let d = shot();
        let area = Rect::of(&d.base);
        let mut h = History::empty(dir.path().to_owned(), &opts);
        h.capture(&d.meta, Some(area), Some(d.flat()));
        h.closed(&d);
        h.flush();
        assert!(h.error.is_empty());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);
        for r in &h.entries {
            let s = fs::read_to_string(name(dir.path(), r.id, "json")).unwrap();
            assert!(!s.contains("source-text"));
        }
        let mut restored = History::empty(dir.path().to_owned(), &opts);
        restored.load().unwrap();
        assert_eq!(restored.last_area(), Some(area));
        assert_eq!(restored.entries.len(), 3);
        let doc = restored.restore().unwrap();
        assert!(doc.marks.is_empty() && doc.meta.original.is_none());
        assert_eq!(doc.base[(5, 5)].0, [15, 25, 35, 255]);
        let keep = dir.path().join("external.png");
        fs::write(&keep, "external").unwrap();
        restored.destroy(d.meta.family);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(keep.exists());
        assert!(restored.restore().is_err() && restored.last_area().is_none());
    }
    #[test]
    fn trim_queue_clear_and_no_resurrection() {
        let dir = tempfile::tempdir().unwrap();
        let mut opts = Prefs {
            history_limit: 3,
            persist_history: true,
            ..Default::default()
        };
        let mut h = History::empty(dir.path().to_owned(), &opts);
        let d = shot();
        for i in 1..10 {
            h.closed(&d);
            h.capture(&d.meta, Some(Rect::new(i, 0, 25, 35)), Some(d.flat()));
        }
        assert_eq!(h.entries.len(), 9);
        assert_eq!(h.last_area().unwrap().x, 9);
        h.entries[1].at = 1;
        h.trim();
        assert_eq!(h.entries.len(), 8);
        let latest = h.restore().unwrap();
        assert_eq!(latest.marks.len(), 1);
        h.closed(&d);
        h.clear();
        assert!(h.entries.is_empty() && h.restore().is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        h.closed(&d);
        opts.persist_history = false;
        h.configure(&opts);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(h.restore().is_ok());
    }
}
