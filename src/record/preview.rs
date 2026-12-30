//! Decode into a bounded queue. Dropping the player immediately closes both
//! decoders, including during scrubbing. No TCP, HTTP, or arbitrary demuxers.
use super::*;
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use std::io::Read;
use std::sync::{
    Arc,
    mpsc::{self, Receiver, TryRecvError},
};

const RATE: u32 = 12;
pub struct Player {
    video: Child,
    audio: Option<Child>,
    rx: Receiver<Arc<RenderImage>>,
    offset: u32,
    duration: u32,
    running: bool,
    started: Option<Instant>,
    pub audio_error: bool,
    next: u32,
}
pub struct Update {
    pub frame: Option<Arc<RenderImage>>,
    pub position: u32,
    pub done: bool,
}
fn decode(movie: &Movie, seek: u32) -> Command {
    let mut cmd = runtime::tool("ffmpeg");
    cmd.args([
        "-nostdin",
        "-loglevel",
        "error",
        "-threads",
        "2",
        "-filter_threads",
        "2",
        "-filter_complex_threads",
        "2",
        "-ss",
        &format!("{:.3}", seek as f64 / 1000.),
        "-f",
        "matroska",
        "-i",
    ])
    .arg(movie.path());
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    runtime::on_parent_exit(&mut cmd, libc::SIGKILL);
    cmd
}
fn terminate(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
}
impl Player {
    pub fn open(movie: &Movie, edit: &Edit, pos: u32, playing: bool, sound: bool) -> Result<Self> {
        let duration = edit.duration();
        let meta = movie.meta();
        let frame = 1000u32.div_ceil(u32::from(meta.fps));
        let offset = pos.min(duration.saturating_sub(frame + 1));
        let (seek, rest) = edit.seek(offset);
        let (vw, vh) = meta.dimensions();
        let factor = (1024. / vw as f32).min(576. / vh as f32).min(1.);
        let w = (vw as f32 * factor).round().max(2.) as u32;
        let h = (vh as f32 * factor).round().max(2.) as u32;
        let mut cmd = decode(movie, seek);
        let filter = if playing {
            format!(
                "{},fps={RATE},scale={w}:{h}:flags=bilinear",
                rest.video(meta.fps)
            )
        } else {
            cmd.args(["-frames:v", "1"]);
            format!("scale={w}:{h}:flags=bilinear")
        };
        cmd.args([
            "-map", "0:v:0", "-vf", &filter, "-an", "-pix_fmt", "bgra", "-f", "rawvideo",
            "-threads", "1", "pipe:1",
        ]);
        let mut video = cmd
            .stdout(Stdio::piped())
            .spawn()
            .context("无法启动预览解码器")?;
        let mut pipe = video.stdout.take().unwrap();
        let (sender, rx) = mpsc::sync_channel(2);
        let mut player = Self {
            video,
            audio: None,
            rx,
            offset: pos.min(duration),
            duration,
            running: playing,
            started: None,
            audio_error: false,
            next: 0,
        };
        thread::Builder::new()
            .name("neko-pix-preview".into())
            .spawn(move || {
                loop {
                    let mut bytes = vec![0u8; (w * h * 4) as usize];
                    if pipe.read_exact(&mut bytes).is_err() {
                        break;
                    }
                    // The pipe delivers BGRA in GPUI texture order directly.
                    let pixels = RgbaImage::from_raw(w, h, bytes).unwrap();
                    if sender
                        .send(Arc::new(RenderImage::new([Frame::new(pixels)])))
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        if playing
            && sound
            && let Some(graph) = rest.audio(meta)
        {
            let mut audio = decode(movie, seek);
            player.audio = audio
                .args([
                    "-filter_complex",
                    &graph,
                    "-map",
                    "[mix]",
                    "-vn",
                    "-f",
                    "pulse",
                    "-buffer_duration",
                    "100",
                    "NekoPix",
                ])
                .stdout(Stdio::null())
                .spawn()
                .ok();
            player.audio_error = player.audio.is_none();
        }
        Ok(player)
    }
    pub fn poll(&mut self) -> Result<Update> {
        if let Some(audio) = self.audio.as_mut()
            && let Some(status) = audio.try_wait()?
        {
            self.audio_error = !status.success();
            self.audio = None;
        }
        let elapsed = self.started.map_or(0, |t| t.elapsed().as_millis() as u32);
        let mut frame = None;
        let mut done = false;
        while self.next.saturating_mul(1000) / RATE <= elapsed {
            match self.rx.try_recv() {
                Ok(texture) => {
                    frame = Some(texture);
                    self.started.get_or_insert_with(Instant::now);
                    self.next += 1;
                    if !self.running {
                        done = true;
                        break;
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    ensure!(self.next > 0, "当前帧解码失败，请移动播放头后重试");
                    done = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        let position = if done && self.running {
            self.duration
        } else {
            self.offset.saturating_add(elapsed).min(self.duration)
        };
        Ok(Update {
            frame,
            position,
            done,
        })
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        terminate(&mut self.video);
        if let Some(audio) = self.audio.as_mut() {
            terminate(audio)
        }
    }
}
