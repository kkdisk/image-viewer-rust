//! 測試輔助：egui 0.37 起面板只能掛在 [`egui::Ui`] 上。
//!
//! 測試以 [`egui::Context::run_pass`] 驅動一幀時，透過 [`egui::Context::root_ui`] 取得 root `Ui`
//! 再顯示面板，行為等同 0.29 的 `Panel::show(ctx, …)`。正式程式由 `eframe::App::ui` 直接傳入 root `Ui`。

/// 以 [`egui::Context::run_pass`] 驅動一幀並捨棄紋理變更（僅供測試）。
///
/// egui 0.37 的除錯建置會在 `TexturesDelta` 未被套用就丟棄時觸發斷言；
/// 測試沒有繪圖後端可套用，故於回傳前清空，其餘輸出（圖形、平台輸出）照常保留。
#[doc(hidden)]
pub trait RunTestPass {
    fn run_test_pass(
        &self,
        new_input: egui::RawInput,
        run_pass: impl FnMut(&egui::Context),
    ) -> egui::FullOutput;
}

impl RunTestPass for egui::Context {
    fn run_test_pass(
        &self,
        new_input: egui::RawInput,
        run_pass: impl FnMut(&egui::Context),
    ) -> egui::FullOutput {
        let mut output = self.run_pass(new_input, run_pass);
        output.textures_delta.clear();
        output
    }
}

/// 在 root `Ui` 上顯示面板（僅供測試）。
#[doc(hidden)]
pub trait ShowInRoot: Sized {
    fn show_root<R>(
        self,
        ctx: &egui::Context,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R>;
}

impl ShowInRoot for egui::CentralPanel {
    fn show_root<R>(
        self,
        ctx: &egui::Context,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        ctx.root_ui(|ui| self.show(ui, add_contents))
    }
}

impl ShowInRoot for egui::Panel {
    fn show_root<R>(
        self,
        ctx: &egui::Context,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        ctx.root_ui(|ui| self.show(ui, add_contents))
    }
}
