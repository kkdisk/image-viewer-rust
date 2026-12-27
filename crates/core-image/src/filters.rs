//! 快速修復與熱門風格濾鏡（0.10.0，規格 `docs/SPEC_FILTER_PRESETS.md`）。
//!
//! 數值移植自 PyQt6 版 v2.9.0（提交 `afb4c3c`）：
//! - LUT 建置（風格曲線、增益、自動對比）與 NumPy 相同，使用「四捨五入至偶數」（`np.rint`）。
//! - 每像素運算與 PyQt6 版 Rust 融合核心相同，使用 `f32::round`。
//! - 白平衡與細部調整沿用本專案 0.9.1 的截斷語意（D6），未啟用新功能時逐位元組不變。

use image::RgbaImage;
use rayon::prelude::*;

use crate::ops::{FineTune, white_balance_multipliers, white_balance_pixel};

/// 熱門風格預設強度。
pub const DEFAULT_STYLE_STRENGTH: u8 = 80;
/// 自動增強附帶的快速修復飽和度。
pub const AUTO_ENHANCE_SATURATION: f32 = 1.10;
/// 清晰度細節疊加量。
pub const CLARITY_AMOUNT: f32 = 0.45;

const MIDTONE_ENHANCE_CURVE: &[(u8, u8)] = &[(0, 0), (64, 58), (128, 136), (192, 202), (255, 255)];

/// 單通道 256 階查找表。
pub type ChannelLut = [u8; 256];

const IDENTITY_CHANNEL: ChannelLut = {
    let mut lut = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        lut[i] = i as u8;
        i += 1;
    }
    lut
};

/// R、G、B 三通道查找表（對應 PyQt6 版 768-byte LUT）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbLut {
    pub channels: [ChannelLut; 3],
}

impl Default for RgbLut {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl RgbLut {
    pub const IDENTITY: Self = Self {
        channels: [IDENTITY_CHANNEL; 3],
    };

    /// 三通道共用同一條曲線。
    pub fn uniform(lut: ChannelLut) -> Self {
        Self { channels: [lut; 3] }
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// 先套用 `self`，再套用 `next`。
    pub fn then(&self, next: &RgbLut) -> RgbLut {
        let mut out = *self;
        for (ch, out_ch) in out.channels.iter_mut().enumerate() {
            for value in out_ch.iter_mut() {
                *value = next.channels[ch][*value as usize];
            }
        }
        out
    }

    #[inline]
    fn map(&self, pixel: &[u8]) -> [u8; 3] {
        [
            self.channels[0][pixel[0] as usize],
            self.channels[1][pixel[1] as usize],
            self.channels[2][pixel[2] as usize],
        ]
    }
}

/// 依控制點**線性內插**建置單通道 LUT（等同 `np.interp` 後 `np.rint`）。
///
/// 不同於 `curves::Curve::lut()` 的保形 Hermite 插值；控制點須依輸入遞增。
pub fn build_linear_curve_lut(points: &[(u8, u8)]) -> ChannelLut {
    if points.is_empty() {
        return IDENTITY_CHANNEL;
    }
    let mut lut = [0u8; 256];
    for (x, slot) in lut.iter_mut().enumerate() {
        let xf = x as f64;
        let value = if xf <= points[0].0 as f64 {
            points[0].1 as f64
        } else if xf >= points[points.len() - 1].0 as f64 {
            points[points.len() - 1].1 as f64
        } else {
            let j = points
                .windows(2)
                .position(|w| xf >= w[0].0 as f64 && xf < w[1].0 as f64)
                .unwrap_or(points.len() - 2);
            let (x0, y0) = (points[j].0 as f64, points[j].1 as f64);
            let (x1, y1) = (points[j + 1].0 as f64, points[j + 1].1 as f64);
            let slope = (y1 - y0) / (x1 - x0);
            slope * (xf - x0) + y0
        };
        *slot = value.round_ties_even().clamp(0.0, 255.0) as u8;
    }
    lut
}

// ---------------------------------------------------------------------------
// 熱門風格
// ---------------------------------------------------------------------------

/// 內建熱門風格（固定 6 種，不接受字串或未知值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleId {
    JapaneseAir,
    FujiFilm,
    CreamyCool,
    WarmVintage,
    CinematicTealOrange,
    ChicBw,
}

impl StyleId {
    /// 介面顯示順序（2×3 縮圖卡由左至右、由上至下）。
    pub const ALL: [StyleId; 6] = [
        StyleId::JapaneseAir,
        StyleId::FujiFilm,
        StyleId::CreamyCool,
        StyleId::WarmVintage,
        StyleId::CinematicTealOrange,
        StyleId::ChicBw,
    ];

    pub fn label(self) -> &'static str {
        self.preset().label
    }

    pub fn preset(self) -> &'static StylePreset {
        match self {
            StyleId::JapaneseAir => &JAPANESE_AIR,
            StyleId::FujiFilm => &FUJI_FILM,
            StyleId::CreamyCool => &CREAMY_COOL,
            StyleId::WarmVintage => &WARM_VINTAGE,
            StyleId::CinematicTealOrange => &CINEMATIC_TEAL_ORANGE,
            StyleId::ChicBw => &CHIC_BW,
        }
    }
}

/// 單一風格的數學參數（內建常數，不經 `Curve::new` 驗證）。
#[derive(Debug, PartialEq)]
pub struct StylePreset {
    pub label: &'static str,
    /// R、G、B 曲線控制點 `(in, out)`。
    pub curves: [&'static [(u8, u8)]; 3],
    pub saturation: f32,
    pub shadow_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
}

impl StylePreset {
    pub fn lut(&self) -> RgbLut {
        RgbLut {
            channels: self.curves.map(build_linear_curve_lut),
        }
    }
}

const JAPANESE_AIR_CURVE: &[(u8, u8)] = &[(0, 18), (64, 78), (128, 142), (192, 204), (255, 250)];
const CREAMY_COOL_CURVE: &[(u8, u8)] = &[(0, 16), (64, 80), (128, 146), (192, 208), (255, 252)];
const TEAL_ORANGE_CURVE: &[(u8, u8)] = &[(0, 6), (64, 54), (128, 128), (192, 202), (255, 248)];
const CHIC_BW_CURVE: &[(u8, u8)] = &[(0, 4), (64, 50), (128, 128), (192, 208), (255, 252)];

static JAPANESE_AIR: StylePreset = StylePreset {
    label: "日系空氣",
    curves: [JAPANESE_AIR_CURVE; 3],
    saturation: 0.84,
    shadow_tint: [-4.0, 2.0, 10.0],
    highlight_tint: [4.0, 4.0, 6.0],
};

static FUJI_FILM: StylePreset = StylePreset {
    label: "富士膠片",
    curves: [
        &[(0, 8), (64, 62), (128, 130), (192, 198), (255, 248)],
        &[(0, 10), (64, 68), (128, 136), (192, 202), (255, 252)],
        &[(0, 14), (64, 66), (128, 126), (192, 190), (255, 242)],
    ],
    saturation: 1.06,
    shadow_tint: [-6.0, 8.0, 4.0],
    highlight_tint: [6.0, 4.0, -4.0],
};

static CREAMY_COOL: StylePreset = StylePreset {
    label: "奶油冷白",
    curves: [CREAMY_COOL_CURVE; 3],
    saturation: 0.82,
    shadow_tint: [2.0, 4.0, 8.0],
    highlight_tint: [8.0, 4.0, 6.0],
};

static WARM_VINTAGE: StylePreset = StylePreset {
    label: "暖陽底片",
    curves: [
        &[(0, 14), (64, 74), (128, 140), (192, 206), (255, 252)],
        &[(0, 10), (64, 66), (128, 130), (192, 194), (255, 244)],
        &[(0, 6), (64, 52), (128, 110), (192, 174), (255, 228)],
    ],
    saturation: 0.94,
    shadow_tint: [8.0, 2.0, -6.0],
    highlight_tint: [12.0, 6.0, -10.0],
};

static CINEMATIC_TEAL_ORANGE: StylePreset = StylePreset {
    label: "電影青橙",
    curves: [TEAL_ORANGE_CURVE; 3],
    saturation: 1.10,
    shadow_tint: [-14.0, 4.0, 14.0],
    highlight_tint: [16.0, 6.0, -12.0],
};

static CHIC_BW: StylePreset = StylePreset {
    label: "高冷黑白",
    curves: [CHIC_BW_CURVE; 3],
    saturation: 0.0,
    shadow_tint: [-2.0, 0.0, 4.0],
    highlight_tint: [2.0, 2.0, 2.0],
};

/// 目前選取的風格與強度（0..=100）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleSelection {
    pub id: StyleId,
    pub strength: u8,
}

impl StyleSelection {
    pub fn new(id: StyleId, strength: u8) -> Self {
        Self {
            id,
            strength: strength.min(100),
        }
    }

    /// 強度為 0 時不改變任何像素。
    pub fn is_active(&self) -> bool {
        self.strength > 0
    }
}

// ---------------------------------------------------------------------------
// 快速修復旗標與互斥
// ---------------------------------------------------------------------------

/// 快速修復項目。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickFixItem {
    AutoEnhance,
    AutoContrast,
    AutoWhiteBalance,
    Clarity,
}

impl QuickFixItem {
    /// 介面顯示順序（2×2 由左至右、由上至下）。
    pub const ALL: [QuickFixItem; 4] = [
        QuickFixItem::AutoEnhance,
        QuickFixItem::AutoContrast,
        QuickFixItem::AutoWhiteBalance,
        QuickFixItem::Clarity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            QuickFixItem::AutoEnhance => "自動增強",
            QuickFixItem::AutoContrast => "自動對比",
            QuickFixItem::AutoWhiteBalance => "自動白平衡",
            QuickFixItem::Clarity => "清晰度",
        }
    }
}

/// 快速修復開關。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct QuickFixFlags {
    pub auto_enhance: bool,
    pub auto_contrast: bool,
    pub auto_wb: bool,
    pub clarity: bool,
}

impl QuickFixFlags {
    pub fn is_none(&self) -> bool {
        !(self.auto_enhance || self.auto_contrast || self.auto_wb || self.clarity)
    }

    pub fn get(&self, item: QuickFixItem) -> bool {
        match item {
            QuickFixItem::AutoEnhance => self.auto_enhance,
            QuickFixItem::AutoContrast => self.auto_contrast,
            QuickFixItem::AutoWhiteBalance => self.auto_wb,
            QuickFixItem::Clarity => self.clarity,
        }
    }

    /// 切換單一項目並套用互斥規則：自動增強與自動對比／自動白平衡互斥，清晰度可並用。
    #[must_use]
    pub fn toggled(mut self, item: QuickFixItem, checked: bool) -> Self {
        match item {
            QuickFixItem::AutoEnhance => {
                self.auto_enhance = checked;
                if checked {
                    self.auto_contrast = false;
                    self.auto_wb = false;
                }
            }
            QuickFixItem::AutoContrast => {
                self.auto_contrast = checked;
                if checked {
                    self.auto_enhance = false;
                }
            }
            QuickFixItem::AutoWhiteBalance => {
                self.auto_wb = checked;
                if checked {
                    self.auto_enhance = false;
                }
            }
            QuickFixItem::Clarity => self.clarity = checked,
        }
        self
    }

    /// 只保留影響快速修復 LUT 的旗標（作為階段 A 快取鍵；清晰度另行快取）。
    pub fn color_key(&self) -> QuickFixFlags {
        QuickFixFlags {
            clarity: false,
            ..*self
        }
    }
}

// ---------------------------------------------------------------------------
// 直方圖與自動校正
// ---------------------------------------------------------------------------

/// 與 Pillow `convert("L")` 相同的 BT.601 整數亮度（`0.299R + 0.587G + 0.114B` 定點四捨五入）。
#[inline]
pub fn luma_u8(r: u8, g: u8, b: u8) -> u8 {
    ((r as u32 * 19595 + g as u32 * 38470 + b as u32 * 7471 + 0x8000) >> 16) as u8
}

#[inline]
fn luma_f32(r: f32, g: f32, b: f32) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// R、G、B 與亮度直方圖（亮度一律由像素重算，不以通道直方圖加權近似）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Histograms {
    channels: [[u32; 256]; 3],
    luma: [u32; 256],
}

impl Histograms {
    fn empty() -> Self {
        Self {
            channels: [[0; 256]; 3],
            luma: [0; 256],
        }
    }

    fn merge(mut self, other: Self) -> Self {
        for (a, b) in self.channels.iter_mut().zip(other.channels.iter()) {
            for (x, y) in a.iter_mut().zip(b.iter()) {
                *x += *y;
            }
        }
        for (x, y) in self.luma.iter_mut().zip(other.luma.iter()) {
            *x += *y;
        }
        self
    }

    /// 統計可見 RGBA 像素（Alpha 為 0 的全透明像素不計入，其 RGB 看不見且常為任意值）；
    /// `lut` 不為 `None` 時統計套用 LUT 後的真實分佈。
    fn compute(raw: &[u8], lut: Option<&RgbLut>) -> Self {
        raw.par_chunks(4 * 4096)
            .fold(Histograms::empty, |mut hist, chunk| {
                for pixel in chunk.as_chunks::<4>().0 {
                    if pixel[3] == 0 {
                        continue;
                    }
                    let [r, g, b] = match lut {
                        Some(lut) => lut.map(pixel),
                        None => [pixel[0], pixel[1], pixel[2]],
                    };
                    hist.channels[0][r as usize] += 1;
                    hist.channels[1][g as usize] += 1;
                    hist.channels[2][b as usize] += 1;
                    hist.luma[luma_u8(r, g, b) as usize] += 1;
                }
                hist
            })
            .reduce(Histograms::empty, Histograms::merge)
    }
}

/// 依累積分佈取 `(lo, hi)` 百分位（與 PyQt6 版 `_percentile_bounds_from_hist` 相同）。
fn percentile_bounds(hist: &[u32; 256], low_pct: f64, high_pct: f64) -> (u8, u8) {
    let total: u64 = hist.iter().map(|&c| c as u64).sum();
    if total == 0 {
        return (0, 255);
    }
    let low_target = total as f64 * low_pct;
    let high_target = total as f64 * high_pct;
    let mut cdf = 0u64;
    let (mut lo, mut hi) = (0u8, 255u8);
    let mut found_lo = false;
    for (idx, &count) in hist.iter().enumerate() {
        cdf += count as u64;
        if !found_lo && cdf as f64 > low_target {
            lo = idx as u8;
            found_lo = true;
        }
        if cdf as f64 >= high_target {
            hi = idx as u8;
            break;
        }
    }
    (lo, hi)
}

fn contrast_lut_from_histograms(hist: &Histograms, low_pct: f64, high_pct: f64) -> RgbLut {
    let (l_lo, l_hi) = percentile_bounds(&hist.luma, low_pct, high_pct);
    let mut out = RgbLut::IDENTITY;
    for (ch, lut) in out.channels.iter_mut().enumerate() {
        let (c_lo, c_hi) = percentile_bounds(&hist.channels[ch], low_pct, high_pct);
        let lo = 0.8 * l_lo as f64 + 0.2 * c_lo as f64;
        let hi = 0.8 * l_hi as f64 + 0.2 * c_hi as f64;
        if hi - lo < 16.0 {
            continue;
        }
        // NumPy 以 float32 陣列與 Python 純量運算，純量轉為 float32。
        let lo32 = lo as f32;
        let scale32 = (255.0 / (hi - lo)) as f32;
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = ((i as f32 - lo32) * scale32)
                .round_ties_even()
                .clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// 自動對比 LUT：各通道與亮度 `low_pct..high_pct` 百分位混合後線性拉伸。
pub fn auto_contrast_lut(image: &RgbaImage, low_pct: f64, high_pct: f64) -> RgbLut {
    let hist = Histograms::compute(image.as_raw(), None);
    contrast_lut_from_histograms(&hist, low_pct, high_pct)
}

/// 自動白平衡增益：只統計亮度介於 1%–99% 百分位的可見像素（略過全透明），夾持於 0.70..=1.40。
pub fn auto_white_balance_gains(image: &RgbaImage) -> [f64; 3] {
    let hist = Histograms::compute(image.as_raw(), None);
    white_balance_gains_with_luma(image, &hist.luma)
}

fn white_balance_gains_with_luma(image: &RgbaImage, luma_hist: &[u32; 256]) -> [f64; 3] {
    const UNITY: [f64; 3] = [1.0, 1.0, 1.0];
    let (lo, hi) = percentile_bounds(luma_hist, 0.01, 0.99);
    if hi <= lo {
        return UNITY;
    }
    let (lo, hi) = (lo as f32, hi as f32);
    let (sum, count) = image
        .as_raw()
        .par_chunks(4 * 4096)
        .map(|chunk| {
            let mut sum = [0f64; 3];
            let mut count = 0u64;
            for p in chunk.as_chunks::<4>().0 {
                if p[3] == 0 {
                    continue;
                }
                let l = luma_f32(p[0] as f32, p[1] as f32, p[2] as f32);
                if l >= lo && l <= hi {
                    sum[0] += p[0] as f64;
                    sum[1] += p[1] as f64;
                    sum[2] += p[2] as f64;
                    count += 1;
                }
            }
            (sum, count)
        })
        .reduce(
            || ([0f64; 3], 0u64),
            |(a, ca), (b, cb)| ([a[0] + b[0], a[1] + b[1], a[2] + b[2]], ca + cb),
        );
    if count == 0 {
        return UNITY;
    }
    let means = sum.map(|s| s / count as f64);
    if means.iter().any(|&m| m < 1.0) {
        return UNITY;
    }
    let avg = (means[0] + means[1] + means[2]) / 3.0;
    means.map(|m| (avg / m).clamp(0.70, 1.40))
}

/// 依 R、G、B 增益建置 LUT（等同 NumPy `rint(grid_f32 * gain)`）。
pub fn gain_lut(gains: [f64; 3]) -> RgbLut {
    let mut out = RgbLut::IDENTITY;
    for (lut, gain) in out.channels.iter_mut().zip(gains) {
        let gain = gain as f32;
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = (i as f32 * gain).round_ties_even().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// 快速修復階段 A 的結果：合成 LUT 與附帶飽和度。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuickFixStage {
    pub lut: RgbLut,
    pub saturation: f32,
}

impl Default for QuickFixStage {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl QuickFixStage {
    pub const IDENTITY: Self = Self {
        lut: RgbLut::IDENTITY,
        saturation: 1.0,
    };

    pub fn is_identity(&self) -> bool {
        self.lut.is_identity() && (self.saturation - 1.0).abs() < 1e-4
    }

    /// 由全解析度底圖計算快速修復 LUT（清晰度不在此處理）。
    pub fn compute(image: &RgbaImage, flags: QuickFixFlags) -> Self {
        if flags.auto_enhance {
            return Self {
                lut: auto_enhance_lut(image),
                saturation: AUTO_ENHANCE_SATURATION,
            };
        }
        let lut = match (flags.auto_wb, flags.auto_contrast) {
            (true, true) => {
                let hist = Histograms::compute(image.as_raw(), None);
                let wb = gain_lut(white_balance_gains_with_luma(image, &hist.luma));
                let remapped = Histograms::compute(image.as_raw(), Some(&wb));
                wb.then(&contrast_lut_from_histograms(&remapped, 0.005, 0.995))
            }
            (true, false) => gain_lut(auto_white_balance_gains(image)),
            (false, true) => auto_contrast_lut(image, 0.005, 0.995),
            (false, false) => RgbLut::IDENTITY,
        };
        Self {
            lut,
            saturation: 1.0,
        }
    }
}

/// 自動增強：65% 白平衡增益 → 套用後真實直方圖的 1%–99% 自動對比 → 中間調曲線。
pub fn auto_enhance_lut(image: &RgbaImage) -> RgbLut {
    let raw = auto_white_balance_gains(image);
    let weighted = raw.map(|g| 1.0 + 0.65 * (g - 1.0));
    let wb = gain_lut(weighted);
    let remapped = Histograms::compute(image.as_raw(), Some(&wb));
    let contrast = contrast_lut_from_histograms(&remapped, 0.01, 0.99);
    let midtone = RgbLut::uniform(build_linear_curve_lut(MIDTONE_ENHANCE_CURVE));
    wb.then(&contrast).then(&midtone)
}

// ---------------------------------------------------------------------------
// 清晰度
// ---------------------------------------------------------------------------

/// 清晰度模糊標準差：依短邊縮放，夾持於 1.5..=12.0。
pub fn clarity_sigma(width: u32, height: u32) -> f32 {
    let short_side = width.max(1).min(height.max(1));
    (short_side as f32 * 0.008).clamp(1.5, 12.0)
}

/// 以原圖與模糊圖疊加中間調細節：`out = 原圖 + (原圖 − 模糊)·4l(1−l)·amount`，Alpha 保留。
///
/// 兩張影像尺寸必須相同，否則回傳原圖複本。
pub fn apply_clarity_detail(original: &RgbaImage, blurred: &RgbaImage, amount: f32) -> RgbaImage {
    let mut out = original.clone();
    if blurred.dimensions() != original.dimensions() {
        return out;
    }
    let inv_255 = 1.0_f32 / 255.0;
    out.par_chunks_exact_mut(4)
        .zip(blurred.as_raw().par_chunks_exact(4))
        .for_each(|(pixel, blur)| {
            let r0 = pixel[0] as f32;
            let g0 = pixel[1] as f32;
            let b0 = pixel[2] as f32;
            let norm_l = luma_f32(r0, g0, b0) * inv_255;
            let scale = 4.0 * norm_l * (1.0 - norm_l) * amount;
            pixel[0] = (r0 + (r0 - blur[0] as f32) * scale)
                .round()
                .clamp(0.0, 255.0) as u8;
            pixel[1] = (g0 + (g0 - blur[1] as f32) * scale)
                .round()
                .clamp(0.0, 255.0) as u8;
            pixel[2] = (b0 + (b0 - blur[2] as f32) * scale)
                .round()
                .clamp(0.0, 255.0) as u8;
        });
    out
}

/// 對影像套用清晰度（模糊實作依 D5 量測選用 [`box_blur_rgb`]）。
pub fn apply_clarity(image: &RgbaImage) -> RgbaImage {
    let sigma = clarity_sigma(image.width(), image.height());
    let blurred = box_blur_rgb(image, sigma);
    apply_clarity_detail(image, &blurred, CLARITY_AMOUNT)
}

/// Kovesi 三次框形近似高斯的框寬（奇數），與 `image::imageops::fast_blur` 同一演算法。
fn box_widths_for_gauss(sigma: f32, passes: usize) -> Vec<usize> {
    let sigma = sigma.max(0.0) as f64;
    let n = passes as f64;
    let w_ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = w_ideal.floor() as i64;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let wlf = wl as f64;
    let m_ideal =
        (12.0 * sigma * sigma - n * wlf * wlf - 4.0 * n * wlf - 3.0 * n) / (-4.0 * wlf - 4.0);
    let m = m_ideal.round().max(0.0) as usize;
    (0..passes)
        .map(|i| if i < m { wl as usize } else { wu as usize })
        .collect()
}

/// 框形模糊樣本：8 位元（不透明快速路徑）或 16 位元（預乘 Alpha 路徑）。
trait BlurSample: Copy + Default + Send + Sync {
    fn widen(self) -> u32;
    fn narrow(value: u32) -> Self;
}

impl BlurSample for u8 {
    #[inline]
    fn widen(self) -> u32 {
        self as u32
    }
    #[inline]
    fn narrow(value: u32) -> Self {
        value as u8
    }
}

impl BlurSample for u16 {
    #[inline]
    fn widen(self) -> u32 {
        self as u32
    }
    #[inline]
    fn narrow(value: u32) -> Self {
        value as u16
    }
}

/// 單列框形模糊（邊緣延伸、整數累加四捨五入），只模糊前 `channels` 個通道，其餘通道原樣複製。
/// 單次掃描同步維護最多 4 個通道累加器，減少快取未命中並利於自動向量化。
fn box_blur_line<T: BlurSample>(
    src: &[T],
    dst: &mut [T],
    len: usize,
    radius: usize,
    channels: usize,
) {
    let last = len as isize - 1;
    let width = (2 * radius + 1) as u32;
    let half = width / 2;
    let at = |i: isize| i.clamp(0, last) as usize * 4;
    let mut acc = [0u32; 4];
    for k in -(radius as isize)..=radius as isize {
        let base = at(k);
        for (c, slot) in acc.iter_mut().enumerate().take(channels) {
            *slot += src[base + c].widen();
        }
    }
    for x in 0..len {
        let out_base = x * 4;
        for (c, slot) in acc.iter_mut().enumerate().take(channels) {
            dst[out_base + c] = T::narrow((*slot + half) / width);
        }
        dst[(out_base + channels)..(out_base + 4)]
            .copy_from_slice(&src[(out_base + channels)..(out_base + 4)]);
        let xi = x as isize;
        let add_base = at(xi + radius as isize + 1);
        let sub_base = at(xi - radius as isize);
        for (c, slot) in acc.iter_mut().enumerate().take(channels) {
            *slot += src[add_base + c].widen();
            *slot -= src[sub_base + c].widen();
        }
    }
}

fn blur_rows<T: BlurSample>(buf: &mut [T], row_len: usize, radii: &[usize], channels: usize) {
    buf.par_chunks_exact_mut(row_len * 4).for_each_init(
        || vec![T::default(); row_len * 4],
        |tmp, row| {
            for &radius in radii {
                box_blur_line(row, tmp, row_len, radius, channels);
                row.copy_from_slice(tmp);
            }
        },
    );
}

/// 平行轉置四通道緩衝區（`width × height` → `height × width`），以 16 欄為一塊提升快取命中。
fn transpose_rgba<T: Copy + Send + Sync>(src: &[T], width: usize, height: usize, dst: &mut [T]) {
    const BLOCK: usize = 16;
    dst.par_chunks_mut(height * 4 * BLOCK)
        .enumerate()
        .for_each(|(bi, chunk)| {
            let x0 = bi * BLOCK;
            let cols = chunk.len() / (height * 4);
            for y in 0..height {
                let row = &src[(y * width + x0) * 4..(y * width + x0 + cols) * 4];
                for k in 0..cols {
                    let d = (k * height + y) * 4;
                    chunk[d..d + 4].copy_from_slice(&row[k * 4..k * 4 + 4]);
                }
            }
        });
}

/// Rayon 平行的三次框形近似高斯模糊，只模糊 RGB（輸出 Alpha 原樣保留）。
///
/// 全不透明影像走 8 位元快速路徑；含透明像素時以 16 位元預乘 Alpha 模糊後再除回，
/// 讓透明像素的隱藏 RGB 不滲入可見邊緣（避免清晰度在透明邊緣產生光暈）。
/// 模糊後完全透明的區域沿用原像素，使細節量為零。
///
/// 暫存峰值：不透明時為原圖外兩個同尺寸緩衝區（輸出與轉置）；含透明時另需兩個雙倍大小的
/// 16 位元緩衝區，須計入資源預算。
pub fn box_blur_rgb(image: &RgbaImage, sigma: f32) -> RgbaImage {
    let (width, height) = (image.width() as usize, image.height() as usize);
    if width == 0 || height == 0 || sigma <= 0.0 {
        return image.clone();
    }
    let radii: Vec<usize> = box_widths_for_gauss(sigma, 3)
        .into_iter()
        .map(|w| w / 2)
        .collect();
    let raw = image.as_raw();
    if raw.par_chunks_exact(4).all(|p| p[3] == 255) {
        let mut out = raw.clone();
        blur_separable(&mut out, width, height, &radii, 3);
        return RgbaImage::from_raw(image.width(), image.height(), out)
            .unwrap_or_else(|| image.clone());
    }
    // 預乘：RGB·A 縮放至 0..=65535 的 16 位元範圍（保留 8 位元以上精度），Alpha 放大 257 倍。
    let mut premul: Vec<u16> = vec![0; raw.len()];
    premul
        .par_chunks_exact_mut(4)
        .zip(raw.par_chunks_exact(4))
        .for_each(|(dst, p)| {
            let a = p[3] as u32;
            for c in 0..3 {
                dst[c] = ((p[c] as u32 * a * 257 + 127) / 255) as u16;
            }
            dst[3] = (a * 257) as u16;
        });
    blur_separable(&mut premul, width, height, &radii, 4);
    let mut out = raw.clone();
    out.par_chunks_exact_mut(4)
        .zip(premul.par_chunks_exact(4))
        .for_each(|(pixel, blur)| {
            let a = blur[3] as u32;
            if a == 0 {
                return;
            }
            for c in 0..3 {
                pixel[c] = ((blur[c] as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        });
    RgbaImage::from_raw(image.width(), image.height(), out).unwrap_or_else(|| image.clone())
}

/// 水平模糊 → 轉置 → 水平模糊 → 轉置回原方向。
fn blur_separable<T: BlurSample>(
    buf: &mut [T],
    width: usize,
    height: usize,
    radii: &[usize],
    channels: usize,
) {
    blur_rows(buf, width, radii, channels);
    let mut transposed = vec![T::default(); buf.len()];
    transpose_rgba(buf, width, height, &mut transposed);
    blur_rows(&mut transposed, height, radii, channels);
    transpose_rgba(&transposed, height, width, buf);
}

// ---------------------------------------------------------------------------
// 階段 A 快取
// ---------------------------------------------------------------------------

/// 只依底圖的階段 A 快取：快速修復 LUT（依自動旗標分鍵）與清晰度輸出。
///
/// 快取不記錄底圖身分，呼叫端須在底圖（文件或歷史節點）改變時丟棄整個快取。
#[derive(Debug, Default)]
pub struct BaseStageCache {
    quick_fix: Vec<(QuickFixFlags, QuickFixStage)>,
    clarity: Option<std::sync::Arc<RgbaImage>>,
    quick_fix_runs: u64,
    clarity_runs: u64,
}

impl BaseStageCache {
    /// 取得（必要時計算）此底圖在 `flags` 下的快速修復階段；清晰度旗標不影響鍵。
    pub fn quick_fix(&mut self, base: &RgbaImage, flags: QuickFixFlags) -> QuickFixStage {
        let key = flags.color_key();
        if key.is_none() {
            return QuickFixStage::IDENTITY;
        }
        if let Some((_, stage)) = self.quick_fix.iter().find(|(k, _)| *k == key) {
            return *stage;
        }
        let stage = QuickFixStage::compute(base, key);
        self.quick_fix_runs += 1;
        self.quick_fix.push((key, stage));
        stage
    }

    /// 取得（必要時計算）此底圖的清晰度輸出。
    pub fn clarity(&mut self, base: &RgbaImage) -> std::sync::Arc<RgbaImage> {
        if let Some(image) = &self.clarity {
            return image.clone();
        }
        let image = std::sync::Arc::new(apply_clarity(base));
        self.clarity_runs += 1;
        self.clarity = Some(image.clone());
        image
    }

    /// 清晰度關閉時釋放其全解析度輸出，避免持續佔用一張影像的記憶體。
    pub fn release_clarity(&mut self) {
        self.clarity = None;
    }

    /// 累計實際計算快速修復 LUT 的次數（供快取測試）。
    pub fn quick_fix_runs(&self) -> u64 {
        self.quick_fix_runs
    }

    /// 累計實際計算清晰度的次數（供快取測試）。
    pub fn clarity_runs(&self) -> u64 {
        self.clarity_runs
    }

    /// 快取持有的像素位元組（清晰度輸出；LUT 可忽略）。
    pub fn retained_bytes(&self) -> usize {
        self.clarity
            .as_ref()
            .map_or(0, |image| image.as_raw().len())
    }
}

// ---------------------------------------------------------------------------
// 融合核心
// ---------------------------------------------------------------------------

/// 融合核心參數：快速修復 → 風格 → 白平衡 → 細部調整 → 色調曲線（單次記憶體複製）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorPipeline {
    pub quick_fix: QuickFixStage,
    pub style: Option<StyleSelection>,
    pub temperature: i32,
    pub tint: i32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    /// 已合併的 RGB／通道曲線查找表；`None` 代表恆等。
    pub curves: Option<RgbLut>,
}

impl Default for ColorPipeline {
    fn default() -> Self {
        Self {
            quick_fix: QuickFixStage::IDENTITY,
            style: None,
            temperature: 0,
            tint: 0,
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            curves: None,
        }
    }
}

/// 已展開的風格運算參數。
#[derive(Clone, Copy)]
struct StyleKernel {
    lut: RgbLut,
    saturation: f32,
    shadow: [f32; 3],
    highlight: [f32; 3],
    strength: f32,
}

impl StyleKernel {
    fn new(selection: StyleSelection) -> Option<Self> {
        if !selection.is_active() {
            return None;
        }
        let preset = selection.id.preset();
        Some(Self {
            lut: preset.lut(),
            saturation: preset.saturation,
            shadow: preset.shadow_tint,
            highlight: preset.highlight_tint,
            strength: selection.strength.min(100) as f32 / 100.0,
        })
    }

    #[inline]
    fn apply(&self, p0: [f32; 3]) -> [f32; 3] {
        let idx = p0.map(|v| v.round().clamp(0.0, 255.0) as usize);
        let c1 = [
            self.lut.channels[0][idx[0]] as f32,
            self.lut.channels[1][idx[1]] as f32,
            self.lut.channels[2][idx[2]] as f32,
        ];
        let l1 = luma_f32(c1[0], c1[1], c1[2]);
        let l_norm = (l1 / 255.0).clamp(0.0, 1.0);
        let sw = (1.0 - l_norm) * (1.0 - l_norm);
        let hw = l_norm * l_norm;
        std::array::from_fn(|ch| {
            let c2 = l1 + self.saturation * (c1[ch] - l1);
            let c3 = c2 + sw * self.shadow[ch] + hw * self.highlight[ch];
            (p0[ch] + (c3 - p0[ch]) * self.strength).clamp(0.0, 255.0)
        })
    }
}

/// 新段落（快速修復 LUT、快速修復飽和度、風格）的單像素運算；輸出四捨五入為整數值（D6）。
#[derive(Clone, Copy)]
struct PreStage {
    quick_lut: RgbLut,
    quick_sat: Option<f32>,
    style: Option<StyleKernel>,
}

impl PreStage {
    fn new(cfg: &ColorPipeline) -> Option<Self> {
        let quick_sat =
            ((cfg.quick_fix.saturation - 1.0).abs() >= 1e-4).then_some(cfg.quick_fix.saturation);
        let style = cfg.style.and_then(StyleKernel::new);
        if cfg.quick_fix.lut.is_identity() && quick_sat.is_none() && style.is_none() {
            return None;
        }
        Some(Self {
            quick_lut: cfg.quick_fix.lut,
            quick_sat,
            style,
        })
    }

    #[inline]
    fn apply(&self, pixel: &mut [u8]) {
        let mapped = self.quick_lut.map(pixel);
        let mut p = mapped.map(|v| v as f32);
        if let Some(sat) = self.quick_sat {
            let lq = luma_f32(p[0], p[1], p[2]);
            p = p.map(|v| lq + sat * (v - lq));
        }
        if let Some(style) = &self.style {
            p = style.apply(p);
        }
        for (slot, value) in pixel[..3].iter_mut().zip(p) {
            *slot = value.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// 融合核心：只複製一次緩衝區；對比不為 1 時多一次平均亮度掃描；曲線直接併入最後 pass。Alpha 完全保留。
///
/// 快速修復與風格皆未啟用時，結果與 0.9.1 的白平衡＋細部調整逐位元組相同。
pub fn apply_color_pipeline(image: &RgbaImage, cfg: &ColorPipeline) -> RgbaImage {
    let mut out = image.clone();
    let pre = PreStage::new(cfg);
    let wb = (cfg.temperature != 0 || cfg.tint != 0)
        .then(|| white_balance_multipliers(cfg.temperature, cfg.tint));
    let fine = FineTune {
        brightness: cfg.brightness,
        contrast: cfg.contrast,
        saturation: cfg.saturation,
    };
    let fine_active = !fine.is_identity();
    let curves = cfg.curves.filter(|lut| !lut.is_identity());
    if pre.is_none() && wb.is_none() && !fine_active && curves.is_none() {
        return out;
    }

    // 需要對比時，平均亮度須在套用曲線前以細部調整前像素計算，因此曲線只融合在最後一個 pass。
    let fuse_fine = fine_active && !fine.needs_contrast();
    let need_second_pass = fine_active && !fuse_fine;
    out.par_chunks_exact_mut(4).for_each(|pixel| {
        if let Some(pre) = &pre {
            pre.apply(pixel);
        }
        if let Some(mult) = wb {
            white_balance_pixel(pixel, mult);
        }
        if fuse_fine {
            fine.apply_pixel(pixel, 127.5);
        }
        if !need_second_pass && let Some(lut) = &curves {
            for (slot, lut_ch) in pixel[..3].iter_mut().zip(&lut.channels) {
                *slot = lut_ch[*slot as usize];
            }
        }
    });

    if need_second_pass {
        let (width, height) = out.dimensions();
        let mean = fine.mean_luma(out.as_raw(), 4, width, height);
        out.par_chunks_exact_mut(4).for_each(|pixel| {
            fine.apply_pixel(pixel, mean);
            if let Some(lut) = &curves {
                for (slot, lut_ch) in pixel[..3].iter_mut().zip(&lut.channels) {
                    *slot = lut_ch[*slot as usize];
                }
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_curve_lut_matches_numpy_rint() {
        let lut = build_linear_curve_lut(JAPANESE_AIR_CURVE);
        assert_eq!(lut[0], 18);
        assert_eq!(lut[255], 250);
        // 18 + 8·60/64 = 25.5 → 偶數 26；18 + 24·60/64 = 40.5 → 偶數 40。
        assert_eq!(lut[8], 26);
        assert_eq!(lut[24], 40);
        assert_eq!(build_linear_curve_lut(&[]), IDENTITY_CHANNEL);
    }

    #[test]
    fn lut_composition_applies_in_order() {
        let a = RgbLut::uniform(std::array::from_fn(|i| (i / 2) as u8));
        let b = RgbLut::uniform(std::array::from_fn(|i| 255 - i as u8));
        assert_eq!(a.then(&b).channels[0][200], 155);
        assert_eq!(b.then(&a).channels[0][200], 27);
        assert_eq!(a.then(&RgbLut::IDENTITY), a);
    }

    #[test]
    fn pillow_luma_matches_bt601_rounding() {
        assert_eq!(luma_u8(255, 255, 255), 255);
        assert_eq!(luma_u8(0, 0, 0), 0);
        assert_eq!(luma_u8(255, 0, 0), 76);
        assert_eq!(luma_u8(0, 0, 255), 29);
    }

    #[test]
    fn percentile_bounds_follow_cdf_rules() {
        let mut hist = [0u32; 256];
        hist[10] = 50;
        hist[200] = 50;
        assert_eq!(percentile_bounds(&hist, 0.005, 0.995), (10, 200));
        assert_eq!(percentile_bounds(&[0; 256], 0.01, 0.99), (0, 255));
    }

    #[test]
    fn fused_curves_match_separate_curve_pass_byte_for_byte() {
        use crate::curves::{Curve, CurvePoint, CurveSet};
        let image = RgbaImage::from_fn(48, 32, |x, y| {
            image::Rgba([
                ((x * 5) % 256) as u8,
                ((y * 7) % 256) as u8,
                (((x + y) * 3) % 256) as u8,
                ((x * 11) % 256) as u8,
            ])
        });
        let curves = CurveSet {
            rgb: Curve::new(&[
                CurvePoint {
                    input: 0,
                    output: 8,
                },
                CurvePoint {
                    input: 96,
                    output: 120,
                },
                CurvePoint {
                    input: 255,
                    output: 248,
                },
            ])
            .unwrap(),
            red: Curve::new(&[
                CurvePoint {
                    input: 0,
                    output: 0,
                },
                CurvePoint {
                    input: 128,
                    output: 145,
                },
                CurvePoint {
                    input: 255,
                    output: 255,
                },
            ])
            .unwrap(),
            ..Default::default()
        };
        let curve_lut = curves.combined_lut();
        for contrast in [1.0, 1.35] {
            let separate_cfg = ColorPipeline {
                quick_fix: QuickFixStage::compute(
                    &image,
                    QuickFixFlags {
                        auto_enhance: true,
                        ..Default::default()
                    },
                ),
                style: Some(StyleSelection::new(StyleId::WarmVintage, 75)),
                temperature: 15,
                tint: -8,
                brightness: 1.08,
                contrast,
                saturation: 1.12,
                curves: None,
            };
            let mut separate = apply_color_pipeline(&image, &separate_cfg);
            curves.apply_in_place(&mut separate);

            let fused_cfg = ColorPipeline {
                curves: curve_lut,
                ..separate_cfg
            };
            let fused = apply_color_pipeline(&image, &fused_cfg);
            assert_eq!(
                fused, separate,
                "contrast={contrast} 時曲線融合應逐位元組一致"
            );
        }
    }
}
