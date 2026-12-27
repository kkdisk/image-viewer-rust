//! 0.10.0 濾鏡驗收：黃金樣本、恆等與舊管線一致、互斥、自動校正與清晰度性質。

use core_image::filters::{
    CLARITY_AMOUNT, ColorPipeline, QuickFixFlags, QuickFixItem, QuickFixStage, RgbLut, StyleId,
    StyleSelection, apply_clarity, apply_clarity_detail, apply_color_pipeline,
    auto_white_balance_gains, box_blur_rgb, clarity_sigma,
};
use core_image::{apply_fine_tune_raw, apply_white_balance_raw};
use image::{Rgba, RgbaImage};
use serde_json::Value;

/// 與 `scripts/gen_filter_golden.py` 的 `test_image()` 相同公式。
fn golden_image() -> RgbaImage {
    RgbaImage::from_fn(48, 36, |x, y| {
        let a = if (x + y) % 11 == 0 {
            0
        } else {
            255 - (x * y) % 128
        };
        Rgba([
            (x * 255 / 47) as u8,
            (y * 255 / 35) as u8,
            (((47 - x) * 3 + y * 5) * 255 / 316) as u8,
            a as u8,
        ])
    })
}

fn decode_base64(text: &str) -> Vec<u8> {
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("非法 Base64 字元 {c}"),
        }
    };
    let bytes: Vec<u8> = text.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut acc = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            acc |= value(c) << (18 - 6 * i);
        }
        out.extend_from_slice(&acc.to_be_bytes()[1..chunk.len()]);
    }
    out
}

fn style_id(name: &str) -> StyleId {
    match name {
        "JapaneseAir" => StyleId::JapaneseAir,
        "FujiFilm" => StyleId::FujiFilm,
        "CreamyCool" => StyleId::CreamyCool,
        "WarmVintage" => StyleId::WarmVintage,
        "CinematicTealOrange" => StyleId::CinematicTealOrange,
        "ChicBw" => StyleId::ChicBw,
        other => panic!("未知風格 {other}"),
    }
}

fn flags_from(case: &Value) -> QuickFixFlags {
    let mut flags = QuickFixFlags::default();
    for item in case["quick"].as_array().unwrap() {
        match item.as_str().unwrap() {
            "auto_enhance" => flags.auto_enhance = true,
            "auto_contrast" => flags.auto_contrast = true,
            "auto_wb" => flags.auto_wb = true,
            other => panic!("未知快速修復 {other}"),
        }
    }
    flags
}

fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

#[test]
fn golden_samples_match_pyqt6_within_one_level() {
    let doc: Value =
        serde_json::from_str(include_str!("data/filter_golden_v1.json")).expect("黃金樣本 JSON");
    assert_eq!(doc["version"], 1);
    let img = golden_image();
    assert_eq!(doc["width"], img.width());
    assert_eq!(doc["height"], img.height());

    // PyQt6 版統計直方圖時不看 Alpha；Rust 版刻意排除全透明像素（見
    // `auto_corrections_ignore_fully_transparent_pixels`）。為驗證其餘公式仍與參考實作一致，
    // 快速修復 LUT 以 Alpha 全設 255 的同一張圖計算，像素管線仍作用於原圖。
    let mut stats_img = img.clone();
    stats_img.pixels_mut().for_each(|p| p[3] = 255);

    let cases = doc["cases"].as_array().unwrap();
    let mut worst = 0u8;
    assert_eq!(cases.len(), 6 * 4 + 4 + 3);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let flags = flags_from(case);
        let quick_fix = QuickFixStage::compute(&stats_img, flags);
        if let Some(lut) = case["quick_lut"].as_str() {
            let expected = decode_base64(lut);
            let actual: Vec<u8> = quick_fix.lut.channels.concat();
            assert!(max_diff(&actual, &expected) <= 1, "{name} LUT 差異過大");
            let sat = case["quick_saturation"].as_f64().unwrap() as f32;
            assert!((quick_fix.saturation - sat).abs() < 1e-6, "{name} 飽和度");
        }
        let cfg = ColorPipeline {
            quick_fix,
            style: case["style"].as_str().map(|s| {
                StyleSelection::new(style_id(s), case["strength"].as_u64().unwrap() as u8)
            }),
            temperature: case["temperature"].as_i64().unwrap() as i32,
            tint: case["tint"].as_i64().unwrap() as i32,
            brightness: case["brightness"].as_f64().unwrap() as f32,
            contrast: case["contrast"].as_f64().unwrap() as f32,
            saturation: case["saturation"].as_f64().unwrap() as f32,
            curves: None,
        };
        let out = apply_color_pipeline(&img, &cfg);
        let expected = decode_base64(case["pixels"].as_str().unwrap());
        let diff = max_diff(out.as_raw(), &expected);
        assert!(diff <= 1, "{name} 最大逐像素差 {diff} > 1");
        worst = worst.max(diff);
    }
    println!("{} 個黃金樣本案例，最大逐像素差 {worst}", cases.len());
}

#[test]
fn identity_pipeline_returns_input_unchanged() {
    let img = golden_image();
    assert_eq!(apply_color_pipeline(&img, &ColorPipeline::default()), img);
    let zero_strength = ColorPipeline {
        style: Some(StyleSelection::new(StyleId::CinematicTealOrange, 0)),
        ..Default::default()
    };
    assert_eq!(apply_color_pipeline(&img, &zero_strength), img);
}

#[test]
fn fused_kernel_matches_legacy_wb_and_fine_tune_byte_for_byte() {
    let img = RgbaImage::from_fn(97, 61, |x, y| {
        Rgba([
            (x * 7 % 256) as u8,
            (y * 13 % 256) as u8,
            ((x * y) % 256) as u8,
            (x % 256) as u8,
        ])
    });
    for (temp, tint, b, c, s) in [
        (0, 0, 1.0, 1.0, 1.0),
        (35, -20, 1.0, 1.0, 1.0),
        (-70, 40, 1.15, 1.0, 0.8),
        (12, 0, 0.9, 1.3, 1.2),
        (0, 0, 1.0, 0.6, 1.0),
        (100, 100, 2.0, 2.0, 2.0),
    ] {
        let (w, h) = img.dimensions();
        let wb = apply_white_balance_raw(img.as_raw(), 4, temp, tint);
        let legacy = apply_fine_tune_raw(&wb, w, h, 4, b, c, s);
        let cfg = ColorPipeline {
            temperature: temp,
            tint,
            brightness: b,
            contrast: c,
            saturation: s,
            ..Default::default()
        };
        assert_eq!(
            apply_color_pipeline(&img, &cfg).as_raw(),
            &legacy,
            "temp={temp} tint={tint} b={b} c={c} s={s}"
        );
    }
}

#[test]
fn alpha_is_preserved_including_fully_transparent_pixels() {
    let img = golden_image();
    let cfg = ColorPipeline {
        quick_fix: QuickFixStage::compute(
            &img,
            QuickFixFlags {
                auto_enhance: true,
                ..Default::default()
            },
        ),
        style: Some(StyleSelection::new(StyleId::WarmVintage, 100)),
        temperature: 50,
        contrast: 1.4,
        ..Default::default()
    };
    let out = apply_color_pipeline(&img, &cfg);
    let clarity = apply_clarity(&img);
    for ((a, b), c) in img.pixels().zip(out.pixels()).zip(clarity.pixels()) {
        assert_eq!(a[3], b[3]);
        assert_eq!(a[3], c[3]);
    }
}

#[test]
fn quick_fix_mutex_rules() {
    let none = QuickFixFlags::default();
    let ac_wb = none
        .toggled(QuickFixItem::AutoContrast, true)
        .toggled(QuickFixItem::AutoWhiteBalance, true)
        .toggled(QuickFixItem::Clarity, true);
    assert!(ac_wb.auto_contrast && ac_wb.auto_wb && ac_wb.clarity);

    let enhanced = ac_wb.toggled(QuickFixItem::AutoEnhance, true);
    assert!(enhanced.auto_enhance && enhanced.clarity);
    assert!(!enhanced.auto_contrast && !enhanced.auto_wb);

    let back = enhanced.toggled(QuickFixItem::AutoWhiteBalance, true);
    assert!(!back.auto_enhance && back.auto_wb && back.clarity);

    // 取消勾選不影響其他項目
    let off = back.toggled(QuickFixItem::AutoWhiteBalance, false);
    assert!(!off.auto_wb && off.clarity);
    assert!(off.toggled(QuickFixItem::Clarity, false).is_none());
}

#[test]
fn auto_contrast_stretches_red_blue_two_tone_image() {
    // 純紅＋純藍：三通道邊際直方圖加權會誤判亮度範圍，真實亮度只集中在 29 與 76。
    let img = RgbaImage::from_fn(40, 20, |x, _| {
        if x < 20 {
            Rgba([200, 0, 0, 255])
        } else {
            Rgba([0, 0, 200, 255])
        }
    });
    let stage = QuickFixStage::compute(
        &img,
        QuickFixFlags {
            auto_contrast: true,
            ..Default::default()
        },
    );
    assert!(!stage.lut.is_identity(), "雙色圖應被拉伸");
    let out = apply_color_pipeline(
        &img,
        &ColorPipeline {
            quick_fix: stage,
            ..Default::default()
        },
    );
    assert!(out.get_pixel(0, 0)[0] > 200, "紅色通道應被拉亮");
}

#[test]
fn auto_white_balance_returns_unity_for_black_and_white_images() {
    for value in [0u8, 255] {
        let img = RgbaImage::from_pixel(32, 32, Rgba([value, value, value, 255]));
        assert_eq!(auto_white_balance_gains(&img), [1.0, 1.0, 1.0]);
        let stage = QuickFixStage::compute(
            &img,
            QuickFixFlags {
                auto_wb: true,
                ..Default::default()
            },
        );
        assert_eq!(stage.lut, RgbLut::IDENTITY);
    }
}

#[test]
fn auto_white_balance_neutralizes_color_cast_within_limits() {
    let img = RgbaImage::from_fn(64, 64, |x, y| {
        let v = (40 + (x + y) * 2) as f32;
        Rgba([(v * 1.2).min(255.0) as u8, v as u8, (v * 0.8) as u8, 255])
    });
    let gains = auto_white_balance_gains(&img);
    assert!(gains[0] < 1.0 && gains[2] > 1.0);
    assert!(gains.iter().all(|g| (0.70..=1.40).contains(g)));
}

#[test]
fn chic_bw_keeps_split_tone_at_zero_saturation() {
    let img = RgbaImage::from_fn(16, 1, |x, _| {
        let v = (x * 16) as u8;
        Rgba([v, v.saturating_add(40), 255 - v, 255])
    });
    let out = apply_color_pipeline(
        &img,
        &ColorPipeline {
            style: Some(StyleSelection::new(StyleId::ChicBw, 100)),
            ..Default::default()
        },
    );
    let dark = out.get_pixel(0, 0);
    assert!(dark[2] > dark[0], "暗部應偏冷：{dark:?}");
    for p in out.pixels() {
        let spread = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
        assert!(spread <= 6, "飽和度 0 只剩分離色調色偏：{p:?}");
    }
}

#[test]
fn style_ids_have_six_distinct_presets() {
    let labels: std::collections::HashSet<_> = StyleId::ALL.iter().map(|s| s.label()).collect();
    assert_eq!(labels.len(), 6);
    for id in StyleId::ALL {
        assert!(!id.preset().lut().is_identity());
    }
}

#[test]
fn clarity_sigma_scales_with_short_side() {
    assert_eq!(clarity_sigma(100, 50), 1.5);
    assert_eq!(clarity_sigma(4000, 1000), 8.0);
    assert_eq!(clarity_sigma(6000, 4000), 12.0);
    assert_eq!(clarity_sigma(0, 0), 1.5);
}

#[test]
fn clarity_keeps_pure_black_and_white_and_enhances_midtones() {
    for value in [0u8, 255] {
        let img = RgbaImage::from_fn(30, 30, |x, _| {
            if x < 15 {
                Rgba([value, value, value, 200])
            } else {
                Rgba([128, 128, 128, 200])
            }
        });
        let out = apply_clarity(&img);
        assert_eq!(out.get_pixel(0, 0), img.get_pixel(0, 0), "純黑／純白不變");
    }
    // 中間調邊緣：亮側更亮、暗側更暗（局部對比增強）。
    let img = RgbaImage::from_fn(40, 40, |x, _| {
        let v = if x < 20 { 100 } else { 156 };
        Rgba([v, v, v, 255])
    });
    let out = apply_clarity(&img);
    assert!(out.get_pixel(18, 20)[0] < 100);
    assert!(out.get_pixel(21, 20)[0] > 156);
    // 平坦區域不變
    let flat = RgbaImage::from_pixel(20, 20, Rgba([90, 120, 150, 255]));
    assert_eq!(apply_clarity(&flat), flat);
}

#[test]
fn clarity_detail_rejects_mismatched_blur() {
    let img = RgbaImage::from_pixel(4, 4, Rgba([100, 100, 100, 255]));
    let blur = RgbaImage::from_pixel(2, 2, Rgba([0, 0, 0, 255]));
    assert_eq!(apply_clarity_detail(&img, &blur, CLARITY_AMOUNT), img);
}

#[test]
fn box_blur_is_close_to_gaussian_and_keeps_alpha() {
    // 與真高斯比較只用不透明影像（含透明時改走預乘 Alpha 路徑，與直通 RGB 高斯本就不同）。
    let img = RgbaImage::from_fn(120, 80, |x, y| {
        Rgba([
            ((x * 2) % 256) as u8,
            ((y * 3) % 256) as u8,
            if (x / 10 + y / 10) % 2 == 0 { 40 } else { 220 },
            255,
        ])
    });
    let translucent = RgbaImage::from_fn(120, 80, |x, y| {
        let p = img.get_pixel(x, y);
        Rgba([p[0], p[1], p[2], (x % 256) as u8])
    });
    let blurred = box_blur_rgb(&translucent, 3.0);
    for (x, y, p) in blurred.enumerate_pixels() {
        assert_eq!(p[3], translucent.get_pixel(x, y)[3], "預乘路徑 Alpha 保留");
    }
    let sigma = 3.0;
    let ours = box_blur_rgb(&img, sigma);
    let gauss = image::imageops::blur(&img, sigma);
    let margin = 10; // 約 3σ；邊界延伸方式各實作不同，只以內部比較近似程度
    let (mut interior, mut edge) = (0u8, 0u8);
    for (x, y, a) in ours.enumerate_pixels() {
        assert_eq!(a[3], img.get_pixel(x, y)[3], "Alpha 保留");
        let inside = x >= margin && y >= margin && x < 120 - margin && y < 80 - margin;
        let d = (0..3)
            .map(|c| a[c].abs_diff(gauss.get_pixel(x, y)[c]))
            .max()
            .unwrap();
        if inside {
            interior = interior.max(d);
        } else {
            edge = edge.max(d);
        }
    }
    println!("與真高斯差異：內部 {interior}、邊緣 {edge}（棋盤 40／220）");
    assert!(interior <= 6, "內部與真高斯差 {interior}");
    let flat = RgbaImage::from_pixel(7, 5, Rgba([10, 20, 30, 40]));
    assert_eq!(box_blur_rgb(&flat, 12.0), flat);
    let single = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 4]));
    assert_eq!(box_blur_rgb(&single, 5.0), single);
}

// ---------------------------------------------------------------------------
// B2：參數與管線整合
// ---------------------------------------------------------------------------

fn legacy_091(img: &RgbaImage, params: &core_image::AdjustmentParams) -> RgbaImage {
    // 0.9.1 的 `apply_adjustments_rgba`：白平衡 → 細部調整（各複製一次）→ 曲線。
    if params.is_identity() {
        return img.clone();
    }
    let (w, h) = img.dimensions();
    let wb = apply_white_balance_raw(img.as_raw(), 4, params.temperature, params.tint);
    let fine = apply_fine_tune_raw(
        &wb,
        w,
        h,
        4,
        params.brightness,
        params.contrast,
        params.saturation,
    );
    let mut out = RgbaImage::from_raw(w, h, fine).unwrap();
    params.curves.apply_in_place(&mut out);
    out
}

#[test]
fn adjustments_without_filters_match_091_byte_for_byte() {
    use core_image::curves::{Curve, CurveInterpolation, CurvePoint};
    let img = golden_image();
    let curve = Curve::new(&[
        CurvePoint {
            input: 0,
            output: 20,
        },
        CurvePoint {
            input: 128,
            output: 160,
        },
        CurvePoint {
            input: 255,
            output: 240,
        },
    ])
    .unwrap();
    for interpolation in [CurveInterpolation::Linear, CurveInterpolation::Smooth] {
        for (temp, tint, b, c, s) in [
            (0, 0, 1.0, 1.0, 1.0),
            (25, -10, 1.1, 1.3, 0.7),
            (-60, 30, 0.8, 1.0, 1.5),
        ] {
            let mut params = core_image::AdjustmentParams {
                temperature: temp,
                tint,
                brightness: b,
                contrast: c,
                saturation: s,
                ..Default::default()
            };
            params.curves.interpolation = interpolation;
            params.curves.rgb = curve;
            assert_eq!(
                core_image::apply_adjustments_rgba(&img, &params),
                legacy_091(&img, &params)
            );
        }
    }
}

#[test]
fn identity_accounts_for_filters() {
    let mut params = core_image::AdjustmentParams::default();
    assert!(params.is_identity() && !params.has_filters());
    params.style = Some(StyleSelection::new(StyleId::ChicBw, 0));
    assert!(params.is_identity(), "強度 0 視為未套用");
    params.style = Some(StyleSelection::new(StyleId::ChicBw, 1));
    assert!(!params.is_identity());
    params.style = None;
    for item in QuickFixItem::ALL {
        params.quick_fix = QuickFixFlags::default().toggled(item, true);
        assert!(!params.is_identity(), "{item:?}");
    }
    assert_eq!(StyleSelection::new(StyleId::ChicBw, 250).strength, 100);
}

#[test]
fn pipeline_order_is_clarity_then_color_then_curves_and_cache_matches() {
    use core_image::filters::BaseStageCache;
    let img = golden_image();
    let mut params = core_image::AdjustmentParams {
        quick_fix: QuickFixFlags {
            auto_contrast: true,
            auto_wb: true,
            clarity: true,
            ..Default::default()
        },
        style: Some(StyleSelection::new(StyleId::JapaneseAir, 70)),
        temperature: -20,
        saturation: 1.2,
        ..Default::default()
    };
    params.curves.rgb = core_image::curves::Curve::new(&[
        core_image::curves::CurvePoint {
            input: 0,
            output: 30,
        },
        core_image::curves::CurvePoint {
            input: 255,
            output: 255,
        },
    ])
    .unwrap();
    // 快速修復 LUT 由原底圖計算，色彩管線作用於清晰度輸出，曲線最後。
    let quick_fix = QuickFixStage::compute(&img, params.quick_fix);
    let mut expected = apply_color_pipeline(
        &apply_clarity(&img),
        &ColorPipeline {
            quick_fix,
            style: params.style,
            temperature: params.temperature,
            tint: params.tint,
            brightness: params.brightness,
            contrast: params.contrast,
            saturation: params.saturation,
            curves: None,
        },
    );
    params.curves.apply_in_place(&mut expected);
    assert_eq!(core_image::apply_adjustments_rgba(&img, &params), expected);

    let mut cache = BaseStageCache::default();
    for strength in [10, 40, 90] {
        params.style = Some(StyleSelection::new(StyleId::JapaneseAir, strength));
        params.brightness = 1.0 + strength as f32 / 200.0;
        assert_eq!(
            core_image::apply_adjustments_rgba_cached(&img, &params, &mut cache),
            core_image::apply_adjustments_rgba(&img, &params)
        );
    }
    assert_eq!((cache.quick_fix_runs(), cache.clarity_runs()), (1, 1));
    assert_eq!(cache.retained_bytes(), img.as_raw().len());
}

/// 主體像素與「隱藏 RGB 任意」的全透明背景組成的測試圖。
fn subject_on_transparent(hidden: [u8; 3]) -> RgbaImage {
    RgbaImage::from_fn(64, 48, |x, y| {
        if (16..48).contains(&x) && (12..36).contains(&y) {
            Rgba([
                (60 + x * 3) as u8,
                (40 + y * 3) as u8,
                (90 + (x + y)) as u8,
                255,
            ])
        } else {
            Rgba([hidden[0], hidden[1], hidden[2], 0])
        }
    })
}

#[test]
fn auto_corrections_ignore_fully_transparent_pixels() {
    let black = subject_on_transparent([0, 0, 0]);
    let white = subject_on_transparent([255, 255, 255]);
    // 只有可見主體參與統計：隱藏 RGB 不同，結果必須相同。
    assert_eq!(
        auto_white_balance_gains(&black),
        auto_white_balance_gains(&white)
    );
    for flags in [
        QuickFixFlags {
            auto_contrast: true,
            ..Default::default()
        },
        QuickFixFlags {
            auto_wb: true,
            auto_contrast: true,
            ..Default::default()
        },
        QuickFixFlags {
            auto_enhance: true,
            ..Default::default()
        },
    ] {
        assert_eq!(
            QuickFixStage::compute(&black, flags),
            QuickFixStage::compute(&white, flags)
        );
    }
    // 全透明影像沒有可見像素：維持恆等。
    let empty = RgbaImage::from_pixel(8, 8, Rgba([200, 10, 10, 0]));
    assert_eq!(auto_white_balance_gains(&empty), [1.0, 1.0, 1.0]);
}

#[test]
fn clarity_blur_does_not_bleed_hidden_transparent_color_into_edges() {
    let black = subject_on_transparent([0, 0, 0]);
    let white = subject_on_transparent([255, 255, 255]);
    let (cb, cw) = (apply_clarity(&black), apply_clarity(&white));
    for (x, y, p) in cb.enumerate_pixels() {
        if p[3] == 0 {
            continue;
        }
        // 可見像素的清晰度結果不受透明背景隱藏顏色影響（只容許預乘量化誤差）。
        let q = cw.get_pixel(x, y);
        for c in 0..3 {
            assert!(
                (p[c] as i32 - q[c] as i32).abs() <= 1,
                "({x},{y}) 通道 {c}：{} vs {}",
                p[c],
                q[c]
            );
        }
        assert_eq!(p[3], 255);
    }
    // 均勻不透明色塊外圍全透明：邊緣不應產生光暈（輸出與原色差距極小）。
    let flat = RgbaImage::from_fn(40, 40, |x, y| {
        if (10..30).contains(&x) && (10..30).contains(&y) {
            Rgba([128, 128, 128, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });
    for p in apply_clarity(&flat).pixels().filter(|p| p[3] == 255) {
        assert!(p.0[..3].iter().all(|&v| v.abs_diff(128) <= 1), "{p:?}");
    }
    // 全不透明影像仍走原本的 8 位元路徑：與舊實作同義（模糊後 Alpha 不變）。
    let opaque = RgbaImage::from_fn(30, 20, |x, y| {
        Rgba([(x * 8) as u8, (y * 12) as u8, 77, 255])
    });
    assert!(box_blur_rgb(&opaque, 2.0).pixels().all(|p| p[3] == 255));
}

#[test]
fn clarity_cache_is_released_when_clarity_is_turned_off() {
    use core_image::filters::BaseStageCache;
    let img = golden_image();
    let mut params = core_image::AdjustmentParams {
        quick_fix: QuickFixFlags {
            clarity: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut cache = BaseStageCache::default();
    core_image::apply_adjustments_rgba_cached(&img, &params, &mut cache);
    assert_eq!(cache.retained_bytes(), img.as_raw().len());
    params.quick_fix.clarity = false;
    params.temperature = 30;
    core_image::apply_adjustments_rgba_cached(&img, &params, &mut cache);
    assert_eq!(cache.retained_bytes(), 0, "關閉清晰度後應釋放其輸出");
}
