//! 按住圖片（或 `\\` 鍵）暫時顯示原圖，放開即恢復；只影響畫面，不改變編輯內容。

use crate::app::ImageViewerApp;
use image::RgbaImage;
use std::sync::Arc;

/// 按住超過此秒數才切換，避免干擾拖曳與雙擊。
const HOLD_SECONDS: f64 = 0.2;
/// 單圖畫布的互動識別；與 `CanvasView` 共用。
pub(crate) const SINGLE_CANVAS_ID: &str = "single_canvas_viewport";

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Press {
    #[default]
    Idle,
    /// 已按下但尚未判定，記錄起始時間。
    Waiting(f64),
    /// 已判定為拖曳，放開前不再切換。
    Dragging,
    Holding,
}

#[derive(Debug, Clone, Copy)]
struct PeekInput {
    down: bool,
    moved: bool,
    key: bool,
    now: f64,
}

#[derive(Debug, Default)]
pub(crate) struct OriginalPeek {
    press: Press,
    key: bool,
    /// 按住期間及放開的那一幀，畫布不處理平移與雙擊。
    lock_view: bool,
}

impl OriginalPeek {
    /// 更新狀態；回傳尚需等待的秒數，供安排下一次重繪。
    fn update(&mut self, input: PeekInput) -> Option<f64> {
        let was_holding = self.press == Press::Holding;
        self.key = input.key;
        self.press = match self.press {
            _ if !input.down => Press::Idle,
            Press::Idle | Press::Waiting(_) if input.moved => Press::Dragging,
            Press::Idle => Press::Waiting(input.now),
            Press::Waiting(start) if input.now - start >= HOLD_SECONDS => Press::Holding,
            other => other,
        };
        self.lock_view = was_holding || self.press == Press::Holding;
        match self.press {
            Press::Waiting(start) => Some((HOLD_SECONDS - (input.now - start)).max(0.0)),
            _ => None,
        }
    }

    pub(crate) fn is_showing(&self) -> bool {
        self.key || self.press == Press::Holding
    }

    /// 按下當下就開始準備紋理，判定完成時通常已可顯示。
    fn wants_texture(&self) -> bool {
        self.is_showing() || matches!(self.press, Press::Waiting(_))
    }

    pub(crate) fn locks_view(&self) -> bool {
        self.lock_view
    }
}

/// 可供對照的底圖與畫面標籤。
pub(crate) struct PeekBase {
    pub image: Arc<RgbaImage>,
    pub label: &'static str,
}

impl ImageViewerApp {
    /// 與目前畫面不同、且像素位置一一對應的對照圖；沒有差異時為 `None`。
    pub(crate) fn peek_base(&self) -> Option<PeekBase> {
        if self.comparison.is_active || self.photo_browser.grid_open || self.geometry.is_some() {
            return None;
        }
        let session = self.session.as_ref()?;
        let active = session.active_image();
        let (image, label) = if session.keeps_original_layout() {
            (session.original_image(), "原圖")
        } else {
            (session.committed_image(), "上次套用的結果")
        };
        let differs = self.proxy_preview.is_some() || !Arc::ptr_eq(&image, &active);
        (differs && image.dimensions() == active.dimensions()).then_some(PeekBase { image, label })
    }

    /// 依滑鼠與按鍵更新對照狀態；必須在同步紋理之前呼叫。
    pub(crate) fn update_original_peek(&mut self, ctx: &egui::Context) {
        if self.peek_base().is_none() {
            // 仍按住滑鼠時保留鎖定，避免對照圖消失的瞬間誤觸平移或雙擊。
            let pressed = ctx.input(|input| input.pointer.primary_down());
            if !(pressed && self.original_peek.lock_view) {
                self.original_peek = OriginalPeek::default();
            } else {
                self.original_peek.key = false;
            }
            return;
        }
        let on_canvas = ctx
            .read_response(egui::Id::unique(SINGLE_CANVAS_ID))
            .is_some_and(|response| response.is_pointer_button_down_on());
        let key_allowed = !self.shortcuts_blocked(ctx);
        // 與 egui 判定拖曳的距離一致。
        let drag_distance = ctx.options(|options| options.input_options.max_click_dist);
        let input = ctx.input(|input| PeekInput {
            down: on_canvas && input.pointer.primary_down(),
            moved: input
                .pointer
                .press_origin()
                .zip(input.pointer.interact_pos())
                .is_some_and(|(origin, pos)| origin.distance(pos) > drag_distance),
            key: key_allowed && input.modifiers.is_none() && input.key_down(egui::Key::Backslash),
            now: input.time,
        });
        if let Some(wait) = self.original_peek.update(input) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    /// 需要時準備對照圖紋理；沿用雙圖比對左側的顯示工作。
    pub(crate) fn sync_peek_texture(&mut self, ctx: &egui::Context) {
        if !self.original_peek.wants_texture() {
            return;
        }
        if let Some(base) = self.peek_base() {
            self.original_display.sync_view(
                ctx,
                base.image,
                &mut self.original_texture,
                "original_viewport_image",
                &self.viewport,
                SINGLE_CANVAS_ID,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RunTestPass;
    use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
    use viewer_state::EditingSession;

    /// 以完整主畫面流程驅動，直接檢查畫布實際繪製的紋理。
    struct Harness {
        ctx: egui::Context,
        app: ImageViewerApp,
        time: f64,
    }

    /// 單圖畫布內、避開空白處的位置（視窗 800×600，側欄關閉）。
    const CENTER: Pos2 = pos2(400.0, 280.0);

    impl Harness {
        fn new(edit: impl FnOnce(&mut EditingSession)) -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx);
            let mut session = EditingSession::new(
                RgbaImage::from_pixel(64, 48, image::Rgba([90, 90, 90, 255])),
                None,
            );
            edit(&mut session);
            let mut app = ImageViewerApp::default();
            app.session = Some(session);
            app.show_side_panel = false;
            let mut harness = Self {
                ctx,
                app,
                time: 0.0,
            };
            for _ in 0..4 {
                harness.frame(0.02, vec![]);
            }
            harness.wait(|h| h.app.texture.is_some());
            harness
        }

        fn frame(&mut self, elapsed: f64, events: Vec<Event>) -> egui::FullOutput {
            self.time += elapsed;
            let (app, mut frame) = (&mut self.app, eframe::Frame::_new_kittest());
            self.ctx.run_test_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                },
                |ctx| ctx.root_ui(|ui| eframe::App::ui(app, ui, &mut frame)),
            )
        }

        fn wait(&mut self, ready: impl Fn(&Self) -> bool) {
            let start = std::time::Instant::now();
            while !ready(self) {
                assert!(start.elapsed().as_secs() < 5, "等待背景紋理逾時");
                std::thread::sleep(std::time::Duration::from_millis(2));
                self.frame(0.0, vec![]);
            }
        }

        fn button(&mut self, elapsed: f64, pos: Pos2, pressed: bool) {
            self.frame(
                elapsed,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }

        fn key(&mut self, pressed: bool) {
            self.frame(
                0.02,
                vec![Event::Key {
                    key: Key::Backslash,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }

        /// 目前畫面是否畫出對照圖，並核對標籤一致。
        fn shows(&mut self, label: &str) -> bool {
            fn visit(shape: &egui::Shape, found: &mut dyn FnMut(&egui::Shape)) {
                match shape {
                    egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| visit(s, found)),
                    other => found(other),
                }
            }
            let output = self.frame(0.0, vec![]);
            let original = self.app.original_texture.as_ref().map(|t| t.id());
            let active = self.app.texture.as_ref().map(|t| t.id());
            let (mut base, mut edited, mut labelled) = (false, false, false);
            for shape in &output.shapes {
                visit(&shape.shape, &mut |shape| match shape {
                    egui::Shape::Mesh(mesh) => {
                        base |= Some(mesh.texture_id) == original;
                        edited |= Some(mesh.texture_id) == active;
                    }
                    egui::Shape::Text(text) => labelled |= text.galley.text() == label,
                    _ => {}
                });
            }
            assert_ne!(base, edited, "畫布必須只畫其中一張");
            assert_eq!(base, labelled, "標籤必須與畫面一致");
            base
        }

        fn view(&self) -> (f32, (f32, f32), bool) {
            let view = &self.app.viewport;
            (view.zoom, view.pan, view.auto_fit)
        }
    }

    fn brighten(session: &mut EditingSession) {
        session.update_preview(core_image::AdjustmentParams {
            brightness: 1.5,
            ..Default::default()
        });
    }

    #[test]
    fn 按住顯示原圖且放開恢復不改變視圖與編輯() {
        let mut h = Harness::new(brighten);
        let (view, edited) = (h.view(), h.app.session.as_ref().unwrap().active_image());
        h.button(0.02, CENTER, true);
        assert!(!h.shows("原圖"), "未滿 0.2 秒不可切換");
        h.frame(0.25, vec![]);
        h.wait(|h| h.app.original_texture.is_some());
        assert!(h.shows("原圖"));
        // 超過 egui 的 0.8 秒點擊上限並大幅移動，仍不可平移或取消符合視窗。
        h.frame(1.0, vec![Event::PointerMoved(CENTER + vec2(60.0, 30.0))]);
        assert!(h.shows("原圖"));
        assert_eq!(h.view(), view);
        h.button(0.02, CENTER, false);
        assert!(!h.shows("原圖"));
        assert_eq!(h.view(), view);
        let session = h.app.session.as_ref().unwrap();
        assert!(Arc::ptr_eq(&session.active_image(), &edited));
        assert!(session.has_active_preview() && !session.can_undo());
    }

    #[test]
    fn 拖曳仍平移且雙擊仍縮放() {
        let mut h = Harness::new(brighten);
        h.button(0.02, CENTER, true);
        h.frame(0.05, vec![Event::PointerMoved(CENTER + vec2(40.0, 0.0))]);
        h.frame(0.5, vec![Event::PointerMoved(CENTER + vec2(50.0, 0.0))]);
        assert!(!h.shows("原圖"), "拖曳中停頓也不可切換");
        assert!(h.app.viewport.pan.0 > 30.0 && !h.app.viewport.auto_fit);
        h.button(0.02, CENTER, false);

        let mut h = Harness::new(brighten);
        assert!(h.app.viewport.auto_fit);
        for pressed in [true, false, true, false] {
            h.button(0.05, CENTER, pressed);
        }
        assert!(!h.app.viewport.auto_fit, "雙擊必須切到原始尺寸");
    }

    #[test]
    fn 連續兩次按住不會誤判為雙擊() {
        let mut h = Harness::new(brighten);
        let view = h.view();
        for _ in 0..2 {
            h.button(0.02, CENTER, true);
            h.frame(0.21, vec![]);
            h.button(0.01, CENTER, false);
        }
        assert_eq!(h.view(), view);
    }

    #[test]
    fn 按鍵按住顯示原圖且開啟對話框時無效() {
        let mut h = Harness::new(brighten);
        h.key(true);
        h.wait(|h| h.app.original_texture.is_some());
        assert!(h.shows("原圖"));
        h.key(false);
        assert!(!h.shows("原圖"));
        h.app.browsing.help = true;
        h.key(true);
        assert!(!h.app.original_peek.is_showing());
    }

    #[test]
    fn 已套用調色後仍可對照開啟時的原圖() {
        let mut h = Harness::new(|session| {
            brighten(session);
            assert!(session.apply_adjustments());
        });
        h.key(true);
        h.wait(|h| h.app.original_texture.is_some());
        assert!(h.shows("原圖"));
    }

    #[test]
    fn 改變尺寸後改與上次套用結果對照() {
        let resized = Arc::new(RgbaImage::new(40, 40));
        let geometry = |session: &mut EditingSession| {
            session.set_geometry_preview(Arc::new(RgbaImage::new(40, 40)));
            assert!(session.apply_geometry_preview("裁切"));
        };
        // 裁切後沒有其他調整時沒有可對照的內容。
        assert!(Harness::new(geometry).app.peek_base().is_none());
        let mut h = Harness::new(|session| {
            geometry(session);
            brighten(session);
        });
        let base = h.app.peek_base().unwrap();
        assert_eq!(base.image.dimensions(), resized.dimensions());
        h.key(true);
        h.wait(|h| h.app.original_texture.is_some());
        assert!(h.shows("上次套用的結果"));
    }

    #[test]
    fn 沒有編輯時長按維持原本行為() {
        let mut h = Harness::new(|_| {});
        h.button(0.02, CENTER, true);
        h.frame(0.5, vec![]);
        assert!(!h.shows("原圖"));
        assert!(!h.app.original_peek.locks_view());
        assert!(h.app.original_texture.is_none(), "沒有差異時不可占用紋理");
    }
}
