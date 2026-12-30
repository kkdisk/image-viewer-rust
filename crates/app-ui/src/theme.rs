//! 自訂現代暗色主題與視覺風格配置

use egui::{
    Color32, CornerRadius, FontId, Margin, Stroke, Style, TextStyle, Visuals,
    epaint::Shadow,
    style::{ScrollStyle, WidgetVisuals},
};

/// 暗房風格的中性深色調色盤（三層表面：畫布 → 面板 → 控制項／浮窗）。
///
/// 重音色為琥珀金，只用於主要動作、選取的圖片與數值填色；開關與分頁使用中性灰。
pub struct ThemeColors;

impl ThemeColors {
    pub const BG_APP: Color32 = Color32::from_rgb(13, 13, 16); // 工具列與縮圖列背景
    pub const BG_PANEL: Color32 = Color32::from_rgb(17, 17, 21); // 面板/側欄背景
    pub const BG_CANVAS: Color32 = Color32::from_rgb(9, 9, 11); // 中央畫布底色
    pub const BG_CARD: Color32 = Color32::from_rgb(20, 20, 25); // 縮圖卡與清單項目底色
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(24, 24, 31); // 選單/浮窗底色
    pub const BG_WIDGET: Color32 = Color32::from_rgb(25, 25, 32); // 元件背景
    pub const BG_WIDGET_HOVER: Color32 = Color32::from_rgb(35, 35, 45); // 元件懸停背景
    pub const BG_WIDGET_ACTIVE: Color32 = Color32::from_rgb(46, 46, 58); // 元件按下背景
    pub const BG_SEGMENT: Color32 = Color32::from_rgb(27, 27, 34); // 分段控制外框底色
    pub const BG_SEGMENT_ON: Color32 = Color32::from_rgb(52, 52, 66); // 分段控制與開關的選取底色
    pub const TRACK: Color32 = Color32::from_rgb(58, 58, 72); // 滑桿軌道

    pub const ACCENT: Color32 = Color32::from_rgb(229, 169, 59); // 琥珀金重音色
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(240, 186, 84); // 淺琥珀（深底上的強調文字）
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(64, 50, 28); // 選取項目的柔和底色
    pub const ON_ACCENT: Color32 = Color32::from_rgb(11, 11, 13); // 重音色上的文字

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(237, 237, 239); // 主文字
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(173, 173, 183); // 次要文字
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 142, 152); // 暗淡文字

    pub const BORDER: Color32 = Color32::from_rgb(34, 34, 42); // 分隔細線
    pub const BORDER_CONTROL: Color32 = Color32::from_rgb(46, 46, 57); // 控制項與浮窗外框
    pub const BORDER_HOVER: Color32 = Color32::from_rgb(82, 82, 100); // 懸停外框
    pub const STROKE_SUBTLE: Color32 = Self::BORDER; // 面板邊界細線
    pub const BORDER_FOCUS: Color32 = Self::ACCENT; // 鍵盤焦點邊框

    pub const SUCCESS: Color32 = Color32::from_rgb(74, 200, 120); // 成功綠
    pub const WARNING: Color32 = Color32::from_rgb(255, 128, 82); // 警示橘（與琥珀金區隔）
    pub const ERROR: Color32 = Color32::from_rgb(248, 113, 113); // 錯誤文字
    pub const DANGER: Color32 = Color32::from_rgb(200, 40, 40); // 刪除動作按鈕底色

    pub const CHANNEL_RED: Color32 = Color32::from_rgb(248, 113, 113); // 紅色通道
    pub const CHANNEL_GREEN: Color32 = Color32::from_rgb(74, 222, 128); // 綠色通道
    pub const CHANNEL_BLUE: Color32 = Color32::from_rgb(96, 165, 250); // 藍色通道
}

/// 字級規範；全介面只使用這四級。
pub mod font_size {
    /// 輔助說明、刻度與日期。
    pub const CAPTION: f32 = 11.0;
    /// 次要資訊、分區標題與數值。
    pub const SMALL: f32 = 12.0;
    /// 內文、按鈕與選單。
    pub const BODY: f32 = 13.0;
    /// 視窗與頁面標題。
    pub const TITLE: f32 = 20.0;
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

/// 配置字型：英數字優先使用 Segoe UI，中文使用微軟正黑體等系統字型。
pub fn setup_custom_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |name: &str, path: &str| {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        fonts.font_data.insert(
            name.to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        true
    };
    let latin = load("segoeui", r"C:\Windows\Fonts\segoeui.ttf").then_some("segoeui");
    let cjk = [
        ("msjh", r"C:\Windows\Fonts\msjh.ttc"), // 微軟正黑體 (首選)
        ("msjh_light", r"C:\Windows\Fonts\msjhl.ttc"), // 微軟正黑體 Light
        ("mingliu", r"C:\Windows\Fonts\mingliu.ttc"), // 細明體
    ]
    .into_iter()
    .find_map(|(name, path)| load(name, path).then_some(name));

    // 等寬字型僅補中文後備，數字仍使用內建等寬字形。
    if let (Some(name), Some(mono)) = (cjk, fonts.families.get_mut(&egui::FontFamily::Monospace)) {
        mono.push(name.to_owned());
    }
    if let Some(proportional) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        let names = [latin, cjk].into_iter().flatten().map(str::to_owned);
        proportional.splice(0..0, names);
    }
    if latin.is_some() || cjk.is_some() {
        ctx.set_fonts(fonts);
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
    visuals.faint_bg_color = ThemeColors::BG_CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, ThemeColors::BORDER_CONTROL);
    visuals.warn_fg_color = ThemeColors::WARNING;
    visuals.error_fg_color = ThemeColors::ERROR;
    visuals.hyperlink_color = ThemeColors::ACCENT_HOVER;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);

    // 元件外觀：按鈕讀取 `weak_bg_fill`、勾選框讀取 `bg_fill`，兩者必須一起設定。
    let widget = |fill: Color32, border: Color32, text: Color32| WidgetVisuals {
        weak_bg_fill: fill,
        bg_fill: fill,
        bg_stroke: Stroke::new(1.0_f32, border),
        fg_stroke: Stroke::new(1.0_f32, text),
        corner_radius: CornerRadius::same(6),
        expansion: 0.0,
    };
    use ThemeColors as C;
    visuals.widgets.noninteractive = widget(C::BG_WIDGET, C::BORDER, C::TEXT_SECONDARY);
    visuals.widgets.inactive = widget(C::BG_WIDGET, C::BORDER_CONTROL, C::TEXT_PRIMARY);
    visuals.widgets.hovered = widget(C::BG_WIDGET_HOVER, C::BORDER_HOVER, Color32::WHITE);
    visuals.widgets.active = widget(C::BG_WIDGET_ACTIVE, C::BORDER_FOCUS, Color32::WHITE);
    visuals.widgets.open = widget(C::BG_SEGMENT, C::BORDER_HOVER, Color32::WHITE);

    // 陰影與選取高亮
    let elevated_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    visuals.selection.bg_fill = ThemeColors::ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ThemeColors::ACCENT_HOVER);
    visuals.window_shadow = elevated_shadow;
    visuals.popup_shadow = elevated_shadow;

    // 間距、捲軸與字級
    let mut style = Style::clone(&*ctx.global_style());
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.window_margin = Margin::same(8);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    // 細捲軸保留自己的欄寬，不覆蓋內容；底色透明、握把為中性灰。
    style.spacing.scroll = ScrollStyle {
        bar_width: 6.0,
        floating_width: 4.0,
        floating_allocated_width: 8.0,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        // 以文字色降低不透明度作為握把，深色面板上仍可辨識但不搶眼。
        foreground_color: true,
        dormant_handle_opacity: 0.35,
        active_handle_opacity: 0.45,
        interact_handle_opacity: 0.7,
        ..ScrollStyle::thin()
    };
    for (text_style, size) in [
        (TextStyle::Small, font_size::CAPTION),
        (TextStyle::Body, font_size::BODY),
        (TextStyle::Button, font_size::BODY),
        // 浮窗標題列採用此樣式，維持內文大小以免標題列過高。
        (TextStyle::Heading, font_size::BODY),
    ] {
        style
            .text_styles
            .insert(text_style, FontId::proportional(size));
    }
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(font_size::SMALL));
    style.visuals = visuals;

    ctx.set_global_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RunTestPass;

    /// 介面字串實際用到的符號；圖示一律使用 `icons.rs` 向量繪製，不以 emoji 代替。
    const UI_SYMBOLS: &str = "←→−＋≤≥└●•×…";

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

    /// WCAG 相對亮度對比。
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |c: Color32| {
            let channel = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_tokens_meet_wcag_aa_on_every_surface() {
        use ThemeColors as C;
        for surface in [
            C::BG_APP,
            C::BG_PANEL,
            C::BG_CANVAS,
            C::BG_CARD,
            C::BG_ELEVATED,
            C::BG_WIDGET,
        ] {
            for text in [
                C::TEXT_PRIMARY,
                C::TEXT_SECONDARY,
                C::TEXT_MUTED,
                C::ACCENT_HOVER,
                C::SUCCESS,
                C::WARNING,
                C::ERROR,
            ] {
                let ratio = contrast(text, surface);
                assert!(ratio >= 4.5, "{text:?} 在 {surface:?} 上對比僅 {ratio:.2}");
            }
        }
        for (text, surface) in [
            (C::ON_ACCENT, C::ACCENT),
            (C::ACCENT_HOVER, C::ACCENT_SOFT),
            (C::TEXT_PRIMARY, C::BG_SEGMENT_ON),
            (C::TEXT_SECONDARY, C::BG_SEGMENT),
            (C::TEXT_PRIMARY, C::BG_WIDGET_HOVER),
            (Color32::WHITE, C::DANGER),
        ] {
            let ratio = contrast(text, surface);
            assert!(ratio >= 4.5, "{text:?} 在 {surface:?} 上對比僅 {ratio:.2}");
        }
    }

    #[test]
    fn buttons_use_theme_surface_instead_of_the_framework_default() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let widgets = &ctx.global_style().visuals.widgets;
        let defaults = Visuals::dark().widgets;
        for (state, default) in [
            (&widgets.inactive, defaults.inactive),
            (&widgets.hovered, defaults.hovered),
            (&widgets.active, defaults.active),
            (&widgets.open, defaults.open),
        ] {
            assert_eq!(state.weak_bg_fill, state.bg_fill);
            assert_ne!(state.weak_bg_fill, default.weak_bg_fill);
        }
    }
}
