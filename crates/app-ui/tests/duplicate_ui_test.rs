use app_ui::panels::{DuplicateFinderState, DuplicateGroupUi, DuplicateItemUi, DuplicateMode};
#[allow(unused_imports)]
use app_ui::test_support::{RunTestPass, ShowInRoot};
use image::{ImageBuffer, Rgba};
use std::fs;

fn label_position(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
    match shape {
        egui::Shape::Text(text) if text.galley.text() == label => {
            Some(text.pos + text.galley.size() * 0.5)
        }
        egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| label_position(shape, label)),
        _ => None,
    }
}

fn duplicate_frame(
    ctx: &egui::Context,
    state: &mut DuplicateFinderState,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<std::path::PathBuf>) {
    let mut path = None;
    let output = ctx.run_test_pass(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            path = app_ui::panels::duplicate_dialog::DuplicateFinderDialog::show(ctx, state);
        },
    );
    (output, path)
}

fn click_duplicate_button(
    ctx: &egui::Context,
    state: &mut DuplicateFinderState,
    label: &str,
) -> Option<std::path::PathBuf> {
    // 等待新視窗完成配置，再以真實指標事件點擊按鈕。
    for _ in 0..3 {
        duplicate_frame(ctx, state, vec![]);
    }
    let (output, _) = duplicate_frame(ctx, state, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| label_position(&shape.shape, label))
        .unwrap_or_else(|| panic!("找不到按鈕：{label}"));
    duplicate_frame(
        ctx,
        state,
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
    duplicate_frame(
        ctx,
        state,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    )
    .1
}

#[test]
fn large_view_hides_list_switches_pair_and_preserves_selection_on_return() {
    let ctx = egui::Context::default();
    let dir = tempfile::tempdir().unwrap();
    let mut state = DuplicateFinderState::default();
    state.open_with_dir(Some(dir.path().to_path_buf()));
    let paths = [dir.path().join("base.png"), dir.path().join("compare.png")];
    state.groups = vec![DuplicateGroupUi {
        id: 22,
        max_distance: 10,
        is_expanded: true,
        items: paths
            .iter()
            .enumerate()
            .map(|(index, path)| DuplicateItemUi {
                path: path.clone(),
                size_bytes: 100,
                dimensions: Some((100, 100)),
                selected_for_delete: index == 1,
            })
            .collect(),
    }];
    state.active_group_idx = Some(0);
    state.active_item_idx = Some(1);
    assert_eq!(
        click_duplicate_button(&ctx, &mut state, "🖥 大圖檢視（暫時收起清單）"),
        Some(paths[0].clone())
    );
    assert!(state.viewing_large);
    let (output, _) = duplicate_frame(&ctx, &mut state, vec![]);
    assert!(output.shapes.iter().all(|shape| {
        label_position(&shape.shape, "🖥 大圖檢視（暫時收起清單）").is_none()
    }));
    assert_eq!(
        click_duplicate_button(&ctx, &mut state, "開啟比對圖"),
        Some(paths[1].clone())
    );
    assert_eq!(
        click_duplicate_button(&ctx, &mut state, "開啟基準圖"),
        Some(paths[0].clone())
    );
    assert_eq!(
        click_duplicate_button(&ctx, &mut state, "返回查重清單"),
        None
    );
    assert!(!state.viewing_large);
    assert!(state.is_open);
    assert_eq!(state.active_group_idx, Some(0));
    assert_eq!(state.active_item_idx, Some(1));
    assert_eq!(state.groups[0].id, 22);
    assert!(state.groups[0].items[1].selected_for_delete);
    assert_eq!(state.target_dir.as_deref(), Some(dir.path()));
    state.viewing_large = true;
    state.close();
    assert!(!state.viewing_large);
    state.open_with_dir(None);
    assert!(!state.viewing_large);
}

#[test]
fn scan_delivers_metadata_failures_and_isolates_replaced_scan() {
    use app_ui::panels::duplicate_dialog::ScanStatus;
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.png");
    ImageBuffer::from_pixel(8, 8, Rgba([100u8, 50, 50, 255]))
        .save(&good)
        .unwrap();
    fs::copy(&good, dir.path().join("copy.png")).unwrap();
    fs::write(dir.path().join("bad.png"), b"invalid").unwrap();
    let mut state = DuplicateFinderState::default();
    state.target_dir = Some(dir.path().to_path_buf());
    state.mode = DuplicateMode::SimilarPhash;
    state.start_scan();
    let start = Instant::now();
    loop {
        state.update_progress();
        if matches!(state.status, ScanStatus::Completed { .. }) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(
        state.status,
        ScanStatus::Completed {
            total_scanned: 3,
            succeeded: 2,
            failed: 1
        }
    ));
    assert_eq!(state.groups.len(), 1);
    assert!(
        state.groups[0]
            .items
            .iter()
            .all(|item| item.dimensions == Some((8, 8)) && item.size_bytes > 0)
    );
    state.start_scan();
    let empty = tempfile::tempdir().unwrap();
    state.target_dir = Some(empty.path().to_path_buf());
    state.start_scan();
    let start = Instant::now();
    loop {
        state.update_progress();
        if matches!(
            state.status,
            ScanStatus::Completed {
                total_scanned: 0,
                ..
            }
        ) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(state.groups.is_empty());
}

#[test]
fn smart_selection_keeps_unknown_sizes_and_a_valid_representative() {
    let mut state = DuplicateFinderState::default();
    let item = |dimensions, size_bytes| DuplicateItemUi {
        path: "test.png".into(),
        dimensions,
        size_bytes,
        selected_for_delete: true,
    };
    state.groups = vec![DuplicateGroupUi {
        id: 1,
        max_distance: 0,
        is_expanded: true,
        items: vec![
            item(None, u64::MAX),
            item(Some((32, 32)), 10),
            item(Some((64, 64)), 1),
            item(Some((0, 100)), u64::MAX),
        ],
    }];
    state.mark_all_duplicates_keep_highest_resolution();
    let selected: Vec<_> = state.groups[0]
        .items
        .iter()
        .map(|i| i.selected_for_delete)
        .collect();
    assert_eq!(selected, vec![false, true, false, false]);
    state.groups[0].items = vec![item(None, 100), item(Some((0, 0)), 200)];
    state.mark_all_duplicates_keep_highest_resolution();
    assert!(state.groups[0].items.iter().all(|i| !i.selected_for_delete));
}

#[test]
fn test_duplicate_finder_state_selection_and_deletion() {
    let isolated_dir = tempfile::tempdir().unwrap();
    let temp_dir = isolated_dir.path().to_path_buf();

    let path_a1 = temp_dir.join("dup_a1.png");
    let path_a2 = temp_dir.join("dup_a2.png");
    let path_a3 = temp_dir.join("dup_a3.png");

    // 建立測試圖片
    let img_small = ImageBuffer::from_pixel(32, 32, Rgba([200u8, 50u8, 50u8, 255u8]));
    let img_large = ImageBuffer::from_pixel(64, 64, Rgba([200u8, 50u8, 50u8, 255u8]));

    img_small.save(&path_a1).unwrap();
    img_small.save(&path_a2).unwrap();
    img_large.save(&path_a3).unwrap();

    let mut state = DuplicateFinderState::default();
    state.open_with_dir(Some(temp_dir.clone()));
    assert_eq!(state.target_dir, Some(temp_dir.clone()));

    // 模擬已載入之重複分群資料
    let item1 = DuplicateItemUi {
        path: path_a1.clone(),
        size_bytes: fs::metadata(&path_a1).unwrap().len(),
        dimensions: Some((32, 32)),
        selected_for_delete: false,
    };
    let item2 = DuplicateItemUi {
        path: path_a2.clone(),
        size_bytes: fs::metadata(&path_a2).unwrap().len(),
        dimensions: Some((32, 32)),
        selected_for_delete: false,
    };
    let item3 = DuplicateItemUi {
        path: path_a3.clone(),
        size_bytes: fs::metadata(&path_a3).unwrap().len(),
        dimensions: Some((64, 64)),
        selected_for_delete: false,
    };

    state.groups = vec![DuplicateGroupUi {
        id: 1,
        max_distance: 0,
        is_expanded: true,
        items: vec![item1, item2, item3],
    }];

    // 1. 測試「保留每組第一張」
    state.mark_all_duplicates_except_first();
    assert!(!state.groups[0].items[0].selected_for_delete);
    assert!(state.groups[0].items[1].selected_for_delete);
    assert!(state.groups[0].items[2].selected_for_delete);
    let (count, _) = state.selected_delete_stats();
    assert_eq!(count, 2);

    // 2. 測試「保留最高解析度 (item3: 64x64)」
    state.mark_all_duplicates_keep_highest_resolution();
    assert!(state.groups[0].items[0].selected_for_delete);
    assert!(state.groups[0].items[1].selected_for_delete);
    assert!(!state.groups[0].items[2].selected_for_delete);

    // 3. 測試「全部取消勾選」
    state.uncheck_all();
    let (count, _) = state.selected_delete_stats();
    assert_eq!(count, 0);

    // 4. 測試安全移至系統資源回收桶
    state.groups[0].items[1].selected_for_delete = true; // 僅刪除 a2
    state.execute_safe_delete();

    // 驗證 a2 在原目錄已被移除 (移至回收桶)
    assert!(!path_a2.exists());
    // a1 與 a3 仍然完好
    assert!(path_a1.exists());
    assert!(path_a3.exists());

    // 驗證群組中剩下 a1 與 a3
    assert_eq!(state.groups.len(), 1);
    assert_eq!(state.groups[0].items.len(), 2);
    assert_eq!(state.groups[0].items[0].path, path_a1);
    assert_eq!(state.groups[0].items[1].path, path_a3);

    // 清理殘留測試檔案
    let _ = fs::remove_file(path_a1);
    let _ = fs::remove_file(path_a3);
    let _ = fs::remove_dir(temp_dir);
}

/// 收集所有文字與外框的可見水平範圍（含巢狀圖形），供版面越界檢查。
fn collect_bounds(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
    match shape {
        egui::Shape::Text(text) if !text.galley.text().trim().is_empty() => {
            out.push((text.galley.text().to_owned(), text.visual_bounding_rect()));
        }
        egui::Shape::Rect(rect) if rect.blur_width == 0.0 && rect.rect.is_positive() => {
            out.push(("外框".to_owned(), rect.rect));
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_bounds(shape, out)),
        _ => {}
    }
}

#[test]
fn long_paths_and_names_keep_dialog_stable_and_inside_screen() {
    let root =
        r"C:\不存在的測試目錄\temp\data\AiDraw\AIP\20261120\一個相當長的中文資料夾名稱用來撐開版面";
    let name = "_ebacf6ab-ef01-4de6-a5a4-323da034c71b-ebacf6ab-ef01-4de6-a5a4-323da034c71b.jpg";
    for mode in [DuplicateMode::ExactMd5, DuplicateMode::SimilarPhash] {
        for size in [
            egui::vec2(800.0, 600.0),
            egui::vec2(1278.0, 674.0),
            egui::vec2(1534.0, 809.0),
            egui::vec2(1917.0, 1011.0),
        ] {
            let ctx = egui::Context::default();
            app_ui::theme::setup_custom_fonts(&ctx);
            app_ui::theme::apply_theme(&ctx);
            let mut state = DuplicateFinderState::default();
            state.open_with_dir(Some(root.into()));
            state.mode = mode;
            state.delete_status_msg = Some((format!("無法移動 {root}\\{name}"), false));
            state.groups = (0..12)
                .map(|id| DuplicateGroupUi {
                    id,
                    max_distance: 0,
                    is_expanded: true,
                    items: ["中秋", "備份"]
                        .iter()
                        .map(|dir| DuplicateItemUi {
                            path: std::path::Path::new(root).join(dir).join(name),
                            size_bytes: 174_254,
                            dimensions: Some((1024, 1024)),
                            selected_for_delete: true,
                        })
                        .collect(),
                })
                .collect();
            state.active_group_idx = Some(0);
            state.active_item_idx = Some(1);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let mut rects = Vec::new();
            for frame in 0..40 {
                let output = ctx.run_test_pass(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| {
                        app_ui::panels::duplicate_dialog::DuplicateFinderDialog::show(
                            ctx, &mut state,
                        );
                    },
                );
                // 首幀僅計算尺寸，尚無視窗範圍。
                let Some(window) = ctx.memory(|memory| {
                    memory
                        .areas()
                        .visible_layer_ids()
                        .into_iter()
                        .filter(|layer| layer.order == egui::Order::Middle)
                        .find_map(|layer| memory.area_rect(layer.id))
                }) else {
                    assert!(frame < 3, "找不到查重視窗");
                    continue;
                };
                rects.push(window);
                if frame == 39 {
                    assert!(
                        screen.contains_rect(window),
                        "{size:?} 視窗超出畫面：{window:?}"
                    );
                    let mut bounds = Vec::new();
                    for shape in &output.shapes {
                        collect_bounds(&shape.shape, &mut bounds);
                    }
                    for (label, rect) in bounds {
                        assert!(
                            rect.left() >= window.left() - 2.0
                                && rect.right() <= window.right() + 2.0,
                            "{size:?}「{label}」超出視窗：{rect:?}，視窗 {window:?}"
                        );
                    }
                }
            }
            let (early, last) = (rects[5], rects[rects.len() - 1]);
            assert!(
                (early.size() - last.size()).length() < 1.0,
                "{size:?} 視窗逐幀變大：{early:?} → {last:?}"
            );
        }
    }
}
