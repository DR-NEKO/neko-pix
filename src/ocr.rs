//! Local OCR for flattened images. The caller runs this on a worker thread.
pub mod format;
mod job;
pub mod language;
pub mod text;
mod tiles;
use crate::document::Rect;
use anyhow::{Context, Result, bail, ensure};
use image::{
    ExtendedColorType, GrayImage, ImageEncoder, Luma, RgbaImage, codecs::png::PngEncoder, imageops,
};
pub use job::Job;
pub use language::Language;
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const BORDER: u32 = 12;
const LIMIT: Duration = Duration::from_secs(45);
const TIMEOUT: &str = "文字识别超时，请缩小选区再试";
const LANG_HELP: &str = "缺少识别语言包，请安装 tesseract-ocr-chi-sim 或 tesseract-ocr-eng";

#[derive(Debug, Clone, serde::Serialize)]
pub struct Word {
    pub line: usize,
    pub text: String,
    /// Left, top, width, height in the original image, before OCR preprocessing.
    pub rect: (i32, i32, u32, u32),
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OcrResult {
    pub text: String,
    pub words: Vec<Word>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Block,
    Sparse,
    Code,
}

pub(crate) const EMPTY: &str = "未识别到文字，请框选更清晰的文字区域后重试";
const CANCELLED: &str = "已取消文字识别";
pub fn recognize_with(
    image: &RgbaImage,
    language: Language,
    layout: Layout,
    cancel: &AtomicBool,
) -> Result<OcrResult> {
    recognize_filtered(image, language, layout, cancel, None)
}

// Pin selection must not intercept drags over low-confidence marks. Keep
// the full evidence for redaction, explicit correction and CLI exports.
const PIN_MIN_CONFIDENCE: f32 = 30.;
fn recognize_filtered(
    image: &RgbaImage,
    language: Language,
    layout: Layout,
    cancel: &AtomicBool,
    min_confidence: Option<f32>,
) -> Result<OcrResult> {
    let (w, h) = image.dimensions();
    crate::export::check_size(w, h)?;
    ensure!(!cancel.load(Ordering::Acquire), CANCELLED);
    let model = language.resolve(cancel)?;
    let tiles = tiles::tiles(w as i32, h as i32);
    let mut words = vec![];
    for tile in &tiles {
        ensure!(!cancel.load(Ordering::Acquire), CANCELLED);
        if tile.area == Rect::of(image) {
            return run_tile(image, &model, layout, cancel, min_confidence).and_then(nonempty);
        }
        let image = tile.area.crop(image);
        let result = run_tile(&image, &model, layout, cancel, min_confidence)?;
        words.extend(result.words.into_iter().filter_map(|word| tile.own(word)));
        ensure!(words.len() <= 150_000, "单张文字过多，请分段识别");
    }
    nonempty(tiles::join(words))
}
/// File recognition is usable offline without DISPLAY or the GUI process.
pub fn cli(args: &[String], scan: bool) -> Result<()> {
    let path = args.first().context("请提供图片文件")?;
    let mut json = false;
    let mut fmt = format::Format::default();
    let mut layout = Layout::Block;
    let mut language = crate::prefs::Prefs::load()?.ocr_lang;
    let mut extra = args[1..].iter();
    while let Some(arg) = extra.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--merge" if !scan => fmt.merge = true,
            "--smart-space" if !scan && fmt.space == format::Space::Original => {
                fmt.space = format::Space::Clean
            }
            "--remove-space" if !scan && fmt.space == format::Space::Original => {
                fmt.space = format::Space::None
            }
            "--zh-punctuation" if !scan && fmt.punctuation == format::Punctuation::Original => {
                fmt.punctuation = format::Punctuation::Chinese
            }
            "--en-punctuation" if !scan && fmt.punctuation == format::Punctuation::Original => {
                fmt.punctuation = format::Punctuation::Ascii
            }
            "--lang" if !scan => {
                let id = extra.next().context("请提供语言代号")?;
                language = if id == "auto" {
                    Language::Mixed
                } else {
                    Language::single(id)?
                };
            }
            "--sparse" if !scan && layout == Layout::Block => layout = Layout::Sparse,
            "--code" if !scan && layout == Layout::Block => layout = Layout::Code,
            _ => bail!("无效或重复的参数 {arg}"),
        }
    }
    let image = crate::read_image(std::path::Path::new(path))?;
    if scan {
        let codes = crate::codes::scan(&image, true);
        if json {
            println!("{}", serde_json::to_string(&codes)?)
        } else {
            ensure!(!codes.is_empty(), "未识别到二维码或条码");
            for c in codes {
                println!(
                    "{}\t{}",
                    c.kind,
                    c.value
                        .chars()
                        .flat_map(|c| if c.is_control() {
                            c.escape_default().to_string().chars().collect::<Vec<_>>()
                        } else {
                            vec![c]
                        })
                        .collect::<String>()
                )
            }
        }
    } else {
        let mut data = recognize_with(&image, language, layout, &AtomicBool::new(false))?;
        if layout == Layout::Code {
            data.text = text::code_lines(&data).join("\n")
        }
        data.text = fmt.apply(&data.text);
        if json {
            println!("{}", serde_json::to_string(&data)?)
        } else {
            println!("{}", data.text)
        }
    }
    Ok(())
}
fn nonempty(result: OcrResult) -> Result<OcrResult> {
    ensure!(!result.words.is_empty(), EMPTY);
    Ok(result)
}
/// A wide crop often contains a single baseline. A block segmenter
/// sometimes returns duplicated fragments there, especially for CJK.
fn single_line(image: &GrayImage, scale: u32) -> bool {
    if image.width() < image.height() * 2 {
        return false;
    }
    let mut last = None;
    let mut active = 0;
    for (y, row) in image.rows().enumerate() {
        let threshold = (image.width() / 140).clamp(2, 10) as usize;
        if row.filter(|p| p[0] < 142).take(threshold).count() < threshold {
            continue;
        }
        if let Some(prev) = last
            && y - prev > (scale as usize * 5).max(6)
        {
            return false;
        }
        active += 1;
        last = Some(y);
    }
    active >= scale * 6
}
fn run_tile(
    image: &RgbaImage,
    model: &language::Spec,
    layout: Layout,
    cancel: &AtomicBool,
    min_confidence: Option<f32>,
) -> Result<OcrResult> {
    let (pixels, scale) = prepare(image);
    ensure!(!cancel.load(Ordering::Acquire), CANCELLED);
    let psm = if layout == Layout::Sparse {
        "11"
    } else if layout == Layout::Block && single_line(&pixels, scale) {
        "7"
    } else {
        "6"
    };
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            pixels.as_raw(),
            pixels.width(),
            pixels.height(),
            ExtendedColorType::L8,
        )
        .context("无法编码识别图像")?;
    drop(pixels);
    let mut command = Command::new("tesseract");
    command.env("OMP_THREAD_LIMIT", "2").args([
        "stdin",
        "stdout",
        "-l",
        model.code,
        "--psm",
        psm,
        "--dpi",
        "300",
        "-c",
        "tessedit_create_tsv=1",
    ]);
    if layout == Layout::Code {
        command.args([
            "-c",
            "preserve_interword_spaces=1",
            "-c",
            "load_system_dawg=0",
            "-c",
            "load_freq_dawg=0",
        ]);
    }
    if let Some(dir) = &model.dir {
        command.arg("--tessdata-dir").arg(dir);
    }
    let (tsv, _) = exchange_controlled(&mut command, png, Instant::now() + LIMIT, cancel)?;
    parse_rows(
        std::str::from_utf8(&tsv).context("识别结果不是有效的 UTF-8 文本")?,
        image.dimensions(),
        scale,
        min_confidence,
    )
}
fn select_languages(listing: &str) -> Result<&'static str> {
    let has = |lang: &str| listing.lines().any(|s| s.trim() == lang);
    match (has("chi_sim"), has("eng")) {
        (true, true) => Ok("chi_sim+eng"),
        (true, false) => Ok("chi_sim"),
        (false, true) => Ok("eng"),
        _ => bail!(LANG_HELP),
    }
}

// All three pipes must progress independently. In particular, a child that
// never consumes stdin must not block the thread enforcing the deadline.
fn pipe<T: Send + 'static>(
    task: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> mpsc::Receiver<io::Result<T>> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = tx.send(task());
    });
    rx
}

fn collect<T>(rx: mpsc::Receiver<io::Result<T>>, deadline: Instant) -> Result<T> {
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .context(TIMEOUT)?
        .context("与文字识别进程通信失败")
}

fn read_pipe(reader: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("文字识别结果过长"));
    }
    Ok(bytes)
}

#[cfg(test)]
fn exchange(
    command: &mut Command,
    input: Vec<u8>,
    deadline: Instant,
) -> Result<(Vec<u8>, Vec<u8>)> {
    exchange_controlled(command, input, deadline, &AtomicBool::new(false))
}
fn exchange_controlled(
    command: &mut Command,
    input: Vec<u8>,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(Vec<u8>, Vec<u8>)> {
    ensure!(Instant::now() < deadline, TIMEOUT);
    ensure!(!cancel.load(Ordering::Acquire), CANCELLED);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("无法启动本地文字识别，请安装 tesseract-ocr")?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let writer = pipe(move || stdin.write_all(&input));
    let output = pipe(move || read_pipe(stdout, 16 * 1024 * 1024));
    let errors = pipe(move || read_pipe(stderr, 256 * 1024));
    let status = loop {
        if cancel.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            bail!(CANCELLED)
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                result.context("等待文字识别进程失败")?;
                bail!(TIMEOUT);
            }
        }
    };
    let stderr = collect(errors, deadline)?;
    if !status.success() {
        let details = String::from_utf8_lossy(&stderr);
        if details.contains("Failed loading language") || details.contains("traineddata") {
            bail!(LANG_HELP);
        }
        bail!("本地文字识别失败，请检查 Tesseract 安装及语言包（{status}）");
    }
    collect(writer, deadline)?;
    Ok((collect(output, deadline)?, stderr))
}

fn prepare(image: &RgbaImage) -> (GrayImage, u32) {
    let (w, h) = image.dimensions();
    let mut gray = GrayImage::new(w, h);
    let mut dark = 0;
    for (dst, src) in gray.pixels_mut().zip(image.pixels()) {
        let [r, g, b, a] = src.0.map(u32::from);
        let luma = (77 * r + 150 * g + 29 * b + 128) >> 8;
        // Composite on white, including fully transparent clipboard pixels.
        let value = 255 - ((255 - luma) * a + 127) / 255;
        dst[0] = value as u8;
        dark += u32::from(value < 128);
    }
    if dark > w * h / 2 {
        imageops::invert(&mut gray);
    }

    // Upscale small terminal glyphs without multiplying full 4K frames.
    // Avoid magnifying already-large glyphs: on high-DPI CJK screenshots
    // that can introduce spurious glyph boundaries and substitutions.
    let mut runs = Vec::new();
    let mut height = 0;
    for row in gray.rows() {
        if row.filter(|pixel| pixel[0] < 142).take(4).count() >= 4 {
            height += 1
        } else {
            if height >= 5 {
                runs.push(height);
            }
            height = 0;
        }
    }
    if height >= 5 {
        runs.push(height);
    }
    runs.sort_unstable();
    let large = runs.get(runs.len() / 2).is_some_and(|&h| h >= 29);
    let scale = if !large && w * h <= 4_000_000 && w.max(h) <= 8_000 {
        2
    } else {
        1
    };
    let gray = if scale == 2 {
        imageops::resize(&gray, w * scale, h * scale, imageops::FilterType::Triangle)
    } else {
        gray
    };
    let mut padded =
        GrayImage::from_pixel(w * scale + 2 * BORDER, h * scale + 2 * BORDER, Luma([255]));
    imageops::replace(&mut padded, &gray, i64::from(BORDER), i64::from(BORDER));
    (padded, scale)
}

fn original_span(start: i32, length: u32, limit: u32, scale: u32) -> Option<(i32, u32)> {
    let origin = i64::from(start) - i64::from(BORDER);
    let scale = i64::from(scale);
    let left = origin.div_euclid(scale).max(0);
    let right = (origin + i64::from(length) + scale - 1)
        .div_euclid(scale)
        .min(i64::from(limit));
    (length > 0 && right > left).then_some((left as i32, (right - left) as u32))
}

fn needs_space(left: char, right: char) -> bool {
    let cjk = |c| matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff01}'..='\u{ff60}');
    !(cjk(left) && cjk(right)
        || "([{（《“‘".contains(left)
        || ".,!?;:)]}，。！？、；：）》”’".contains(right))
}

#[cfg(test)]
fn parse_tsv(tsv: &str, size: (u32, u32), scale: u32) -> Result<OcrResult> {
    parse_rows(tsv, size, scale, None).and_then(nonempty)
}
fn parse_rows(
    tsv: &str,
    size: (u32, u32),
    scale: u32,
    min_confidence: Option<f32>,
) -> Result<OcrResult> {
    ensure!(
        tsv.starts_with("level\tpage_num\t"),
        "无法解析文字识别结果，请检查 Tesseract 的 TSV 支持"
    );
    let mut result = OcrResult {
        text: String::new(),
        words: Vec::new(),
    };
    let mut previous_line = None;
    let mut line_number = 0;
    for row in tsv.lines() {
        let fields: Vec<_> = row.splitn(12, '\t').collect();
        if fields.len() != 12 || fields[0] != "5" {
            continue;
        }
        if let Some(min) = min_confidence
            && !fields[10]
                .parse::<f32>()
                .is_ok_and(|score| (min..=100.).contains(&score))
        {
            continue;
        }
        let word = fields[11].trim();
        let Some(first) = word.chars().next() else {
            continue;
        };
        let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
            fields[6].parse(),
            fields[7].parse(),
            fields[8].parse(),
            fields[9].parse(),
        ) else {
            continue;
        };
        let (Some((x, w)), Some((y, h))) = (
            original_span(x, w, size.0, scale),
            original_span(y, h, size.1, scale),
        ) else {
            continue;
        };
        let line = [fields[1], fields[2], fields[3], fields[4]];
        if let Some(last) = result.text.chars().next_back() {
            if previous_line != Some(line) {
                line_number += 1;
                result.text.push('\n');
            } else if needs_space(last, first) {
                result.text.push(' ');
            }
        }
        result.text.push_str(word);
        result.words.push(Word {
            line: line_number,
            text: word.to_owned(),
            rect: (x, y, w, h),
        });
        previous_line = Some(line);
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn languages_must_be_present_and_match_exactly() {
        assert_eq!(
            select_languages("eng\nchi_sim\nosd").unwrap(),
            "chi_sim+eng"
        );
        assert_eq!(select_languages("eng\nchi_sim_vert").unwrap(), "eng");
        assert_eq!(select_languages("chi_sim\r\n").unwrap(), "chi_sim");
        assert!(select_languages("osd\nchi_tra").is_err());
    }

    #[test]
    fn terminal_background_is_inverted_and_padded() {
        let mut image = RgbaImage::from_pixel(32, 12, Rgba([10, 10, 10, 255]));
        for y in 0..12 {
            for x in 4..8 {
                image.put_pixel(x, y, Rgba([240, 240, 240, 255]));
            }
        }
        let (gray, scale) = prepare(&image);
        assert_eq!(scale, 2);
        assert_eq!(gray.dimensions(), (88, 48));
        assert_eq!(gray[(0, 0)][0], 255);
        assert!(gray[(BORDER + 10, BORDER + 8)][0] < 20);
        assert!(gray[(BORDER + 38, BORDER + 8)][0] > 240);
    }

    #[test]
    fn pin_filters_before_building_text_and_hit_boxes() {
        let header = "level\tpage_num\t\n";
        let mut rows = header.to_owned();
        for (i, score) in ["0", "29.99", "NaN", "-1", "bad", "101"].iter().enumerate() {
            rows.push_str(&format!(
                "5\t1\t1\t1\t1\t1\t{}\t16\t12\t18\t{score}\tnoise\n",
                12 + i * 16
            ));
        }
        let pin = |s: &str| parse_rows(s, (240, 80), 1, Some(PIN_MIN_CONFIDENCE)).unwrap();
        assert!(nonempty(pin(&rows)).is_err());
        rows.push_str("5\t1\t1\t1\t2\t1\t125\t16\t20\t18\t30.0\t真\n5\t1\t1\t1\t2\t2\t147\t16\t20\t18\t96.2\t实\n");
        let words = pin(&rows);
        assert_eq!(words.text, "真实");
        assert_eq!(words.words[0].line, 0);
        let mut map = text::TextMap::new(&words);
        assert!(!map.start_pin((15, 12), false));
        assert!(map.start_pin((125, 12), true));
        assert_eq!(map.selected(), Some("真实"));
        assert!(
            parse_tsv(&rows, (240, 80), 1)
                .unwrap()
                .text
                .contains("noise")
        );
    }

    #[test]
    fn tsv_preserves_lines_and_maps_to_unpadded_source_pixels() {
        let tsv = concat!(
            "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n",
            "4\t1\t1\t1\t1\t0\t10\t10\t100\t80\t-1\t\n",
            "5\t1\t1\t1\t1\t1\t11\t15\t20\t20\t97\t中\n",
            "5\t1\t1\t1\t1\t2\t31\t15\t20\t20\t96\t文\n",
            "5\t1\t1\t1\t1\t3\t52\t15\t30\t20\t95\tABC\n",
            "5\t1\t1\t1\t2\t1\t12\t50\t34\t20\t99\tHello\n",
            "5\t1\t1\t1\t2\t2\t52\t50\t50\t28\t84\tworld\n",
            "5\t1\t1\t1\t2\t3\t0\t5\t4\t2\t99\tborder\n"
        );
        let result = parse_tsv(tsv, (40, 30), 2).unwrap();
        assert_eq!(result.text, "中文 ABC\nHello world");
        assert_eq!(result.words.len(), 5);
        assert_eq!(result.words[0].text, "中");
        assert_eq!(result.words[0].rect, (0, 1, 10, 11));
        assert_eq!(result.words[4].rect, (20, 19, 20, 11));
        assert!(parse_tsv("level\tpage_num\t\n", (40, 30), 2).is_err());
    }

    #[test]
    fn pipes_can_exchange_more_than_the_kernel_buffer() {
        let input = vec![42u8; 1_048_576];
        let (echo, _) = exchange(
            &mut Command::new("cat"),
            input.clone(),
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(echo, input);
    }

    #[test]
    fn cancellation_stops_blocked_native_child() {
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        let thread = thread::spawn(move || {
            thread::sleep(Duration::from_millis(45));
            trigger.store(true, Ordering::Release);
        });
        let start = Instant::now();
        let e = exchange_controlled(
            Command::new("sleep").arg("10"),
            vec![0; 1_048_576],
            start + Duration::from_secs(5),
            &cancel,
        )
        .unwrap_err();
        thread.join().unwrap();
        assert_eq!(e.to_string(), CANCELLED);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn timeout_works_even_when_stdin_is_blocked() {
        let error = exchange(
            Command::new("sleep").arg("10"),
            vec![0; 1_048_576],
            Instant::now() + Duration::from_millis(80),
        )
        .unwrap_err();
        assert_eq!(error.to_string(), TIMEOUT);
    }
}
