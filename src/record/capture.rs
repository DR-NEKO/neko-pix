use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Engine {
    #[default]
    Auto,
    Software,
    Jetson,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}
impl Corner {
    pub fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "左上",
            Self::TopRight => "右上",
            Self::BottomLeft => "左下",
            Self::BottomRight => "右下",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub fps: u8,
    pub delay: u8,
    pub cursor: bool,
    #[serde(default)]
    pub clicks: bool,
    #[serde(default)]
    pub modifiers: bool,
    pub mic: Option<String>,
    pub system: Option<String>,
    pub camera: Option<String>,
    pub corner: Corner,
    pub mirror: bool,
    pub round: bool,
    pub camera_size: u8,
    pub engine: Engine,
    pub edit: bool,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            fps: 30,
            delay: 0,
            cursor: true,
            clicks: false,
            modifiers: false,
            mic: None,
            system: None,
            camera: None,
            corner: Corner::default(),
            mirror: true,
            round: true,
            camera_size: 22,
            engine: Engine::Auto,
            edit: false,
        }
    }
}
pub fn jetson() -> bool {
    Path::new("/dev/v4l2-nvenc").exists() || Path::new("/dev/nvhost-msenc").exists()
}
impl Plan {
    pub fn audio_label(&self) -> &'static str {
        match (self.system.is_some(), self.mic.is_some()) {
            (true, true) => "双轨",
            (true, false) => "系统音",
            (false, true) => "麦克风",
            _ => "无声",
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!((1..=60).contains(&self.fps), "帧率范围为 1 – 60");
        ensure!(self.delay <= 60, "倒计时最长 60 秒");
        ensure!(
            (10..=50).contains(&self.camera_size),
            "画中画大小范围为 10% – 50%"
        );
        ensure!(
            self.camera
                .as_ref()
                .is_none_or(|s| s.is_empty() || devices::camera_id(s)),
            "请使用 /dev/video 设备"
        );
        Ok(())
    }
    fn audio(&self) -> impl Iterator<Item = &str> {
        [self.system.as_deref(), self.mic.as_deref()]
            .into_iter()
            .flatten()
    }
    pub fn use_hardware(&self, area: Rect) -> bool {
        self.engine != Engine::Software
            && jetson()
            && self.camera.is_none()
            && area.w >= 160
            && area.h >= 128
            && area.w <= 4096
            && area.h <= 4096
            && area.w % 2 == 0
            && area.h % 2 == 0
            && self.audio().all(|s| {
                s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))
            })
    }
    pub fn picture(&self, area: Rect) -> (i32, i32, i32, i32) {
        let size = (area.w.min(area.h) * i32::from(self.camera_size) / 100).max(4) & !1;
        let w = if self.round {
            size
        } else {
            (size * 4 / 3).min(area.w - 4) & !1
        };
        let gap = (area.w.min(area.h) / 30).clamp(2, 20) & !1;
        let x = if matches!(self.corner, Corner::TopLeft | Corner::BottomLeft) {
            gap
        } else {
            area.w - gap - w
        };
        let y = if matches!(self.corner, Corner::TopLeft | Corner::TopRight) {
            gap
        } else {
            area.h - gap - size
        };
        (x & !1, y & !1, w, size)
    }
    fn camera_filter(&self, area: Rect, input: usize) -> String {
        let (x, y, w, h) = self.picture(area);
        let mirror = if self.mirror { "hflip," } else { "" };
        let mask = if self.round {
            ",format=yuva420p,geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='if(lte(hypot(X-W/2,Y-H/2),W/2-1),255,0)'"
        } else {
            ""
        };
        format!(
            "[{input}:v]{mirror}scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1,setpts=N/(FRAME_RATE*TB){mask}[cam];[0:v]setpts=N/(FRAME_RATE*TB)[desk];[desk][cam]overlay=x={x}:y={y}:eof_action=pass,pad=ceil(iw/2)*2:ceil(ih/2)*2:0:0:black[out]"
        )
    }
    fn software(&self, area: Rect, display: &str, pattern: &str) -> Command {
        let mut cmd = ffmpeg();
        cmd.args([
            "-stdin",
            "-thread_queue_size",
            "4",
            "-probesize",
            "32",
            "-fpsprobesize",
            "0",
            "-f",
            "x11grab",
            "-framerate",
            &self.fps.to_string(),
            "-draw_mouse",
            if self.cursor { "1" } else { "0" },
            "-video_size",
            &format!("{}x{}", area.w, area.h),
            "-i",
            &format!("{display}+{},{}", area.x, area.y),
        ]);
        for source in self.audio() {
            cmd.args([
                "-thread_queue_size",
                "64",
                "-probesize",
                "32",
                "-analyzeduration",
                "1",
                "-f",
                "pulse",
                "-name",
                "NekoPix",
                "-sample_rate",
                "48000",
                "-channels",
                "2",
                "-fragment_size",
                "3840",
                "-i",
                source,
            ]);
        }
        let count = self.audio().count();
        if let Some(camera) = &self.camera {
            cmd.args([
                "-thread_queue_size",
                "6",
                "-fpsprobesize",
                "2",
                "-f",
                "v4l2",
                "-i",
                camera,
                "-filter_complex_threads",
                "2",
                "-filter_complex",
                &self.camera_filter(area, 1 + count),
                "-map",
                "[out]",
            ]);
        } else {
            // The input is exactly the selected rectangle. Only pad the output.
            cmd.args([
                "-map",
                "0:v:0",
                "-vf",
                // x11grab is already paced. Index actual samples so a wall
                // clock step cannot insert or erase seconds of video.
                &format!(
                    "settb=1/{},setpts=N,pad=ceil(iw/2)*2:ceil(ih/2)*2:0:0:black",
                    self.fps
                ),
            ]);
        }
        if count == 0 {
            cmd.arg("-an");
        } else {
            for id in 1..=count {
                cmd.args(["-map", &format!("{id}:a:0")]);
            }
            cmd.args(["-c:a", "pcm_s16le", "-af", "asetpts=N/SR/TB"]);
        }
        cmd.args([
            "-r",
            &self.fps.to_string(),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-crf",
            "22",
            "-threads:v",
            "3",
            "-g",
            &(u16::from(self.fps) * 2).to_string(),
            "-f",
            "segment",
            "-segment_time",
            "6",
            "-segment_format",
            "matroska",
            "-reset_timestamps",
            "1",
            pattern,
        ]);
        cmd.stdin(Stdio::piped());
        cmd
    }
    fn nvidia(&self, area: Rect, display: &str, pattern: &str) -> Result<Command> {
        ensure!(
            display
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b)),
            "X11 地址不支持硬件录屏"
        );
        let mut cmd = Command::new("gst-launch-1.0");
        let fps = i32::from(self.fps);
        let bitrate =
            ((area.w as i64 * area.h as i64 * fps as i64) * 15 / 100).clamp(2_000_000, 60_000_000);
        // GStreamer XImageSrc uses inclusive end coordinates. No shell is used.
        cmd.args([
            "-q",
            "-e",
            "ximagesrc",
            &format!("display-name={display}"),
            "use-damage=false",
            &format!("show-pointer={}", self.cursor),
            &format!("startx={}", area.x),
            &format!("starty={}", area.y),
            &format!("endx={}", area.x + area.w - 1),
            &format!("endy={}", area.y + area.h - 1),
            "!",
            &format!(
                "video/x-raw,width={},height={},framerate={fps}/1",
                area.w, area.h
            ),
            "!",
            "queue",
            "max-size-buffers=3",
            "!",
            "videoconvert",
            "!",
            "video/x-raw,format=RGBA",
            "!",
            "nvvidconv",
            "!",
            "video/x-raw(memory:NVMM),format=NV12",
            "!",
            "nvv4l2h264enc",
            &format!("bitrate={bitrate}"),
            &format!("iframeinterval={}", fps * 2),
            "insert-sps-pps=true",
            "!",
            "h264parse",
            "!",
            "queue",
            "!",
            "mux.video",
            "splitmuxsink",
            "name=mux",
            &format!("location={pattern}"),
            "max-size-time=6000000000",
            "muxer-factory=matroskamux",
            "async-finalize=true",
        ]);
        for (i, id) in self.audio().enumerate() {
            cmd.args([
                "pulsesrc",
                &format!("device={id}"),
                "client-name=NekoPix",
                "!",
                "audioconvert",
                "!",
                "audioresample",
                "!",
                "audio/x-raw,format=S16LE,channels=2,rate=48000",
                "!",
                "queue",
                "!",
                &format!("mux.audio_{i}"),
            ]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        Ok(cmd)
    }
}
pub(super) struct Active {
    hints: Option<crate::xdesktop::hints::Guard>,
    encoder: Encoder,
    hardware: bool,
}
impl Active {
    pub fn start(spec: &Plan, area: Rect, dir: &Path, index: u32, hardware: bool) -> Result<Self> {
        spec.validate()?;
        check_area(area, Desktop::open()?.size())?;
        runtime::check_space(dir)?;
        let display = std::env::var("DISPLAY").context("未找到 X11 显示器")?;
        let pattern = format!("part{index:06}-%06d.mkv");
        let mut cmd = if hardware {
            spec.nvidia(area, &display, &pattern)?
        } else {
            spec.software(area, &display, &pattern)
        };
        cmd.current_dir(dir);
        Ok(Self {
            hints: crate::xdesktop::hints::Guard::open(area, spec.clicks, spec.modifiers)?,
            encoder: Encoder::spawn(cmd)?,
            hardware,
        })
    }
    pub fn running(&mut self) -> Result<()> {
        if let Some(status) = self.encoder.status()? {
            self.encoder.check(status, 0)?;
            bail!("录制已中断，请检查显示器、音视频设备与磁盘");
        }
        Ok(())
    }
    pub fn close(mut self) -> Result<()> {
        self.hints.take();
        if self.hardware {
            if self.encoder.status()?.is_none() {
                // The live child has not been reaped. -e sends EOS on SIGINT,
                // closing Matroska indexes before gst-launch exits.
                unsafe {
                    libc::kill(self.encoder.child.id() as i32, libc::SIGINT);
                }
            }
        } else if let Some(mut input) = self.encoder.child.stdin.take() {
            let _ = input.write_all(b"q\n");
        }
        self.encoder
            .finish(Duration::from_secs(12), u64::from(!self.hardware))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn webcam_remains_inside_odd_selection_in_all_corners() {
        for size in [10, 22, 50] {
            for round in [true, false] {
                for corner in [
                    Corner::TopLeft,
                    Corner::TopRight,
                    Corner::BottomLeft,
                    Corner::BottomRight,
                ] {
                    let spec = Plan {
                        camera_size: size,
                        round,
                        corner,
                        ..Default::default()
                    };
                    for (w, h) in [(16, 16), (321, 1201), (2310, 417)] {
                        let (x, y, cw, ch) = spec.picture(Rect::new(0, 0, w, h));
                        assert!(x >= 0 && y >= 0 && x + cw <= w && y + ch <= h);
                        assert!(cw > 0 && ch > 0 && (cw | ch | x | y) & 1 == 0);
                    }
                }
            }
        }
    }
    #[test]
    #[ignore = "integration test requires FFmpeg with lavfi"]
    fn pip_uses_real_filters_and_respects_mask_and_mirror() {
        // A red/blue test chart is the second video input. The actual capture
        // filter is exercised unchanged, without opening any hardware device.
        for round in [true, false] {
            for mirror in [true, false] {
                let plan = Plan {
                    mirror,
                    round,
                    camera_size: 40,
                    corner: Corner::TopRight,
                    ..Plan::default()
                };
                let area = Rect::new(0, 0, 320, 200);
                let (x, y, w, h) = plan.picture(area);
                let mut cmd = runtime::tool("ffmpeg");
                let raw=cmd.args(["-nostdin","-v","error","-filter_complex_threads","2","-f","lavfi","-i","color=black:size=320x200:rate=24:duration=0.2",
                    "-f","lavfi","-i","color=red:size=200x200:rate=24:duration=0.2,drawbox=x=100:y=0:w=100:h=200:t=fill:color=blue",
                    "-filter_complex",&plan.camera_filter(area,1),"-map","[out]","-pix_fmt","rgb24","-f","rawvideo","-frames:v","1","pipe:1"]).output().unwrap();
                assert!(
                    raw.status.success(),
                    "{}",
                    String::from_utf8_lossy(&raw.stderr)
                );
                assert_eq!(raw.stdout.len(), 320 * 200 * 3);
                let pixel = |x: i32, y: i32| {
                    let offset = ((y * 320 + x) * 3) as usize;
                    (raw.stdout[offset], raw.stdout[offset + 2])
                };
                let (r, b) = pixel(x + w / 4, y + h / 2);
                assert_eq!(mirror, b > 200 && r < 30);
                assert_eq!(!mirror, r > 200 && b < 30);
                let (r, b) = pixel(x + 2, y + 2);
                assert_eq!(round, r < 30 && b < 30);
                assert_eq!(pixel(10, 180), (0, 0));
            }
        }
    }
}
