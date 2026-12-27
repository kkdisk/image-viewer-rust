//! 顯示用等比下採樣，不改變編輯底圖或輸出像素。

use image::{GenericImageView, Rgba, RgbaImage};

/// 顯示紋理最多 4096² RGBA8 像素（64 MiB），不限制編輯底圖尺寸。
pub fn bounded_display_size(size: [u32; 2], max_side: u32) -> [u32; 2] {
    let limit = max_side.clamp(1, 4096);
    let [width, height] = size.map(|value| value.max(1));
    let longest = u64::from(width.max(height));
    if longest <= u64::from(limit) {
        return [width, height];
    }
    [
        (u64::from(width) * u64::from(limit) / longest).max(1) as u32,
        (u64::from(height) * u64::from(limit) / longest).max(1) as u32,
    ]
}

/// 僅用於背景顯示；以雙三次插值重採樣，透明圖先預乘 Alpha，避免隱藏色滲出。
pub fn high_quality_preview<I: GenericImageView<Pixel = Rgba<u8>>>(
    image: &I,
    size: [u32; 2],
    max_side: u32,
) -> RgbaImage {
    let [width, height] = bounded_display_size(size, max_side);
    if image.dimensions() == (width, height) {
        return RgbaImage::from_fn(width, height, |x, y| image.get_pixel(x, y));
    }
    if image.pixels().all(|(_, _, pixel)| pixel[3] == 255) {
        return image::imageops::resize(
            image,
            width,
            height,
            image::imageops::FilterType::CatmullRom,
        );
    }
    let mut premultiplied =
        RgbaImage::from_fn(image.width(), image.height(), |x, y| image.get_pixel(x, y));
    use rayon::prelude::*;
    premultiplied
        .as_mut()
        .par_chunks_exact_mut(4)
        .for_each(|pixel| {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        });
    let mut result = image::imageops::resize(
        &premultiplied,
        width,
        height,
        image::imageops::FilterType::CatmullRom,
    );
    result.as_mut().par_chunks_exact_mut(4).for_each(|pixel| {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = (u32::from(*channel) * 255 + alpha / 2)
                .checked_div(alpha)
                .unwrap_or(0)
                .min(255) as u8;
        }
    });
    result
}

/// 每個來源像素的銳化引導值：亮度細節與鄰域亮度上下限。
type SharpenGuide = [f32; 3];

/// 僅用於背景顯示；雙三次放大後，以來源尺度的亮度細節加強邊緣。
///
/// 結果亮度限制在鄰近來源像素的範圍內，不產生光暈；只調亮度以避免彩色邊緣。
/// 鄰域含透明或半透明像素時不銳化，維持與 [`high_quality_preview`] 相同。
pub fn sharp_preview<I: GenericImageView<Pixel = Rgba<u8>>>(
    image: &I,
    size: [u32; 2],
    max_side: u32,
) -> RgbaImage {
    let mut output = high_quality_preview(image, size, max_side);
    let scale = [
        output.width() as f32 / image.width().max(1) as f32,
        output.height() as f32 / image.height().max(1) as f32,
    ];
    // 強度由 100% 的 0 線性增加，300% 起維持最大值，避免低倍率過銳。
    let amount = SHARPEN_MAX_AMOUNT * ((scale[0].max(scale[1]) - 1.0) / 2.0).clamp(0.0, 1.0);
    if amount > 0.0 {
        sharpen_upscaled(&mut output, &sharpen_guides(image), image.width(), amount);
    }
    output
}

const SHARPEN_MAX_AMOUNT: f32 = 2.0;
/// 低於此亮度差的細節視為雜訊而衰減，避免放大平滑區域的顆粒。
const SHARPEN_NOISE_LEVEL: f32 = 2.0;

fn luma(pixel: &[u8]) -> f32 {
    0.299 * f32::from(pixel[0]) + 0.587 * f32::from(pixel[1]) + 0.114 * f32::from(pixel[2])
}

fn sharpen_guides<I: GenericImageView<Pixel = Rgba<u8>>>(image: &I) -> Vec<SharpenGuide> {
    use rayon::prelude::*;
    let (width, height) = (image.width() as usize, image.height() as usize);
    // 非不透明像素記為 NaN，讓含有它的鄰域不銳化。
    let lumas: Vec<f32> = image
        .pixels()
        .map(|(_, _, pixel)| {
            if pixel[3] == 255 {
                luma(&pixel.0)
            } else {
                f32::NAN
            }
        })
        .collect();
    const WEIGHTS: [f32; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];
    let near =
        |value: usize, offset: usize, len: usize| (value + offset).saturating_sub(2).min(len - 1);
    let mut guides = vec![[0.0, 0.0, 255.0]; width * height];
    guides
        .par_chunks_exact_mut(width.max(1))
        .enumerate()
        .for_each(|(y, row)| {
            for (x, guide) in row.iter_mut().enumerate() {
                let (mut blurred, mut low, mut high) = (0.0, f32::MAX, f32::MIN);
                for (dy, wy) in WEIGHTS.iter().enumerate() {
                    let line = near(y, dy, height) * width;
                    for (dx, wx) in WEIGHTS.iter().enumerate() {
                        let value = lumas[line + near(x, dx, width)];
                        blurred += value * wx * wy;
                        if (1..=3).contains(&dx) && (1..=3).contains(&dy) {
                            low = value.min(low);
                            high = value.max(high);
                        }
                    }
                }
                if blurred.is_nan() {
                    continue;
                }
                let detail = lumas[y * width + x] - blurred / 256.0;
                let power = detail * detail;
                let keep = power / (power + SHARPEN_NOISE_LEVEL * SHARPEN_NOISE_LEVEL);
                *guide = [detail * keep, low, high];
            }
        });
    guides
}

fn sharpen_upscaled(
    output: &mut RgbaImage,
    guides: &[SharpenGuide],
    source_width: u32,
    amount: f32,
) {
    use rayon::prelude::*;
    let source_width = source_width as usize;
    let source_height = guides.len() / source_width;
    let (width, height) = (output.width() as usize, output.height() as usize);
    // 輸出像素中心對應的兩個相鄰來源索引及內插比例。
    let locate = |value: usize, len: usize, source: usize| {
        let position = ((value as f32 + 0.5) * source as f32 / len as f32 - 0.5)
            .clamp(0.0, (source - 1) as f32);
        let first = position as usize;
        (first, (first + 1).min(source - 1), position.fract())
    };
    let columns: Vec<_> = (0..width).map(|x| locate(x, width, source_width)).collect();
    output
        .as_mut()
        .par_chunks_exact_mut(width * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let (top, bottom, fy) = locate(y, height, source_height);
            let top = &guides[top * source_width..][..source_width];
            let bottom = &guides[bottom * source_width..][..source_width];
            for (pixel, &(left, right, fx)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                if pixel[3] != 255 {
                    continue;
                }
                let mix = |index: usize| {
                    let upper = top[left][index] * (1.0 - fx) + top[right][index] * fx;
                    let lower = bottom[left][index] * (1.0 - fx) + bottom[right][index] * fx;
                    upper * (1.0 - fy) + lower * fy
                };
                let base = luma(pixel);
                let (low, high) = (mix(1), mix(2));
                let delta = (base + amount * mix(0)).max(low).min(high) - base;
                for channel in &mut pixel[..3] {
                    *channel = (f32::from(*channel) + delta).round().clamp(0.0, 255.0) as u8;
                }
            }
        });
}

pub fn display_preview<I: GenericImageView<Pixel = Rgba<u8>>>(
    image: &I,
    max_side: u32,
) -> RgbaImage {
    let max_side = max_side.max(1);
    if image.width() <= max_side && image.height() <= max_side {
        return RgbaImage::from_fn(image.width(), image.height(), |x, y| image.get_pixel(x, y));
    }
    let longest = u64::from(image.width().max(image.height()));
    let width = (u64::from(image.width()) * u64::from(max_side) / longest).max(1) as u32;
    let height = (u64::from(image.height()) * u64::from(max_side) / longest).max(1) as u32;
    image::imageops::resize(image, width, height, image::imageops::FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_quality_250_and_400_percent_match_cubic_and_keep_source() {
        let source = RgbaImage::from_fn(8, 4, |x, y| {
            Rgba([(x * x * 4) as u8, (y * 60) as u8, 0, 255])
        });
        let original = source.clone();
        for size in [[8, 4], [20, 10], [32, 16]] {
            let result = high_quality_preview(&source, size, 4096);
            assert_eq!(result.dimensions(), (size[0], size[1]));
            assert_eq!(
                result,
                image::imageops::resize(
                    &source,
                    size[0],
                    size[1],
                    image::imageops::FilterType::CatmullRom
                )
            );
        }
        assert_eq!(source, original);
        assert_ne!(
            high_quality_preview(&source, [20, 10], 4096),
            image::imageops::resize(&source, 20, 10, image::imageops::FilterType::Triangle)
        );
    }
    #[test]
    fn transparent_hidden_color_does_not_bleed_and_bounds_are_enforced() {
        let source = RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                Rgba([0, 0, 255, 255])
            } else {
                Rgba([255, 0, 0, 0])
            }
        });
        let output = high_quality_preview(&source, [8, 4], 4096);
        for pixel in output.pixels() {
            assert_eq!(pixel[0], 0);
            if pixel[3] > 0 {
                assert_eq!(pixel[2], 255);
            }
        }
        assert_eq!(
            high_quality_preview(&source, [20000, 10000], 64).dimensions(),
            (64, 32)
        );
        assert_eq!(
            bounded_display_size([u32::MAX, u32::MAX], u32::MAX),
            [4096, 4096]
        );
        assert_eq!(bounded_display_size([0, 0], 0), [1, 1]);
    }

    #[test]
    fn cropped_view_preserves_source_coordinates_without_copying_source() {
        let source = RgbaImage::from_fn(100, 100, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        let view = image::imageops::crop_imm(&source, 10, 20, 30, 40);
        let preview = display_preview(&*view, 128);
        assert_eq!(preview.dimensions(), (30, 40));
        assert_eq!(preview.get_pixel(0, 0), source.get_pixel(10, 20));
        assert_eq!(source.dimensions(), (100, 100));
    }

    #[test]
    fn long_edges_fit_without_modifying_source() {
        for (width, height, expected) in [
            (100, 2, (16, 1)),
            (2, 100, (1, 16)),
            (16, 16, (16, 16)),
            (1, 1, (1, 1)),
        ] {
            let source = RgbaImage::new(width, height);
            assert_eq!(display_preview(&source, 16).dimensions(), expected);
            assert_eq!(source.dimensions(), (width, height));
        }
        assert_eq!(
            display_preview(&RgbaImage::new(9, 2), 0).dimensions(),
            (1, 1)
        );
    }

    /// 柔邊直線測資：亮度由 40 漸變到 200。
    fn soft_edge() -> RgbaImage {
        RgbaImage::from_fn(24, 12, |x, _| {
            let value = [40, 50, 85, 155, 190, 200][(x.clamp(9, 14) - 9) as usize];
            Rgba([value, value, value, 255])
        })
    }

    #[test]
    fn sharp_steepens_edges_without_halo_or_changing_source() {
        let source = soft_edge();
        let original = source.clone();
        let cubic = high_quality_preview(&source, [96, 48], 4096);
        let sharp = sharp_preview(&source, [96, 48], 4096);
        assert_eq!(sharp.dimensions(), (96, 48));
        let slope = |image: &RgbaImage| {
            (1..96)
                .map(|x| {
                    i32::from(image.get_pixel(x, 24)[0]) - i32::from(image.get_pixel(x - 1, 24)[0])
                })
                .max()
                .unwrap()
        };
        assert!(
            slope(&sharp) > slope(&cubic),
            "{} {}",
            slope(&sharp),
            slope(&cubic)
        );
        assert!(sharp.pixels().all(|pixel| (40..=200).contains(&pixel[0])));
        assert_eq!(source, original);
    }

    #[test]
    fn sharp_keeps_flat_noise_native_scale_and_size_limit() {
        // ±1 階雜訊不得被放大到超出雙三次結果 1 階以上。
        let noise = RgbaImage::from_fn(32, 32, |x, y| {
            let value = 127 + ((x * 7 + y * 13 + x * y) % 3) as u8;
            Rgba([value, value, value, 255])
        });
        let cubic = high_quality_preview(&noise, [128, 128], 4096);
        let sharp = sharp_preview(&noise, [128, 128], 4096);
        for (a, b) in cubic.pixels().zip(sharp.pixels()) {
            assert!(a[0].abs_diff(b[0]) <= 1);
        }
        assert_eq!(sharp_preview(&noise, [32, 32], 4096), noise);
        for size in [[1, 1], [1, 9], [9, 1]] {
            let tiny = RgbaImage::from_pixel(size[0], size[1], Rgba([9, 80, 200, 255]));
            let output = sharp_preview(&tiny, size.map(|value| value * 4), 4096);
            assert!(
                output
                    .pixels()
                    .all(|pixel| *pixel == Rgba([9, 80, 200, 255]))
            );
        }
        assert_eq!(
            sharp_preview(&noise, [20000, 20000], 64).dimensions(),
            (64, 64)
        );
    }

    #[test]
    fn sharp_leaves_transparent_neighborhoods_unchanged() {
        let mut source = soft_edge();
        for y in 0..12 {
            source.put_pixel(12, y, Rgba([255, 0, 0, 0]));
        }
        let cubic = high_quality_preview(&source, [96, 48], 4096);
        let sharp = sharp_preview(&source, [96, 48], 4096);
        // 透明點 x=12 的鄰域為來源 10..=14，對應輸出像素中心 42..58。
        for (x, y, pixel) in sharp.enumerate_pixels() {
            if (42..58).contains(&x) {
                assert_eq!(pixel, cubic.get_pixel(x, y));
            }
            assert_eq!(pixel[3], cubic.get_pixel(x, y)[3]);
        }
    }

    #[test]
    #[ignore = "量測用：設定 SHARP_SOURCE 圖檔與 SHARP_OUTPUT 目錄後手動執行"]
    fn sharp_preview_measure() {
        let source = image::open(std::env::var("SHARP_SOURCE").unwrap())
            .unwrap()
            .to_rgba8();
        let output = std::path::PathBuf::from(std::env::var("SHARP_OUTPUT").unwrap());
        let size = [source.width() * 4, source.height() * 4];
        for round in 0..3 {
            let start = std::time::Instant::now();
            let cubic = high_quality_preview(&source, size, 4096);
            let cubic_ms = start.elapsed().as_millis();
            let start = std::time::Instant::now();
            let sharp = sharp_preview(&source, size, 4096);
            println!(
                "{:?} 雙三次 {cubic_ms} ms，銳利 {} ms",
                cubic.dimensions(),
                start.elapsed().as_millis()
            );
            if round == 0 {
                cubic.save(output.join("cubic.png")).unwrap();
                sharp.save(output.join("sharp.png")).unwrap();
            }
        }
    }
}
