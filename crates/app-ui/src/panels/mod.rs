use crate::theme::ThemeColors;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};

pub mod duplicate_dialog;
pub use duplicate_dialog::{
    DuplicateFinderDialog, DuplicateFinderState, DuplicateGroupUi, DuplicateItemUi, DuplicateMode,
};

pub mod archive_dialog;
pub use archive_dialog::{ArchivePasswordAction, ArchivePasswordDialog};

pub mod histogram_view;
pub use histogram_view::{HistogramMode, HistogramWidget};

/// 選單觸發之動作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    ImportPreset,
    ExportPreset,
    Crop,
    Resize,
    Export,
    Sampling(crate::preferences::SamplingMode),
    Refresh,
    Delete,
    Slideshow,
    SlideInterval(u64),
    SlideLoop,
    SlideRandom,
    ConfirmDelete,
    Info,
    Transform(crate::convenience::Transform),
    CopyImage,
    CopyPath,
    OpenFolder,
    OpenRecent(usize),
    ClearRecent,
    Sort(crate::playlist::SortOptions),
    Fullscreen,
    Shortcuts,
    Exit,
    Open,
    Save,
    SaveAs,
    Undo,
    Redo,
    Reset100,
    ResetFit,
    DuplicateFinder,
    About,
}

/// 選單狀態與切換開關
pub struct MenuBarState<'a> {
    pub can_copy_image: bool,
    pub sampling: crate::preferences::SamplingMode,
    pub slideshow_seconds: u64,
    pub slideshow_loop: bool,
    pub slideshow_random: bool,
    pub confirm_delete: bool,
    pub recent: &'a [crate::recent::RecentEntry],
    pub sort: crate::playlist::SortOptions,
    pub can_undo: bool,
    pub can_redo: bool,
    pub show_side_panel: &'a mut bool,
    pub show_filmstrip: &'a mut bool,
    pub is_side_by_side: &'a mut bool,
    pub sync_viewport: &'a mut bool,
    pub magnifier_enabled: &'a mut bool,
}

/// 頂部主選單列
pub struct MenuBar;

impl MenuBar {
    pub fn show(ui: &mut egui::Ui, state: &mut MenuBarState<'_>) -> Option<MenuAction> {
        let mut triggered_action = None;

        egui::Panel::top("top_menu_bar")
            .frame(
                egui::Frame::NONE
                    .fill(ThemeColors::BG_PANEL)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::NONE),
            )
            .show(ui, |ui| {
                // 自訂頂部選單列專屬樣式：高對比清晰文字、平時透明底、平滑懸停底色
                let menu_style = ui.style_mut();
                menu_style.visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                menu_style.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                menu_style.visuals.widgets.inactive.fg_stroke =
                    Stroke::new(1.0_f32, Color32::from_rgb(235, 235, 242));
                menu_style.visuals.widgets.hovered.bg_fill = ThemeColors::BG_WIDGET_HOVER;
                menu_style.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                menu_style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
                menu_style.visuals.widgets.open.bg_fill = ThemeColors::ACCENT_SOFT;
                menu_style.visuals.widgets.open.bg_stroke =
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(59, 130, 246, 110));
                menu_style.visuals.widgets.open.fg_stroke =
                    Stroke::new(1.0_f32, ThemeColors::ACCENT_HOVER);
                menu_style.spacing.button_padding = egui::vec2(8.0, 4.0);

                use crate::icons::{Icon, icon_toggle_button, menu_item};

                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("檔案", |ui| {
                        ui.set_min_width(232.0);
                        if menu_item(
                            ui,
                            Some(Icon::FolderOpen),
                            "開啟圖片…",
                            Some("Ctrl+O"),
                            true,
                        )
                        .clicked()
                        {
                            triggered_action = Some(MenuAction::Open);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::Folder), "開啟資料夾…", None, true).clicked()
                        {
                            triggered_action = Some(MenuAction::OpenFolder);
                            ui.close();
                        }
                        ui.menu_button("最近開啟", |ui| {
                            if state.recent.is_empty() {
                                ui.label(
                                    RichText::new("尚無最近項目").color(ThemeColors::TEXT_MUTED),
                                );
                            }
                            for (index, entry) in state.recent.iter().enumerate() {
                                let label = entry
                                    .path
                                    .file_name()
                                    .unwrap_or(entry.path.as_os_str())
                                    .to_string_lossy();
                                if ui
                                    .button(label)
                                    .on_hover_text(entry.path.display().to_string())
                                    .clicked()
                                {
                                    triggered_action = Some(MenuAction::OpenRecent(index));
                                    ui.close();
                                }
                            }
                            if !state.recent.is_empty() {
                                ui.separator();
                                if menu_item(ui, Some(Icon::Trash), "清除最近清單", None, true)
                                    .clicked()
                                {
                                    triggered_action = Some(MenuAction::ClearRecent);
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        if menu_item(ui, Some(Icon::Save), "儲存變更", Some("Ctrl+S"), true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Save);
                            ui.close();
                        }
                        if menu_item(
                            ui,
                            Some(Icon::SaveAs),
                            "另存新檔…",
                            Some("Ctrl+Shift+S"),
                            true,
                        )
                        .clicked()
                        {
                            triggered_action = Some(MenuAction::SaveAs);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::Export), "匯出副本…", None, true).clicked()
                        {
                            triggered_action = Some(MenuAction::Export);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, Some(Icon::Exit), "結束", None, true).clicked() {
                            triggered_action = Some(MenuAction::Exit);
                            ui.close();
                        }
                    });

                    ui.menu_button("編輯", |ui| {
                        ui.set_min_width(232.0);
                        if menu_item(ui, Some(Icon::Crop), "裁切圖片…", None, true).clicked()
                        {
                            triggered_action = Some(MenuAction::Crop);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::Resize), "變更圖片尺寸…", None, true).clicked()
                        {
                            triggered_action = Some(MenuAction::Resize);
                            ui.close();
                        }
                        ui.separator();
                        for (icon, label, transform) in [
                            (
                                Icon::RotateCw,
                                "順時針旋轉 90 度",
                                crate::convenience::Transform::Clockwise,
                            ),
                            (
                                Icon::RotateCcw,
                                "逆時針旋轉 90 度",
                                crate::convenience::Transform::Counterclockwise,
                            ),
                            (
                                Icon::FlipH,
                                "水平翻轉",
                                crate::convenience::Transform::Horizontal,
                            ),
                            (
                                Icon::FlipV,
                                "垂直翻轉",
                                crate::convenience::Transform::Vertical,
                            ),
                        ] {
                            if menu_item(ui, Some(icon), label, None, true).clicked() {
                                triggered_action = Some(MenuAction::Transform(transform));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if menu_item(
                            ui,
                            Some(Icon::Copy),
                            "複製圖片",
                            Some("Ctrl+C"),
                            state.can_copy_image,
                        )
                        .on_disabled_hover_text("請先開啟圖片、套用或取消預覽，並等待目前工作完成")
                        .on_hover_text("複製已套用編輯的完整解析度影像，可貼到聊天或文件")
                        .clicked()
                        {
                            triggered_action = Some(MenuAction::CopyImage);
                            ui.close();
                        }
                        if menu_item(
                            ui,
                            Some(Icon::Link),
                            "複製來源路徑",
                            Some("Ctrl+Shift+C"),
                            true,
                        )
                        .clicked()
                        {
                            triggered_action = Some(MenuAction::CopyPath);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, Some(Icon::Undo), "復原", Some("Ctrl+Z"), state.can_undo)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Undo);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::Redo), "重做", Some("Ctrl+Y"), state.can_redo)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Redo);
                            ui.close();
                        }
                    });

                    ui.menu_button("檢視", |ui| {
                        ui.set_min_width(240.0);
                        ui.menu_button("縮放取樣", |ui| {
                            for mode in [
                                crate::preferences::SamplingMode::Fast,
                                crate::preferences::SamplingMode::HighQuality,
                                crate::preferences::SamplingMode::Sharp,
                                crate::preferences::SamplingMode::Pixel,
                            ] {
                                if ui
                                    .selectable_label(state.sampling == mode, mode.label())
                                    .clicked()
                                {
                                    triggered_action = Some(MenuAction::Sampling(mode));
                                    ui.close();
                                }
                            }
                        });
                        if menu_item(ui, Some(Icon::Refresh), "重新整理並重載", Some("F5"), true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Refresh);
                            ui.close();
                        }
                        if menu_item(
                            ui,
                            Some(Icon::Play),
                            "開始／停止幻燈片",
                            Some("空白鍵"),
                            true,
                        )
                        .clicked()
                        {
                            triggered_action = Some(MenuAction::Slideshow);
                            ui.close();
                        }
                        ui.menu_button("幻燈片選項", |ui| {
                            for seconds in [2, 3, 5, 10] {
                                if ui
                                    .selectable_label(
                                        state.slideshow_seconds == seconds,
                                        format!("{seconds} 秒"),
                                    )
                                    .clicked()
                                {
                                    triggered_action = Some(MenuAction::SlideInterval(seconds));
                                }
                            }
                            if ui
                                .selectable_label(state.slideshow_loop, "循環播放")
                                .clicked()
                            {
                                triggered_action = Some(MenuAction::SlideLoop);
                            }
                            if ui
                                .selectable_label(state.slideshow_random, "隨機順序")
                                .clicked()
                            {
                                triggered_action = Some(MenuAction::SlideRandom);
                            }
                        });
                        ui.separator();
                        if menu_item(ui, Some(Icon::Trash), "移至回收桶", Some("Delete"), true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Delete);
                            ui.close();
                        }
                        if ui
                            .selectable_label(state.confirm_delete, "刪除前確認")
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::ConfirmDelete);
                        }
                        if menu_item(ui, Some(Icon::Info), "圖片資訊（唯讀）", None, true).clicked()
                        {
                            triggered_action = Some(MenuAction::Info);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::Fullscreen), "全螢幕", Some("F11"), true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Fullscreen);
                            ui.close();
                        }
                        ui.menu_button("排序", |ui| {
                            for (mode, label) in [
                                (crate::playlist::SortMode::Natural, "自然檔名"),
                                (
                                    crate::playlist::SortMode::Captured,
                                    "拍攝時間（相機當地時間）",
                                ),
                                (crate::playlist::SortMode::Modified, "修改日期"),
                                (crate::playlist::SortMode::Size, "檔案大小"),
                            ] {
                                if ui
                                    .selectable_label(state.sort.mode == mode, label)
                                    .clicked()
                                {
                                    triggered_action =
                                        Some(MenuAction::Sort(crate::playlist::SortOptions {
                                            mode,
                                            ..state.sort
                                        }));
                                    ui.close();
                                }
                            }
                            let mut descending = state.sort.descending;
                            if ui.checkbox(&mut descending, "降冪").changed() {
                                triggered_action =
                                    Some(MenuAction::Sort(crate::playlist::SortOptions {
                                        descending,
                                        ..state.sort
                                    }));
                            }
                        });
                        ui.separator();
                        ui.checkbox(state.show_side_panel, "調整／資訊側欄");
                        ui.checkbox(state.show_filmstrip, "底部縮圖列");
                        ui.checkbox(state.magnifier_enabled, "局部放大鏡（M）");
                        ui.checkbox(state.is_side_by_side, "雙圖分割比對（Ctrl+D）");
                        if *state.is_side_by_side {
                            ui.checkbox(state.sync_viewport, "  └ 同步平移與縮放");
                        }
                        ui.separator();
                        if menu_item(ui, Some(Icon::ActualSize), "100% 原始尺寸", Some("1"), true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Reset100);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::FitWindow), "符合視窗", Some("0 / F"), true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::ResetFit);
                            ui.close();
                        }
                    });

                    ui.menu_button("工具", |ui| {
                        ui.set_min_width(220.0);
                        if menu_item(ui, Some(Icon::Palette), "匯入調色預設集…", None, true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::ImportPreset);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::Export), "匯出調色預設集…", None, true)
                            .on_hover_text(
                                "只保存白平衡、細部調整與色調曲線；不含快速修復與熱門風格",
                            )
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::ExportPreset);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, Some(Icon::Duplicate), "重複圖片檢查器…", None, true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::DuplicateFinder);
                            ui.close();
                        }
                    });

                    ui.menu_button("說明", |ui| {
                        ui.set_min_width(210.0);
                        if menu_item(ui, Some(Icon::Help), "快捷鍵說明", Some("F1"), true).clicked()
                        {
                            triggered_action = Some(MenuAction::Shortcuts);
                            ui.close();
                        }
                        if menu_item(ui, Some(Icon::About), "關於 Rust Image Viewer", None, true)
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::About);
                            ui.close();
                        }
                    });

                    // 右側精巧 Ghost 快捷切換按鈕群
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if icon_toggle_button(ui, Icon::Fullscreen, false, "切換全螢幕（F11）")
                            .clicked()
                        {
                            triggered_action = Some(MenuAction::Fullscreen);
                        }
                        if icon_toggle_button(
                            ui,
                            Icon::Compare,
                            *state.is_side_by_side,
                            "雙圖分割比對（Ctrl+D）",
                        )
                        .clicked()
                        {
                            *state.is_side_by_side = !*state.is_side_by_side;
                        }
                        if icon_toggle_button(
                            ui,
                            Icon::Magnifier,
                            *state.magnifier_enabled,
                            "局部放大鏡（M）",
                        )
                        .clicked()
                        {
                            *state.magnifier_enabled = !*state.magnifier_enabled;
                        }
                        if icon_toggle_button(
                            ui,
                            Icon::Filmstrip,
                            *state.show_filmstrip,
                            "切換底部縮圖列",
                        )
                        .clicked()
                        {
                            *state.show_filmstrip = !*state.show_filmstrip;
                        }
                        if icon_toggle_button(
                            ui,
                            Icon::Sliders,
                            *state.show_side_panel,
                            "切換調整／資訊側欄",
                        )
                        .clicked()
                        {
                            *state.show_side_panel = !*state.show_side_panel;
                        }
                    });
                });

                // 選單列底部細緻高光分隔線
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left() - 10.0, rect.bottom() + 4.0),
                        egui::pos2(rect.right() + 10.0, rect.bottom() + 4.0),
                    ],
                    Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE),
                );
            });

        triggered_action
    }
}

/// 關於對話框視窗
pub struct AboutDialog;

impl AboutDialog {
    pub fn show(ctx: &egui::Context, is_open: &mut bool) {
        if !*is_open {
            return;
        }

        egui::Window::new("ℹ 關於 Rust Image Viewer")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(440.0, 340.0))
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(ThemeColors::BG_PANEL)
                    .inner_margin(Margin::same(20))
                    .stroke(Stroke::new(1.0_f32, ThemeColors::BORDER))
                    .corner_radius(CornerRadius::same(8)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("🖼").size(48.0));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Rust Image Viewer")
                            .size(20.0)
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(concat!(
                            "版本 v",
                            env!("CARGO_PKG_VERSION"),
                            " (Rust 2024 Edition)"
                        ))
                        .size(12.0)
                        .color(ThemeColors::ACCENT),
                    );
                });

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(10.0);

                ui.label(
                    RichText::new("高效能純 Rust 桌面圖片瀏覽、編輯與查重工具：")
                        .size(13.0)
                        .strong()
                        .color(ThemeColors::TEXT_PRIMARY),
                );
                ui.add_space(6.0);

                ui.label(
                    RichText::new(
                        "• ⚡ 硬體加速：OpenGL (Glow) 與 egui 流暢 60+ FPS 縮放與平移畫布",
                    )
                    .size(12.0)
                    .color(ThemeColors::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new("• ⚙ 平行運算：Rayon 多執行緒微調（白平衡、曝光、對比、飽和度）")
                        .size(12.0)
                        .color(ThemeColors::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new(
                        "• 🛡️ 安全防護：同目錄原子覆寫、EXIF 旋轉自動校正與 64M 像素保護",
                    )
                    .size(12.0)
                    .color(ThemeColors::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new("• 🔀 非破壞式：多步 In-Memory 復原/重做與雙圖分割同步比對視圖")
                        .size(12.0)
                        .color(ThemeColors::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new(
                        "• 👥 重複查重：多執行緒 pHash/DCT 感知雜湊與 Union-Find 自動分群",
                    )
                    .size(12.0)
                    .color(ThemeColors::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new("• 🔍 局部探針：游標局部放大鏡 (M 鍵)、RGB/Luma 即時直方圖分析")
                        .size(12.0)
                        .color(ThemeColors::TEXT_SECONDARY),
                );

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(10.0);

                ui.vertical_centered(|ui| {
                    let close_btn = egui::Button::new(
                        RichText::new("確定 (Close)")
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(ThemeColors::ACCENT)
                    .min_size(egui::vec2(100.0, 28.0));

                    if ui.add(close_btn).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        *is_open = false;
                    }
                });
            });
    }
}

pub mod curve_editor;
pub mod filter_panel;
pub mod status_bar;
pub use status_bar::{DocumentStatus, StatusBar, StatusBarState, ZoomAction};

use core_image::AdjustmentParams;

/// 微調面板觸發之動作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentAction {
    Change,
    Reset,
    Cancel,
    Apply,
}

/// 側邊微調面板狀態與參數容器
pub struct AdjustmentPanelState<'a> {
    pub white_balance_open: &'a mut bool,
    pub fine_tune_open: &'a mut bool,
    pub is_open: &'a mut bool,
    pub has_image: bool,
    pub params: &'a mut AdjustmentParams,
    pub is_computing: bool,
    pub histogram_data: Option<&'a core_image::HistogramData>,
    pub histogram_mode: &'a mut HistogramMode,
    /// 強度滑桿保留值（未選風格時仍保留）。
    pub style_strength: &'a mut u8,
    /// 與目前底圖相符的風格縮圖（依 `StyleId::ALL` 順序）；尚未產生時為 `None`。
    pub style_thumbnails: Option<&'a [egui::TextureHandle]>,
}

/// 側邊微調面板容器
pub struct AdjustmentPanel;

impl AdjustmentPanel {
    pub fn show(
        ui: &mut egui::Ui,
        state: &mut AdjustmentPanelState<'_>,
        action: &mut Option<AdjustmentAction>,
    ) {
        if !*state.is_open {
            return;
        }

        egui::Panel::right("side_adjustment_panel")
            .resizable(true)
            .default_size(300.0)
            .min_size(240.0)
            .max_size(420.0)
            .frame(
                egui::Frame::NONE
                    .fill(ThemeColors::BG_PANEL)
                    .inner_margin(Margin::same(12)),
            )
            .show(ui, |ui| {
                Self::contents(ui, state, action);
            });
    }

    pub fn contents(
        ui: &mut egui::Ui,
        state: &mut AdjustmentPanelState<'_>,
        action: &mut Option<AdjustmentAction>,
    ) {
        if !state.has_image {
            ui.vertical_centered(|ui| {
                ui.add_space(30.0);
                ui.label(
                    RichText::new("尚未開啟圖片\n請先開啟一張圖片後方可進行微調與直方圖分析")
                        .color(ThemeColors::TEXT_MUTED)
                        .size(13.0),
                );
            });
            return;
        }

        let card_frame = || {
            egui::Frame::NONE
                .fill(ThemeColors::BG_CARD)
                .corner_radius(CornerRadius::same(8))
                .stroke(Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE))
                .inner_margin(Margin::same(8))
        };
        let draw_gradient_bar = |ui: &mut egui::Ui, left: Color32, mid: Color32, right: Color32| {
            let w = (ui.available_width() - 4.0).max(40.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 3.0), egui::Sense::hover());
            let mut mesh = egui::Mesh::default();
            let mid_x = rect.center().x;
            for (i, (x0, x1, c0, c1)) in [
                (rect.left(), mid_x, left, mid),
                (mid_x, rect.right(), mid, right),
            ]
            .into_iter()
            .enumerate()
            {
                let base = (i * 4) as u32;
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: egui::pos2(x0, rect.top()),
                    uv: egui::Pos2::ZERO,
                    color: c0,
                });
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: egui::pos2(x1, rect.top()),
                    uv: egui::Pos2::ZERO,
                    color: c1,
                });
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: egui::pos2(x1, rect.bottom()),
                    uv: egui::Pos2::ZERO,
                    color: c1,
                });
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: egui::pos2(x0, rect.bottom()),
                    uv: egui::Pos2::ZERO,
                    color: c0,
                });
                mesh.indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base,
                    base + 2,
                    base + 3,
                ]);
            }
            ui.painter().add(egui::Shape::mesh(mesh));
        };

        let mut changed = false;
        egui::ScrollArea::vertical()
            .id_salt("adjustment_controls_scroll")
            .max_height((ui.available_height() - 86.0).max(0.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 即時分佈直方圖卡片
                card_frame().show(ui, |ui| {
                    HistogramWidget::show(ui, state.histogram_data, state.histogram_mode);
                });
                ui.add_space(6.0);

                // 快速修復、熱門風格與強度卡片
                card_frame().show(ui, |ui| {
                    changed |= filter_panel::show(
                        ui,
                        state.params,
                        state.style_strength,
                        state.style_thumbnails,
                    );
                });
                ui.add_space(6.0);

                // 1. 白平衡卡片
                card_frame().show(ui, |ui| {
                    let white_balance = egui::CollapsingHeader::new(
                        RichText::new("白平衡")
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    )
                    .id_salt("white_balance")
                    .open(Some(*state.white_balance_open))
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let (lbl, s_temp) = ui
                            .horizontal(|ui| {
                                ui.set_min_height(26.0);
                                ui.spacing_mut().slider_width =
                                    (ui.available_width() - 116.0).max(40.0);
                                let lbl = ui
                                    .add_sized(
                                        [44.0, 22.0],
                                        egui::Label::new("色溫").sense(egui::Sense::click()),
                                    )
                                    .on_hover_text("雙擊重設色溫為 0");
                                let slider = ui.add(
                                    egui::Slider::new(&mut state.params.temperature, -100..=100)
                                        .clamping(egui::SliderClamping::Always),
                                );
                                (lbl, slider)
                            })
                            .inner;
                        if lbl.double_clicked() && state.params.temperature != 0 {
                            state.params.temperature = 0;
                            changed = true;
                        }
                        if s_temp.changed() {
                            changed = true;
                        }
                        draw_gradient_bar(
                            ui,
                            Color32::from_rgb(59, 130, 246),
                            Color32::from_rgb(120, 120, 130),
                            Color32::from_rgb(245, 158, 11),
                        );
                        ui.add_space(4.0);

                        let (lbl, s_tint) = ui
                            .horizontal(|ui| {
                                ui.set_min_height(26.0);
                                ui.spacing_mut().slider_width =
                                    (ui.available_width() - 116.0).max(40.0);
                                let lbl = ui
                                    .add_sized(
                                        [44.0, 22.0],
                                        egui::Label::new("色調").sense(egui::Sense::click()),
                                    )
                                    .on_hover_text("雙擊重設色調為 0");
                                let slider = ui.add(
                                    egui::Slider::new(&mut state.params.tint, -100..=100)
                                        .clamping(egui::SliderClamping::Always),
                                );
                                (lbl, slider)
                            })
                            .inner;
                        if lbl.double_clicked() && state.params.tint != 0 {
                            state.params.tint = 0;
                            changed = true;
                        }
                        if s_tint.changed() {
                            changed = true;
                        }
                        draw_gradient_bar(
                            ui,
                            Color32::from_rgb(34, 197, 94),
                            Color32::from_rgb(120, 120, 130),
                            Color32::from_rgb(236, 72, 153),
                        );
                    });
                    if white_balance.header_response.clicked() {
                        *state.white_balance_open = !*state.white_balance_open;
                    }
                });

                ui.add_space(6.0);

                // 2. 細部微調卡片
                card_frame().show(ui, |ui| {
                    let fine_tune = egui::CollapsingHeader::new(
                        RichText::new("細部調整")
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    )
                    .id_salt("fine_tune")
                    .open(Some(*state.fine_tune_open))
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let fine_slider =
                            |ui: &mut egui::Ui, label: &str, value: &mut f32| -> bool {
                                let (lbl, slider) = ui
                                    .horizontal(|ui| {
                                        ui.set_min_height(26.0);
                                        ui.spacing_mut().slider_width =
                                            (ui.available_width() - 116.0).max(40.0);
                                        let lbl = ui
                                            .add_sized(
                                                [44.0, 22.0],
                                                egui::Label::new(label).sense(egui::Sense::click()),
                                            )
                                            .on_hover_text("雙擊重設為 100%");
                                        let slider = ui.add(
                                            egui::Slider::new(value, 0.0..=2.0).custom_formatter(
                                                |n, _| format!("{:.0}%", n * 100.0),
                                            ),
                                        );
                                        (lbl, slider)
                                    })
                                    .inner;
                                if lbl.double_clicked() && (*value - 1.0).abs() > 1e-4 {
                                    *value = 1.0;
                                    return true;
                                }
                                slider.changed()
                            };
                        changed |= fine_slider(ui, "亮度", &mut state.params.brightness);
                        changed |= fine_slider(ui, "對比", &mut state.params.contrast);
                        changed |= fine_slider(ui, "飽和度", &mut state.params.saturation);
                    });
                    if fine_tune.header_response.clicked() {
                        *state.fine_tune_open = !*state.fine_tune_open;
                    }
                });

                ui.add_space(6.0);

                // 3. 色調曲線卡片
                card_frame().show(ui, |ui| {
                    egui::CollapsingHeader::new(
                        RichText::new("色調曲線")
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    )
                    .id_salt("tone_curves")
                    .show(ui, |ui| {
                        changed |=
                            curve_editor::show(ui, &mut state.params.curves, state.histogram_data);
                    });
                });
            });

        if changed {
            *action = Some(AdjustmentAction::Change);
        }

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        // 3. 動作按鈕群
        let is_dirty = !state.params.is_identity();
        ui.label(
            RichText::new(if state.is_computing {
                "預覽運算中，完成後即可套用"
            } else if is_dirty {
                "預覽尚未套用；套用後才可儲存"
            } else {
                "調整滑桿後可預覽效果"
            })
            .size(11.0)
            .color(ThemeColors::TEXT_SECONDARY),
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(is_dirty, egui::Button::new("重設"))
                .on_hover_text("將預覽參數恢復為預設值")
                .clicked()
            {
                *action = Some(AdjustmentAction::Reset);
            }

            if ui
                .add_enabled(is_dirty, egui::Button::new("取消"))
                .on_hover_text("移除預覽，保留已套用的編輯")
                .clicked()
            {
                *action = Some(AdjustmentAction::Cancel);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let apply_btn =
                    egui::Button::new(RichText::new("套用").strong().color(egui::Color32::WHITE))
                        .fill(ThemeColors::ACCENT);

                if ui
                    .add_enabled(is_dirty && !state.is_computing, apply_btn)
                    .on_hover_text("將目前預覽加入編輯歷史，再使用 Ctrl+S 儲存")
                    .clicked()
                {
                    *action = Some(AdjustmentAction::Apply);
                }
            });
        });
    }
}

pub mod filmstrip;
pub use filmstrip::FilmstripPanel;
