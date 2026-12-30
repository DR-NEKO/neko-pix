//! Exports never rewrite the source. Unedited H.264 can be remuxed without
//! quality loss. The edit list refers to source milliseconds, including after
//! repeated cuts. Preview and export share the same audio gain and cut graph.
use super::*;
use project::Meta;
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Mp4,
    Gif,
    Webp,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Gif => "GIF",
            Self::Webp => "WebP",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub spans: Vec<Range<u32>>,
    pub system: u16,
    pub mic: u16,
    pub scale: u16,
    pub format: Format,
    pub animation_rate: u8,
}
impl Edit {
    pub fn original(length: u32) -> Self {
        Self {
            spans: std::iter::once(0..length).collect(),
            system: 100,
            mic: 100,
            scale: 100,
            format: Format::Mp4,
            animation_rate: 12,
        }
    }
    pub fn load(movie: &Movie) -> Self {
        let path = movie.edit_path();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.is_file()
            && meta.len() < 65536
            && let Ok(data) = fs::read(path)
            && let Ok(edit) = serde_json::from_slice::<Self>(&data)
            && edit.validate(movie.duration).is_ok()
        {
            return edit;
        }
        Self::original(movie.duration)
    }
    pub fn store(&self, movie: &Movie) -> Result<()> {
        if movie.private() {
            return Ok(());
        }
        self.validate(movie.duration)?;
        crate::prefs::atomic_write(&movie.edit_path(), &serde_json::to_vec(self)?)
    }
    pub fn validate(&self, len: u32) -> Result<()> {
        ensure!(
            !self.spans.is_empty() && self.spans.len() <= 512,
            "剪辑区间无效"
        );
        let mut last = 0;
        for span in &self.spans {
            ensure!(
                !span.is_empty() && span.start >= last && span.end <= len,
                "剪辑点超出录屏"
            );
            last = span.end;
        }
        ensure!(
            self.mic <= 200
                && self.system <= 200
                && (10..=100).contains(&self.scale)
                && (1..=60).contains(&self.animation_rate),
            "声音或画面设置无效"
        );
        Ok(())
    }
    pub fn duration(&self) -> u32 {
        self.spans.iter().map(|r| r.end - r.start).sum()
    }
    pub fn size(&self, meta: &Meta) -> (u32, u32) {
        let dim = |n: u32| {
            ((n * u32::from(self.scale) + 50) / 100)
                .max(2)
                .next_multiple_of(2)
        };
        (dim(meta.width), dim(meta.height))
    }
    /// Rebase both audio and video on the same input seek point.
    pub(super) fn seek(&self, mut pos: u32) -> (u32, Self) {
        let mut result = self.clone();
        pos = pos.min(self.duration().saturating_sub(1));
        result.spans.clear();
        let mut offset = None;
        for span in &self.spans {
            if pos >= span.end - span.start {
                pos -= span.end - span.start;
                continue;
            }
            let start = span.start + pos;
            let base = *offset.get_or_insert(start);
            result.spans.push(start - base..span.end - base);
            pos = 0;
        }
        (offset.unwrap_or_default(), result)
    }
    fn expression(&self) -> String {
        self.spans
            .iter()
            .map(|r| {
                format!(
                    "gte(t,{:.3})*lt(t,{:.3})",
                    r.start as f64 / 1000.,
                    r.end as f64 / 1000.
                )
            })
            .collect::<Vec<_>>()
            .join("+")
    }
    pub(super) fn video(&self, fps: u8) -> String {
        format!(
            "fps={fps},select='{}',setpts=N/({fps}*TB)",
            self.expression()
        )
    }
    pub(super) fn audio(&self, meta: &Meta) -> Option<String> {
        let mut graph = String::new();
        let mut inputs = vec![];
        for (index, gain) in [
            meta.system.then_some(self.system),
            meta.mic.then_some(self.mic),
        ]
        .into_iter()
        .flatten()
        .enumerate()
        {
            if gain == 0 {
                continue;
            }
            let name = format!("[s{index}]");
            graph.push_str(&format!(
                "[0:a:{index}]aresample=48000:async=1:min_hard_comp=0.010:first_pts=0,volume={:.3}{name};",
                gain as f64 / 100.
            ));
            inputs.push(name);
        }
        if inputs.is_empty() {
            return None;
        }
        graph.push_str(&inputs.concat());
        if inputs.len() > 1 {
            graph.push_str("amix=inputs=2:duration=longest:normalize=0,");
        }
        // Normalize timing in 10 ms chunks so cuts crossing source segments
        // stay aligned even when devices deliver packets of different sizes.
        // FFmpeg 4.4 can duplicate a previous segment when soft drift
        // compensation runs after amix. Correct gaps on each input instead.
        graph.push_str(&format!(
            "asetnsamples=n=480:p=0,aselect='{}',asetpts=N/SR/TB,apad,atrim=duration={:.3}[mix]",
            self.expression(),
            self.duration() as f64 / 1000.
        ));
        Some(graph)
    }
    pub fn export(
        &self,
        movie: &Movie,
        options: &crate::export::Options,
        progress: std::sync::Arc<Progress>,
    ) -> Result<PathBuf> {
        self.validate(movie.duration)?;
        let meta = movie.meta();
        let (w, h) = self.size(meta);
        let (dir, stem) =
            options.target_ext((w, h), crate::export::Stamp::now(), self.format.extension())?;
        DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&dir)
            .context("无法创建录屏目录")?;
        runtime::check_space(&dir)?;
        let dest = dir.join(format!("{stem}.{}", self.format.extension()));
        let output = Output::new(&dest)?;
        let mut cmd = ffmpeg();
        cmd.args(["-nostdin", "-threads", "2", "-f", "matroska", "-i"])
            .arg(movie.path())
            .args([
                "-map",
                "0:v:0",
                "-map_metadata",
                "-1",
                "-map_chapters",
                "-1",
                "-filter_complex_threads",
                "2",
            ]);
        let unchanged = self.duration() == movie.duration && self.scale == 100;
        let video = format!(
            "{},scale={w}:{h}:flags=lanczos,setsar=1",
            self.video(meta.fps)
        );
        if self.format == Format::Mp4 {
            if unchanged {
                cmd.args(["-c:v", "copy"]);
            } else {
                cmd.args([
                    "-vf",
                    &video,
                    "-r",
                    &meta.fps.to_string(),
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "20",
                    "-threads:v",
                    "3",
                ]);
            }
            if let Some(graph) = self.audio(meta) {
                cmd.args([
                    "-filter_complex",
                    &graph,
                    "-map",
                    "[mix]",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "160k",
                ]);
            } else {
                cmd.arg("-an");
            }
            cmd.args(["-movflags", "+faststart"]);
        } else {
            let filter = format!("{video},fps={}", self.animation_rate);
            animation(&mut cmd, self.format, &filter);
        }
        cmd.arg(&output.temporary).stdin(Stdio::null());
        let mut encoder = Encoder::track(cmd, progress.clone())?;
        // A remux has no video encoder. FFmpeg 6.1 may report time
        // without a frame count in this case. Verify the actual MP4 below.
        let min = if self.format == Format::Mp4 { 0 } else { 2 };
        encoder.finish(
            Duration::from_secs((u64::from(self.duration()) / 100).max(90)),
            min,
        )?;
        if self.format == Format::Mp4 {
            check_mp4(&output.temporary, (w, h), self.audio(meta).is_some())?;
        } else {
            check_animation(&output.temporary, self.format)?;
        }
        ensure!(!progress.cancelled(), "已取消导出");
        output.publish()
    }
}
fn check_mp4(path: &Path, size: (u32, u32), audio: bool) -> Result<()> {
    let mut cmd = runtime::tool("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-f",
        "mov",
        "-show_entries",
        "stream=codec_type,codec_name,width,height,nb_frames:format=duration",
        "-of",
        "json",
        "-i",
    ])
    .arg(path);
    let report = devices::probe(cmd, Duration::from_secs(15))
        .context("无法检查 MP4，请确认 ffprobe 已安装")?;
    validate_mp4(&serde_json::from_slice(&report)?, size, audio)
}
fn validate_mp4(report: &serde_json::Value, (w, h): (u32, u32), audio: bool) -> Result<()> {
    let streams = report["streams"].as_array().context("MP4 没有视频轨道")?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .context("MP4 缺少画面")?;
    let frames = video["nb_frames"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    ensure!(
        video["width"] == w && video["height"] == h && video["codec_name"] == "h264" && frames > 0,
        "MP4 画面无效，原片仍可重新导出"
    );
    let seconds = report["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.);
    ensure!(seconds.is_finite() && seconds > 0., "MP4 缺少有效时长");
    let mut tracks = streams.iter().filter(|s| s["codec_type"] == "audio");
    if audio {
        ensure!(
            tracks.next().is_some_and(|s| s["codec_name"] == "aac"),
            "MP4 音轨丢失"
        );
    }
    ensure!(tracks.next().is_none(), "MP4 含有意外音轨");
    Ok(())
}
pub(super) fn animation(cmd: &mut Command, format: Format, filter: &str) {
    cmd.arg("-an");
    if format == Format::Gif {
        // A per-frame palette bounds memory independently of clip duration.
        let graph = format!(
            "{filter},split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=bayer"
        );
        cmd.args(["-vf", &graph, "-c:v", "gif"]);
    } else {
        cmd.args([
            "-vf",
            filter,
            "-c:v",
            "libwebp",
            "-quality",
            "80",
            "-compression_level",
            "3",
        ]);
    }
    cmd.args(["-loop", "0"]);
}
pub(super) fn check_animation(path: &Path, format: Format) -> Result<()> {
    if format == Format::Webp {
        let decoder = image::codecs::webp::WebPDecoder::new(BufReader::new(File::open(path)?))?;
        ensure!(decoder.has_animation(), "WebP 只有一帧，请录制更长的内容");
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copied_streams_are_verified_from_mp4_not_ffmpeg_progress() {
        let mut probe = serde_json::json!({
            "streams":[{"codec_type":"video","codec_name":"h264","width":322,"height":162,"nb_frames":"88"}],
            "format":{"duration":"7.332"}
        });
        assert!(validate_mp4(&probe, (322, 162), false).is_ok());
        assert!(validate_mp4(&probe, (322, 162), true).is_err());
        probe["streams"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"codec_type":"audio","codec_name":"aac"}));
        assert!(validate_mp4(&probe, (322, 162), true).is_ok());
        assert!(validate_mp4(&probe, (322, 162), false).is_err());
        probe["streams"][0]["nb_frames"] = "0".into();
        assert!(validate_mp4(&probe, (322, 162), true).is_err());
    }
    fn meta() -> Meta {
        Meta {
            width: 691,
            height: 289,
            fps: 30,
            system: true,
            mic: true,
            camera: false,
            hardware: false,
            stamp: 0,
        }
    }
    #[test]
    fn rebasing_preserves_exclusive_cut_boundaries() {
        let mut edit = Edit::original(9000);
        edit.spans = vec![200..3200, 5000..5500, 7000..8200];
        let (start, rest) = edit.seek(2999);
        assert_eq!(start, 3199);
        assert_eq!(rest.spans, vec![0..1, 1801..2301, 3801..5001]);
        assert_eq!(edit.seek(3000).0, 5000);
        assert_eq!(edit.seek(3500).0, 7000);
        assert_eq!(edit.duration(), 4700);
        assert!(edit.validate(9000).is_ok());
        edit.spans.push(7100..7200);
        assert!(edit.validate(9000).is_err());
    }
    #[test]
    fn track_routing_preserves_indices_on_mute_and_on_single_mic() {
        let mut edit = Edit::original(5321);
        let mut meta = meta();
        assert_eq!(edit.size(&meta), (692, 290));
        assert!(edit.audio(&meta).unwrap().contains("amix="));
        edit.scale = 50;
        assert_eq!(edit.size(&meta), (346, 146));
        edit.system = 0;
        let g = edit.audio(&meta).unwrap();
        assert!(g.starts_with("[0:a:1]"));
        assert!(!g.contains("amix"));
        meta.system = false;
        assert!(edit.audio(&meta).unwrap().starts_with("[0:a:0]"));
        edit.mic = 0;
        assert!(edit.audio(&meta).is_none());
    }
}
