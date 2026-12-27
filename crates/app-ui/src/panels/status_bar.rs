//! 文件狀態、檔名資訊與可操作縮放控制。

use crate::{app::ImageViewerApp, theme::ThemeColors};
use egui::{Color32, Margin, RichText};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentStatus {
    Empty,
    Saved,
    Unsaved,
    Preview {
        committed_dirty: bool,
        computing: bool,
    },
}

impl DocumentStatus {
    fn label(self) -> (&'static str, Color32) {
        match self {
            Self::Empty => ("未載入影像", ThemeColors::TEXT_MUTED),
            Self::Saved => ("已儲存", ThemeColors::SUCCESS),
            Self::Unsaved => ("編輯未儲存", ThemeColors::WARNING),
            Self::Preview {
                computing: true, ..
            } => ("預覽運算中", ThemeColors::WARNING),
            Self::Preview { .. } => ("預覽未套用", ThemeColors::WARNING),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomAction {
    In,
    Out,
    Fit,
    Actual,
    Set(f32),
}

pub struct StatusBarState<'a> {
    pub animated: bool,
    pub filename: Option<&'a str>,
    pub dimensions: Option<(u32, u32)>,
    pub zoom: f32,
    pub document: DocumentStatus,
    pub playlist_info: Option<(usize, usize)>,
    pub notification: Option<&'a str>,
    pub history_details: Option<&'a str>,
}

pub struct StatusBar;

impl StatusBar {
    pub fn show(ui: &mut egui::Ui, state: &StatusBarState<'_>) -> Option<ZoomAction> {
        let mut action = None;
        egui::Panel::bottom("bottom_status_bar")
            .exact_size(56.0)
            .frame(
                egui::Frame::NONE
                    .fill(ThemeColors::BG_PANEL)
                    // 下邊距少 1pt，留給面板自帶的分隔線，內容合計剛好 56pt。
                    .inner_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 4,
                        bottom: 3,
                    }),
            )
            .show(ui, |ui| {
                // 頂部細緻高光分隔線
                let top_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(top_rect.left() - 12.0, top_rect.top() - 4.0),
                        egui::pos2(top_rect.right() + 12.0, top_rect.top() - 4.0),
                    ],
                    egui::Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE),
                );
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.spacing_mut().interact_size.y = 22.0;
                ui.horizontal(|ui| {
                    let (label, color) = state.document.label();
                    ui.set_min_height(22.0);
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 22.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 3.5, color);
                    ui.label(RichText::new(label).strong().size(12.0).color(color))
                        .on_hover_text(state.history_details.unwrap_or("尚無編輯歷史"));
                    if state.animated {
                        ui.label(
                            RichText::new("動畫檔（僅顯示第一格）")
                                .size(11.5)
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                    }
                    ui.separator();
                    let size_text = state
                        .dimensions
                        .map(|(w, h)| format!("{w} × {h} px"))
                        .unwrap_or_default();
                    let size_width = ui
                        .painter()
                        .layout_no_wrap(
                            size_text.clone(),
                            egui::FontId::proportional(12.0),
                            ThemeColors::TEXT_SECONDARY,
                        )
                        .size()
                        .x;
                    let name = state.filename.unwrap_or("請開啟圖片");
                    let width = (ui.available_width() - size_width - 12.0).max(0.0);
                    ui.add_sized(
                        [width, 18.0],
                        egui::Label::new(
                            RichText::new(name)
                                .size(12.0)
                                .color(ThemeColors::TEXT_PRIMARY),
                        )
                        .truncate(),
                    )
                    .on_hover_text(name);
                    ui.label(
                        RichText::new(size_text)
                            .size(12.0)
                            .color(ThemeColors::TEXT_SECONDARY),
                    );
                });
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    if let Some((current, total)) = state.playlist_info {
                        ui.label(
                            RichText::new(format!("{} / {total}", current + 1))
                                .size(12.0)
                                .color(ThemeColors::TEXT_SECONDARY),
                        );
                    }
                    // 縮放控制膠囊群組
                    egui::Frame::NONE
                        .fill(ThemeColors::BG_CARD)
                        .corner_radius(egui::CornerRadius::same(6))
                        .stroke(egui::Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE))
                        .inner_margin(Margin::symmetric(4, 1))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            // 全域按鈕內距會使膠囊高於第二列的 24pt，下緣被固定高度的狀態列裁掉。
                            ui.spacing_mut().button_padding.y = 1.0;
                            ui.spacing_mut().interact_size.y = 20.0;
                            ui.add_enabled_ui(state.document != DocumentStatus::Empty, |ui| {
                                if ui
                                    .add_enabled(
                                        state.zoom > 0.02,
                                        egui::Button::new("−").frame(false),
                                    )
                                    .on_hover_text("縮小（−，下限 2%）")
                                    .clicked()
                                {
                                    action = Some(ZoomAction::Out);
                                }
                                let mut percent = state.zoom * 100.0;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut percent)
                                            .range(2.0..=5000.0)
                                            .clamp_existing_to_range(false)
                                            .suffix("%")
                                            .speed(1.0),
                                    )
                                    .on_hover_text("拖曳或點擊輸入縮放百分比")
                                    .changed()
                                {
                                    action = Some(ZoomAction::Set(percent / 100.0));
                                }
                                if ui
                                    .add_enabled(
                                        state.zoom < 50.0,
                                        egui::Button::new("＋").frame(false),
                                    )
                                    .on_hover_text("放大（＋，上限 5000%）")
                                    .clicked()
                                {
                                    action = Some(ZoomAction::In);
                                }
                                ui.separator();
                                if ui
                                    .add(egui::Button::new("100%").frame(false))
                                    .on_hover_text("原始尺寸（1）")
                                    .clicked()
                                {
                                    action = Some(ZoomAction::Actual);
                                }
                                if ui
                                    .add(egui::Button::new("符合視窗").frame(false))
                                    .on_hover_text("符合視窗（F 或 0）")
                                    .clicked()
                                {
                                    action = Some(ZoomAction::Fit);
                                }
                            });
                        });
                    if let DocumentStatus::Preview {
                        committed_dirty, ..
                    } = state.document
                    {
                        ui.label(
                            RichText::new(if committed_dirty {
                                "底圖未儲存"
                            } else {
                                "底圖已儲存"
                            })
                            .size(11.5)
                            .color(ThemeColors::TEXT_SECONDARY),
                        )
                        .on_hover_text("預覽需先套用才可儲存；取消只移除預覽");
                    }
                    // 通知只繪製於工具列剩餘空間，不參與父層高度計算。
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width().max(0.0), 22.0),
                        egui::Sense::hover(),
                    );
                    if let Some(message) = state.notification {
                        let color = ThemeColors::ACCENT_HOVER;
                        let mut job = egui::text::LayoutJob::simple(
                            message.to_owned(),
                            egui::FontId::proportional(11.5),
                            color,
                            rect.width(),
                        );
                        job.wrap.max_rows = 1;
                        let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
                        let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
                        ui.painter().with_clip_rect(rect).galley(pos, galley, color);
                        response.on_hover_text(message);
                    }
                });
            });
        action
    }
}

impl ImageViewerApp {
    pub fn document_status(&self) -> DocumentStatus {
        let Some(session) = &self.session else {
            return DocumentStatus::Empty;
        };
        if self.is_preview_pending()
            || session.has_active_preview()
            || !self.slider_params.is_identity()
        {
            DocumentStatus::Preview {
                committed_dirty: session.is_committed_dirty(),
                computing: self.is_preview_pending(),
            }
        } else if session.is_dirty() {
            DocumentStatus::Unsaved
        } else {
            DocumentStatus::Saved
        }
    }

    pub fn apply_zoom_action(&mut self, action: ZoomAction) {
        if self.session.is_none() || self.is_saving() || self.has_pending_leave() {
            return;
        }
        match action {
            ZoomAction::Fit => self.viewport.reset_fit_window(),
            ZoomAction::Actual => self.viewport.reset_actual_size(),
            ZoomAction::In if self.viewport.zoom < 50.0 => self.viewport.zoom_at(1.2, 0.0, 0.0),
            ZoomAction::Out if self.viewport.zoom > 0.02 => {
                self.viewport.zoom_at(1.0 / 1.2, 0.0, 0.0)
            }
            ZoomAction::In | ZoomAction::Out => {}
            ZoomAction::Set(zoom) if zoom.is_finite() && self.viewport.zoom > 0.0 => self
                .viewport
                .zoom_at(zoom.clamp(0.02, 50.0) / self.viewport.zoom, 0.0, 0.0),
            ZoomAction::Set(_) => {}
        }
    }
}
