//! 側欄「快速修復」2×2 切換、「熱門風格」2×3 縮圖卡與強度滑桿（規格 SPEC_FILTER_PRESETS.md 第 5 節）。

use crate::theme::ThemeColors;
use core_image::AdjustmentParams;
use core_image::filters::{DEFAULT_STYLE_STRENGTH, QuickFixItem, StyleId, StyleSelection};
use egui::{Color32, RichText, Sense, Stroke, Ui, vec2};

const SAMPLE_ASPECT: f32 = 76.0 / 112.0;
const CARD_LABEL_HEIGHT: f32 = 18.0;

/// 繪製濾鏡區塊；回傳參數是否改變（需重新排入預覽）。
///
/// `strength` 為介面保留的強度值：未選風格時滑桿停用但數值保留，選取風格時帶入。
pub fn show(
    ui: &mut Ui,
    params: &mut AdjustmentParams,
    strength: &mut u8,
    thumbnails: Option<&[egui::TextureHandle]>,
) -> bool {
    let mut changed = false;
    let gap = ui.spacing().item_spacing.x;

    section_title(ui, "快速修復");
    let width = ((ui.available_width() - gap) / 2.0).floor().max(40.0);
    for row in QuickFixItem::ALL.chunks(2) {
        ui.horizontal(|ui| {
            for &item in row {
                let on = params.quick_fix.get(item);
                let text = RichText::new(item.label()).color(if on {
                    Color32::WHITE
                } else {
                    ThemeColors::TEXT_PRIMARY
                });
                let mut button = egui::Button::new(text)
                    .selected(on)
                    .corner_radius(egui::CornerRadius::same(6))
                    .min_size(vec2(width, 30.0));
                if on {
                    button = button.fill(ThemeColors::ACCENT);
                }
                let response = ui.add(button).on_hover_text(quick_fix_hint(item));
                if response.clicked() {
                    params.quick_fix = params.quick_fix.toggled(item, !on);
                    changed = true;
                }
            }
        });
    }

    ui.add_space(8.0);
    section_title(ui, "熱門風格");
    let card_width = ((ui.available_width() - 2.0 * gap) / 3.0).floor().max(24.0);
    let image_height = (card_width * SAMPLE_ASPECT).round();
    for (row_index, row) in StyleId::ALL.chunks(3).enumerate() {
        ui.horizontal(|ui| {
            for (col, &id) in row.iter().enumerate() {
                let texture = thumbnails.and_then(|t| t.get(row_index * 3 + col));
                let selected = params.style.is_some_and(|s| s.id == id);
                if style_card(ui, id, selected, texture, card_width, image_height).clicked() {
                    params.style = if selected {
                        None
                    } else {
                        Some(StyleSelection::new(id, *strength))
                    };
                    changed = true;
                }
            }
        });
    }

    ui.add_space(4.0);
    let enabled = params.style.is_some();
    let response = ui
        .horizontal(|ui| {
            ui.set_min_height(28.0);
            ui.spacing_mut().slider_width = (ui.available_width() - 120.0).max(40.0);
            ui.add_sized([44.0, 24.0], egui::Label::new("強度"));
            ui.add_enabled(
                enabled,
                egui::Slider::new(strength, 0..=100).clamping(egui::SliderClamping::Always),
            )
        })
        .inner
        .on_hover_text("雙擊恢復 80；未選風格時停用")
        .on_disabled_hover_text("先選擇一種熱門風格");
    if response.double_clicked() {
        *strength = DEFAULT_STYLE_STRENGTH;
    }
    // 每次數值改變都排入預覽（去抖佇列只算最新一筆），放開時的最終值因此必然已送出（D4）。
    if let Some(style) = &mut params.style
        && style.strength != *strength
    {
        style.strength = *strength;
        changed = true;
    }
    changed
}

fn section_title(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .strong()
            .color(ThemeColors::TEXT_PRIMARY),
    );
    ui.add_space(2.0);
}

fn quick_fix_hint(item: QuickFixItem) -> &'static str {
    match item {
        QuickFixItem::AutoEnhance => "白平衡、對比與中間調一次校正（與自動對比、自動白平衡互斥）",
        QuickFixItem::AutoContrast => "依直方圖拉伸色階",
        QuickFixItem::AutoWhiteBalance => "依中間亮度像素校正色偏",
        QuickFixItem::Clarity => "增強中間調局部對比，可與其他項目並用",
    }
}

fn style_card(
    ui: &mut Ui,
    id: StyleId,
    selected: bool,
    texture: Option<&egui::TextureHandle>,
    width: f32,
    image_height: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, image_height + CARD_LABEL_HEIGHT),
        Sense::click(),
    );
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, id.label()));
    let response = response.on_hover_text(if selected {
        "再點一次取消風格"
    } else {
        id.label()
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let image_rect = egui::Rect::from_min_size(rect.min, vec2(width, image_height));
        let radius = egui::CornerRadius::same(6);
        match texture {
            Some(texture) => {
                egui::Image::new(texture)
                    .corner_radius(radius)
                    .paint_at(ui, image_rect);
            }
            None => {
                painter.rect_filled(image_rect, radius, ThemeColors::BG_CANVAS);
            }
        }
        painter.text(
            egui::pos2(
                rect.center().x,
                image_rect.bottom() + CARD_LABEL_HEIGHT / 2.0,
            ),
            egui::Align2::CENTER_CENTER,
            id.label(),
            egui::FontId::proportional(11.0),
            if selected {
                ThemeColors::ACCENT_HOVER
            } else {
                ThemeColors::TEXT_SECONDARY
            },
        );
        let stroke = if selected {
            Stroke::new(2.0_f32, ThemeColors::ACCENT_HOVER)
        } else if response.hovered() || response.has_focus() {
            Stroke::new(1.0_f32, ThemeColors::TEXT_MUTED)
        } else {
            Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE)
        };
        painter.rect_stroke(image_rect, radius, stroke, egui::StrokeKind::Middle);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};
    use core_image::filters::QuickFixFlags;

    struct Harness {
        ctx: egui::Context,
        width: f32,
        params: AdjustmentParams,
        strength: u8,
    }

    impl Harness {
        fn new(width: f32, pixels_per_point: f32) -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx);
            ctx.set_pixels_per_point(pixels_per_point);
            Self {
                ctx,
                width,
                params: AdjustmentParams::default(),
                strength: DEFAULT_STYLE_STRENGTH,
            }
        }

        /// 執行一幀；回傳（是否改變、已用區域、輸出）。
        fn frame(&mut self, events: Vec<egui::Event>) -> (bool, egui::Rect, egui::FullOutput) {
            let (mut changed, mut used) = (false, egui::Rect::NOTHING);
            let (params, strength) = (&mut self.params, &mut self.strength);
            let output = self.ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(self.width, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show_root(ctx, |ui| {
                            changed = show(ui, params, strength, None);
                            used = ui.min_rect();
                        });
                },
            );
            (changed, used, output)
        }

        fn position(&mut self, label: &str) -> egui::Pos2 {
            let (_, _, output) = self.frame(vec![]);
            output
                .shapes
                .iter()
                .find_map(|s| find_text(&s.shape, label))
                .unwrap_or_else(|| panic!("找不到「{label}」"))
        }

        fn click(&mut self, label: &str) -> bool {
            let pos = self.position(label);
            self.frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ]);
            self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }])
            .0
        }
    }

    fn find_text(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find_text(s, label)),
            _ => None,
        }
    }

    #[test]
    fn minimum_sidebar_width_and_high_dpi_fit_without_clipping() {
        // 側欄最小寬 240（調整面板）／280（檢視器側欄）扣除左右各 12 內距。
        for (inner, ppp) in [(216.0, 1.0), (216.0, 2.0), (256.0, 1.5), (396.0, 1.0)] {
            let mut h = Harness::new(inner, ppp);
            for _ in 0..3 {
                h.frame(vec![]);
            }
            let (_, used, output) = h.frame(vec![]);
            assert!(
                used.right() <= inner + 0.5,
                "寬 {inner} ×{ppp}：內容 {used:?} 超出"
            );
            for label in StyleId::ALL
                .map(StyleId::label)
                .into_iter()
                .chain(QuickFixItem::ALL.map(QuickFixItem::label))
            {
                let pos = output
                    .shapes
                    .iter()
                    .find_map(|s| find_text(&s.shape, label))
                    .unwrap_or_else(|| panic!("寬 {inner}：缺少「{label}」"));
                assert!(
                    pos.x > 0.0 && pos.x < inner,
                    "寬 {inner}：「{label}」位於 {pos:?}"
                );
            }
        }
    }

    #[test]
    fn clicking_cards_selects_and_deselects_with_retained_strength() {
        let mut h = Harness::new(256.0, 1.0);
        h.strength = 55;
        assert!(h.click("電影青橙"));
        assert_eq!(
            h.params.style,
            Some(StyleSelection::new(StyleId::CinematicTealOrange, 55))
        );
        assert!(h.click("富士膠片"));
        assert_eq!(h.params.style.map(|s| s.id), Some(StyleId::FujiFilm));
        assert!(h.click("富士膠片"), "再點一次取消");
        assert_eq!(h.params.style, None);
        assert_eq!(h.strength, 55, "取消風格保留強度值");
        assert!(h.params.is_identity());
    }

    #[test]
    fn quick_fix_buttons_apply_mutex_rules() {
        let mut h = Harness::new(256.0, 1.0);
        assert!(h.click("自動對比"));
        assert!(h.click("清晰度"));
        assert!(h.click("自動增強"));
        assert_eq!(
            h.params.quick_fix,
            QuickFixFlags {
                auto_enhance: true,
                clarity: true,
                ..Default::default()
            }
        );
        assert!(h.click("自動白平衡"));
        assert!(!h.params.quick_fix.auto_enhance && h.params.quick_fix.auto_wb);
        assert!(h.click("自動白平衡"));
        assert!(!h.params.quick_fix.auto_wb);
    }

    #[test]
    fn strength_changes_selected_style_only() {
        let mut h = Harness::new(256.0, 1.0);
        h.strength = 30;
        assert!(!h.frame(vec![]).0, "未選風格時改強度不觸發預覽");
        h.params.style = Some(StyleSelection::new(StyleId::ChicBw, 80));
        let (changed, _, _) = h.frame(vec![]);
        assert!(changed);
        assert_eq!(h.params.style.unwrap().strength, 30);
        assert!(!h.frame(vec![]).0, "數值未變不重送");
    }
}
