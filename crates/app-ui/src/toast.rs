//! 畫布右下角的浮動通知：一次性訊息的唯一顯示位置。

use crate::{app::ImageViewerApp, theme::ThemeColors};
use std::time::Duration;

const FADE_SECONDS: f32 = 0.7;
const MARGIN: f32 = 14.0;

/// 顯示秒數隨文字長度增加，讓較長的錯誤訊息有時間讀完。
fn visible_seconds(message: &str) -> f32 {
    (3.5 + message.chars().count().saturating_sub(12) as f32 * 0.12).min(8.0)
}

impl ImageViewerApp {
    /// 不阻擋指標、不影響畫布高度；全螢幕看圖時不顯示。
    pub(crate) fn show_toast(&self, ui: &egui::Ui) {
        if self.browsing.fullscreen {
            return;
        }
        let Some((message, started)) = &self.status_notification else {
            return;
        };
        let elapsed = started.elapsed().as_secs_f32();
        let total = visible_seconds(message);
        if message.is_empty() || elapsed >= total {
            return;
        }
        let alpha = ((total - elapsed) / FADE_SECONDS).clamp(0.0, 1.0);
        let ctx = ui.ctx();
        let canvas = ui.max_rect();
        let max_width = (canvas.width() - MARGIN * 2.0 - 24.0).clamp(80.0, 460.0);
        let offset =
            canvas.right_bottom() - egui::vec2(MARGIN, MARGIN) - ctx.content_rect().right_bottom();
        let color = ThemeColors::TEXT_PRIMARY.gamma_multiply(alpha);
        // 先排版再決定大小：短訊息貼合文字，長訊息自動換行且不超出畫布。
        let galley = ui.painter().layout(
            message.clone(),
            egui::FontId::proportional(crate::theme::font_size::SMALL),
            color,
            max_width,
        );
        egui::Area::new(egui::Id::unique("canvas_toast"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, offset)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(ThemeColors::BG_ELEVATED.gamma_multiply(0.95 * alpha))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        ThemeColors::BORDER_CONTROL.gamma_multiply(alpha),
                    ))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                        ui.painter().galley(rect.min, galley, color);
                    });
            });
        let fade_in = total - FADE_SECONDS - elapsed;
        ctx.request_repaint_after(if fade_in > 0.0 {
            Duration::from_secs_f32(fade_in)
        } else {
            Duration::from_millis(32)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{RunTestPass, ShowInRoot};

    #[test]
    fn 長訊息顯示較久但有上限() {
        assert_eq!(visible_seconds("圖片已儲存"), 3.5);
        assert!(visible_seconds(&"錯".repeat(30)) > 5.0);
        assert_eq!(visible_seconds(&"錯".repeat(500)), 8.0);
    }

    fn toast_rect(app: &ImageViewerApp, width: f32) -> Option<egui::Rect> {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx);
        let mut found = None;
        for _ in 0..3 {
            let output = ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 400.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show_root(ctx, |ui| app.show_toast(ui));
                },
            );
            found = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                _ => None,
            });
        }
        found
    }

    #[test]
    fn 長通知在窄畫布換行且不超出邊界() {
        let mut app = ImageViewerApp::default();
        assert!(toast_rect(&app, 460.0).is_none());
        app.status_notification = Some((
            format!("載入失敗：{}", "無法讀取檔案".repeat(20)),
            std::time::Instant::now(),
        ));
        for width in [200.0, 460.0, 1280.0] {
            let rect = toast_rect(&app, width).expect("通知必須顯示");
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{width}: {rect:?}"
            );
            assert!(
                rect.top() >= 0.0 && rect.bottom() <= 400.0,
                "{width}: {rect:?}"
            );
        }
        app.browsing.fullscreen = true;
        assert!(toast_rect(&app, 460.0).is_none(), "全螢幕看圖不顯示通知");
    }
}
