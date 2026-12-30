//! Decode on a worker. Keep compressed input immutable and only a rolling
//! cache of composited frames. Backward seeks outside it replay the decoder,
//! so GIF disposal and APNG blend operations stay correct.
use anyhow::{Context, Result, bail, ensure};
use image::{
    AnimationDecoder, Frames, ImageDecoder, ImageFormat, RgbaImage,
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
};
use std::{
    collections::VecDeque,
    fs::File,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

const MIB: usize = 1024 * 1024;
const MAX_BYTES: usize = 96 * MIB;
const CACHE: usize = 32 * MIB;
const MAX_INDEX: usize = 100_000;
pub const LAST: usize = usize::MAX;
#[derive(Clone)]
pub struct Sample {
    pub index: usize,
    pub delay: u32,
    pub image: Arc<RgbaImage>,
}
type Job = (u64, usize);
pub struct Request(pub async_channel::Sender<Job>);
pub enum Reply {
    Frame {
        serial: u64,
        frame: Sample,
        count: Option<usize>,
    },
    Done(Option<String>),
}
/// Test header bytes before allocating a worker. Imported files only. A
/// plain text card containing a path must not cause a file to be opened.
pub fn candidate(path: &Path) -> Option<PathBuf> {
    let mut file = File::open(path).ok()?;
    let mut first = [0; 32];
    file.read_exact(&mut first).ok()?;
    let animated = match image::guess_format(&first).ok()? {
        ImageFormat::Gif => true,
        ImageFormat::WebP => &first[12..16] == b"VP8X" && first[20] & 2 != 0,
        ImageFormat::Png => {
            // acTL precedes the first IDAT. Skip ancillary profiles without
            // scanning their compressed data for what could be a false match.
            use std::io::{Seek, SeekFrom};
            file.seek(SeekFrom::Start(8)).ok()?;
            for _ in 0..1024 {
                let mut chunk = [0; 8];
                file.read_exact(&mut chunk).ok()?;
                match &chunk[4..] {
                    b"acTL" => return Some(path.to_owned()),
                    b"IDAT" | b"IEND" => return None,
                    _ => {}
                }
                let n = u32::from_be_bytes(chunk[..4].try_into().ok()?);
                file.seek(SeekFrom::Current(i64::from(n) + 4)).ok()?;
            }
            false
        }
        _ => false,
    };
    animated.then(|| path.to_owned())
}
fn validated<'a, D: ImageDecoder + AnimationDecoder<'a> + 'a>(
    mut decoder: D,
    size: (u32, u32),
) -> Result<Frames<'a>> {
    ensure!(decoder.dimensions() == size, "动图尺寸发生变化，请重新打开");
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(176 * MIB as u64);
    decoder.set_limits(limits)?;
    Ok(decoder.into_frames())
}
fn frames(bytes: &[u8], size: (u32, u32)) -> Result<Frames<'_>> {
    let input = Cursor::new(bytes);
    match image::guess_format(bytes)? {
        ImageFormat::Gif => validated(GifDecoder::new(input)?, size),
        ImageFormat::WebP => validated(WebPDecoder::new(input)?, size),
        ImageFormat::Png => {
            let mut png = PngDecoder::new(input)?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(176 * MIB as u64);
            png.set_limits(limits)?;
            ensure!(
                png.dimensions() == size && png.is_apng()?,
                "不是有效的 APNG"
            );
            Ok(png.apng()?.into_frames())
        }
        _ => bail!("格式不支持动图播放"),
    }
}
struct Decoder<'a> {
    bytes: &'a [u8],
    size: (u32, u32),
    iter: Frames<'a>,
    next: usize,
    count: Option<usize>,
    capacity: usize,
    samples: VecDeque<Sample>,
}
impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8], size: (u32, u32)) -> Result<Self> {
        let pixels = u64::from(size.0) * u64::from(size.1);
        ensure!((1..=4096 * 2304).contains(&pixels), "单帧过大，保留静态图");
        Ok(Self {
            bytes,
            size,
            iter: frames(bytes, size)?,
            next: 0,
            count: None,
            capacity: (CACHE / (pixels as usize * 4)).clamp(1, 120),
            samples: VecDeque::new(),
        })
    }
    fn get(&mut self, requested: usize, interrupted: impl Fn() -> bool) -> Result<Option<Sample>> {
        loop {
            if interrupted() {
                return Ok(None);
            }
            let wanted = match self.count {
                Some(n) if requested == LAST => n - 1,
                Some(n) => requested % n,
                None => requested,
            };
            if let Some(sample) = self.samples.iter().find(|a| a.index == wanted) {
                return Ok(Some(sample.clone()));
            }
            if wanted < self.next {
                self.iter = frames(self.bytes, self.size)?;
                self.next = 0;
                self.samples.clear();
            }
            if let Some(item) = self.iter.next() {
                ensure!(self.next < MAX_INDEX, "动图超过十万帧");
                let frame = item?;
                let (n, d) = frame.delay().numer_denom_ms();
                let delay = if n == 0 {
                    100
                } else {
                    n.div_ceil(d.max(1)).clamp(16, 60_000)
                };
                let img = frame.into_buffer();
                ensure!(img.dimensions() == self.size, "解码后的帧尺寸不一致");
                if self.samples.len() >= self.capacity {
                    self.samples.pop_front();
                }
                self.samples.push_back(Sample {
                    index: self.next,
                    delay,
                    image: Arc::new(img),
                });
                self.next += 1;
            } else {
                ensure!(
                    self.next > 0 && self.count.is_none_or(|c| c == self.next),
                    "动图缺少图像帧"
                );
                self.count = Some(self.next);
            }
        }
    }
}
fn worker(
    path: PathBuf,
    sz: (u32, u32),
    jobs: async_channel::Receiver<Job>,
    updates: &async_channel::Sender<Reply>,
) -> Result<()> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX_BYTES as u64,
        "动图大于 96 MiB，仅显示静态图"
    );
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() == meta.len() as usize, "动图文件已改变");
    let mut dec = Decoder::new(&bytes, sz)?;
    let first = dec.get(0, || false)?.context("无法读取首帧")?;
    if dec.get(1, || jobs.is_closed())?.is_none() || dec.count == Some(1) {
        return Ok(());
    }
    if updates
        .send_blocking(Reply::Frame {
            serial: 0,
            frame: first,
            count: None,
        })
        .is_err()
    {
        return Ok(());
    }
    while let Ok((serial, index)) = jobs.recv_blocking() {
        let Some(frame) = dec.get(index, || jobs.is_closed() || !jobs.is_empty())? else {
            continue;
        };
        if updates
            .send_blocking(Reply::Frame {
                serial,
                frame,
                count: dec.count,
            })
            .is_err()
        {
            break;
        }
    }
    Ok(())
}
pub fn start(path: PathBuf, size: (u32, u32)) -> Result<(Request, async_channel::Receiver<Reply>)> {
    let (request, jobs) = async_channel::bounded(1);
    let (updates, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("nekopix-frames".into())
        .spawn(move || {
            let message = worker(path, size, jobs, &updates)
                .err()
                .map(|e| format!("{e}"));
            let _ = updates.send_blocking(Reply::Done(message));
        })?;
    Ok((Request(request), rx))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(n: u8) -> Vec<u8> {
        use image::{Delay, Frame, Rgba, codecs::gif::GifEncoder};
        let mut bytes = vec![];
        {
            let mut out = GifEncoder::new(&mut bytes);
            for i in 0..n {
                let img = RgbaImage::from_pixel(18, 9, Rgba([i * 50, 0, 0, 255]));
                out.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(80 + i as u32 * 10, 1),
                ))
                .unwrap();
            }
        }
        bytes
    }
    #[test]
    fn past_cache_rewinds_and_wraps_with_timing() {
        let b = sample(5);
        let mut dec = Decoder::new(&b, (18, 9)).unwrap();
        dec.capacity = 2;
        for (wanted, i) in [(0, 0), (1, 1), (4, 4), (2, 2), (LAST, 4), (5, 0), (8, 3)] {
            let frame = dec.get(wanted, || false).unwrap().unwrap();
            assert_eq!(frame.index, i);
            assert_eq!(frame.image.get_pixel(0, 0)[0], i as u8 * 50);
            assert_eq!(frame.delay, 80 + 10 * i as u32);
            assert!(dec.samples.len() <= 2);
        }
        assert_eq!(dec.count, Some(5));
        assert!(dec.get(0, || true).unwrap().is_none());
        assert!(Decoder::new(&b, (20, 20)).is_err());
    }
    #[test]
    fn static_gif_does_not_start_playback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.gif");
        std::fs::write(&path, sample(1)).unwrap();
        let (_tx, rx) = start(candidate(&path).unwrap(), (18, 9)).unwrap();
        assert!(matches!(rx.recv_blocking(), Ok(Reply::Done(None))));
    }
}
