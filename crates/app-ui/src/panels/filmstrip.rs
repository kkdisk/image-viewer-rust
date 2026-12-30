//! 等比例縮圖列與選取捲動管理。

use crate::playlist::ImagePlaylist;
use crate::theme::ThemeColors;
use crate::thumbnail_loader::ThumbnailManager;
use egui::{Align, Rect, ScrollArea, pos2, vec2};
use egui::{CornerRadius, Margin, Stroke};

/// 縮圖列高度範圍與預設值（邏輯點），偏好設定共用。
pub const FILMSTRIP_MIN_HEIGHT: f32 = 80.0;
pub const FILMSTRIP_MAX_HEIGHT: f32 = 220.0;
pub const FILMSTRIP_DEFAULT_HEIGHT: f32 = 96.0;
/// 左右操作欄寬度。
const SIDE_WIDTH: f32 = 26.0;

/// 底部 Filmstrip 縮圖列容器
pub struct FilmstripPanel;

fn fitted_rect(bounds: Rect, image_size: egui::Vec2) -> Rect {
    let scale = (bounds.width() / image_size.x).min(bounds.height() / image_size.y);
    Rect::from_center_size(bounds.center(), image_size * scale)
}

fn selection_changed(ctx: &egui::Context, current: Option<std::path::PathBuf>) -> bool {
    let key = egui::Id::unique("filmstrip_last_selection");
    ctx.data_mut(|data| {
        let changed = data.get_temp::<Option<std::path::PathBuf>>(key).as_ref() != Some(&current);
        data.insert_temp(key, current);
        changed
    })
}

impl FilmstripPanel {
    pub fn show(
        ui: &mut egui::Ui,
        is_open: &mut bool,
        playlist: &ImagePlaylist,
        thumbnail_mgr: &mut ThumbnailManager,
        on_select: &mut impl FnMut(usize),
        height: &mut f32,
        on_navigate: &mut impl FnMut(isize),
    ) {
        if !*is_open {
            return;
        }
        let ctx = &ui.ctx().clone();
        let recenter = selection_changed(ctx, playlist.current_file().cloned());

        let panel = egui::Panel::bottom("bottom_filmstrip_panel")
            .resizable(true)
            .default_size(*height)
            .size_range(FILMSTRIP_MIN_HEIGHT..=FILMSTRIP_MAX_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(ThemeColors::BG_APP)
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(ui, |ui| {
                // 頂部細緻分隔線
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(panel_rect.left() - 10.0, panel_rect.top() - 6.0),
                        pos2(panel_rect.right() + 10.0, panel_rect.top() - 6.0),
                    ],
                    Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE),
                );
                // 左右兩側放置導覽與收合，縮圖使用整個列高；目前位置顯示於狀態列。
                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, egui::Sense::hover());
                let icon_at = |ui: &mut egui::Ui, center: egui::Pos2, icon, tooltip: &str| {
                    let rect = Rect::from_center_size(center, vec2(SIDE_WIDTH, 24.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    crate::icons::icon_toggle_button(&mut child, icon, false, tooltip).clicked()
                };
                let left_x = full.left() + SIDE_WIDTH / 2.0;
                let right_x = full.right() - SIDE_WIDTH / 2.0;
                if !playlist.is_empty() {
                    if icon_at(
                        ui,
                        pos2(left_x, full.center().y),
                        crate::icons::Icon::ChevronLeft,
                        "上一張",
                    ) {
                        on_navigate(-1);
                    }
                    // 稍微下移，與上方的收合鈕保持距離。
                    if icon_at(
                        ui,
                        pos2(right_x, full.center().y + 6.0),
                        crate::icons::Icon::ChevronRight,
                        "下一張",
                    ) {
                        on_navigate(1);
                    }
                }
                if icon_at(
                    ui,
                    pos2(right_x, full.top() + 12.0),
                    crate::icons::Icon::ChevronDown,
                    "收合縮圖列（可由右上角圖示或「檢視」選單重新開啟）",
                ) {
                    *is_open = false;
                }
                if playlist.is_empty() {
                    ui.painter().text(
                        full.center(),
                        egui::Align2::CENTER_CENTER,
                        "開啟圖片後，同資料夾的縮圖會顯示在這裡",
                        egui::FontId::proportional(crate::theme::font_size::SMALL),
                        ThemeColors::TEXT_MUTED,
                    );
                    return;
                }
                let strip = full.shrink2(vec2(SIDE_WIDTH + 6.0, 0.0));
                let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(strip));

                let card_edge = (ui.available_height() - 12.0).clamp(48.0, 196.0);
                // 橫向縮圖滾動區（僅配置與繪製可見範圍卡片，支援萬張相簿流暢捲動）
                ScrollArea::horizontal()
                    .auto_shrink([false, false])
                    .show_viewport(ui, |ui, viewport| {
                        let count = playlist.len();
                        if count == 0 {
                            return;
                        }
                        let curr_idx = playlist.current_index();
                        let card_size = vec2(card_edge, card_edge);
                        let gap = ui.spacing().item_spacing.x;
                        let stride = card_edge + gap;
                        let total_width = (count as f32 * stride - gap).max(card_edge);
                        let (strip_rect, _) = ui.allocate_exact_size(
                            vec2(total_width, card_edge),
                            egui::Sense::hover(),
                        );

                        if recenter && let Some(idx) = curr_idx {
                            let target_rect = Rect::from_min_size(
                                pos2(strip_rect.left() + idx as f32 * stride, strip_rect.top()),
                                card_size,
                            );
                            ui.scroll_to_rect(target_rect, Some(Align::Center));
                        }

                        let first = ((viewport.min.x / stride).floor() as isize - 2)
                            .clamp(0, count as isize) as usize;
                        let last = ((viewport.max.x / stride).ceil() as isize + 2)
                            .clamp(0, count as isize) as usize;

                        for idx in first..last {
                            let path = &playlist.files()[idx];
                            let is_selected = curr_idx == Some(idx);
                            let rect = Rect::from_min_size(
                                pos2(strip_rect.left() + idx as f32 * stride, strip_rect.top()),
                                card_size,
                            );
                            let response = ui.interact(
                                rect,
                                ui.scope_id().with(("filmstrip_item", idx)),
                                egui::Sense::click(),
                            );

                            // 背景底板
                            let bg_color = if is_selected {
                                ThemeColors::BG_WIDGET_ACTIVE
                            } else if response.hovered() {
                                ThemeColors::BG_WIDGET_HOVER
                            } else {
                                ThemeColors::BG_CARD
                            };
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(6), bg_color);

                            let tex_opt = thumbnail_mgr.get_or_request(path);

                            if let Some(tex) = tex_opt {
                                let img_rect = fitted_rect(rect.shrink(4.0), tex.size_vec2());
                                egui::Image::new(tex)
                                    .corner_radius(CornerRadius::same(4))
                                    .paint_at(ui, img_rect);
                            } else {
                                // 柔和圓角骨架佔位方塊
                                ui.painter().rect_filled(
                                    rect.shrink(6.0),
                                    CornerRadius::same(4),
                                    ThemeColors::BG_WIDGET_HOVER,
                                );
                            }

                            // 邊框高亮與選中底部重音色指示條
                            let border_stroke = if is_selected {
                                Stroke::new(1.8_f32, ThemeColors::ACCENT)
                            } else if response.hovered() {
                                Stroke::new(1.0_f32, ThemeColors::BORDER_HOVER)
                            } else {
                                Stroke::new(1.0_f32, ThemeColors::STROKE_SUBTLE)
                            };
                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(6),
                                border_stroke,
                                egui::StrokeKind::Middle,
                            );
                            if is_selected {
                                let bar = Rect::from_center_size(
                                    pos2(rect.center().x, rect.bottom() - 2.0),
                                    vec2((rect.width() * 0.5).max(16.0), 2.5),
                                );
                                ui.painter().rect_filled(
                                    bar,
                                    CornerRadius::same(2),
                                    ThemeColors::ACCENT_HOVER,
                                );
                            }

                            // 點擊卡片切換
                            if response.clicked() {
                                on_select(idx);
                            }
                        }
                    });
            });
        if ctx.input(|i| i.pointer.primary_down() || i.pointer.any_released()) {
            *height = panel
                .response
                .rect
                .height()
                .clamp(FILMSTRIP_MIN_HEIGHT, FILMSTRIP_MAX_HEIGHT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};

    #[test]
    fn thumbnails_preserve_portrait_and_landscape_proportions() {
        let bounds = Rect::from_min_size(pos2(10.0, 10.0), vec2(60.0, 60.0));
        for size in [vec2(100.0, 200.0), vec2(400.0, 100.0), vec2(100.0, 100.0)] {
            let fitted = fitted_rect(bounds, size);
            assert!(bounds.expand(0.001).contains_rect(fitted));
            assert_eq!(fitted.center(), bounds.center());
            assert!((fitted.width() / fitted.height() - size.x / size.y).abs() < 0.001);
        }
    }

    #[test]
    fn unchanged_selection_does_not_recenter_after_manual_scroll() {
        let ctx = egui::Context::default();
        let first = Some(std::path::PathBuf::from("folder/a.png"));
        assert!(selection_changed(&ctx, first.clone()));
        assert!(!selection_changed(&ctx, first));
        assert!(selection_changed(&ctx, Some("other/a.png".into())));
        assert!(selection_changed(&ctx, None));
        assert!(!selection_changed(&ctx, None));
    }
    #[test]
    fn filmstrip_dragged_height_is_restored_in_a_new_context() {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx);
        let playlist = ImagePlaylist::new();
        let mut manager = ThumbnailManager::new();
        let mut height = 140.0;
        let mut frame = |ctx: &egui::Context, events| {
            let mut top = 0.0;
            let _ = ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|ui| {
                        FilmstripPanel::show(
                            ui,
                            &mut true,
                            &playlist,
                            &mut manager,
                            &mut |_| {},
                            &mut height,
                            &mut |_| {},
                        );
                        top = ui.available_rect_before_wrap().bottom();
                    });
                },
            );
            top
        };
        for _ in 0..3 {
            frame(&ctx, vec![]);
        }
        let top = frame(&ctx, vec![]);
        let pointer = pos2(400.0, top);
        frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        let moved = pointer - vec2(0.0, 40.0);
        frame(&ctx, vec![egui::Event::PointerMoved(moved)]);
        frame(&ctx, vec![]);
        frame(
            &ctx,
            vec![egui::Event::PointerButton {
                pos: moved,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        let resized_top = frame(&ctx, vec![]);
        assert!(resized_top < top - 20.0, "拖曳必須實際改變縮圖列高度");
        let restored = egui::Context::default();
        crate::theme::apply_theme(&restored);
        for _ in 0..3 {
            frame(&restored, vec![]);
        }
        let restored_top = frame(&restored, vec![]);
        assert!(
            (resized_top - restored_top).abs() < 1.0,
            "重建介面必須恢復拖曳後的高度"
        );
    }

    /// 以固定視窗繪製縮圖列；`click` 為要點擊的位置，回傳（導覽、選取、是否仍開啟、縮圖卡外框）。
    fn strip_frames(
        height: f32,
        files: usize,
        click: Option<egui::Pos2>,
    ) -> (Vec<isize>, Vec<usize>, bool, Vec<Rect>) {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx);
        let mut playlist = ImagePlaylist::new();
        playlist.set_custom_list(
            (0..files)
                .map(|i| std::path::PathBuf::from(format!("相片_{i}.png")))
                .collect(),
        );
        let mut manager = ThumbnailManager::new();
        let (mut height, mut open) = (height, true);
        let (mut moves, mut picks, mut cards) = (Vec::new(), Vec::new(), Vec::new());
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut steps = vec![vec![], vec![], vec![]];
        if let Some(pos) = click {
            steps.push(vec![egui::Event::PointerMoved(pos), button(pos, true)]);
            steps.push(vec![button(pos, false)]);
        }
        for events in steps {
            let output = ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|ui| {
                        FilmstripPanel::show(
                            ui,
                            &mut open,
                            &playlist,
                            &mut manager,
                            &mut |idx| picks.push(idx),
                            &mut height,
                            &mut |direction| moves.push(direction),
                        );
                    });
                },
            );
            cards = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill == ThemeColors::BG_CARD
                            || rect.fill == ThemeColors::BG_WIDGET_ACTIVE =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
        }
        (moves, picks, open, cards)
    }

    #[test]
    fn 縮圖使用大部分列高且不被裁切() {
        for (height, minimum) in [
            (FILMSTRIP_MIN_HEIGHT, 52.0),
            (FILMSTRIP_DEFAULT_HEIGHT, 68.0),
            (FILMSTRIP_MAX_HEIGHT, 188.0),
        ] {
            let (_, _, _, cards) = strip_frames(height, 4, None);
            assert!(!cards.is_empty());
            for card in cards {
                assert!(card.height() >= minimum, "列高 {height}：{card:?}");
                assert!(
                    card.top() >= 600.0 - height && card.bottom() <= 600.0,
                    "列高 {height}：{card:?}"
                );
            }
        }
    }

    #[test]
    fn 兩側按鈕可導覽與收合且不誤觸縮圖() {
        let height = FILMSTRIP_MIN_HEIGHT;
        let middle = 600.0 - height / 2.0;
        // 清單夠長，縮圖會延伸到右側操作欄底下。
        let (moves, picks, open, _) = strip_frames(height, 50, Some(pos2(23.0, middle)));
        assert_eq!((moves, picks, open), (vec![-1], vec![], true));
        let (moves, picks, open, _) = strip_frames(height, 50, Some(pos2(777.0, middle + 8.0)));
        assert_eq!((moves, picks, open), (vec![1], vec![], true));
        let (moves, picks, open, _) =
            strip_frames(height, 50, Some(pos2(777.0, 600.0 - height + 16.0)));
        assert_eq!((moves, picks, open), (vec![], vec![], false));
        let (moves, picks, open, _) = strip_frames(height, 50, Some(pos2(70.0, middle)));
        assert_eq!((moves, picks, open), (vec![], vec![0], true));
    }

    #[test]
    fn large_playlist_filmstrip_only_draws_visible_cards() {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx);
        let mut playlist = ImagePlaylist::new();
        let paths: Vec<_> = (0..20_000)
            .map(|i| std::path::PathBuf::from(format!("相片_{i}.png")))
            .collect();
        playlist.set_custom_list(paths);
        let mut manager = ThumbnailManager::new();
        let mut height = 110.0;
        let output = ctx.run_test_pass(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|ui| {
                    FilmstripPanel::show(
                        ui,
                        &mut true,
                        &playlist,
                        &mut manager,
                        &mut |_| {},
                        &mut height,
                        &mut |_| {},
                    );
                });
            },
        );
        assert!(
            output.shapes.len() < 300,
            "虛擬化縮圖列不得繪製整份清單：shapes={}",
            output.shapes.len()
        );
    }
}
