//! Self-contained drafts hold the exact *flattened inputs* and their layout.
//! There are no paths to resolve, hidden source layers or executable payloads.
use super::model::{BUDGET, Board, Item, MAX, Piece, Style};
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
const MAGIC: &[u8; 8] = b"NPIX\r\n\x01\0";
const MAX_FILE: u64 = 184 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Meta {
    style: Style,
    items: Vec<Item>,
}
pub fn folder() -> PathBuf {
    crate::history::storage().join("collages")
}
pub fn is_project(p: &Path) -> bool {
    p.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("npix"))
}
pub fn recent() -> Vec<PathBuf> {
    let Ok(rows) = fs::read_dir(folder()) else {
        return vec![];
    };
    let mut items = rows
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            (is_project(&path) && f.file_type().ok()?.is_file()).then(|| {
                (
                    f.metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(SystemTime::UNIX_EPOCH),
                    path,
                )
            })
        })
        .collect::<Vec<_>>();
    items.sort_unstable_by(|a, b| b.cmp(a));
    items.into_iter().take(48).map(|(_, p)| p).collect()
}
pub fn save(board: &Board) -> Result<PathBuf> {
    write(board, &folder())
}
fn write(board: &Board, dir: &Path) -> Result<PathBuf> {
    ensure!(
        !board.private(),
        "私密图片只能在内存中拼接，请移除后再存草稿"
    );
    let bounds = board.layout()?;
    let meta = Meta {
        style: board.style,
        items: board.pieces.iter().map(|p| p.item.clone()).collect(),
    };
    let json = serde_json::to_vec(&meta)?;
    ensure!(json.len() < 64 * 1024, "草稿信息过长");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(dir)?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".pending-")
        .tempfile_in(dir)?;
    tmp.write_all(MAGIC)?;
    tmp.write_all(&(json.len() as u32).to_le_bytes())?;
    tmp.write_all(&json)?;
    for p in &board.pieces {
        let mark = tmp.stream_position()?;
        tmp.write_all(&[0; 4])?;
        p.src.write_to(tmp.as_file_mut(), image::ImageFormat::Png)?;
        let end = tmp.stream_position()?;
        ensure!(end <= MAX_FILE, "草稿超过 184 MiB");
        tmp.seek(SeekFrom::Start(mark))?;
        tmp.write_all(&((end - mark - 4) as u32).to_le_bytes())?;
        tmp.seek(SeekFrom::Start(end))?;
    }
    tmp.as_file().sync_all()?;
    let stamp = crate::export::Stamp::now();
    let title = stamp.expand("拼图-{date}-{time}-{w}x{h}", (bounds.width, bounds.height));
    let path = dir.join(format!(
        "{title}-{:05}.npix",
        crate::document::unique_id() % 100000
    ));
    tmp.persist_noclobber(&path)?;
    Ok(path)
}
fn read_len(fd: &mut File) -> Result<usize> {
    let mut le = [0u8; 4];
    fd.read_exact(&mut le)?;
    Ok(u32::from_le_bytes(le) as usize)
}
pub fn read(path: &Path) -> Result<Board> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let attr = file.metadata()?;
    ensure!(
        attr.is_file() && attr.len() <= MAX_FILE,
        "草稿过大或不是普通文件"
    );
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    ensure!(&magic == MAGIC, "草稿版本或文件类型不支持");
    let length = read_len(&mut file)?;
    ensure!(length < 64 * 1024, "草稿信息无效");
    let mut json = vec![0; length];
    file.read_exact(&mut json)?;
    let data: Meta = serde_json::from_slice(&json)?;
    ensure!((1..=MAX).contains(&data.items.len()), "草稿素材数量无效");
    let mut board = Board {
        style: data.style,
        pieces: Vec::new(),
    };
    for item in data.items {
        ensure!(
            item.label.chars().count() <= 80 && !item.label.chars().any(char::is_control),
            "图片标签无效"
        );
        let length = read_len(&mut file)?;
        ensure!(
            length > 0 && length as u64 <= attr.len().saturating_sub(file.stream_position()?),
            "草稿图像不完整"
        );
        let mut bytes = vec![0; length];
        file.read_exact(&mut bytes)?;
        let mut loader =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
        let (w, h) =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png)
                .into_dimensions()?;
        crate::export::check_size(w, h)?;
        ensure!(
            board.bytes() + (w as usize * h as usize * 4) <= BUDGET,
            "草稿解码后超过限制"
        );
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 * 1024 * 1024);
        loader.limits(limits);
        let pixels = loader.decode().context("草稿图像损坏")?.into_rgba8();
        let mut pic = Piece::new("", Arc::new(pixels), false);
        pic.item = item;
        board.pieces.push(pic);
    }
    ensure!(attr.len() == file.stream_position()?, "草稿中发现多余数据");
    board.layout()?;
    Ok(board)
}
#[cfg(test)]
mod tests {
    use super::super::model::Mode;
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::os::unix::fs::{PermissionsExt, symlink};
    #[test]
    fn self_contained_roundtrip_private_and_corrupt_input() {
        let temp = tempfile::tempdir().unwrap();
        let image = Arc::new(RgbaImage::from_pixel(55, 18, Rgba([160, 64, 92, 180])));
        let mut b = Board::default();
        b.append(vec![
            Piece::new("中英", image.clone(), false),
            Piece::new("2", image, true),
        ])
        .unwrap();
        assert!(write(&b, temp.path()).is_err());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        b.pieces[1].private = false;
        b.set_mode(Mode::Free);
        b.pieces[1].item.turn = 3;
        b.pieces[1].item.zoom = 145;
        b.pieces[1].item.x = -9;
        let path = write(&b, temp.path()).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        let c = read(&path).unwrap();
        assert_eq!(c.bake().unwrap(), b.bake().unwrap());
        assert_ne!(b.pieces[0].id, c.pieces[0].id);
        let alias = temp.path().join("test.npix");
        symlink(&path, &alias).unwrap();
        assert!(read(&alias).is_err());
        let raw = fs::read(&path).unwrap();
        for end in [0, 9, 13, raw.len() - 1] {
            fs::write(&path, &raw[..end]).unwrap();
            assert!(read(&path).is_err());
        }
        let mut bad = raw;
        bad[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&path, &bad).unwrap();
        assert!(read(&path).is_err());
    }
}
