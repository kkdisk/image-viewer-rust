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

/// 空狀態引導卡觸發之動作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyCanvasAction {
    OpenFile,
    OpenFolder,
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
    pub is_opaque: bool,
    pub viewport: &'a mut ViewportState,
    pub left_texture: Option<&'a TextureHandle>,
    pub left_dims: Option<(u32, u32)>,
    pub left_is_opaque: bool,
    pub left_viewport: &'a mut ViewportState,
    pub comparison: &'a mut ComparisonConfig,
    pub image_data: Option<&'a image::RgbaImage>,
    pub magnifier_enabled: bool,
    pub magnifier_zoom: u32,
}

struct ViewportImage<'a> {
    texture: &'a TextureHandle,
    region: Rect,
    dims: (u32, u32),
    is_opaque: bool,
}

/// 中央影像畫布視圖
pub struct CanvasView;

impl CanvasView {
    /// 取出空狀態引導卡觸發的開檔動作（不改變既有 `show` 簽名）。
    pub fn take_empty_action(ctx: &egui::Context) -> Option<EmptyCanvasAction> {
        let id = Id::unique("empty_canvas_action");
        ctx.data_mut(|data| {
            let action = data.get_temp::<EmptyCanvasAction>(id);
            if action.is_some() {
                data.remove::<EmptyCanvasAction>(id);
            }
            action
        })
    }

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

        let right_image = match (state.texture, state.image_dims) {
            (Some(texture), Some(dims)) => Some(ViewportImage {
                texture,
                region: state.texture_region,
                dims,
                is_opaque: state.is_opaque,
            }),
            _ => None,
        };

        let active_image_rect = if !state.comparison.is_active {
            // 單圖模式
            let (_resp, img_rect) = Self::render_viewport(
                ui,
                rect,
                Id::unique("single_canvas_viewport"),
                right_image,
                state.viewport,
                None,
            );
            img_rect
        } else {
            let left_image = match (state.left_texture, state.left_dims) {
                (Some(texture), Some(dims)) => Some(ViewportImage {
                    texture,
                    region: state.left_region,
                    dims,
                    is_opaque: state.left_is_opaque,
                }),
                _ => None,
            };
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
                    left_image,
                    state.viewport,
                    Some(&left_label),
                );

                // 渲染右側視口
                let (_resp, img_rect) = Self::render_viewport(
                    ui,
                    right_rect,
                    Id::unique("right_canvas_viewport"),
                    right_image,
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
                    left_image,
                    state.left_viewport,
                    Some(&left_label),
                );

                let (_resp, img_rect) = Self::render_viewport(
                    ui,
                    right_rect,
                    Id::unique("right_canvas_viewport"),
                    right_image,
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
        image: Option<ViewportImage<'_>>,
        viewport: &mut ViewportState,
        label: Option<&str>,
    ) -> (Response, Option<Rect>) {
        let response = ui.interact(rect, id, Sense::click_and_drag());
        ui.ctx()
            .data_mut(|data| data.insert_temp(id.with("bounds"), rect));
        let mut rendered_image_rect = None;

        // 設置局部裁切範圍，防止圖片放大平移時超出視口
        let painter = ui.painter().with_clip_rect(rect);

        if let Some(ViewportImage {
            texture: tex,
            region,
            dims: (img_w_u, img_h_u),
            is_opaque,
        }) = image
        {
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

            // 僅針對含透明像素的影像繪製重複棋盤格紋理（單一 Quad，不逐格建立矩形）
            if !is_opaque {
                Self::draw_checkerboard(ui.ctx(), &painter, image_rect);
            }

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
            // 品牌化空狀態引導卡片
            let card_w = (rect.width() - 48.0).clamp(240.0, 380.0);
            let card_h = 200.0;
            let card_rect = Rect::from_center_size(rect.center(), vec2(card_w, card_h));
            painter.rect_filled(card_rect, CornerRadius::same(12), ThemeColors::BG_PANEL);
            // 虛線圓角邊框
            let border_color = Color32::from_white_alpha(38);
            let stroke = Stroke::new(1.2_f32, border_color);
            let dash = 8.0_f32;
            let gap = 5.0_f32;
            let r = card_rect.shrink(1.0);
            for (start, end) in [
                (r.left_top(), r.right_top()),
                (r.right_top(), r.right_bottom()),
                (r.right_bottom(), r.left_bottom()),
                (r.left_bottom(), r.left_top()),
            ] {
                let delta = end - start;
                let len = delta.length();
                if len <= 0.0 {
                    continue;
                }
                let dir = delta / len;
                let mut t = 0.0;
                while t < len {
                    let seg_end = (t + dash).min(len);
                    painter.line_segment([start + dir * t, start + dir * seg_end], stroke);
                    t += dash + gap;
                }
            }

            ui.scope_builder(UiBuilder::new().max_rect(card_rect.shrink(16.0)), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                    crate::icons::paint(
                        ui.painter(),
                        icon_rect,
                        crate::icons::Icon::Image,
                        ThemeColors::TEXT_MUTED,
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("拖曳圖片、資料夾或壓縮檔至此處")
                            .size(14.0)
                            .strong()
                            .color(ThemeColors::TEXT_PRIMARY),
                    );
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new("支援 JPEG、PNG、WebP、GIF、TIFF、BMP、HEIC／AVIF、ZIP／7z")
                            .size(11.0)
                            .color(ThemeColors::TEXT_MUTED),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let total_w = 216.0;
                        ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));
                        let open_btn = egui::Button::new(
                            RichText::new("開啟圖片")
                                .size(12.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(ThemeColors::ACCENT)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(102.0, 30.0));
                        if ui.add(open_btn).clicked() {
                            ui.ctx().data_mut(|data| {
                                data.insert_temp(
                                    Id::unique("empty_canvas_action"),
                                    EmptyCanvasAction::OpenFile,
                                );
                            });
                        }
                        ui.add_space(8.0);
                        let folder_btn = egui::Button::new(
                            RichText::new("開啟資料夾")
                                .size(12.5)
                                .color(ThemeColors::TEXT_PRIMARY),
                        )
                        .fill(ThemeColors::BG_WIDGET)
                        .stroke(Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(vec2(102.0, 30.0));
                        if ui.add(folder_btn).clicked() {
                            ui.ctx().data_mut(|data| {
                                data.insert_temp(
                                    Id::unique("empty_canvas_action"),
                                    EmptyCanvasAction::OpenFolder,
                                );
                            });
                        }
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

    /// 繪製頂部懸浮比對工具列（使用 `egui::Area` 自適應內容寬度，避免溢出裁切）
    fn render_comparison_hud(
        ui: &mut Ui,
        rect: Rect,
        config: &ComparisonConfig,
        action: &mut Option<ComparisonAction>,
    ) {
        let top_offset = rect.top() + 12.0 - ui.ctx().content_rect().top();
        let center_x_offset = rect.center().x - ui.ctx().content_rect().center().x;
        egui::Area::new(Id::unique("comparison_hud"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, vec2(center_x_offset, top_offset))
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(28, 28, 34, 232))
                    .stroke(Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE))
                    .corner_radius(CornerRadius::same(18))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    })
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let is_orig = config.source == ComparisonSource::Original;
                            if ui
                                .selectable_label(
                                    is_orig,
                                    RichText::new("原圖比對").size(12.0).color(if is_orig {
                                        ThemeColors::ACCENT_HOVER
                                    } else {
                                        ThemeColors::TEXT_SECONDARY
                                    }),
                                )
                                .clicked()
                                && !is_orig
                            {
                                *action =
                                    Some(ComparisonAction::SetSource(ComparisonSource::Original));
                            }
                            let is_ref = config.source == ComparisonSource::Reference;
                            if ui
                                .selectable_label(
                                    is_ref,
                                    RichText::new("外部參考圖").size(12.0).color(if is_ref {
                                        ThemeColors::ACCENT_HOVER
                                    } else {
                                        ThemeColors::TEXT_SECONDARY
                                    }),
                                )
                                .clicked()
                                && !is_ref
                            {
                                *action =
                                    Some(ComparisonAction::SetSource(ComparisonSource::Reference));
                            }
                            if is_ref && ui.small_button("選擇…").clicked() {
                                *action = Some(ComparisonAction::OpenReferenceFile);
                            }
                            ui.separator();
                            if crate::icons::icon_toggle_button(
                                ui,
                                crate::icons::Icon::Link,
                                config.sync_viewport,
                                if config.sync_viewport {
                                    "視口已同步（點擊切換為獨立）"
                                } else {
                                    "視口獨立（點擊切換為同步）"
                                },
                            )
                            .clicked()
                            {
                                *action = Some(ComparisonAction::ToggleSync);
                            }
                            ui.separator();
                            if ui.small_button("退出比對").clicked() {
                                *action = Some(ComparisonAction::CloseComparison);
                            }
                        });
                    });
            });
    }

    /// 以 GPU 重複紋理繪製可見範圍內的棋盤格背景（指示透明區域，單一 Quad）
    fn draw_checkerboard(ctx: &egui::Context, painter: &egui::Painter, rect: Rect) {
        let visible = rect.intersect(painter.clip_rect());
        if !visible.is_positive() {
            return;
        }
        let tex_id = Id::unique("canvas_checkerboard_tex");
        let texture = ctx
            .data(|data| data.get_temp::<TextureHandle>(tex_id))
            .unwrap_or_else(|| {
                let dark = Color32::from_rgb(24, 24, 28);
                let light = Color32::from_rgb(32, 32, 38);
                let image = egui::ColorImage::new([2, 2], vec![dark, light, light, dark]);
                let options = egui::TextureOptions {
                    magnification: egui::TextureFilter::Nearest,
                    minification: egui::TextureFilter::Nearest,
                    wrap_mode: egui::TextureWrapMode::Repeat,
                    mipmap_mode: None,
                };
                let handle = ctx.load_texture("canvas_checkerboard", image, options);
                ctx.data_mut(|data| data.insert_temp(tex_id, handle.clone()));
                handle
            });

        // 每個 2×2 紋理單元對應 32 邏輯點（單格 16 邏輯點）
        const PERIOD: f32 = 32.0;
        let uv = Rect::from_min_max(
            pos2(
                (visible.left() - rect.left()) / PERIOD,
                (visible.top() - rect.top()) / PERIOD,
            ),
            pos2(
                (visible.right() - rect.left()) / PERIOD,
                (visible.bottom() - rect.top()) / PERIOD,
            ),
        );
        painter.image(texture.id(), visible, uv, Color32::WHITE);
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
                        Some(ViewportImage {
                            texture: &texture,
                            region,
                            dims: (100, 200),
                            is_opaque: false,
                        }),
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

    #[test]
    fn checkerboard_uses_single_tiled_quad_at_high_zoom() {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture(
            "large",
            egui::ColorImage::filled([4, 4], Color32::WHITE),
            Default::default(),
        );
        let region = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

        for is_opaque in [false, true] {
            let mut view = ViewportState::new();
            view.auto_fit = false;
            view.zoom = 4.0; // 4000×3000 → 16000×12000 邏輯點
            let output = ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show_root(ctx, |ui| {
                        CanvasView::render_viewport(
                            ui,
                            ui.available_rect_before_wrap(),
                            Id::unique("checker_test"),
                            Some(ViewportImage {
                                texture: &texture,
                                region,
                                dims: (4000, 3000),
                                is_opaque,
                            }),
                            &mut view,
                            None,
                        );
                    });
                },
            );
            assert!(
                output.shapes.len() < 30,
                "放大至 16000×12000 不得逐格繪製棋盤矩形：shapes={}",
                output.shapes.len()
            );
            let checker_meshes = output
                .shapes
                .iter()
                .filter(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) => mesh.texture_id != texture.id(),
                    _ => false,
                })
                .count();
            if is_opaque {
                assert_eq!(checker_meshes, 0, "不透明影像應略過棋盤格");
            } else {
                assert_eq!(checker_meshes, 1, "透明影像應只繪製單一重複紋理 Quad");
            }
        }
    }
}
