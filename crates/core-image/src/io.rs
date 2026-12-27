//! 影像安全載入與原子儲存模組

use std::fs::File;
use std::io::{BufReader, BufWriter, Cursor, Seek, SeekFrom, Write};
use std::path::Path;

use image::{DynamicImage, ImageFormat, ImageReader};
use tempfile::{Builder, NamedTempFile};

use crate::error::ImageError;
use crate::exif::{apply_orientation, read_orientation};
use crate::heif;

/// 安全檢查尺寸後，最多讀取兩格以辨識 GIF／WebP 動畫；不遍歷完整動畫。
pub fn inspect_animation<P: AsRef<Path>>(path: P) -> Result<bool, ImageError> {
    use image::AnimationDecoder;
    // HEIF 家族只顯示主影像：先套用像素上限，不交給 image crate（它無法辨識而會提前失敗）。
    if heif::is_heif_path(path.as_ref()) {
        let (width, height) = heif::dimensions(heif::Source::Path(path.as_ref()))?;
        check_pixel_limit(width, height, MAX_SAFE_PIXELS)?;
        return Ok(false);
    }
    let reader = ImageReader::open(path.as_ref())?.with_guessed_format()?;
    let format = reader.format();
    let (width, height) = reader.into_dimensions()?;
    check_pixel_limit(width, height, MAX_SAFE_PIXELS)?;
    let file = BufReader::new(File::open(path)?);
    let mut frames = match format {
        Some(ImageFormat::Gif) => image::codecs::gif::GifDecoder::new(file)?.into_frames(),
        Some(ImageFormat::WebP) => image::codecs::webp::WebPDecoder::new(file)?.into_frames(),
        _ => return Ok(false),
    };
    if let Some(frame) = frames.next() {
        frame?;
    } else {
        return Ok(false);
    }
    match frames.next() {
        Some(frame) => {
            frame?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// 預設最大安全像素上限：64M 像素 (64 * 1024 * 1024 = 67,108,864 像素)
pub const MAX_SAFE_PIXELS: u64 = 64 * 1024 * 1024;

/// 檢查像素是否超出安全限制
#[inline]
pub fn check_pixel_limit(width: u32, height: u32, max_pixels: u64) -> Result<(), ImageError> {
    let total_pixels = (width as u64) * (height as u64);
    if total_pixels > max_pixels {
        return Err(ImageError::ImageTooLarge {
            width,
            height,
            total_pixels,
            max_pixels,
        });
    }
    Ok(())
}

/// 僅讀取影像標頭以獲取圖片尺寸 (width, height)，不解碼像素資料
pub fn inspect_dimensions<P: AsRef<Path>>(path: P) -> Result<(u32, u32), ImageError> {
    if heif::is_heif_path(path.as_ref()) {
        return heif::dimensions(heif::Source::Path(path.as_ref()));
    }
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let (width, height) = reader.into_dimensions()?;
    Ok((width, height))
}

/// 自記憶體二進位資料讀取影像標頭以獲取圖片尺寸 (width, height)
pub fn inspect_dimensions_from_memory(bytes: &[u8]) -> Result<(u32, u32), ImageError> {
    if heif::is_heif_bytes(bytes) {
        return heif::dimensions(heif::Source::Memory(bytes));
    }
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let (width, height) = reader.into_dimensions()?;
    Ok((width, height))
}

/// 單次開檔解碼結果：一次取得影像像素、動畫旗標與唯讀拍攝元資料，避免重複開檔。
#[derive(Debug, Clone)]
pub struct LoadedImageBundle {
    pub image: DynamicImage,
    pub animated: bool,
    pub metadata: crate::exif::PhotoMetadata,
}

/// 單次開檔載入影像、EXIF 元資料與動畫偵測（GIF／WebP 最多讀兩格）。
pub fn load_image_bundle<P: AsRef<Path>>(
    path: P,
    max_pixels: u64,
) -> Result<LoadedImageBundle, ImageError> {
    let path_ref = path.as_ref();
    // HEIF 家族：平台解碼已套用容器方向，不再依 EXIF 校正以免重複旋轉。
    if heif::is_heif_path(path_ref) {
        let image = heif::decode(heif::Source::Path(path_ref), max_pixels)?;
        let metadata = crate::exif::read_photo_metadata(path_ref);
        return Ok(LoadedImageBundle {
            image,
            animated: false,
            metadata,
        });
    }

    let file = File::open(path_ref)?;
    let mut buf_reader = BufReader::new(file);

    // 1. 預檢格式與尺寸以防範解壓炸彈
    let reader = ImageReader::new(&mut buf_reader).with_guessed_format()?;
    let format = reader.format();
    let (width, height) = reader.into_dimensions()?;
    check_pixel_limit(width, height, max_pixels)?;

    // 2. 一次讀取完整 EXIF（方向、相機、拍攝時間）
    buf_reader.seek(SeekFrom::Start(0))?;
    let metadata = crate::exif::read_photo_metadata_from_reader(&mut buf_reader);
    let orientation = metadata.orientation.unwrap_or(1);

    // 3. 僅針對 GIF／WebP 最多讀取兩格判斷是否為動畫
    let animated = if matches!(format, Some(ImageFormat::Gif | ImageFormat::WebP)) {
        use image::AnimationDecoder;
        buf_reader.seek(SeekFrom::Start(0))?;
        let mut frames = match format {
            Some(ImageFormat::Gif) => {
                image::codecs::gif::GifDecoder::new(&mut buf_reader)?.into_frames()
            }
            Some(ImageFormat::WebP) => {
                image::codecs::webp::WebPDecoder::new(&mut buf_reader)?.into_frames()
            }
            _ => return Err(ImageError::UnsupportedFormat("未預期的動畫格式".into())),
        };
        if let Some(frame) = frames.next() {
            frame?;
            match frames.next() {
                Some(next_frame) => {
                    next_frame?;
                    true
                }
                None => false,
            }
        } else {
            false
        }
    } else {
        false
    };

    // 4. 重用已判斷的格式解碼完整影像資料
    buf_reader.seek(SeekFrom::Start(0))?;
    let reader = match format {
        Some(fmt) => ImageReader::with_format(buf_reader, fmt),
        None => ImageReader::new(buf_reader).with_guessed_format()?,
    };
    let decoded = reader.decode()?;

    // 5. 依照 EXIF Orientation 校正方向
    Ok(LoadedImageBundle {
        image: apply_orientation(decoded, orientation),
        animated,
        metadata,
    })
}

/// 載入影像並依據 EXIF 自動校正方向，預設安全上限為 64M 像素
pub fn load_image<P: AsRef<Path>>(path: P) -> Result<DynamicImage, ImageError> {
    load_image_with_limit(path, MAX_SAFE_PIXELS)
}

/// 載入指定路徑影像，具備自訂最大像素保護上限與 EXIF Orientation 自動校正
pub fn load_image_with_limit<P: AsRef<Path>>(
    path: P,
    max_pixels: u64,
) -> Result<DynamicImage, ImageError> {
    let path_ref = path.as_ref();
    // HEIF 家族：平台解碼已套用容器方向，不再依 EXIF 校正以免重複旋轉。
    if heif::is_heif_path(path_ref) {
        return heif::decode(heif::Source::Path(path_ref), max_pixels);
    }
    let file = File::open(path_ref)?;
    let mut buf_reader = BufReader::new(file);

    // 1. 預檢尺寸以防範解壓炸彈
    let reader = ImageReader::new(&mut buf_reader).with_guessed_format()?;
    let (width, height) = reader.into_dimensions()?;
    check_pixel_limit(width, height, max_pixels)?;

    // 2. 嘗試讀取 EXIF Orientation
    buf_reader.seek(SeekFrom::Start(0))?;
    let orientation = read_orientation(&mut buf_reader).unwrap_or(1);

    // 3. 解碼完整影像資料
    buf_reader.seek(SeekFrom::Start(0))?;
    let reader = ImageReader::new(buf_reader).with_guessed_format()?;
    let decoded = reader.decode()?;

    // 4. 依照 EXIF Orientation 校正方向
    Ok(apply_orientation(decoded, orientation))
}

/// 自記憶體位元組載入影像，預設安全上限為 64M 像素
pub fn load_image_from_memory(bytes: &[u8]) -> Result<DynamicImage, ImageError> {
    load_image_from_memory_with_limit(bytes, MAX_SAFE_PIXELS)
}

/// 自記憶體位元組載入影像，具備自訂最大像素保護上限與 EXIF Orientation 自動校正
pub fn load_image_from_memory_with_limit(
    bytes: &[u8],
    max_pixels: u64,
) -> Result<DynamicImage, ImageError> {
    if heif::is_heif_bytes(bytes) {
        return heif::decode(heif::Source::Memory(bytes), max_pixels);
    }
    let mut cursor = Cursor::new(bytes);

    // 1. 預檢尺寸
    let reader = ImageReader::new(&mut cursor).with_guessed_format()?;
    let (width, height) = reader.into_dimensions()?;
    check_pixel_limit(width, height, max_pixels)?;

    // 2. 嘗試讀取 EXIF Orientation
    cursor.seek(SeekFrom::Start(0))?;
    let orientation = read_orientation(&mut cursor).unwrap_or(1);

    // 3. 解碼完整影像資料
    cursor.seek(SeekFrom::Start(0))?;
    let reader = ImageReader::new(cursor).with_guessed_format()?;
    let decoded = reader.decode()?;

    // 4. 校正方向
    Ok(apply_orientation(decoded, orientation))
}

/// 同目錄暫存寫入，替換失敗直接保留原檔，不先移動或刪除目標。
pub fn write_atomic(
    target: &Path,
    encode: impl FnOnce(&mut BufWriter<&mut File>) -> Result<(), ImageError>,
) -> Result<(), ImageError> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = Builder::new()
        .prefix(".image-output-")
        .tempfile_in(parent)?;
    {
        let mut writer = BufWriter::new(temp.as_file_mut());
        encode(&mut writer)?;
        writer.flush()?;
    }
    temp.as_file().sync_all()?;
    persist_with_retry(temp, target).map_err(ImageError::Io)?;
    Ok(())
}

/// 替換重試間隔：合計約 1.3 秒，涵蓋防毒、搜尋索引與雲端同步短暫開啟目標檔的時間。
const PERSIST_RETRY_DELAYS_MS: [u64; 7] = [10, 20, 40, 80, 160, 320, 640];

/// 以暫存檔原子替換目標；Windows 上目標被其他程序短暫開啟時重試。
///
/// 防毒、搜尋索引或 OneDrive 等同步程式可能在不允許刪除共用的情況下短暫開啟目標檔，
/// 此時替換會回傳「存取被拒」（os error 5）或「共用違規」（os error 32）。
/// 這類錯誤多在數十毫秒內消失，重試後仍失敗才回報；其他錯誤立即回報。
/// 失敗時目標檔維持原狀，暫存檔隨回傳的錯誤一併刪除。
pub fn persist_with_retry(temp: NamedTempFile, target: &Path) -> std::io::Result<()> {
    persist_with(temp, target, |temp, target| temp.persist(target).map(drop))
}

/// 與 [`persist_with_retry`] 相同，但目標已存在時不覆寫。
pub fn persist_noclobber_with_retry(temp: NamedTempFile, target: &Path) -> std::io::Result<()> {
    persist_with(temp, target, |temp, target| {
        temp.persist_noclobber(target).map(drop)
    })
}

fn persist_with(
    mut temp: NamedTempFile,
    target: &Path,
    persist: impl Fn(NamedTempFile, &Path) -> Result<(), tempfile::PersistError>,
) -> std::io::Result<()> {
    let mut delays = PERSIST_RETRY_DELAYS_MS.iter();
    loop {
        match persist(temp, target) {
            Ok(()) => return Ok(()),
            Err(error) => match delays.next() {
                Some(&delay) if is_transient_lock(&error.error) => {
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                    temp = error.file;
                }
                _ => return Err(error.error),
            },
        }
    }
}

/// 只把 Windows 的存取被拒與共用違規視為暫時性鎖定。
fn is_transient_lock(error: &std::io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32))
}

/// 舊有儲存入口維持格式支援；未知副檔名明確拒絕，JPEG 使用白色背景。
pub fn save_image_atomic<P: AsRef<Path>>(
    img: &DynamicImage,
    target_path: P,
) -> Result<(), ImageError> {
    let target = target_path.as_ref();
    // HEIC／HEIF／AVIF 只能解碼；image crate 可能辨識副檔名卻無編碼器，需在寫入前明確拒絕。
    if crate::formats::is_read_only_extension(target) {
        return Err(ImageError::UnsupportedFormat(format!(
            "無法寫出 {}（此格式只能讀取，請另存為其他格式）",
            target.display()
        )));
    }
    let format = ImageFormat::from_path(target)
        .map_err(|_| ImageError::UnsupportedFormat(target.display().to_string()))?;
    if format == ImageFormat::Jpeg {
        return crate::output::save_with_options(
            &img.to_rgba8(),
            target,
            crate::output::OutputOptions {
                format: crate::output::OutputFormat::Jpeg,
                quality: 80,
                ..Default::default()
            },
        );
    }
    write_atomic(target, |writer| {
        img.write_to(writer, format)?;
        Ok(())
    })
}

#[cfg(test)]
mod bundle_tests {
    use super::*;

    #[test]
    fn load_image_bundle_matches_individual_helpers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.png");
        let img = image::RgbaImage::from_fn(24, 16, |x, y| {
            image::Rgba([(x * 9) as u8, (y * 12) as u8, 80, 255])
        });
        img.save(&path).unwrap();

        let bundle = load_image_bundle(&path, MAX_SAFE_PIXELS).unwrap();
        assert_eq!(
            bundle.image.to_rgba8(),
            load_image(&path).unwrap().to_rgba8()
        );
        assert_eq!(bundle.animated, inspect_animation(&path).unwrap());
        assert_eq!(bundle.metadata, crate::exif::read_photo_metadata(&path));
    }
}
