use super::{Capture, Document, Plan, Prefs, Rect, Step, feedback};
use crate::{Core, history::History, ocr, routes::Route};
use anyhow::{Context as _, Result, ensure};
use gpui::{App, AsyncApp, Global};
use image::RgbaImage;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub struct Running {
    stop: Arc<AtomicBool>,
    id: u64,
    status: String,
}
impl Global for Running {}
pub fn cancel(cx: &App) {
    if let Some(r) = cx.try_global::<Running>() {
        r.stop.store(true, Ordering::Release);
    }
}
pub fn status(cx: &App) -> Option<&str> {
    cx.try_global::<Running>().map(|r| r.status.as_str())
}

/// Current file and step advance only after success. Retrying never repeats
/// completed clipboard writes, file exports or window creation.
pub struct Batch {
    paths: Vec<PathBuf>,
    plan: Plan,
    private: bool,
    crop: Option<Rect>,
    at: usize,
    next: usize,
    doc: Option<Document>,
    area: Option<Rect>,
    pixels: Option<Arc<RgbaImage>>,
    last_saved: Option<PathBuf>,
}
impl Batch {
    pub fn files(paths: Vec<PathBuf>, plan: Plan, spec: Capture) -> Self {
        Self {
            paths,
            plan,
            private: spec.private,
            crop: spec.initial,
            at: 0,
            next: 0,
            doc: None,
            area: None,
            pixels: None,
            last_saved: None,
        }
    }
    pub fn capture(doc: Document, area: Option<Rect>, plan: Plan) -> Self {
        let private = doc.meta.private;
        Self {
            doc: Some(doc),
            area,
            private,
            ..Self::files(vec![], plan, Default::default())
        }
    }
    pub fn title(&self) -> String {
        let part = if self.paths.len() > 1 {
            format!("第 {} / {} 张   ·   ", self.at + 1, self.paths.len())
        } else {
            String::new()
        };
        if self.doc.is_none() {
            return format!("{part}读取图片");
        }
        let op = self.plan.0[self.next].unwrap().display().1;
        format!("{part}第 {} 步   {op}", self.next + 1)
    }
    async fn open(&mut self, cx: &mut AsyncApp) -> Result<()> {
        if self.doc.is_some() {
            return Ok(());
        }
        let path = self.paths[self.at].clone();
        let private = self.private;
        let bounds = self.crop;
        self.doc = Some(
            cx.background_executor()
                .spawn(async move {
                    let mut img = crate::read_image(&path).context("无法解码图片")?;
                    if let Some(r) = bounds {
                        ensure!(
                            r.valid() && r.intersect(Rect::of(&img)) == Some(r),
                            "指定范围超出图片尺寸"
                        );
                        img = r.crop(&img);
                    }
                    // A composed static image, never the unedited original path.
                    let mut doc = Document::new(img);
                    doc.meta.private = private;
                    Ok::<_, anyhow::Error>(doc)
                })
                .await?,
        );
        Ok(())
    }
    async fn run(&mut self, stop: Arc<AtomicBool>, cx: &mut AsyncApp) -> Result<()> {
        let count = self.paths.len().max(1);
        while self.at < count {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            self.open(cx).await?;
            if self.pixels.is_none() {
                let doc = self.doc.as_ref().unwrap().clone();
                let image = cx
                    .background_executor()
                    .spawn(async move { doc.flat() })
                    .await;
                if self.paths.is_empty() && !self.private {
                    let meta = &self.doc.as_ref().unwrap().meta;
                    cx.update(|cx| {
                        cx.global_mut::<History>()
                            .capture(meta, self.area, Some(image.clone()))
                    });
                }
                self.pixels = Some(image);
            }
            while let Some(op) = self.plan.0.get(self.next).copied().flatten() {
                if stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                cx.update(|cx| {
                    cx.global_mut::<Running>().status = self.title();
                    feedback::refresh(cx)
                });
                let image = self.pixels.as_ref().unwrap().clone();
                match op {
                    Step::Save => {
                        let opts = cx.update(|cx| cx.global::<Prefs>().for_action(Route::Shot));
                        self.last_saved = Some(
                            cx.background_executor()
                                .spawn(async move { opts.save(&image, image.dimensions()) })
                                .await?,
                        );
                    }
                    Step::Copy => cx.update(|cx| crate::copy_image(image.as_ref().clone(), cx))?,
                    Step::Pin => {
                        let pos = self.area.map(|r| (r.x, r.y));
                        let doc = self.doc.as_ref().unwrap().clone();
                        let completion = cx.update(|cx| crate::pin::tracked(doc, pos, cx));
                        completion.recv().await.context("贴图窗口已关闭")??;
                    }
                    Step::Collage => {
                        let label = if self.paths.is_empty() {
                            "截图"
                        } else {
                            "文件"
                        };
                        let pending = cx
                            .update(|cx| crate::collage::tracked(label, image, self.private, cx))?;
                        if let Some(rx) = pending {
                            rx.recv().await.context("拼图窗口已关闭")??;
                        }
                    }
                    Step::Text => {
                        let (lang, fmt) = cx.update(|cx| {
                            let p = cx.global::<Prefs>();
                            (p.ocr_lang, p.quick_format)
                        });
                        let token = stop.clone();
                        let result = cx
                            .background_executor()
                            .spawn(async move {
                                ocr::recognize_with(&image, lang, ocr::Layout::Block, &token)
                                    .map(|s| fmt.apply(&s.text))
                            })
                            .await?;
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        cx.update(|cx| crate::copy_text(result, cx))?;
                    }
                }
                self.next += 1;
            }
            self.at += 1;
            self.doc = None;
            self.pixels = None;
            self.next = 0;
        }
        Ok(())
    }
}
pub fn start(mut batch: Batch, cx: &mut App) -> Result<()> {
    ensure!(!super::busy(cx), "请先结束当前组合动作");
    feedback::dismiss(cx);
    let id = crate::document::unique_id();
    let stop = Arc::new(AtomicBool::new(false));
    cx.set_global(Running {
        id,
        status: batch.title(),
        stop: stop.clone(),
    });
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(350))
            .await;
        cx.update(|cx| {
            if cx.try_global::<Running>().is_some_and(|r| r.id == id) {
                feedback::show(feedback::Note::Working, cx)
            }
        })
    })
    .detach();
    cx.spawn(async move |cx| {
        let result = batch.run(stop.clone(), cx).await;
        cx.update(|cx| {
            cx.remove_global::<Running>();
            let note = if stop.load(Ordering::Acquire) {
                feedback::Note::Finished("已停止   ·   已完成的操作保留".into())
            } else if let Err(e) = result {
                let msg = format!("{e:#}");
                feedback::Note::Problem(msg, Box::new(batch))
            } else {
                if !batch.private
                    && let Some(path) = batch.last_saved
                {
                    cx.global_mut::<Core>().info = format!("已保存  {}", path.display());
                }
                let n = batch.at;
                feedback::Note::Finished(format!("已完成 {} 张    {}", n, batch.plan.label()))
            };
            feedback::show(note, cx)
        });
    })
    .detach();
    Ok(())
}
