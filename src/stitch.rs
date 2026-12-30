//! Register successive captures of one fixed viewport. Only the output pixels
//! plus a byte-bounded undo journal of replaced seams and sample columns
//! are retained. The optional edits always refer to the uncut strip.
use crate::ranges::Excerpts;
use std::{collections::VecDeque, ops::Range};
const UNDO_BYTES: usize = 32 * 1024 * 1024;
struct Patch {
    length: u32,
    seam: usize,
    overwritten: Vec<u8>,
    samples: Vec<Row>,
}
impl Patch {
    fn bytes(&self) -> usize {
        self.overwritten.len() + std::mem::size_of_val(self.samples.as_slice())
    }
}
use image::{RgbaImage, imageops};

const MAX_BYTES: usize = 192 * 1024 * 1024;
const MAX_LENGTH: u32 = 60_000;
const LIMIT_ERROR: &str = "长图已达到内存或长度上限，请完成这张图后分段截取";
const OVERLAP_ERROR: &str = "没有找到可靠的重叠区域，请回到上次位置，再向前滚动一小段";
const SAMPLES: usize = 48;
type Row = [[u8; 3]; SAMPLES];

pub struct Stitcher {
    width: u32,
    frame_height: u32,
    length: u32,
    horizontal: bool,
    pixels: Vec<u8>,
    previous: Vec<Row>,
    undo: VecDeque<Patch>,
    pub reverse: Option<(u32, usize)>,
    bytes: usize,
    pub cuts: Excerpts,
}

impl Stitcher {
    pub fn new(first: RgbaImage) -> Self {
        let (width, frame_height) = first.dimensions();
        let previous = if frame_height <= MAX_LENGTH && first.len() <= MAX_BYTES {
            sample(&first)
        } else {
            Vec::new()
        };
        Self {
            width,
            frame_height,
            length: frame_height,
            horizontal: false,
            undo: Default::default(),
            reverse: None,
            bytes: 0,
            cuts: Excerpts::new(frame_height),
            pixels: first.into_raw(),
            previous,
        }
    }

    /// Scroll to the right. Rotation maps increasing source x to increasing y.
    pub fn horizontal(first: RgbaImage) -> Self {
        let mut state = Self::new(imageops::rotate90(&first));
        state.horizontal = true;
        state
    }

    /// Length along the scrolling direction, i.e. width for a horizontal strip.
    pub fn height(&self) -> u32 {
        self.length
    }

    /// A skipped or rejected frame never changes the last accepted position.
    pub fn append(&mut self, next: RgbaImage) -> Result<bool, String> {
        self.reverse = None;
        let (w, h) = next.dimensions();
        let dims = if self.horizontal { (h, w) } else { (w, h) };
        if dims != (self.width, self.frame_height) {
            return Err("截图区域大小发生变化，请恢复原始区域或重新开始".into());
        }
        if self.width < 8 || self.frame_height < 16 {
            return Err("选区太小，请扩大滚动截图范围".into());
        }
        if self.previous.is_empty() {
            return Err(LIMIT_ERROR.into());
        }
        let next = if self.horizontal {
            imageops::rotate90(&next)
        } else {
            next
        };
        let rows = sample(&next);
        let (shift, seam) = match align(&self.previous, &rows) {
            Ok(None) => return Ok(false),
            Ok(Some(pair)) => pair,
            Err(err) => {
                // Suggest an exact saved boundary only. A reverse displacement on
                // repeating content alone is not reliable enough to discard it.
                if !self.undo.is_empty()
                    && let Ok(Some((back, _))) = align(&rows, &self.previous)
                {
                    let position = self.length - back as u32;
                    if let Some((steps, patch)) = self
                        .undo
                        .iter()
                        .rev()
                        .enumerate()
                        .find(|(_, p)| p.length == position)
                        && matches!(align(&patch.samples, &rows), Ok(None))
                    {
                        self.reverse = Some((back as u32, steps + 1));
                    }
                }
                return Err(err);
            }
        };

        let length = self.length + shift as u32;
        let stride = self.width as usize * 4;
        let bytes = stride.checked_mul(length as usize).ok_or(LIMIT_ERROR)?;
        if length > MAX_LENGTH || bytes > MAX_BYTES {
            return Err(LIMIT_ERROR.into());
        }
        if bytes > self.pixels.capacity() {
            // Grow in chunks. Keep fallible allocations ahead of any mutation.
            let target = bytes
                .max(self.pixels.capacity().saturating_mul(2))
                .min(MAX_BYTES);
            self.pixels
                .try_reserve_exact(target - self.pixels.len())
                .map_err(|_| LIMIT_ERROR)?;
        }
        // Splice inside the shared moving content. The initial header survives,
        // as does only the newest footer. No fixed-bar heights are assumed.
        let keep = (self.length - self.frame_height) as usize + shift + seam;
        let seam_byte = keep * stride;
        let size = self.pixels.len() - seam_byte + std::mem::size_of_val(self.previous.as_slice());
        while self.bytes + size > UNDO_BYTES || self.undo.len() >= 128 {
            let Some(old) = self.undo.pop_front() else {
                break;
            };
            self.bytes -= old.bytes();
        }
        let mut overwritten = Vec::new();
        if size <= UNDO_BYTES
            && overwritten
                .try_reserve_exact(self.pixels.len() - seam_byte)
                .is_ok()
        {
            overwritten.extend_from_slice(&self.pixels[seam_byte..]);
            self.undo.push_back(Patch {
                length: self.length,
                seam: seam_byte,
                overwritten,
                samples: std::mem::take(&mut self.previous),
            });
            self.bytes += size;
        } else {
            // Never let undo skip over an unjournaled splice.
            self.undo.clear();
            self.bytes = 0;
        }
        self.cuts.resize(length);
        self.pixels.truncate(seam_byte);
        self.pixels
            .extend_from_slice(&next.as_raw()[seam * stride..self.frame_height as usize * stride]);
        self.length = length;
        self.previous = rows;
        Ok(true)
    }

    pub fn rollback(&mut self) -> bool {
        let Some(patch) = self.undo.pop_back() else {
            return false;
        };
        self.reverse = None;
        self.bytes -= patch.bytes();
        self.pixels.truncate(patch.seam);
        self.pixels.extend_from_slice(&patch.overwritten);
        self.length = patch.length;
        self.cuts.resize(patch.length);
        self.previous = patch.samples;
        true
    }
    pub fn can_rollback(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn cross(&self) -> u32 {
        self.width
    }
    pub fn dimensions(&self, length: u32) -> (u32, u32) {
        if self.horizontal {
            (length, self.width)
        } else {
            (self.width, length)
        }
    }
    fn row_ids(&self, range: Range<u32>) -> Vec<u32> {
        self.cuts.subslice(range).into_iter().flatten().collect()
    }
    // Bounded box sampler for narrow text. Allocate only the current preview (even
    // when displaying a 60k-pixel panorama), never a full RGBA clone.
    pub fn preview(&self, range: Range<u32>, scale: f32) -> RgbaImage {
        let rows = self.row_ids(range);
        assert!(!rows.is_empty() && self.width != 0);
        let scaled = |v: usize| ((v as f32 * scale).round() as u32).max(1);
        let cross = scaled(self.width as usize);
        let len = scaled(rows.len());
        let from = |x: u32, y: u32| {
            if scale >= 1. {
                let i = (rows[y as usize] as usize * self.width as usize + x as usize) * 4;
                return image::Rgba(self.pixels[i..i + 4].try_into().unwrap());
            }
            let sy = rows.len();
            let sx = self.width as usize;
            let top = y as usize * sy / len as usize;
            let left = x as usize * sx / cross as usize;
            let dy = ((y + 1) as usize * sy / len as usize - top).max(1);
            let dx = ((x + 1) as usize * sx / cross as usize - left).max(1);
            let (ny, nx) = (dy.min(4), dx.min(4));
            let mut sum = [0u32; 4];
            for j in 0..ny {
                let r = rows[top + (2 * j + 1) * dy / (2 * ny)] as usize;
                for k in 0..nx {
                    let i = (r * sx + left + (2 * k + 1) * dx / (2 * nx)) * 4;
                    for c in 0..4 {
                        sum[c] += self.pixels[i + c] as u32;
                    }
                }
            }
            let n = (nx * ny) as u32;
            image::Rgba(sum.map(|v| ((v + n / 2) / n) as u8))
        };
        if self.horizontal {
            RgbaImage::from_fn(len, cross, |x, y| from(cross - 1 - y, x))
        } else {
            RgbaImage::from_fn(cross, len, from)
        }
    }
    fn extract(&self, range: Range<u32>) -> RgbaImage {
        if self.horizontal {
            return self.preview(range, 1.);
        }
        let mut pixels = Vec::with_capacity(self.width as usize * range.len() * 4);
        let stride = self.width as usize * 4;
        for part in self.cuts.subslice(range) {
            pixels.extend_from_slice(
                &self.pixels[part.start as usize * stride..part.end as usize * stride],
            );
        }
        RgbaImage::from_raw(self.width, (pixels.len() / stride) as u32, pixels).unwrap()
    }
    pub fn save_segments(&self, prefs: &crate::export::Options) -> anyhow::Result<usize> {
        use crate::export::{Format, Stamp, commit};
        let len = self.cuts.len();
        let step = (4_194_304 / self.width).clamp(1, 2048);
        let (dir, stem) = prefs.target_ext(self.dimensions(len), Stamp::now(), "png")?;
        let opts = crate::export::Options {
            format: Format::Png,
            ..Default::default()
        };
        let mut count = 0;
        for start in (0..len).step_by(step as usize) {
            let part = self.extract(start..(start + step).min(len));
            let bytes = opts.encode(&part, part.dimensions())?;
            let name = format!("{stem}-{:03}", count + 1);
            commit(&dir, &name, "png", &bytes)
                .map_err(|err| anyhow::anyhow!("已写入 {count} 张，其余保存失败  {err}"))?;
            count += 1
        }
        Ok(count)
    }
    pub fn finish(mut self) -> RgbaImage {
        self.undo.clear();
        // Compact in place. Source spans are sorted, non-overlapping and
        // always at or beyond their destination.
        if !self.cuts.identity() {
            let mut out = 0usize;
            let stride = self.width as usize * 4;
            for part in self.cuts.subslice(0..self.cuts.len()) {
                let bytes = part.start as usize * stride..part.end as usize * stride;
                let n = bytes.len();
                self.pixels.copy_within(bytes, out);
                out += n
            }
            self.pixels.truncate(out);
            self.length = self.cuts.len();
        }
        let out = RgbaImage::from_raw(self.width, self.length, self.pixels)
            .expect("the stitch buffer contains complete RGBA rows");
        if self.horizontal {
            imageops::rotate270(&out)
        } else {
            out
        }
    }
}

fn sample(image: &RgbaImage) -> Vec<Row> {
    let (w, h) = image.dimensions();
    if w == 0 {
        return Vec::new();
    }
    // Exclude thin side gutters on either side, including the scrollbar.
    let inset = (w / 10).min(20);
    let columns: [u32; SAMPLES] = std::array::from_fn(|i| {
        inset + ((2 * i + 1) as u32 * (w - 2 * inset)) / (2 * SAMPLES as u32)
    });
    (0..h)
        .map(|y| {
            columns.map(|x| {
                let [r, g, b, _] = image[(x, y)].0;
                [r, g, b]
            })
        })
        .collect()
}

fn distance(a: &Row, b: &Row) -> u32 {
    // Limit the influence of a single bright animated pixel.
    a.iter()
        .zip(b)
        .map(|(p, q)| {
            p[0].abs_diff(q[0])
                .max(p[1].abs_diff(q[1]))
                .max(p[2].abs_diff(q[2]))
                .min(64) as u32
        })
        .sum()
}

fn align(prev: &[Row], next: &[Row]) -> Result<Option<(usize, usize)>, String> {
    let h = prev.len();
    // Static rows carry no evidence of motion. Small pixel noise, blinking
    // cursors and unchanged page chrome should not vote for a displacement.
    let changed: Vec<_> = (0..h)
        .filter_map(|y| {
            let delta = distance(&prev[y], &next[y]);
            (delta > SAMPLES as u32 * 2).then_some((y, delta))
        })
        .collect();
    if changed.len() <= (h / 100).max(2) {
        return Ok(None);
    }

    let top = changed[0].0;
    let bottom = changed.last().unwrap().0 + 1;
    let overlap = (h / 5).max(8);
    let max_shift = (bottom - top).saturating_sub(overlap);
    // Bound search cost independently of viewport height squared. Both the
    // current and displaced observations must fit inside the moving region.
    let step = changed.len().div_ceil(128);
    let probes: Vec<_> = changed.iter().copied().step_by(step).collect();
    let min_votes = (probes.len() / 7).max(4);
    let mut best = (0.0f32, 0);
    let mut runner_up = 0.0f32;
    'search: for shift in 1..=max_shift {
        let votes = probes.partition_point(|&(y, _)| y + shift < bottom);
        if votes < min_votes {
            break;
        }
        let mut support = 0.0;
        for (i, &(y, delta)) in probes[..votes].iter().enumerate() {
            // Even perfect remaining rows cannot reach the acceptance score
            // or compete as a plausible second offset.
            if support + ((votes - i) as f32) < 0.64 * votes as f32 {
                continue 'search;
            }
            let diff = distance(&prev[y + shift], &next[y]);
            // Reward exact correspondence, but allow local redraws and minor
            // antialiasing changes when alignment clearly improves the match.
            support += if diff == 0 {
                1.0
            } else {
                0.85 * (1.0 - 2.0 * diff as f32 / delta as f32).max(0.0)
            };
        }
        let score = support / votes as f32;
        if score > best.0 {
            runner_up = best.0;
            best = (score, shift);
        } else {
            runner_up = runner_up.max(score);
        }
    }
    let (score, shift) = best;
    if score < 0.70 {
        return Err(OVERLAP_ERROR.into());
    }
    if score - runner_up < 0.055 {
        return Err(
            "画面有重复内容，无法确定拼接位置，请缩小滚动距离或选择包含更多不同内容的区域".into(),
        );
    }

    // Check all informative rows after the sparse search. Cut near the middle
    // of the overlap at a row that actually agrees, never at a sticky edge.
    let center = (top + bottom - shift) / 2;
    let mut checked = 0;
    let mut matched = 0;
    let mut seam = top;
    for (y, delta) in changed {
        if y + shift >= bottom {
            break;
        }
        checked += 1;
        if distance(&prev[y + shift], &next[y]) * 4 <= delta {
            matched += 1;
            if matched == 1 || y.abs_diff(center) < seam.abs_diff(center) {
                seam = y;
            }
        }
    }
    if matched * 10 < checked * 7 {
        return Err(OVERLAP_ERROR.into());
    }
    Ok(Some((shift, seam)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn row_pixel(x: u32, y: u32) -> Rgba<u8> {
        let value = y.wrapping_mul(375_593_411) ^ x.wrapping_mul(426_438_011);
        let bytes = value.to_le_bytes();
        Rgba([bytes[3], bytes[2], bytes[1], 255])
    }

    fn page(offset: u32) -> RgbaImage {
        RgbaImage::from_fn(120, 160, |x, y| row_pixel(x, y + offset))
    }

    #[test]
    fn exact_frames_tiny_noise_and_multiple_steps() {
        let mut stitch = Stitcher::new(page(0));
        assert_eq!(stitch.append(page(0)), Ok(false));
        let mut noisy = page(0);
        noisy.put_pixel(50, 50, Rgba([0; 4]));
        assert_eq!(stitch.append(noisy), Ok(false));
        for offset in [24, 80, 153] {
            assert_eq!(stitch.append(page(offset)), Ok(true));
            assert_eq!(stitch.height(), 160 + offset);
        }
        assert_eq!(stitch.finish(), RgbaImage::from_fn(120, 313, row_pixel));
    }

    #[test]
    fn rejected_frame_does_not_corrupt_the_next_match() {
        let mut stitch = Stitcher::new(page(50));
        assert!(stitch.append(page(209)).is_err());
        assert!(stitch.append(page(12)).is_err());
        assert!(stitch.append(RgbaImage::new(123, 160)).is_err());
        assert_eq!(stitch.height(), 160);
        assert_eq!(stitch.append(page(102)), Ok(true));
        assert_eq!(
            stitch.finish(),
            RgbaImage::from_fn(120, 212, |x, y| row_pixel(x, y + 50))
        );
    }

    #[test]
    fn one_header_and_one_footer_despite_moving_scrollbar() {
        let frame = |offset: u32| {
            RgbaImage::from_fn(120, 160, |x, y| {
                if x >= 110 {
                    Rgba([offset as u8, 50, 0, 255])
                } else if !(18..146).contains(&y) {
                    row_pixel(x, 800 + y)
                } else {
                    row_pixel(x, y + offset)
                }
            })
        };
        let mut stitch = Stitcher::new(frame(0));
        for offset in [20, 75, 123] {
            assert_eq!(stitch.append(frame(offset)), Ok(true));
        }
        let output = stitch.finish();
        assert_eq!(output.dimensions(), (120, 283));
        for y in 0..283 {
            let src = if y < 18 {
                800 + y
            } else if y >= 269 {
                800 + y - 123
            } else {
                y
            };
            for x in 0..110 {
                assert_eq!(output[(x, y)], row_pixel(x, src));
            }
        }
    }

    #[test]
    fn ambiguous_stripes_are_not_silently_stitched() {
        let striped = |offset| RgbaImage::from_fn(120, 160, |x, y| row_pixel(x, (y + offset) % 12));
        let mut stitch = Stitcher::new(striped(0u32));
        assert!(stitch.append(striped(4u32)).is_err());
        assert_eq!(stitch.height(), 160);
    }

    #[test]
    fn sparse_lines_on_plain_background() {
        let doc = |x: u32, y: u32| {
            if y % 20 < 9 && x < 90 {
                row_pixel(x, y)
            } else {
                Rgba([255; 4])
            }
        };
        let mut stitch = Stitcher::new(RgbaImage::from_fn(120, 160, doc));
        let frame = RgbaImage::from_fn(120, 160, |x, y| doc(x, y + 37));
        assert_eq!(stitch.append(frame), Ok(true));
        assert_eq!(stitch.finish(), RgbaImage::from_fn(120, 197, doc));
    }

    #[test]
    fn undo_restores_exact_footer_before_realignment() {
        let mut first = page(0);
        let mut b = page(30);
        for y in 146..160 {
            for x in 0..120 {
                first[(x, y)] = Rgba([1; 4]);
                b[(x, y)] = Rgba([1; 4]);
            }
        }
        let mut stitch = Stitcher::new(first.clone());
        assert!(stitch.append(b).unwrap());
        assert!(stitch.rollback());
        assert!(!stitch.rollback());
        assert_eq!(stitch.preview(0..160, 1.), first);
        assert!(stitch.append(page(18)).unwrap());
        assert_eq!(stitch.height(), 178)
    }
    #[test]
    fn clipped_segments_equal_the_preview_in_either_direction() {
        for horizontal in [true, false] {
            let orient = |p: RgbaImage| {
                if horizontal {
                    imageops::rotate270(&p)
                } else {
                    p
                }
            };
            let mut st = if horizontal {
                Stitcher::horizontal(orient(page(0)))
            } else {
                Stitcher::new(page(0))
            };
            st.append(orient(page(70))).unwrap();
            st.cuts.edit(15..208, true).unwrap();
            st.cuts.edit(22..60, false).unwrap();
            let expected = orient(RgbaImage::from_fn(120, 155, |x, y| {
                row_pixel(x, y + 15 + if y >= 22 { 38 } else { 0 })
            }));
            assert_eq!(st.preview(0..155, 1.), expected);
            assert_eq!(st.extract(0..155), expected);
            assert_eq!(st.finish(), expected);
        }
    }
    #[test]
    fn reverse_requires_a_verified_saved_position_and_explicit_rollback() {
        let mut st = Stitcher::new(page(0));
        st.append(page(41)).unwrap();
        st.append(page(92)).unwrap();
        assert!(st.append(page(7)).is_err());
        assert_eq!(st.reverse, None);
        assert!(st.append(page(0)).is_err());
        assert_eq!(st.reverse, Some((92, 2)));
        assert_eq!(st.height(), 252);
        assert!(st.rollback());
        assert_eq!(st.reverse, None);
        assert!(st.rollback());
        assert!(st.append(page(60)).unwrap());
        assert_eq!(st.finish(), RgbaImage::from_fn(120, 220, row_pixel));
    }
    #[test]
    fn rightward_scroll_preserves_orientation() {
        let mut stitch = Stitcher::horizontal(imageops::rotate270(&page(0)));
        assert_eq!(stitch.append(imageops::rotate270(&page(44))), Ok(true));
        assert_eq!(stitch.height(), 204);
        assert_eq!(
            stitch.finish(),
            imageops::rotate270(&RgbaImage::from_fn(120, 204, row_pixel))
        );
    }
}
