//! 自訂現代暗色主題與視覺風格配置

use egui::{Color32, CornerRadius, Margin, Stroke, Style, Visuals, epaint::Shadow};

/// 現代深色系色彩調色盤（三層表面階層：畫布 → 面板 → 卡片／浮窗）
#[allow(dead_code)]
pub struct ThemeColors;

#[allow(dead_code)]
impl ThemeColors {
    pub const BG_APP: Color32 = Color32::from_rgb(16, 16, 20); // 最深底層背景
    pub const BG_PANEL: Color32 = Color32::from_rgb(24, 24, 28); // 面板/側欄背景
    pub const BG_CANVAS: Color32 = Color32::from_rgb(12, 12, 14); // 中央畫布底色
    pub const BG_CARD: Color32 = Color32::from_rgb(30, 30, 36); // 側欄分區卡片底色
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(34, 34, 42); // 浮動彈窗/膠囊底色
    pub const BG_WIDGET: Color32 = Color32::from_rgb(38, 38, 45); // 元件背景
    pub const BG_WIDGET_HOVER: Color32 = Color32::from_rgb(52, 52, 62); // 元件懸停背景
    pub const BG_WIDGET_ACTIVE: Color32 = Color32::from_rgb(66, 66, 78); // 元件按下背景

    pub const ACCENT: Color32 = Color32::from_rgb(59, 130, 246); // 亮藍重音色 (Blue-500)
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(96, 165, 250); // 淺藍重音色 (Blue-400)
    pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(9, 19, 37, 38); // 柔和強調底色

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 245); // 主文字 (Zinc-100)
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(184, 184, 194); // 次要文字
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(132, 132, 144); // 暗淡文字

    pub const BORDER: Color32 = Color32::from_rgb(46, 46, 54); // 分隔邊框色
    pub const STROKE_SUBTLE: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20); // 半透明高光細框
    pub const BORDER_FOCUS: Color32 = Color32::from_rgb(59, 130, 246); // 焦點邊框
    pub const SUCCESS: Color32 = Color32::from_rgb(34, 197, 94); // 成功綠
    pub const WARNING: Color32 = Color32::from_rgb(234, 179, 8); // 警示黃
}

/// 啟用 Windows 10/11 原生深色視窗標題列（避免淺色系統主題下標題列與深色介面割裂）。
#[cfg(windows)]
pub fn apply_windows_dark_titlebar(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;

    if let Ok(handle) = cc.window_handle()
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
        let enabled: i32 = 1;
        let ptr = (&enabled as *const i32).cast::<core::ffi::c_void>();
        let size = core::mem::size_of::<i32>() as u32;
        // Safety: hwnd 取自有效的 CreationContext 視窗控制代碼，pv_attribute 指向 stack 上的 BOOL。
        let hr = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, ptr, size) };
        if hr != 0 {
            let _ = unsafe {
                DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1, ptr, size)
            };
        }
    }
}

#[cfg(not(windows))]
pub fn apply_windows_dark_titlebar(_cc: &eframe::CreationContext<'_>) {}

/// 配置繁體中文字型支援（載入微軟正黑體等系統字型以杜絕方框豆腐塊）
pub fn setup_custom_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Windows 繁體中文與 CJK 候選字型路徑
    let candidate_fonts = [
        ("msjh", r"C:\Windows\Fonts\msjh.ttc"), // 微軟正黑體 (首選)
        ("msjh_light", r"C:\Windows\Fonts\msjhl.ttc"), // 微軟正黑體 Light
        ("mingliu", r"C:\Windows\Fonts\mingliu.ttc"), // 細明體
    ];

    for (font_name, font_path) in candidate_fonts {
        if let Ok(font_bytes) = std::fs::read(font_path) {
            fonts.font_data.insert(
                font_name.to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(font_bytes)),
            );

            // 將中文字型置於 Proportional 無襯線字型優先清單最前列
            if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                prop.insert(0, font_name.to_owned());
            }

            // 同步加入 Monospace 等寬字型作為備用
            if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                mono.push(font_name.to_owned());
            }

            ctx.set_fonts(fonts);
            break;
        }
    }
}

/// 套用專業暗色主題視覺設定至 egui::Context
pub fn apply_theme(ctx: &egui::Context) {
    // 優先設定中文字型
    setup_custom_fonts(ctx);

    // 固定深色偏好，避免系統淺色模式覆蓋浮窗與原生元件樣式。
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = Visuals::dark();

    // 背景底色
    visuals.panel_fill = ThemeColors::BG_PANEL;
    visuals.window_fill = ThemeColors::BG_ELEVATED;
    visuals.extreme_bg_color = ThemeColors::BG_CANVAS;
    visuals.window_stroke = Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE);

    // 圓角設定 (細緻微圓角)
    let corner_radius = CornerRadius::same(6);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);

    // 元件外觀 (Widgets)
    visuals.widgets.noninteractive.bg_fill = ThemeColors::BG_WIDGET;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, ThemeColors::TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = corner_radius;

    visuals.widgets.inactive.bg_fill = ThemeColors::BG_WIDGET;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, ThemeColors::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = corner_radius;

    visuals.widgets.hovered.bg_fill = ThemeColors::BG_WIDGET_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ThemeColors::ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = corner_radius;

    visuals.widgets.active.bg_fill = ThemeColors::BG_WIDGET_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, ThemeColors::ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = corner_radius;

    visuals.widgets.open.bg_fill = ThemeColors::BG_WIDGET_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.corner_radius = corner_radius;

    // 陰影與選取高亮（恢復柔和浮動陰影建立視覺層次）
    let elevated_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    visuals.selection.bg_fill = ThemeColors::ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_shadow = elevated_shadow;
    visuals.popup_shadow = elevated_shadow;

    // 間距配置
    let mut style = Style::clone(&*ctx.global_style());
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.window_margin = Margin::same(8);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    style.visuals = visuals;

    ctx.set_global_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RunTestPass;

    /// 介面字串實際用到的圖示與符號（選單、面板、對話框）；新增圖示時一併加入。
    const UI_SYMBOLS: &str = "←→−≤≥⏳└▶▼◀●⚠⚡⛓✏✔✖❌⭐↩↪🎉🎞👁👥💾📁📂📊📋📌📐📑📝📦📷🔀🔍🔎🔒🔗🖥🖼🗑🛡⚙";

    #[test]
    fn ui_symbols_have_glyphs_instead_of_tofu() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        // 字型在下一幀生效。
        let _ = ctx.run_test_pass(Default::default(), |_| {});
        let font = egui::FontId::proportional(14.0);
        let missing: String = ctx.fonts_mut(|fonts| {
            UI_SYMBOLS
                .chars()
                .filter(|&c| !fonts.has_glyph(&font, c))
                .collect()
        });
        assert!(
            missing.is_empty(),
            "以下符號缺字形、會顯示成方框：{missing}"
        );
    }
}
