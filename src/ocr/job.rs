//! Dropping a job suppresses callbacks and tells the worker to stop the
//! native OCR process. A replacement job never receives a previous result.
use super::{Language, Layout, OcrResult, PIN_MIN_CONFIDENCE, recognize_filtered, text::TextMap};
use crate::annotations::Annotations;
use gpui::{Context, Task};
use image::RgbaImage;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

// Only background recognition joins this queue. A manual request never
// has to wait for the pins restored at startup. The permit stays with
// the worker until Tesseract actually exits, even if the pin is closed.
struct Permit(&'static async_channel::Sender<()>);
impl Permit {
    async fn acquire() -> Self {
        static SLOT: OnceLock<(async_channel::Sender<()>, async_channel::Receiver<()>)> =
            OnceLock::new();
        let (tx, rx) = SLOT.get_or_init(|| {
            let (tx, rx) = async_channel::bounded(1);
            tx.try_send(()).unwrap();
            (tx, rx)
        });
        rx.recv().await.expect("static OCR queue");
        Self(tx)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        let _ = self.0.try_send(());
    }
}

pub struct Job {
    cancelled: Arc<AtomicBool>,
    _task: Task<()>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release)
    }
}
impl Job {
    pub fn passive<T: 'static>(
        language: Language,
        cx: &mut Context<T>,
        source: impl FnOnce(&T, &gpui::App) -> Option<(Arc<RgbaImage>, Annotations)> + 'static,
        complete: impl FnOnce(&mut T, Option<TextMap>, &mut Context<T>) + 'static,
    ) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let task = cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            let permit = Permit::acquire().await;
            // Let a new screenshot/recording start without competing for CPU.
            while cx.update(|cx| crate::editor::busy(cx)) {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
            }
            let Ok(Some((base, marks))) = weak.update(cx, |s, cx| source(s, cx)) else {
                return;
            };
            let map = cx
                .background_executor()
                .spawn(async move {
                    let _permit = permit;
                    if token.load(Ordering::Acquire) {
                        return None;
                    }
                    let pixels = if marks.is_empty() {
                        base
                    } else {
                        Arc::new(marks.render(&base))
                    };
                    let result = recognize_filtered(
                        &pixels,
                        language,
                        Layout::Block,
                        &token,
                        Some(PIN_MIN_CONFIDENCE),
                    )
                    .ok()?;
                    // Bound retained glyph boxes for very dense, very long images.
                    // Explicit OCR is still available without this cache limit.
                    (result.text.len() <= 64 * 1024 && !token.load(Ordering::Acquire))
                        .then(|| TextMap::new(&result))
                })
                .await;
            let _ = weak.update(cx, |s, cx| complete(s, map, cx));
        });
        Self {
            cancelled,
            _task: task,
        }
    }

    pub fn pin<T: 'static>(
        image: Arc<RgbaImage>,
        language: Language,
        cx: &mut Context<T>,
        complete: impl FnOnce(&mut T, anyhow::Result<OcrResult>, &mut Context<T>) + 'static,
    ) -> Self {
        Self::run(
            image,
            language,
            Layout::Block,
            Some(PIN_MIN_CONFIDENCE),
            cx,
            complete,
        )
    }
    pub fn start<T: 'static>(
        image: Arc<RgbaImage>,
        language: Language,
        layout: Layout,
        cx: &mut Context<T>,
        complete: impl FnOnce(&mut T, anyhow::Result<OcrResult>, &mut Context<T>) + 'static,
    ) -> Self {
        Self::run(image, language, layout, None, cx, complete)
    }
    fn run<T: 'static>(
        image: Arc<RgbaImage>,
        language: Language,
        layout: Layout,
        min_confidence: Option<f32>,
        cx: &mut Context<T>,
        complete: impl FnOnce(&mut T, anyhow::Result<OcrResult>, &mut Context<T>) + 'static,
    ) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    recognize_filtered(&image, language, layout, &token, min_confidence)
                })
                .await;
            let _ = weak.update(cx, |s, cx| complete(s, result, cx));
        });
        Self {
            cancelled,
            _task: task,
        }
    }
}
