//! 檔案雜湊 (MD5) 與感知雜湊 (pHash / DCT) 計算模組

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use image::DynamicImage;
use md5::{Digest, Md5};
use rayon::prelude::*;

use crate::error::DuplicateError;

/// 預設 pHash 低頻方塊邊長 (8x8 產生 64-bit 雜湊)
pub const DEFAULT_HASH_SIZE: u32 = 8;

/// 預先計算之 32 點 DCT-II 餘弦查詢表 (32x32 = 1024 項)，避免百萬次重複三角函數計算
static COS_TABLE_32: LazyLock<Vec<f64>> = LazyLock::new(|| compute_dct_cos_table(32));

/// 預先計算 N 點 DCT-II 餘弦查詢表: table[k * n + i] = cos(PI * (2*i + 1) * k / (2*n))
fn compute_dct_cos_table(n: usize) -> Vec<f64> {
    let mut table = vec![0.0f64; n * n];
    let n_f64 = n as f64;
    for k in 0..n {
        let row_offset = k * n;
        for i in 0..n {
            table[row_offset + i] =
                ((std::f64::consts::PI * (2.0 * i as f64 + 1.0) * k as f64) / (2.0 * n_f64)).cos();
        }
    }
    table
}

/// 計算單一檔案之 MD5 雜湊值 (以 64KB 緩衝區串流讀取，不佔用巨量記憶體)
pub fn compute_md5<P: AsRef<Path>>(path: P) -> Result<String, DuplicateError> {
    let path_ref = path.as_ref();
    let mut file = File::open(path_ref).map_err(|e| DuplicateError::IoError {
        path: path_ref.to_path_buf(),
        source: e,
    })?;

    let mut hasher = Md5::new();
    // 平行工作可能巢狀分割，避免大型陣列隨內嵌呼叫累積於工作執行緒堆疊。
    // 直接串流讀入堆積緩衝區，亦不再額外配置一份 BufReader 緩衝。
    let mut buffer = vec![0u8; 65536];

    loop {
        let bytes_read = file
            .read(&mut buffer)
            .map_err(|e| DuplicateError::IoError {
                path: path_ref.to_path_buf(),
                source: e,
            })?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    Ok(format!("{:x}", hasher.finalize()))
}

/// 計算單一圖片檔案之感知雜湊 (pHash)
///
/// 整合 core-image 安全載入與 EXIF 方向校正，避免旋轉標籤影響雜湊一致性。
pub fn compute_phash<P: AsRef<Path>>(path: P, hash_size: u32) -> Result<Vec<u8>, DuplicateError> {
    let path_ref = path.as_ref();
    let dyn_img = core_image::load_image(path_ref).map_err(|e| DuplicateError::DecodeError {
        path: path_ref.to_path_buf(),
        message: e.to_string(),
    })?;

    Ok(compute_phash_from_image(&dyn_img, hash_size))
}

/// 自記憶體中之 DynamicImage 計算感知雜湊 (pHash)
///
/// 流程：
/// 1. 先轉為單通道灰階圖 (Luma8)
/// 2. 若解析度大於 256x256 先行盒狀採樣，再以 Triangle 平滑縮放至 (hash_size * 4) x (hash_size * 4)
/// 3. 計算 2D DCT (Type-II) 頻譜矩陣（基於預計算餘弦表查表加速）
/// 4. 取左上 hash_size x hash_size 低頻區塊（跳過 DC [0,0] 分量）
/// 5. 計算低頻分量之中位數，進行二值化並打包為 bytes
pub fn compute_phash_from_image(img: &DynamicImage, hash_size: u32) -> Vec<u8> {
    let resize_dim = hash_size * 4;

    // 先轉為單通道灰階圖 (運算量減少 66%)
    let gray = img.to_luma8();

    // 若原圖過大，先快速盒狀採樣縮至 256x256（保持充分取樣率杜絕混疊噪點，同時大幅縮減運算量）
    let intermediate = if gray.width() > 256 || gray.height() > 256 {
        image::imageops::thumbnail(&gray, 256, 256)
    } else {
        gray
    };

    // 使用平滑三角濾波 (Triangle) 縮放至目標低頻方塊 32x32
    let resized = image::imageops::resize(
        &intermediate,
        resize_dim,
        resize_dim,
        image::imageops::FilterType::Triangle,
    );

    let n = resize_dim as usize;
    let pixels: Vec<f64> = resized.pixels().map(|p| p.0[0] as f64).collect();

    let hs = hash_size as usize;
    // 只計算左上 hs × hs 低頻區塊，避免計算不會用到的高頻係數。
    let low_dct = dct_2d_low_freq(&pixels, n, n, hs);

    let mut low_freq: Vec<f64> = Vec::with_capacity(hs * hs - 1);
    for y in 0..hs {
        for x in 0..hs {
            if x == 0 && y == 0 {
                continue; // 排除 DC 分量
            }
            low_freq.push(low_dct[y * hs + x]);
        }
    }

    let median = compute_median(&low_freq);

    // 二值化與 bit 打包
    let total_bits = hs * hs;
    let num_bytes = total_bits.div_ceil(8);
    let mut hash_bytes = vec![0u8; num_bytes];

    let mut bit_idx = 0;
    for y in 0..hs {
        for x in 0..hs {
            let val = low_dct[y * hs + x];
            if val > median {
                let byte_idx = bit_idx / 8;
                let bit_pos = 7 - (bit_idx % 8);
                hash_bytes[byte_idx] |= 1 << bit_pos;
            }
            bit_idx += 1;
        }
    }

    hash_bytes
}

/// 批次計算單一檔案雜湊的結果型別
pub type HashItemResult = (PathBuf, Result<(String, Vec<u8>), DuplicateError>);

/// 批次平行計算多個檔案的 MD5 與 pHash (使用 Rayon 多執行緒)
pub fn batch_compute_hashes<P: AsRef<Path> + Sync>(
    paths: &[P],
    hash_size: u32,
) -> Vec<HashItemResult> {
    paths
        .par_iter()
        .map(|p| {
            let path_buf = p.as_ref().to_path_buf();
            let res = (|| {
                let md5 = compute_md5(&path_buf)?;
                let phash = compute_phash(&path_buf, hash_size)?;
                Ok((md5, phash))
            })();
            (path_buf, res)
        })
        .collect()
}

/// 僅計算左上 `keep × keep` 低頻區塊的 2D 離散餘弦變換 (DCT-II)。
/// 標準 32×32 輸入走堆疊陣列零堆積配置路徑。
fn dct_2d_low_freq(input: &[f64], rows: usize, cols: usize, keep: usize) -> Vec<f64> {
    let keep = keep.min(rows).min(cols);
    if rows == 32 && cols == 32 {
        let table = &COS_TABLE_32[..];
        let mut row_low = [[0.0f64; 32]; 32];
        for r in 0..32 {
            let row = &input[r * 32..r * 32 + 32];
            for (k, slot) in row_low[r].iter_mut().enumerate().take(keep) {
                let row_offset = k * 32;
                let mut sum = 0.0f64;
                for i in 0..32 {
                    sum += row[i] * table[row_offset + i];
                }
                *slot = sum;
            }
        }
        let mut out = vec![0.0f64; keep * keep];
        for c in 0..keep {
            for kr in 0..keep {
                let col_offset = kr * 32;
                let mut sum = 0.0f64;
                for (r, row_vals) in row_low.iter().enumerate() {
                    sum += row_vals[c] * table[col_offset + r];
                }
                out[kr * keep + c] = sum;
            }
        }
        return out;
    }

    let mut row_dct = vec![0.0f64; rows * keep];
    let n_cols = cols as f64;
    for r in 0..rows {
        let row = &input[r * cols..r * cols + cols];
        for k in 0..keep {
            let mut sum = 0.0f64;
            for (i, &inp) in row.iter().enumerate() {
                sum += inp
                    * ((std::f64::consts::PI * (2.0 * i as f64 + 1.0) * k as f64) / (2.0 * n_cols))
                        .cos();
            }
            row_dct[r * keep + k] = sum;
        }
    }
    let mut out = vec![0.0f64; keep * keep];
    let n_rows = rows as f64;
    for c in 0..keep {
        for kr in 0..keep {
            let mut sum = 0.0f64;
            for r in 0..rows {
                sum += row_dct[r * keep + c]
                    * ((std::f64::consts::PI * (2.0 * r as f64 + 1.0) * kr as f64)
                        / (2.0 * n_rows))
                        .cos();
            }
            out[kr * keep + c] = sum;
        }
    }
    out
}

/// 計算浮點數陣列之中位數
fn compute_median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let len = sorted.len();
    if len % 2 == 1 {
        sorted[len / 2]
    } else {
        (sorted[len / 2 - 1] + sorted[len / 2]) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dct_2d_low_freq_matches_full_reference_for_32x32() {
        let input: Vec<f64> = (0..32 * 32).map(|i| ((i * 37) % 256) as f64).collect();
        let table = &COS_TABLE_32[..];
        let mut row_full = vec![0.0f64; 32 * 32];
        for r in 0..32 {
            for k in 0..32 {
                let mut sum = 0.0f64;
                for i in 0..32 {
                    sum += input[r * 32 + i] * table[k * 32 + i];
                }
                row_full[r * 32 + k] = sum;
            }
        }
        let low = dct_2d_low_freq(&input, 32, 32, 8);
        for c in 0..8 {
            for kr in 0..8 {
                let mut expected = 0.0f64;
                for r in 0..32 {
                    expected += row_full[r * 32 + c] * table[kr * 32 + r];
                }
                assert!((low[kr * 8 + c] - expected).abs() < 1e-9);
            }
        }
    }
}
