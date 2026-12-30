//! GPUI's linear sampler sees only four texels. In a small pin that skips
//! whole strokes. Integrate each output pixel over its full source footprint.
use super::Pin;
use gpui::{Context, RenderImage, Task, Window};
use image::{Frame, RgbaImage};
use std::{sync::Arc, time::Duration};

pub(super) struct Reduction {
    size: (u32, u32),
    pub texture: Option<Arc<RenderImage>>,
    _job: Task<()>,
}

impl Pin {
    pub(super) fn clear_reduction(&mut self, win: &mut Window) {
        if let Some(old) = self.reduction.take().and_then(|v| v.texture) {
            let _ = win.drop_image(old);
        }
    }

    pub(super) fn reduced(
        &mut self,
        size: (u32, u32),
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(cache) = &self.reduction
            && cache.size == size
        {
            return cache.texture.clone();
        }
        self.clear_reduction(win);
        let src = self.preview.size(0);
        let (w, h) = (src.width.0 as u32, src.height.0 as u32);
        if size.0 > w
            || size.1 > h
            || size == (w, h)
            || self.live.is_some()
            || self
                .movie
                .as_ref()
                .is_some_and(super::motion::Movie::active)
        {
            return None;
        }
        let source = self.preview.clone();
        // A wheel burst continues to draw the existing preview. Only the
        // settled size needs a new texture. Dropping the task cancels delivery
        // when replacing, hiding, or resizing this pin.
        let job = cx.spawn(async move |weak, cx| {
            if w * h > 640 * 1024 {
                cx.background_executor()
                    .timer(Duration::from_millis(55))
                    .await;
            }
            let (source, texture) = cx
                .background_executor()
                .spawn(async move {
                    let pixels = source.as_bytes(0).expect("pin preview has one BGRA frame");
                    let small = area_average(pixels, (w, h), size);
                    // The preview is already in GPUI's BGRA byte order.
                    (source, Arc::new(RenderImage::new([Frame::new(small)])))
                })
                .await;
            let _ = weak.update(cx, |pin, cx| {
                if let Some(cache) = &mut pin.reduction
                    && cache.size == size
                    && Arc::ptr_eq(&pin.preview, &source)
                {
                    cache.texture = Some(texture);
                    cx.notify();
                }
            });
        });
        self.reduction = Some(Reduction {
            size,
            texture: None,
            _job: job,
        });
        None
    }
}

// Both axes are at most 8192 texels. Integer overlap is exact for fractional
// zoom too. Compute associated colors so invisible RGB cannot tint a cutout.
fn area_average(bytes: &[u8], (w, h): (u32, u32), (dw, dh): (u32, u32)) -> RgbaImage {
    debug_assert!(dw <= w && dh <= h && w.max(h) <= 8192);
    let src = bytes.as_chunks::<4>().0;
    let mut out = RgbaImage::new(dw, dh);
    let area = u64::from(w) * u64::from(h);
    for (y, row) in out
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(dw as usize)
        .enumerate()
    {
        let top = y as u32 * h;
        let bottom = top + h;
        for (x, dst) in row.iter_mut().enumerate() {
            let left = x as u32 * w;
            let right = left + w;
            let mut sum = [0u64; 4];
            for j in top / dh..bottom.div_ceil(dh) {
                let dy = bottom.min((j + 1) * dh) - top.max(j * dh);
                for i in left / dw..right.div_ceil(dw) {
                    let dx = right.min((i + 1) * dw) - left.max(i * dw);
                    let p = src[(j * w + i) as usize];
                    let weight = u64::from(dx * dy) * u64::from(p[3]);
                    for k in 0..3 {
                        sum[k] += weight * u64::from(p[k]);
                    }
                    sum[3] += weight;
                }
            }
            let alpha = sum[3];
            if let Some(divisor) = std::num::NonZeroU64::new(alpha) {
                for k in 0..3 {
                    dst[k] = ((sum[k] + alpha / 2) / divisor) as u8;
                }
                dst[3] = ((alpha + area / 2) / area) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thin_stripes_do_not_disappear_between_sampler_taps() {
        let row = [
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        ];
        let image = area_average(row.repeat(16).as_flattened(), (8, 8), (2, 2));
        assert!(image.pixels().all(|p| p.0 == [128, 128, 128, 255]));
    }

    #[test]
    fn fractional_coverage_preserves_color_without_transparent_fringes() {
        let row = [[200, 90, 0, 255], [255, 255, 255, 0], [0, 60, 90, 255]];
        let image = area_average(row.as_flattened(), (3, 1), (2, 1));
        assert_eq!(image.get_pixel(0, 0).0, [200, 90, 0, 170]);
        assert_eq!(image.get_pixel(1, 0).0, [0, 60, 90, 170]);
        assert_eq!(
            area_average(&[255; 60], (3, 5), (2, 3)).as_raw(),
            &[255; 24]
        );
    }
}
