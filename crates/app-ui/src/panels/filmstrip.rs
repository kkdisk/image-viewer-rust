//! 等比例縮圖列與選取捲動管理。

use crate::playlist::ImagePlaylist;
use crate::theme::ThemeColors;
use crate::thumbnail_loader::ThumbnailManager;
use egui::{Align, Rect, ScrollArea, pos2, vec2};
use egui::{CornerRadius, Margin, RichText, Stroke};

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
            .size_range(110.0..=220.0)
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
                // 頂部小工具列
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    crate::icons::paint(
                        ui.painter(),
                        icon_rect,
                        crate::icons::Icon::Filmstrip,
                        ThemeColors::TEXT_SECONDARY,
                    );
                    let count_text = if playlist.is_empty() {
                        "縮圖列表（無檔案）".to_owned()
                    } else if let Some(idx) = playlist.current_index() {
                        format!("縮圖列表（{} / {}）", idx + 1, playlist.len())
                    } else {
                        format!("縮圖列表（共 {} 張）", playlist.len())
                    };

                    ui.label(
                        RichText::new(count_text)
                            .color(ThemeColors::TEXT_SECONDARY)
                            .size(12.0),
                    );

                    if !playlist.is_empty() {
                        ui.add_space(6.0);
                        if crate::icons::icon_toggle_button(
                            ui,
                            crate::icons::Icon::ChevronLeft,
                            false,
                            "上一張",
                        )
                        .clicked()
                        {
                            on_navigate(-1);
                        }
                        if crate::icons::icon_toggle_button(
                            ui,
                            crate::icons::Icon::ChevronRight,
                            false,
                            "下一張",
                        )
                        .clicked()
                        {
                            on_navigate(1);
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("收合").clicked() {
                            *is_open = false;
                        }
                    });
                });

                ui.add_space(4.0);

                let card_edge = (ui.available_height() - 12.0).clamp(48.0, 164.0);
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
                                    ThemeColors::BG_WIDGET,
                                );
                            }

                            // 邊框高亮與選中底部藍色指示條
                            let border_stroke = if is_selected {
                                Stroke::new(1.8_f32, ThemeColors::ACCENT)
                            } else if response.hovered() {
                                Stroke::new(1.0_f32, ThemeColors::ACCENT_HOVER)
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
            *height = panel.response.rect.height().clamp(110.0, 220.0);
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
