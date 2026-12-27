//! 濾鏡效能量測（手動執行，不列入一般測試）：
//! `cargo test -p core-image --release --test filters_measure -- --ignored --nocapture`

use std::time::Instant;

use core_image::filters::{
    ColorPipeline, QuickFixFlags, QuickFixStage, StyleId, StyleSelection, apply_clarity,
    apply_color_pipeline, clarity_sigma,
};
use image::RgbaImage;

fn synthetic(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([
            (x * 255 / width.max(1)) as u8,
            (y * 255 / height.max(1)) as u8,
            ((x ^ y) & 0xff) as u8,
            255,
        ])
    })
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    println!("{label}: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
    out
}

#[test]
#[ignore = "手動量測"]
fn measure_clarity_blur_24mp() {
    let img = synthetic(6000, 4000);
    let sigma = clarity_sigma(img.width(), img.height());
    println!("24MP σ = {sigma}");
    time("imageops::fast_blur", || {
        image::imageops::fast_blur(&img, sigma)
    });
    time("imageops::blur", || image::imageops::blur(&img, sigma));
    time("filters::box_blur_rgb（Rayon）", || {
        core_image::filters::box_blur_rgb(&img, sigma)
    });
}

#[test]
#[ignore = "手動量測"]
fn measure_filter_pipeline() {
    for (label, w, h) in [("12MP", 4000, 3000), ("24MP", 6000, 4000)] {
        let img = synthetic(w, h);
        time(&format!("{label} 清晰度首次"), || apply_clarity(&img));
        let flags = QuickFixFlags {
            auto_enhance: true,
            ..Default::default()
        };
        let quick_fix = time(&format!("{label} 自動增強 LUT"), || {
            QuickFixStage::compute(&img, flags)
        });
        let cfg = ColorPipeline {
            quick_fix,
            style: Some(StyleSelection::new(StyleId::CinematicTealOrange, 80)),
            temperature: 20,
            tint: -10,
            brightness: 1.05,
            contrast: 1.1,
            saturation: 0.95,
            curves: None,
        };
        time(
            &format!("{label} 融合核心（含對比兩次掃描）"),
            || apply_color_pipeline(&img, &cfg),
        );
    }
}

#[test]
#[ignore = "手動量測"]
fn measure_preview_with_stage_cache() {
    use core_image::{AdjustmentParams, apply_adjustments_rgba_cached, filters::BaseStageCache};
    for (label, w, h) in [("12MP", 4000, 3000), ("24MP", 6000, 4000)] {
        let img = synthetic(w, h);
        let mut params = AdjustmentParams {
            quick_fix: QuickFixFlags {
                auto_enhance: true,
                clarity: true,
                ..Default::default()
            },
            style: Some(StyleSelection::new(StyleId::FujiFilm, 80)),
            contrast: 1.1,
            ..Default::default()
        };
        let mut cache = BaseStageCache::default();
        time(&format!("{label} 首次預覽（含階段 A）"), || {
            apply_adjustments_rgba_cached(&img, &params, &mut cache)
        });
        params.style = Some(StyleSelection::new(StyleId::FujiFilm, 60));
        time(&format!("{label} 拖動強度（快取命中）"), || {
            apply_adjustments_rgba_cached(&img, &params, &mut cache)
        });
        params.contrast = 1.0;
        time(
            &format!("{label} 拖動強度（快取命中、對比 1）"),
            || apply_adjustments_rgba_cached(&img, &params, &mut cache),
        );
        let plain = AdjustmentParams {
            temperature: 20,
            brightness: 1.1,
            contrast: 1.1,
            ..Default::default()
        };
        time(&format!("{label} 僅白平衡＋細部調整"), || {
            core_image::apply_adjustments_rgba(&img, &plain)
        });
    }
}
