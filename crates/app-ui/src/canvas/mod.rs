//! GPU 加速之圖片視口畫布 (平移、滾輪縮放、最適視窗、雙圖分割同步比對視圖)

use crate::theme::ThemeColors;
use egui::{
    Color32, CornerRadius, FontId, Id, Rect, Response, RichText, Sense, Stroke, TextureHandle, Ui,
    UiBuilder, pos2, vec2,
};
use std::path::PathBuf;
use viewer_state::ViewportState;

/// 本幀未經平滑的滾輪位移（egui 0.37 移除 `InputState::raw_scroll_delta`，改由滾輪事件加總）。
///
/// 只用於判斷方向與是否有捲動，不換算行／頁單位。
pub(crate) fn raw_wheel_delta(input: &egui::InputState) -> egui::Vec2 {
    input
        .events
        .iter()
        .filter_map(|event| match event {
            egui::Event::MouseWheel { delta, .. } => Some(*delta),
            _ => None,
        })
        .fold(egui::Vec2::ZERO, |sum, delta| sum + delta)
}

pub mod magnifier;
pub use magnifier::MagnifierWidget;

/// 雙圖比對來源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ComparisonSource {
    #[default]
    Original, // 原始載入底圖
    Reference, // 外部參考圖片
}

/// 雙圖比對視圖配置
#[derive(Debug, Clone)]
pub struct ComparisonConfig {
    pub is_active: bool,
    pub sync_viewport: bool,
    pub source: ComparisonSource,
    pub reference_path: Option<PathBuf>,
}

impl Default for ComparisonConfig {
    fn default() -> Self {
        Self {
            is_active: false,
            sync_viewport: true,
            source: ComparisonSource::Original,
            reference_path: None,
        }
    }
}

/// 雙圖比對浮動列觸發之動作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonAction {
    ToggleSync,
    SetSource(ComparisonSource),
    OpenReferenceFile,
    CloseComparison,
}

/// 畫布渲染狀態容器
pub struct CanvasState<'a> {
    pub hide_controls: bool,
    pub texture_region: Rect,
    pub left_region: Rect,
    pub texture: Option<&'a TextureHandle>,
    pub image_dims: Option<(u32, u32)>,
    pub viewport: &'a mut ViewportState,
    pub left_texture: Option<&'a TextureHandle>,
    pub left_dims: Option<(u32, u32)>,
    pub left_viewport: &'a mut ViewportState,
    pub comparison: &'a mut ComparisonConfig,
    pub image_data: Option<&'a image::RgbaImage>,
    pub magnifier_enabled: bool,
    pub magnifier_zoom: u32,
}

/// 中央影像畫布視圖
pub struct CanvasView;

impl CanvasView {
    /// 繪製中央畫布區域（自動依據 ComparisonConfig 呈現單圖或雙圖比對模式）
    pub fn show(
        ui: &mut Ui,
        state: &mut CanvasState<'_>,
        action: &mut Option<ComparisonAction>,
    ) -> Option<Rect> {
        let available_size = ui.available_size();
        let (rect, _response) = ui.allocate_exact_size(available_size, Sense::hover());

        // 畫布總底色
        ui.painter().rect_filled(rect, 0.0, ThemeColors::BG_CANVAS);

        let active_image_rect = if !state.comparison.is_active {
            // 單圖模式
            let (_resp, img_rect) = Self::render_viewport(
                ui,
                rect,
                Id::unique("single_canvas_viewport"),
                state.texture.map(|texture| (texture, state.texture_region)),
                state.image_dims,
                state.viewport,
                None,
            );
            img_rect
        } else {
            // 雙圖分割模式 (50% : 50%)
            let split_width = (rect.width() - 2.0) * 0.5;
            let left_rect = Rect::from_min_size(rect.min, vec2(split_width, rect.height()));
            let right_rect = Rect::from_min_size(
                pos2(rect.min.x + split_width + 2.0, rect.min.y),
                vec2(split_width, rect.height()),
            );

            // 取得左側標籤名稱
            let left_label = match state.comparison.source {
                ComparisonSource::Original => "📷 原始圖片 (Original)".to_string(),
                ComparisonSource::Reference => {
                    if let Some(p) = &state.comparison.reference_path {
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("參考圖");
                        format!("📑 參考圖: {name}")
                    } else {
                        "📑 外部參考圖 (未載入)".to_string()
                    }
                }
            };

            // 若開啟同步視口，兩者共享右側的主 viewport 狀態
            let right_img_rect = if state.comparison.sync_viewport {
                // 渲染左側視口
                Self::render_viewport(
                    ui,
                    left_rect,
                    Id::unique("left_canvas_viewport"),
                    state
                        .left_texture
                        .map(|texture| (texture, state.left_region)),
                    state.left_dims,
                    state.viewport,
                    Some(&left_label),
                );

                // 渲染右側視口
                let (_resp, img_rect) = Self::render_viewport(
                    ui,
                    right_rect,
                    Id::unique("right_canvas_viewport"),
                    state.texture.map(|texture| (texture, state.texture_region)),
                    state.image_dims,
                    state.viewport,
                    Some("✏️ 目前編輯 (Current Edit)"),
                );
                img_rect
            } else {
                // 獨立視口平移與縮放
                Self::render_viewport(
                    ui,
                    left_rect,
                    Id::unique("left_canvas_viewport"),
                    state
                        .left_texture
                        .map(|texture| (texture, state.left_region)),
                    state.left_dims,
                    state.left_viewport,
                    Some(&left_label),
                );

                let (_resp, img_rect) = Self::render_viewport(
                    ui,
                    right_rect,
                    Id::unique("right_canvas_viewport"),
                    state.texture.map(|texture| (texture, state.texture_region)),
                    state.image_dims,
                    state.viewport,
                    Some("✏️ 目前編輯 (Current Edit)"),
                );
                img_rect
            };

            // 繪製中央垂直分割線
            let split_line_x = rect.min.x + split_width + 1.0;
            ui.painter().line_segment(
                [
                    pos2(split_line_x, rect.min.y),
                    pos2(split_line_x, rect.max.y),
                ],
                Stroke::new(2.0_f32, ThemeColors::BORDER),
            );

            // 繪製頂部浮動對比控制條 (Floating HUD)
            if !state.hide_controls {
                Self::render_comparison_hud(ui, rect, state.comparison, action);
            }

            right_img_rect
        };

        // 若啟用局部放大鏡，於最上層繪製放大鏡浮動 HUD
        if state.magnifier_enabled
            && let (Some(img_rect), Some(img)) = (active_image_rect, state.image_data)
            && let Some(cursor_pos) = ui.input(|i| i.pointer.hover_pos())
        {
            MagnifierWidget::render(ui, rect, img_rect, img, state.magnifier_zoom, cursor_pos);
        }
        active_image_rect
    }

    /// 渲染單個視口畫布與處理互動，並回傳 (Response, 影像繪製區域)
    fn render_viewport(
        ui: &mut Ui,
        rect: Rect,
        id: Id,
        texture: Option<(&TextureHandle, Rect)>,
        image_dims: Option<(u32, u32)>,
        viewport: &mut ViewportState,
        label: Option<&str>,
    ) -> (Response, Option<Rect>) {
        let response = ui.interact(rect, id, Sense::click_and_drag());
        ui.ctx()
            .data_mut(|data| data.insert_temp(id.with("bounds"), rect));
        let mut rendered_image_rect = None;

        // 設置局部裁切範圍，防止圖片放大平移時超出視口
        let painter = ui.painter().with_clip_rect(rect);

        if let (Some((tex, region)), Some((img_w_u, img_h_u))) = (texture, image_dims) {
            let img_w = img_w_u as f32;
            let img_h = img_h_u as f32;

            // 計算自適應視窗縮放比例 (Auto-fit scale)
            let fit_scale = {
                let margin = 20.0;
                let available_w = (rect.width() - margin).max(10.0);
                let available_h = (rect.height() - margin).max(10.0);
                (available_w / img_w).min(available_h / img_h)
            };

            let current_scale = if viewport.auto_fit {
                viewport.zoom = fit_scale;
                viewport.pan = (0.0, 0.0);
                fit_scale
            } else {
                viewport.zoom
            };

            // 計算圖片位置與繪製尺寸
            let display_size = vec2(img_w * current_scale, img_h * current_scale);
            let center_pos = rect.center() + vec2(viewport.pan.0, viewport.pan.1);
            let image_rect = Rect::from_center_size(center_pos, display_size);
            rendered_image_rect = Some(image_rect);

            // 繪製微縮棋盤格襯底
            Self::draw_checkerboard(&painter, image_rect);

            // 繪製 GPU 紋理影像
            painter.image(
                tex.id(),
                Rect::from_min_max(
                    image_rect.min + region.min.to_vec2() * image_rect.size(),
                    image_rect.min + region.max.to_vec2() * image_rect.size(),
                ),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );

            // 繪製邊框
            painter.rect_stroke(
                image_rect,
                0.0,
                Stroke::new(1.0_f32, Color32::from_white_alpha(35)),
                egui::StrokeKind::Middle,
            );

            // 處理滑鼠拖曳平移
            if response.dragged()
                && !ui.ctx().data(|data| {
                    data.get_temp::<bool>(Id::unique("crop_active"))
                        .unwrap_or(false)
                })
            {
                let delta = response.drag_delta();
                viewport.pan.0 += delta.x;
                viewport.pan.1 += delta.y;
                viewport.auto_fit = false;
            }

            // 處理滑鼠滾輪縮放 (Zoom at cursor)
            let scroll_delta = ui.input(|i| raw_wheel_delta(i).y);
            if scroll_delta != 0.0 && response.hovered() {
                let zoom_factor = if scroll_delta > 0.0 { 1.15 } else { 1.0 / 1.15 };
                let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());

                let base_zoom = if viewport.auto_fit {
                    viewport.auto_fit = false;
                    fit_scale
                } else {
                    viewport.zoom
                };

                let new_zoom = (base_zoom * zoom_factor).clamp(0.02, 50.0);
                let actual_factor = new_zoom / base_zoom;

                viewport.pan.0 = cursor.x
                    - rect.center().x
                    - (cursor.x - rect.center().x - viewport.pan.0) * actual_factor;
                viewport.pan.1 = cursor.y
                    - rect.center().y
                    - (cursor.y - rect.center().y - viewport.pan.1) * actual_factor;
                viewport.zoom = new_zoom;
            }

            // 雙擊切換自適應 / 100%
            if response.double_clicked() {
                if viewport.auto_fit || (viewport.zoom - fit_scale).abs() < 1e-3 {
                    viewport.reset_actual_size();
                } else {
                    viewport.reset_fit_window();
                }
            }
        } else {
            // 空狀態引導介面
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(rect.height() * 0.35);
                        ui.label(RichText::new("🖼").size(36.0).color(ThemeColors::TEXT_MUTED));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("無影像資料")
                                .size(14.0)
                                .strong()
                                .color(ThemeColors::TEXT_PRIMARY),
                        );
                    });
                });
            });
        }

        // 繪製角落膠囊標籤 (Pill Badge)
        if let Some(txt) = label {
            let badge_pos = pos2(rect.left() + 12.0, rect.top() + 12.0);
            let font = FontId::proportional(12.0);
            let text_color = ThemeColors::TEXT_PRIMARY;
            let galley = painter.layout_no_wrap(txt.to_string(), font, text_color);
            let badge_rect = Rect::from_min_size(
                badge_pos,
                vec2(galley.size().x + 16.0, galley.size().y + 8.0),
            );

            // 半透明暗色膠囊背景
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(12),
                Color32::from_black_alpha(190),
            );
            painter.rect_stroke(
                badge_rect,
                CornerRadius::same(12),
                Stroke::new(1.0_f32, ThemeColors::BORDER),
                egui::StrokeKind::Middle,
            );
            painter.galley(
                pos2(badge_pos.x + 8.0, badge_pos.y + 4.0),
                galley,
                text_color,
            );
        }

        (response, rendered_image_rect)
    }

    /// 繪製頂部懸浮比對工具列
    fn render_comparison_hud(
        ui: &mut Ui,
        rect: Rect,
        config: &ComparisonConfig,
        action: &mut Option<ComparisonAction>,
    ) {
        let hud_size = vec2(480.0, 36.0);
        let hud_rect = Rect::from_center_size(pos2(rect.center().x, rect.top() + 26.0), hud_size);

        // 懸浮膠囊框背景
        ui.painter().rect_filled(
            hud_rect,
            CornerRadius::same(18),
            Color32::from_black_alpha(220),
        );
        ui.painter().rect_stroke(
            hud_rect,
            CornerRadius::same(18),
            Stroke::new(1.0_f32, ThemeColors::BORDER),
            egui::StrokeKind::Middle,
        );

        ui.scope_builder(UiBuilder::new().max_rect(hud_rect), |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(12.0);

                // 來源切換按鈕
                let is_orig = config.source == ComparisonSource::Original;
                let orig_btn =
                    egui::Button::new(RichText::new("📷 原圖比對").size(12.0).color(if is_orig {
                        ThemeColors::ACCENT
                    } else {
                        ThemeColors::TEXT_SECONDARY
                    }));
                if ui.add(orig_btn).clicked() && !is_orig {
                    *action = Some(ComparisonAction::SetSource(ComparisonSource::Original));
                }

                let is_ref = config.source == ComparisonSource::Reference;
                let ref_btn =
                    egui::Button::new(RichText::new("📑 外部參考圖").size(12.0).color(if is_ref {
                        ThemeColors::ACCENT
                    } else {
                        ThemeColors::TEXT_SECONDARY
                    }));
                if ui.add(ref_btn).clicked() && !is_ref {
                    *action = Some(ComparisonAction::SetSource(ComparisonSource::Reference));
                }

                if is_ref && ui.button("📁 選擇...").clicked() {
                    *action = Some(ComparisonAction::OpenReferenceFile);
                }

                ui.separator();

                // 同步平移縮放切換
                let sync_text = if config.sync_viewport {
                    RichText::new("🔗 視口已同步")
                        .size(12.0)
                        .color(ThemeColors::ACCENT)
                } else {
                    RichText::new("⛓ 視口獨立")
                        .size(12.0)
                        .color(ThemeColors::TEXT_MUTED)
                };
                if ui.button(sync_text).clicked() {
                    *action = Some(ComparisonAction::ToggleSync);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    if ui.button("✖ 退出比對").clicked() {
                        *action = Some(ComparisonAction::CloseComparison);
                    }
                });
            });
        });
    }

    /// 繪製微縮棋盤格背景（指示透明區域）
    fn draw_checkerboard(painter: &egui::Painter, rect: Rect) {
        painter.rect_filled(rect, 0.0, Color32::from_rgb(20, 20, 24));

        let tile_size = 16.0;
        let mut x = rect.left();
        let mut row_even = true;

        let dark_color = Color32::from_rgb(24, 24, 28);
        let light_color = Color32::from_rgb(32, 32, 38);

        while x < rect.right() {
            let mut y = rect.top();
            let mut col_even = row_even;
            let tile_w = (rect.right() - x).min(tile_size);

            while y < rect.bottom() {
                let tile_h = (rect.bottom() - y).min(tile_size);
                let color = if col_even { dark_color } else { light_color };
                painter.rect_filled(
                    Rect::from_min_size(pos2(x, y), vec2(tile_w, tile_h)),
                    0.0,
                    color,
                );
                y += tile_size;
                col_even = !col_even;
            }
            x += tile_size;
            row_even = !row_even;
        }
    }
}

#[cfg(test)]
mod region_tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};
    #[test]
    fn cropped_texture_is_drawn_in_full_image_coordinates() {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture(
            "crop",
            egui::ColorImage::filled([4, 4], Color32::WHITE),
            Default::default(),
        );
        let region = Rect::from_min_max(pos2(0.25, 0.5), pos2(0.75, 1.0));
        let mut view = ViewportState::new();
        view.auto_fit = false;
        view.zoom = 1.0;
        let mut full = Rect::NOTHING;
        let output = ctx.run_test_pass(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show_root(ctx, |ui| {
                    full = CanvasView::render_viewport(
                        ui,
                        ui.available_rect_before_wrap(),
                        Id::unique("crop_test"),
                        Some((&texture, region)),
                        Some((100, 200)),
                        &mut view,
                        None,
                    )
                    .1
                    .unwrap();
                });
            },
        );
        let mesh = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => Some(mesh),
                _ => None,
            })
            .unwrap();
        let min_x = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.x)
            .fold(f32::INFINITY, f32::min);
        let min_y = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.y)
            .fold(f32::INFINITY, f32::min);
        let max_x = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_y = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(pos2(min_x, min_y), full.min + vec2(25.0, 100.0));
        assert_eq!(pos2(max_x, max_y), full.min + vec2(75.0, 200.0));
    }
}
