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
    /// 進行中的工作提示；一次性訊息改由畫布浮動通知顯示。
    pub notification: Option<&'a str>,
    pub history_details: Option<&'a str>,
}

pub struct StatusBar;

/// 狀態列固定高度（單行）。
pub const STATUS_BAR_HEIGHT: f32 = 32.0;
/// 視窗窄於此寬度時，次要標記改用短文字，把空間留給檔名。
const COMPACT_WIDTH: f32 = 1000.0;

fn small(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text)
        .size(crate::theme::font_size::SMALL)
        .color(color)
}

impl StatusBar {
    pub fn show(ui: &mut egui::Ui, state: &StatusBarState<'_>) -> Option<ZoomAction> {
        let mut action = None;
        egui::Panel::bottom("bottom_status_bar")
            .exact_size(STATUS_BAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(ThemeColors::BG_PANEL)
                    // 下邊距少 1pt，留給面板自帶的分隔線，內容剛好 24pt。
                    .inner_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 4,
                        bottom: 3,
                    }),
            )
            .show(ui, |ui| {
                let compact = ui.available_width() < COMPACT_WIDTH;
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().interact_size.y = 22.0;
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    Self::document_info(ui, state, compact);
                    ui.separator();

                    // 右側群組的寬度取自上一次排版；有變動時重排同一幀，避免閃動。
                    let width_id = egui::Id::unique("status_bar_right_width");
                    let known: f32 = ui.data(|data| data.get_temp(width_id)).unwrap_or(400.0);
                    let slot =
                        (ui.available_width() - known - ui.spacing().item_spacing.x).max(0.0);
                    Self::name_slot(ui, state, slot);
                    let right = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            if let Some((width, height)) = state.dimensions {
                                ui.label(small(
                                    format!("{width} × {height} px"),
                                    ThemeColors::TEXT_SECONDARY,
                                ));
                            }
                            if let Some((current, total)) = state.playlist_info {
                                ui.label(small(
                                    format!("{} / {total}", current + 1),
                                    ThemeColors::TEXT_SECONDARY,
                                ))
                                .on_hover_text("目前圖片在清單中的位置");
                            }
                            Self::zoom_controls(ui, state, &mut action);
                        })
                        .response
                        .rect
                        .width();
                    if (right - known).abs() > 0.5 {
                        ui.data_mut(|data| data.insert_temp(width_id, right));
                        ui.ctx().request_discard("狀態列右側寬度變動");
                    }
                });
            });
        action
    }

    /// 文件狀態、底圖狀態與動畫標記。
    fn document_info(ui: &mut egui::Ui, state: &StatusBarState<'_>, compact: bool) {
        let (label, color) = state.document.label();
        let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 22.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 3.5, color);
        ui.label(small(label, color).strong())
            .on_hover_text(state.history_details.unwrap_or("尚無編輯歷史"));
        if let DocumentStatus::Preview {
            committed_dirty, ..
        } = state.document
        {
            let text = if committed_dirty {
                "底圖未儲存"
            } else {
                "底圖已儲存"
            };
            ui.label(small(text, ThemeColors::TEXT_SECONDARY))
                .on_hover_text("預覽需先套用才可儲存；取消只移除預覽");
        }
        if state.animated {
            let full = "動畫檔（僅顯示第一格）";
            let text = if compact { "動畫檔" } else { full };
            ui.label(small(text, ThemeColors::TEXT_SECONDARY))
                .on_hover_text(full);
        }
    }

    /// 檔名靠左；進行中的工作提示靠右且最多占一半，兩者都只有一行。
    fn name_slot(ui: &mut egui::Ui, state: &StatusBarState<'_>, width: f32) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::hover());
        let mut name_rect = rect;
        if let Some(message) = state.notification.filter(|message| !message.is_empty()) {
            let color = ThemeColors::TEXT_SECONDARY;
            let mut job = egui::text::LayoutJob::simple(
                message.to_owned(),
                egui::FontId::proportional(crate::theme::font_size::SMALL),
                color,
                rect.width() * 0.5,
            );
            job.wrap.max_rows = 1;
            let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
            let pos = egui::pos2(
                rect.right() - galley.size().x,
                rect.center().y - galley.size().y / 2.0,
            );
            name_rect.max.x = (pos.x - 12.0).max(rect.left());
            let message_rect = egui::Rect::from_min_max(egui::pos2(pos.x, rect.top()), rect.max);
            ui.painter().with_clip_rect(rect).galley(pos, galley, color);
            ui.interact(
                message_rect,
                ui.scope_id().with("status_message"),
                egui::Sense::hover(),
            )
            .on_hover_text(message);
        }
        let name = state.filename.unwrap_or("請開啟圖片");
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(name_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child
            .add(egui::Label::new(small(name, ThemeColors::TEXT_PRIMARY)).truncate())
            .on_hover_text(name);
    }

    fn zoom_controls(
        ui: &mut egui::Ui,
        state: &StatusBarState<'_>,
        action: &mut Option<ZoomAction>,
    ) {
        egui::Frame::NONE
            .fill(ThemeColors::BG_CARD)
            .corner_radius(egui::CornerRadius::same(6))
            .stroke(egui::Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE))
            .inner_margin(Margin::symmetric(4, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // 全域按鈕內距會使膠囊高於內容區的 24pt，下緣被固定高度的狀態列裁掉。
                ui.spacing_mut().button_padding.y = 1.0;
                ui.spacing_mut().interact_size.y = 20.0;
                ui.add_enabled_ui(state.document != DocumentStatus::Empty, |ui| {
                    if ui
                        .add_enabled(state.zoom > 0.02, egui::Button::new("−").frame(false))
                        .on_hover_text("縮小（−，下限 2%）")
                        .clicked()
                    {
                        *action = Some(ZoomAction::Out);
                    }
                    let mut percent = state.zoom * 100.0;
                    if ui
                        // 寬度固定，縮放時兩側按鈕不會移位。
                        .add_sized(
                            [56.0, 20.0],
                            egui::DragValue::new(&mut percent)
                                .range(2.0..=5000.0)
                                .clamp_existing_to_range(false)
                                .suffix("%")
                                .speed(1.0),
                        )
                        .on_hover_text("拖曳或點擊輸入縮放百分比")
                        .changed()
                    {
                        *action = Some(ZoomAction::Set(percent / 100.0));
                    }
                    if ui
                        .add_enabled(state.zoom < 50.0, egui::Button::new("＋").frame(false))
                        .on_hover_text("放大（＋，上限 5000%）")
                        .clicked()
                    {
                        *action = Some(ZoomAction::In);
                    }
                    ui.separator();
                    if ui
                        .add(egui::Button::new("100%").frame(false))
                        .on_hover_text("原始尺寸（1）")
                        .clicked()
                    {
                        *action = Some(ZoomAction::Actual);
                    }
                    if ui
                        .add(egui::Button::new("符合視窗").frame(false))
                        .on_hover_text("符合視窗（F 或 0）")
                        .clicked()
                    {
                        *action = Some(ZoomAction::Fit);
                    }
                });
            });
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
