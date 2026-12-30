#[allow(unused_imports)]
use app_ui::test_support::{RunTestPass, ShowInRoot};
use app_ui::{
    app::ImageViewerApp,
    panels::{DocumentStatus, StatusBar, StatusBarState, ZoomAction},
};
use core_image::AdjustmentParams;
use image::{Rgba, RgbaImage};

fn loaded_app() -> ImageViewerApp {
    let mut app = ImageViewerApp::default();
    app.session = Some(viewer_state::EditingSession::new(
        RgbaImage::from_pixel(4, 4, Rgba([100, 0, 0, 255])),
        None,
    ));
    app
}

#[test]
fn preview_status_preserves_the_committed_save_state() {
    let mut app = loaded_app();
    assert_eq!(app.document_status(), DocumentStatus::Saved);
    app.slider_params.brightness = 1.5;
    assert_eq!(
        app.document_status(),
        DocumentStatus::Preview {
            committed_dirty: false,
            computing: false
        }
    );
    app.session
        .as_mut()
        .unwrap()
        .update_preview(app.slider_params);
    assert_eq!(
        app.document_status(),
        DocumentStatus::Preview {
            committed_dirty: false,
            computing: false
        }
    );
    assert!(app.has_unsaved_changes());
    assert!(app.apply_current_adjustments());
    assert_eq!(app.document_status(), DocumentStatus::Unsaved);
    app.slider_params.brightness = 1.2;
    app.session
        .as_mut()
        .unwrap()
        .update_preview(app.slider_params);
    assert_eq!(
        app.document_status(),
        DocumentStatus::Preview {
            committed_dirty: true,
            computing: false
        }
    );
    app.session.as_mut().unwrap().cancel_adjustments();
    app.slider_params = AdjustmentParams::default();
    assert_eq!(app.document_status(), DocumentStatus::Unsaved);
}

#[test]
fn zoom_controls_respect_limits_and_do_not_change_document_history() {
    let mut app = loaded_app();
    app.viewport.zoom = 0.25;
    app.apply_zoom_action(ZoomAction::In);
    assert!((app.viewport.zoom - 0.3).abs() < 0.0001);
    assert!(!app.viewport.auto_fit);
    app.apply_zoom_action(ZoomAction::Set(100.0));
    assert_eq!(app.viewport.zoom, 50.0);
    app.apply_zoom_action(ZoomAction::Set(f32::NAN));
    assert_eq!(app.viewport.zoom, 50.0);
    app.apply_zoom_action(ZoomAction::Actual);
    assert_eq!(app.viewport.zoom, 1.0);
    app.apply_zoom_action(ZoomAction::Fit);
    assert!(app.viewport.auto_fit);
    app.viewport.zoom = 80.0;
    app.apply_zoom_action(ZoomAction::In);
    assert_eq!(app.viewport.zoom, 80.0);
    assert!(app.viewport.auto_fit);
    assert!(!app.session.as_ref().unwrap().can_undo());
    assert!(!app.session.as_ref().unwrap().is_dirty());
}

fn label_position(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
    match shape {
        egui::Shape::Text(text) if text.galley.text() == label => {
            Some(text.pos + text.galley.size() * 0.5)
        }
        egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| label_position(shape, label)),
        _ => None,
    }
}

fn status_frame(
    ctx: &egui::Context,
    state: &StatusBarState<'_>,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<ZoomAction>) {
    let mut action = None;
    let output = ctx.run_test_pass(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            action = ctx.root_ui(|ui| StatusBar::show(ui, state));
        },
    );
    (output, action)
}

#[test]
fn status_bar_buttons_work_with_pointer_events_and_are_disabled_without_an_image() {
    for (document, expected) in [
        (DocumentStatus::Saved, Some(ZoomAction::In)),
        (DocumentStatus::Empty, None),
    ] {
        let ctx = egui::Context::default();
        let state = StatusBarState {
            animated: false,
            filename: Some("非常長的圖片名稱.png"),
            dimensions: Some((4000, 3000)),
            zoom: 0.25,
            document,
            playlist_info: Some((0, 4)),
            notification: Some("正在背景載入圖片…"),
            history_details: None,
        };
        status_frame(&ctx, &state, vec![]);
        let (output, _) = status_frame(&ctx, &state, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| label_position(&shape.shape, "＋"))
            .unwrap();
        status_frame(
            &ctx,
            &state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        let (_, action) = status_frame(
            &ctx,
            &state,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(action, expected);
    }
}

#[test]
fn histogram_channels_fit_narrow_panels_and_accept_pointer_selection() {
    use app_ui::panels::{HistogramMode, HistogramWidget};
    let ctx = egui::Context::default();
    app_ui::theme::apply_theme(&ctx);
    let mut mode = HistogramMode::Rgb;
    let mut frame = |events| {
        ctx.run_test_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(240.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show_root(ctx, |ui| {
                    HistogramWidget::show(ui, None, &mut mode);
                });
            },
        )
    };
    frame(vec![]);
    let output = frame(vec![]);
    for label in ["RGB", "紅", "綠", "藍", "亮度"] {
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| label_position(&shape.shape, label))
            .unwrap();
        assert!(pos.x > 0.0 && pos.x < 240.0);
    }
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| label_position(&shape.shape, "亮度"))
        .unwrap();
    frame(vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
    ]);
    frame(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }]);
    assert_eq!(mode, HistogramMode::Luma);
}

#[test]
fn adjustment_footer_stays_visible_at_minimum_window_size_and_blocks_early_apply() {
    use app_ui::panels::{AdjustmentAction, AdjustmentPanel, AdjustmentPanelState, HistogramMode};
    for computing in [false, true] {
        let ctx = egui::Context::default();
        app_ui::theme::apply_theme(&ctx);
        let (mut white_balance, mut fine_tune, mut open) = (true, true, true);
        let mut params = AdjustmentParams {
            brightness: 1.5,
            ..Default::default()
        };
        let mut mode = HistogramMode::Rgb;
        let mut strength = 80u8;
        let mut action = None;
        let mut frame = |events| {
            action = None;
            ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::Panel::top("menu_test")
                        .exact_size(30.0)
                        .show_root(ctx, |_| {});
                    egui::Panel::bottom("filmstrip_and_status_test")
                        .exact_size(185.0)
                        .show_root(ctx, |_| {});
                    ctx.root_ui(|ui| {
                        AdjustmentPanel::show(
                            ui,
                            &mut AdjustmentPanelState {
                                white_balance_open: &mut white_balance,
                                fine_tune_open: &mut fine_tune,
                                is_open: &mut open,
                                has_image: true,
                                params: &mut params,
                                is_computing: computing,
                                histogram_data: None,
                                histogram_mode: &mut mode,
                                style_strength: &mut strength,
                                style_thumbnails: None,
                            },
                            &mut action,
                        )
                    });
                },
            )
        };
        // 先完成側欄的初始佈局，再比較捲動前後的位置。
        for _ in 0..4 {
            frame(vec![]);
        }
        let output = frame(vec![]);
        for label in ["重設", "取消", "套用"] {
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| label_position(&shape.shape, label))
                .unwrap();
            assert!(
                pos.y < 415.0 && pos.y > 30.0,
                "按鈕超出可見側欄：{label} {pos:?}"
            );
        }
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| label_position(&shape.shape, "套用"))
            .unwrap();
        frame(vec![
            egui::Event::PointerMoved(egui::pos2(650.0, 180.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -1200.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Default::default(),
            },
        ]);
        let scrolled = frame(vec![]);
        let after_scroll = scrolled
            .shapes
            .iter()
            .find_map(|shape| label_position(&shape.shape, "套用"))
            .unwrap();
        assert!(
            (after_scroll - pos).length() < 0.1,
            "捲動控制時操作區不可移動：捲動前 {pos:?}，捲動後 {after_scroll:?}"
        );
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert_eq!(
            action,
            if computing {
                None
            } else {
                Some(AdjustmentAction::Apply)
            }
        );
    }
}

#[test]
fn status_rendering_preserves_auto_fit_zoom_and_keeps_dimensions_visible_with_long_names() {
    let ctx = egui::Context::default();
    app_ui::theme::apply_theme(&ctx);
    let filename = format!("{}.png", "很長的圖片名稱".repeat(30));
    let message = "載入訊息".repeat(80);
    let state = StatusBarState {
        animated: false,
        filename: Some(&filename),
        dimensions: Some((6400, 4800)),
        zoom: 80.0,
        document: DocumentStatus::Preview {
            committed_dirty: true,
            computing: true,
        },
        playlist_info: Some((0, 500)),
        notification: Some(&message),
        history_details: None,
    };
    status_frame(&ctx, &state, vec![]);
    let (output, action) = status_frame(&ctx, &state, vec![]);
    assert_eq!(
        action, None,
        "繪製不能將自動符合視窗的倍率夾限或改成手動縮放"
    );
    for label in ["6400 × 4800 px", "預覽運算中", "底圖未儲存"] {
        let position = output
            .shapes
            .iter()
            .find_map(|shape| label_position(&shape.shape, label))
            .unwrap();
        assert!(position.x > 0.0 && position.x < 800.0);
    }
}

#[test]
fn notification_changes_keep_the_canvas_area_stable() {
    for width in [800.0, 1344.0] {
        for pixels_per_point in [1.0, 2.0] {
            let ctx = egui::Context::default();
            app_ui::theme::apply_theme(&ctx);
            ctx.set_pixels_per_point(pixels_per_point);
            let mut state = StatusBarState {
                animated: false,
                filename: Some("IMG_2979.JPG"),
                dimensions: Some((2736, 3648)),
                zoom: 0.19,
                document: DocumentStatus::Saved,
                playlist_info: Some((61, 77)),
                notification: None,
                history_details: None,
            };
            let mut frame = |notification| {
                state.notification = notification;
                let mut canvas = egui::Rect::NOTHING;
                let _ = ctx.run_test_pass(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 940.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        ctx.root_ui(|ui| StatusBar::show(ui, &state));
                        egui::CentralPanel::default().show_root(ctx, |ui| {
                            canvas = ui.max_rect();
                        });
                    },
                );
                canvas
            };
            frame(None);
            let baseline = frame(None);
            for notification in [
                Some("正在背景載入圖片…"),
                Some("圖片已載入"),
                Some(
                    "很長的載入通知，很長的載入通知，很長的載入通知，很長的載入通知\n第二列不應撐高狀態列",
                ),
                Some(""),
                None,
            ] {
                for _ in 0..2 {
                    assert_eq!(
                        frame(notification),
                        baseline,
                        "通知切換不可改變畫布：寬度 {width}，顯示倍率 {pixels_per_point}"
                    );
                }
            }
        }
    }
}

#[test]
fn status_bar_controls_stay_inside_the_fixed_height() {
    fn assert_inside(shape: &egui::Shape, clip: egui::Rect, context: &str) {
        let (name, rect) = match shape {
            egui::Shape::Text(text) => (text.galley.text(), text.visual_bounding_rect()),
            egui::Shape::Rect(rect) => ("外框", rect.rect),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    assert_inside(shape, clip, context);
                }
                return;
            }
            _ => return,
        };
        assert!(
            !rect.is_positive() || (rect.top() >= clip.top() && rect.bottom() <= clip.bottom()),
            "{context}：「{name}」{rect:?} 超出可見範圍 {clip:?}"
        );
    }
    for pixels_per_point in [1.0, 1.25, 1.5, 2.0] {
        for document in [
            DocumentStatus::Empty,
            DocumentStatus::Saved,
            DocumentStatus::Preview {
                committed_dirty: true,
                computing: true,
            },
        ] {
            let ctx = egui::Context::default();
            app_ui::theme::apply_theme(&ctx);
            ctx.set_pixels_per_point(pixels_per_point);
            let state = StatusBarState {
                animated: true,
                filename: Some("ChatGPT Image 2026年9月9日 下午04_29_00.png"),
                dimensions: Some((1086, 1448)),
                zoom: 4.0,
                document,
                playlist_info: Some((11, 259)),
                notification: Some("正在背景載入圖片…"),
                history_details: None,
            };
            // 前幾幀等待字型與顯示倍率生效。
            for _ in 0..3 {
                status_frame(&ctx, &state, vec![]);
            }
            let (output, _) = status_frame(&ctx, &state, vec![]);
            assert!(!output.shapes.is_empty());
            for shape in &output.shapes {
                assert_inside(
                    &shape.shape,
                    shape.clip_rect,
                    &format!("{document:?}、顯示倍率 {pixels_per_point}"),
                );
            }
        }
    }
}

#[test]
fn status_bar_uses_one_row_without_overlap_at_minimum_width() {
    fn texts(shape: &egui::Shape, found: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(text) if !text.galley.text().is_empty() => {
                found.push((text.galley.text().to_owned(), text.visual_bounding_rect()));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, found)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    app_ui::theme::apply_theme(&ctx);
    let filename = format!("{}.png", "很長的圖片名稱".repeat(30));
    let state = StatusBarState {
        animated: true,
        filename: Some(&filename),
        dimensions: Some((6400, 4800)),
        zoom: 50.0,
        document: DocumentStatus::Preview {
            committed_dirty: true,
            computing: true,
        },
        playlist_info: Some((9998, 12000)),
        notification: Some("正在背景載入圖片…"),
        history_details: None,
    };
    for _ in 0..3 {
        status_frame(&ctx, &state, vec![]);
    }
    let (output, _) = status_frame(&ctx, &state, vec![]);
    let mut found = Vec::new();
    for shape in &output.shapes {
        texts(&shape.shape, &mut found);
    }
    for label in ["動畫檔", "9999 / 12000", "符合視窗"] {
        assert!(
            found.iter().any(|(text, _)| text == label),
            "缺少「{label}」"
        );
    }
    found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    for (text, rect) in &found {
        assert!(
            rect.left() >= 0.0 && rect.right() <= 800.0 && rect.top() >= 568.0,
            "「{text}」超出狀態列：{rect:?}"
        );
    }
    for pair in found.windows(2) {
        assert!(
            pair[0].1.right() <= pair[1].1.left() + 0.5,
            "文字重疊：{pair:?}"
        );
    }
}
