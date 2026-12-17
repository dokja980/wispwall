//! Importing user wallpapers: files, folders and drag-and-drop paths.
//!
//! Original files are never moved, renamed or modified. The library stores
//! absolute paths plus a content hash, and thumbnails are cached in the app
//! data directory.

use crate::error::AppError;
use crate::library::{self, NewWallpaper, Wallpaper, WallpaperKind};
use rusqlite::Connection;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Longest edge of generated thumbnails, in pixels.
pub const THUMBNAIL_MAX_EDGE: u32 = 512;
const THUMBNAIL_JPEG_QUALITY: u8 = 82;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFailure {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: Vec<Wallpaper>,
    pub duplicates: Vec<String>,
    pub failed: Vec<ImportFailure>,
}

impl ImportReport {
    fn new() -> Self {
        Self {
            imported: Vec::new(),
            duplicates: Vec::new(),
            failed: Vec::new(),
        }
    }
}

/// Import every supported file reachable from `inputs`.
///
/// A bad file is reported in `failed` and does not abort the batch.
pub fn import_paths(
    conn: &Connection,
    thumb_dir: &Path,
    inputs: &[PathBuf],
    now_ms: i64,
) -> Result<ImportReport, AppError> {
    std::fs::create_dir_all(thumb_dir)?;
    let mut report = ImportReport::new();
    for file in collect_files(inputs) {
        match import_one(conn, thumb_dir, &file, now_ms) {
            Ok(Some(wallpaper)) => report.imported.push(wallpaper),
            Ok(None) => report.duplicates.push(file.to_string_lossy().into_owned()),
            Err(error) => report.failed.push(ImportFailure {
                path: file.to_string_lossy().into_owned(),
                reason: error.to_string(),
            }),
        }
    }
    Ok(report)
}

/// Expand inputs into a list of supported files. Directories are walked
/// without following symlinks; unsupported files are ignored silently.
pub fn collect_files(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for input in inputs {
        if input.is_dir() {
            for entry in walkdir::WalkDir::new(input)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_file() && is_supported(entry.path()) {
                    files.push(entry.into_path());
                }
            }
        } else if input.is_file() && is_supported(input) {
            files.push(input.clone());
        }
    }
    files
}

pub fn is_supported(path: &Path) -> bool {
    extension(path)
        .map(|ext| library::SUPPORTED_EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or(false)
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

fn import_one(
    conn: &Connection,
    thumb_dir: &Path,
    file: &Path,
    now_ms: i64,
) -> Result<Option<Wallpaper>, AppError> {
    let canonical = std::fs::canonicalize(file)?;
    let path = canonical.to_string_lossy().into_owned();
    if library::find_by_path(conn, &path)?.is_some() {
        return Ok(None);
    }

    let ext = extension(&canonical).unwrap_or_default();
    let kind = WallpaperKind::from_extension(&ext)
        .ok_or_else(|| AppError::Message(format!("unsupported file type: .{ext}")))?;

    let hash = hash_file(&canonical)?;
    if library::find_by_hash(conn, &hash)?.is_some() {
        return Ok(None);
    }

    let metadata = std::fs::metadata(&canonical)?;
    let (width, height, thumb_path) = if kind.is_image() {
        let reader = image::ImageReader::open(&canonical)?.with_guessed_format()?;
        let (width, height) = reader.into_dimensions()?;
        if width == 0 || height == 0 {
            return Err(AppError::Message("image has invalid dimensions".into()));
        }
        let thumb = generate_thumbnail(&canonical, thumb_dir, &hash)?;
        (Some(width), Some(height), Some(thumb))
    } else {
        // Video metadata/thumbnails arrive with the Phase 2 media engine.
        (None, None, None)
    };

    let name = canonical
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper")
        .to_string();
    let new = NewWallpaper {
        path,
        hash,
        name,
        kind,
        ext,
        width,
        height,
        file_size: metadata.len() as i64,
        thumb_path,
        added_at: now_ms,
    };
    let id = library::insert(conn, &new)?;
    library::get(conn, id)?
        .map(Some)
        .ok_or_else(|| AppError::Message("inserted wallpaper not found".into()))
}

/// BLAKE3 content hash, streamed so large videos never load into memory.
pub fn hash_file(path: &Path) -> Result<String, AppError> {
    let mut hasher = blake3::Hasher::new();
    let mut file = std::fs::File::open(path)?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Decode an image and cache a JPEG thumbnail named after its content hash.
/// Returns the absolute thumbnail path.
pub fn generate_thumbnail(source: &Path, thumb_dir: &Path, hash: &str) -> Result<String, AppError> {
    let image = image::ImageReader::open(source)?
        .with_guessed_format()?
        .decode()?;
    let thumb = image
        .thumbnail(THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE)
        .to_rgb8();
    let output = thumb_dir.join(format!("{hash}.jpg"));
    let file = std::fs::File::create(&output)?;
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, THUMBNAIL_JPEG_QUALITY);
    encoder.encode_image(&image::DynamicImage::ImageRgb8(thumb))?;
    Ok(output.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::migrate;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wispwall-import-{tag}-{}-{}",
            std::process::id(),
            crate::unix_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn
    }

    fn write_test_png(path: &Path, color: [u8; 3]) {
        let image =
            image::RgbaImage::from_pixel(8, 8, image::Rgba([color[0], color[1], color[2], 255]));
        image.save(path).unwrap();
    }

    #[test]
    fn supports_only_known_extensions() {
        assert!(is_supported(Path::new("a.PNG")));
        assert!(is_supported(Path::new("b.mp4")));
        assert!(is_supported(Path::new("c.gif")));
        assert!(!is_supported(Path::new("d.exe")));
        assert!(!is_supported(Path::new("no-extension")));
    }

    #[test]
    fn imports_files_and_generates_thumbnail() {
        let dir = temp_dir("files");
        let thumb_dir = dir.join("thumbs");
        let source = dir.join("sunset.png");
        write_test_png(&source, [200, 80, 40]);
        let conn = memory_db();

        let report = import_paths(&conn, &thumb_dir, std::slice::from_ref(&source), 1000).unwrap();
        assert_eq!(report.imported.len(), 1);
        assert!(report.duplicates.is_empty());
        assert!(report.failed.is_empty());

        let wallpaper = &report.imported[0];
        assert_eq!(wallpaper.width, Some(8));
        assert_eq!(wallpaper.ext, "png");
        let thumb = wallpaper.thumb_path.clone().unwrap();
        assert!(Path::new(&thumb).is_file());

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn importing_same_file_twice_is_a_duplicate() {
        let dir = temp_dir("dup-path");
        let thumb_dir = dir.join("thumbs");
        let source = dir.join("a.png");
        write_test_png(&source, [10, 20, 30]);
        let conn = memory_db();

        importer_first(&conn, &thumb_dir, &source);
        let report = import_paths(&conn, &thumb_dir, std::slice::from_ref(&source), 2000).unwrap();
        assert!(report.imported.is_empty());
        assert_eq!(report.duplicates.len(), 1);

        std::fs::remove_dir_all(dir).unwrap();
    }

    fn importer_first(conn: &Connection, thumb_dir: &Path, source: &Path) {
        let report = import_paths(conn, thumb_dir, &[source.to_path_buf()], 1000).unwrap();
        assert_eq!(report.imported.len(), 1);
    }

    #[test]
    fn duplicate_content_under_a_new_name_is_detected_by_hash() {
        let dir = temp_dir("dup-hash");
        let thumb_dir = dir.join("thumbs");
        let first = dir.join("one.png");
        write_test_png(&first, [90, 90, 90]);
        let second = dir.join("two.png");
        std::fs::copy(&first, &second).unwrap();
        let conn = memory_db();

        let report = import_paths(&conn, &thumb_dir, &[first, second], 1000).unwrap();
        assert_eq!(report.imported.len(), 1);
        assert_eq!(report.duplicates.len(), 1);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_image_fails_without_aborting_the_batch() {
        let dir = temp_dir("corrupt");
        let thumb_dir = dir.join("thumbs");
        let good = dir.join("good.png");
        write_test_png(&good, [1, 2, 3]);
        let broken = dir.join("broken.png");
        std::fs::write(&broken, b"definitely not a png").unwrap();
        let conn = memory_db();

        let report = import_paths(&conn, &thumb_dir, &[broken, good], 1000).unwrap();
        assert_eq!(report.imported.len(), 1);
        assert_eq!(report.failed.len(), 1);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn imports_whole_folders_recursively() {
        let dir = temp_dir("folder");
        let thumb_dir = dir.join("thumbs");
        let nested = dir.join("collection").join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        write_test_png(&dir.join("collection").join("a.png"), [5, 5, 5]);
        write_test_png(&nested.join("b.png"), [6, 6, 6]);
        std::fs::write(nested.join("notes.txt"), b"ignored").unwrap();
        let conn = memory_db();

        let report = import_paths(&conn, &thumb_dir, &[dir.join("collection")], 1000).unwrap();
        assert_eq!(report.imported.len(), 2);

        std::fs::remove_dir_all(dir).unwrap();
    }
}
