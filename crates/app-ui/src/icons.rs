//! 純 Rust 向量圖示系統與統一選單／工具列元件（統一 1.5 邏輯點線寬，零外部字型依賴）。

use crate::theme::ThemeColors;
use egui::{
    Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};

/// 介面共用的向量圖示識別列舉。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Image,
    FolderOpen,
    Folder,
    Save,
    SaveAs,
    Export,
    Exit,
    Crop,
    Resize,
    RotateCw,
    RotateCcw,
    FlipH,
    FlipV,
    Copy,
    Link,
    Undo,
    Redo,
    Refresh,
    Play,
    Trash,
    Info,
    Fullscreen,
    Sort,
    Sliders,
    Filmstrip,
    Magnifier,
    Compare,
    FitWindow,
    ActualSize,
    Duplicate,
    Help,
    About,
    Grid,
    Calendar,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Close,
    Palette,
    Sparkles,
    Check,
    Star,
    Eye,
    EyeOff,
}

impl Icon {
    /// 全部圖示清單（供單元測試逐項核對繪製安全性）。
    #[cfg(test)]
    pub const ALL: &'static [Icon] = &[
        Icon::Image,
        Icon::FolderOpen,
        Icon::Folder,
        Icon::Save,
        Icon::SaveAs,
        Icon::Export,
        Icon::Exit,
        Icon::Crop,
        Icon::Resize,
        Icon::RotateCw,
        Icon::RotateCcw,
        Icon::FlipH,
        Icon::FlipV,
        Icon::Copy,
        Icon::Link,
        Icon::Undo,
        Icon::Redo,
        Icon::Refresh,
        Icon::Play,
        Icon::Trash,
        Icon::Info,
        Icon::Fullscreen,
        Icon::Sort,
        Icon::Sliders,
        Icon::Filmstrip,
        Icon::Magnifier,
        Icon::Compare,
        Icon::FitWindow,
        Icon::ActualSize,
        Icon::Duplicate,
        Icon::Help,
        Icon::About,
        Icon::Grid,
        Icon::Calendar,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::Close,
        Icon::Palette,
        Icon::Sparkles,
        Icon::Check,
        Icon::Star,
        Icon::Eye,
        Icon::EyeOff,
    ];
}

/// 於指定矩形內繪製單色向量圖示。
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = (rect.width().min(rect.height()) / 16.0).max(0.5);
    let p = |x: f32, y: f32| -> Pos2 {
        pos2(
            rect.center().x + (x - 8.0) * s,
            rect.center().y + (y - 8.0) * s,
        )
    };
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
    let stroke = Stroke::new((1.4 * s).max(1.0), color);
    let thin = Stroke::new((1.2 * s).max(0.9), color);
    let rad = CornerRadius::same((1.5 * s).round().clamp(1.0, 4.0) as u8);

    match icon {
        Icon::Image => {
            painter.rect_stroke(r(2.0, 3.0, 14.0, 13.0), rad, stroke, StrokeKind::Middle);
            painter.circle_filled(p(5.5, 6.2), 1.1 * s, color);
            painter.add(egui::Shape::line(
                vec![
                    p(3.0, 11.8),
                    p(6.3, 8.8),
                    p(8.8, 11.0),
                    p(11.0, 9.0),
                    p(13.2, 11.8),
                ],
                thin,
            ));
        }
        Icon::FolderOpen | Icon::Folder => {
            painter.add(egui::Shape::line(
                vec![
                    p(2.0, 12.8),
                    p(2.0, 4.2),
                    p(6.2, 4.2),
                    p(7.6, 5.8),
                    p(13.8, 5.8),
                    p(13.8, 12.8),
                    p(2.0, 12.8),
                ],
                stroke,
            ));
            if matches!(icon, Icon::FolderOpen) {
                painter.line_segment([p(2.0, 8.2), p(13.8, 8.2)], thin);
            }
        }
        Icon::Save | Icon::SaveAs => {
            painter.rect_stroke(r(2.5, 2.5, 13.5, 13.5), rad, stroke, StrokeKind::Middle);
            painter.rect_stroke(
                r(5.0, 2.5, 11.0, 6.0),
                CornerRadius::ZERO,
                thin,
                StrokeKind::Middle,
            );
            painter.rect_stroke(
                r(4.8, 9.0, 11.2, 13.5),
                CornerRadius::ZERO,
                thin,
                StrokeKind::Middle,
            );
            if matches!(icon, Icon::SaveAs) {
                painter.line_segment([p(11.5, 11.5), p(14.5, 11.5)], thin);
                painter.line_segment([p(13.0, 10.0), p(13.0, 13.0)], thin);
            }
        }
        Icon::Export => {
            painter.add(egui::Shape::line(
                vec![p(3.0, 9.5), p(3.0, 13.0), p(13.0, 13.0), p(13.0, 9.5)],
                stroke,
            ));
            painter.line_segment([p(8.0, 10.0), p(8.0, 2.8)], stroke);
            painter.add(egui::Shape::line(
                vec![p(5.2, 5.6), p(8.0, 2.8), p(10.8, 5.6)],
                stroke,
            ));
        }
        Icon::Exit => {
            painter.add(egui::Shape::line(
                vec![p(7.5, 2.8), p(2.8, 2.8), p(2.8, 13.2), p(7.5, 13.2)],
                stroke,
            ));
            painter.line_segment([p(6.5, 8.0), p(13.4, 8.0)], stroke);
            painter.add(egui::Shape::line(
                vec![p(10.8, 5.3), p(13.4, 8.0), p(10.8, 10.7)],
                stroke,
            ));
        }
        Icon::Crop => {
            painter.add(egui::Shape::line(
                vec![p(4.8, 2.2), p(4.8, 11.2), p(13.8, 11.2)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(2.2, 4.8), p(11.2, 4.8), p(11.2, 13.8)],
                stroke,
            ));
        }
        Icon::Resize => {
            painter.rect_stroke(r(2.5, 2.5, 13.5, 13.5), rad, thin, StrokeKind::Middle);
            painter.line_segment([p(5.2, 10.8), p(10.8, 5.2)], stroke);
            painter.add(egui::Shape::line(
                vec![p(8.0, 5.2), p(10.8, 5.2), p(10.8, 8.0)],
                thin,
            ));
            painter.add(egui::Shape::line(
                vec![p(5.2, 8.0), p(5.2, 10.8), p(8.0, 10.8)],
                thin,
            ));
        }
        Icon::RotateCw | Icon::RotateCcw => {
            let cw = matches!(icon, Icon::RotateCw);
            let mut pts = Vec::new();
            let count = 12;
            for i in 0..=count {
                let t = i as f32 / count as f32;
                let angle = if cw {
                    -std::f32::consts::FRAC_PI_2 - t * std::f32::consts::PI * 1.45
                } else {
                    -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI * 1.45
                };
                pts.push(p(8.0 + angle.cos() * 4.8, 8.2 + angle.sin() * 4.8));
            }
            painter.add(egui::Shape::line(pts, stroke));
            if cw {
                painter.add(egui::Shape::line(
                    vec![p(8.2, 1.4), p(10.4, 3.6), p(7.6, 5.0)],
                    stroke,
                ));
            } else {
                painter.add(egui::Shape::line(
                    vec![p(7.8, 1.4), p(5.6, 3.6), p(8.4, 5.0)],
                    stroke,
                ));
            }
        }
        Icon::FlipH => {
            painter.line_segment([p(8.0, 2.2), p(8.0, 13.8)], thin);
            painter.add(egui::Shape::line(
                vec![p(6.0, 4.2), p(2.6, 11.8), p(6.0, 11.8), p(6.0, 4.2)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(10.0, 4.2), p(13.4, 11.8), p(10.0, 11.8), p(10.0, 4.2)],
                thin,
            ));
        }
        Icon::FlipV => {
            painter.line_segment([p(2.2, 8.0), p(13.8, 8.0)], thin);
            painter.add(egui::Shape::line(
                vec![p(4.2, 6.0), p(11.8, 2.6), p(11.8, 6.0), p(4.2, 6.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(4.2, 10.0), p(11.8, 13.4), p(11.8, 10.0), p(4.2, 10.0)],
                thin,
            ));
        }
        Icon::Copy => {
            painter.rect_stroke(r(5.2, 5.2, 13.0, 13.0), rad, stroke, StrokeKind::Middle);
            painter.add(egui::Shape::line(
                vec![
                    p(10.8, 5.2),
                    p(10.8, 3.0),
                    p(3.0, 3.0),
                    p(3.0, 10.8),
                    p(5.2, 10.8),
                ],
                thin,
            ));
        }
        Icon::Link => {
            painter.rect_stroke(
                r(2.0, 5.5, 7.6, 10.5),
                CornerRadius::same(3),
                stroke,
                StrokeKind::Middle,
            );
            painter.rect_stroke(
                r(8.4, 5.5, 14.0, 10.5),
                CornerRadius::same(3),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([p(6.2, 8.0), p(9.8, 8.0)], stroke);
        }
        Icon::Undo | Icon::Redo => {
            let undo = matches!(icon, Icon::Undo);
            if undo {
                painter.add(egui::Shape::line(
                    vec![p(5.8, 3.8), p(2.8, 6.8), p(5.8, 9.8)],
                    stroke,
                ));
                painter.add(egui::Shape::line(
                    vec![
                        p(3.0, 6.8),
                        p(10.2, 6.8),
                        p(12.6, 8.2),
                        p(12.6, 11.2),
                        p(10.2, 12.6),
                        p(6.0, 12.6),
                    ],
                    stroke,
                ));
            } else {
                painter.add(egui::Shape::line(
                    vec![p(10.2, 3.8), p(13.2, 6.8), p(10.2, 9.8)],
                    stroke,
                ));
                painter.add(egui::Shape::line(
                    vec![
                        p(13.0, 6.8),
                        p(5.8, 6.8),
                        p(3.4, 8.2),
                        p(3.4, 11.2),
                        p(5.8, 12.6),
                        p(10.0, 12.6),
                    ],
                    stroke,
                ));
            }
        }
        Icon::Refresh => {
            let mut pts = Vec::new();
            for i in 0..=14 {
                let angle = -0.3 + i as f32 / 14.0 * std::f32::consts::PI * 1.6;
                pts.push(p(8.0 + angle.cos() * 4.8, 8.0 + angle.sin() * 4.8));
            }
            painter.add(egui::Shape::line(pts, stroke));
            painter.add(egui::Shape::line(
                vec![p(10.5, 2.8), p(12.8, 6.2), p(9.2, 6.2)],
                thin,
            ));
        }
        Icon::Play => {
            painter.add(egui::Shape::line(
                vec![p(4.6, 3.2), p(12.6, 8.0), p(4.6, 12.8), p(4.6, 3.2)],
                stroke,
            ));
        }
        Icon::Trash => {
            painter.line_segment([p(2.8, 4.6), p(13.2, 4.6)], stroke);
            painter.line_segment([p(6.0, 2.8), p(10.0, 2.8)], stroke);
            painter.rect_stroke(r(4.0, 4.8, 12.0, 13.4), rad, stroke, StrokeKind::Middle);
            painter.line_segment([p(6.6, 7.2), p(6.6, 11.2)], thin);
            painter.line_segment([p(9.4, 7.2), p(9.4, 11.2)], thin);
        }
        Icon::Info | Icon::About => {
            painter.circle_stroke(p(8.0, 8.0), 5.6 * s, stroke);
            painter.circle_filled(p(8.0, 5.2), 0.85 * s, color);
            painter.line_segment([p(8.0, 7.4), p(8.0, 11.2)], stroke);
        }
        Icon::Fullscreen => {
            painter.add(egui::Shape::line(
                vec![p(2.6, 6.0), p(2.6, 2.6), p(6.0, 2.6)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(10.0, 2.6), p(13.4, 2.6), p(13.4, 6.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(13.4, 10.0), p(13.4, 13.4), p(10.0, 13.4)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(6.0, 13.4), p(2.6, 13.4), p(2.6, 10.0)],
                stroke,
            ));
        }
        Icon::Sort => {
            painter.line_segment([p(5.2, 3.0), p(5.2, 13.0)], stroke);
            painter.add(egui::Shape::line(
                vec![p(2.8, 10.4), p(5.2, 13.0), p(7.6, 10.4)],
                thin,
            ));
            painter.line_segment([p(10.8, 13.0), p(10.8, 3.0)], stroke);
            painter.add(egui::Shape::line(
                vec![p(8.4, 5.6), p(10.8, 3.0), p(13.2, 5.6)],
                thin,
            ));
        }
        Icon::Sliders => {
            for (y, kx) in [(4.2, 10.5), (8.0, 5.5), (11.8, 9.2)] {
                painter.line_segment([p(2.4, y), p(13.6, y)], thin);
                painter.circle_filled(p(kx, y), 1.5 * s, color);
            }
        }
        Icon::Filmstrip => {
            painter.rect_stroke(r(2.0, 3.6, 14.0, 12.4), rad, stroke, StrokeKind::Middle);
            painter.line_segment([p(5.8, 3.6), p(5.8, 12.4)], thin);
            painter.line_segment([p(10.2, 3.6), p(10.2, 12.4)], thin);
            painter.line_segment([p(2.0, 6.2), p(14.0, 6.2)], thin);
            painter.line_segment([p(2.0, 9.8), p(14.0, 9.8)], thin);
        }
        Icon::Magnifier => {
            painter.circle_stroke(p(7.0, 7.0), 4.0 * s, stroke);
            painter.line_segment([p(9.9, 9.9), p(13.4, 13.4)], stroke);
        }
        Icon::Compare => {
            painter.rect_stroke(r(2.2, 3.0, 13.8, 13.0), rad, stroke, StrokeKind::Middle);
            painter.line_segment([p(8.0, 2.0), p(8.0, 14.0)], stroke);
        }
        Icon::FitWindow => {
            painter.rect_stroke(r(2.4, 3.2, 13.6, 12.8), rad, thin, StrokeKind::Middle);
            painter.add(egui::Shape::line(
                vec![p(5.0, 7.0), p(5.0, 5.2), p(6.8, 5.2)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![p(11.0, 9.0), p(11.0, 10.8), p(9.2, 10.8)],
                stroke,
            ));
        }
        Icon::ActualSize => {
            painter.rect_stroke(r(2.2, 3.5, 13.8, 12.5), rad, thin, StrokeKind::Middle);
            painter.text(
                p(8.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "1:1",
                FontId::proportional((7.4 * s).max(7.0)),
                color,
            );
        }
        Icon::Duplicate => {
            painter.rect_stroke(r(2.4, 2.6, 9.6, 10.2), rad, stroke, StrokeKind::Middle);
            painter.rect_stroke(r(6.4, 5.8, 13.6, 13.4), rad, stroke, StrokeKind::Middle);
        }
        Icon::Help => {
            painter.circle_stroke(p(8.0, 8.0), 5.6 * s, stroke);
            painter.add(egui::Shape::line(
                vec![
                    p(6.4, 6.2),
                    p(7.2, 4.9),
                    p(8.9, 4.9),
                    p(9.6, 6.2),
                    p(8.0, 7.8),
                    p(8.0, 9.0),
                ],
                thin,
            ));
            painter.circle_filled(p(8.0, 11.1), 0.85 * s, color);
        }
        Icon::Grid => {
            for (x0, y0) in [(2.6, 2.6), (9.0, 2.6), (2.6, 9.0), (9.0, 9.0)] {
                painter.rect_stroke(
                    r(x0, y0, x0 + 4.4, y0 + 4.4),
                    rad,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
        Icon::Calendar => {
            painter.rect_stroke(r(2.4, 3.6, 13.6, 13.2), rad, stroke, StrokeKind::Middle);
            painter.line_segment([p(2.4, 6.8), p(13.6, 6.8)], thin);
            painter.line_segment([p(5.4, 2.2), p(5.4, 4.8)], stroke);
            painter.line_segment([p(10.6, 2.2), p(10.6, 4.8)], stroke);
        }
        Icon::ChevronLeft => {
            painter.add(egui::Shape::line(
                vec![p(10.2, 3.4), p(5.6, 8.0), p(10.2, 12.6)],
                stroke,
            ));
        }
        Icon::ChevronRight => {
            painter.add(egui::Shape::line(
                vec![p(5.8, 3.4), p(10.4, 8.0), p(5.8, 12.6)],
                stroke,
            ));
        }
        Icon::ChevronDown => {
            painter.add(egui::Shape::line(
                vec![p(3.4, 5.8), p(8.0, 10.4), p(12.6, 5.8)],
                stroke,
            ));
        }
        Icon::Check => {
            painter.add(egui::Shape::line(
                vec![p(3.0, 8.4), p(6.4, 11.8), p(13.0, 4.6)],
                stroke,
            ));
        }
        Icon::Star => {
            let mut pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let radius = if i % 2 == 0 { 6.2 } else { 2.7 };
                    p(8.0 + angle.cos() * radius, 8.4 + angle.sin() * radius)
                })
                .collect();
            pts.push(pts[0]);
            painter.add(egui::Shape::line(pts, thin));
        }
        Icon::Eye | Icon::EyeOff => {
            for side in [-1.0, 1.0] {
                painter.add(egui::Shape::line(
                    (0..=10)
                        .map(|i| {
                            let t = i as f32 / 10.0;
                            let bulge = (t * std::f32::consts::PI).sin() * 4.2;
                            p(1.8 + t * 12.4, 8.0 + side * bulge)
                        })
                        .collect(),
                    thin,
                ));
            }
            painter.circle_stroke(p(8.0, 8.0), 1.8 * s, thin);
            if matches!(icon, Icon::EyeOff) {
                painter.line_segment([p(3.0, 13.2), p(13.0, 2.8)], stroke);
            }
        }
        Icon::Close => {
            painter.line_segment([p(4.0, 4.0), p(12.0, 12.0)], stroke);
            painter.line_segment([p(12.0, 4.0), p(4.0, 12.0)], stroke);
        }
        Icon::Palette => {
            painter.circle_stroke(p(8.0, 8.0), 5.6 * s, stroke);
            painter.circle_filled(p(6.0, 6.0), 0.9 * s, color);
            painter.circle_filled(p(9.8, 5.8), 0.9 * s, color);
            painter.circle_filled(p(5.8, 9.6), 0.9 * s, color);
            painter.circle_filled(p(10.0, 10.0), 1.1 * s, color);
        }
        Icon::Sparkles => {
            painter.line_segment([p(7.5, 2.4), p(7.5, 13.6)], stroke);
            painter.line_segment([p(2.0, 8.0), p(13.0, 8.0)], stroke);
            painter.line_segment([p(11.8, 2.4), p(11.8, 5.8)], thin);
            painter.line_segment([p(10.1, 4.1), p(13.5, 4.1)], thin);
        }
    }
}

/// 統一對齊的選單項目：固定圖示欄、純繁體中文標籤與右對齊淡色快捷鍵。
pub fn menu_item(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
) -> Response {
    let min_width = ui.available_width().max(210.0);
    let desired = vec2(min_width, 26.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);
    let hovered = enabled && response.hovered();
    let painter = ui.painter();

    if hovered {
        painter.rect_filled(rect, CornerRadius::same(6), ThemeColors::BG_WIDGET_HOVER);
    }
    let text_color = if !enabled {
        ThemeColors::TEXT_MUTED
    } else if hovered {
        Color32::WHITE
    } else {
        ThemeColors::TEXT_PRIMARY
    };
    if let Some(icon) = icon {
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(14.0, 14.0));
        paint(
            painter,
            icon_rect,
            icon,
            if enabled {
                if hovered {
                    Color32::WHITE
                } else {
                    ThemeColors::TEXT_SECONDARY
                }
            } else {
                ThemeColors::TEXT_MUTED
            },
        );
    }
    painter.text(
        pos2(rect.left() + 28.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(crate::theme::font_size::BODY),
        text_color,
    );
    if let Some(shortcut) = shortcut {
        painter.text(
            pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            shortcut,
            FontId::proportional(crate::theme::font_size::CAPTION),
            if enabled {
                ThemeColors::TEXT_MUTED
            } else {
                Color32::from_white_alpha(60)
            },
        );
    }
    response
}

/// Ghost 風格圖示切換按鈕（平時透明無框線、懸停淡底、選取時中性亮底）。
pub fn icon_toggle_button(ui: &mut Ui, icon: Icon, selected: bool, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
    let hovered = response.hovered();
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, CornerRadius::same(6), ThemeColors::BG_SEGMENT_ON);
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(6), ThemeColors::BG_WIDGET_HOVER);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, ThemeColors::BORDER_FOCUS),
            StrokeKind::Inside,
        );
    }
    let color = if selected || hovered {
        Color32::WHITE
    } else {
        ThemeColors::TEXT_SECONDARY
    };
    paint(painter, rect.shrink(5.0), icon, color);
    response.on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RunTestPass;

    #[test]
    fn all_vector_icons_paint_cleanly() {
        let ctx = egui::Context::default();
        let output = ctx.run_test_pass(Default::default(), |ctx| {
            ctx.root_ui(|ui| {
                for &icon in Icon::ALL {
                    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint(ui.painter(), rect, icon, Color32::WHITE);
                }
            });
        });
        assert!(output.shapes.len() >= Icon::ALL.len());
    }
}
