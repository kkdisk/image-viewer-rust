//! eframe::App 主桌面應用邏輯

use core_image::AdjustmentParams;
use egui::{CentralPanel, Key, TextureHandle};
use std::path::PathBuf;
use std::sync::Arc;
use viewer_state::{EditingSession, ViewportState};

use crate::canvas::{
    CanvasState, CanvasView, ComparisonAction, ComparisonConfig, ComparisonSource,
};
use crate::debounce_queue::AdjustmentDebouncer;
use crate::panels::{
    AboutDialog, DuplicateFinderDialog, DuplicateFinderState, FilmstripPanel, MenuBar, StatusBar,
};
use crate::playlist::ImagePlaylist;
use crate::theme::apply_theme;
use crate::thumbnail_loader::ThumbnailManager;

/// 主圖片瀏覽與編輯桌面應用狀態
pub struct ImageViewerApp {
    pub(crate) image_clipboard: crate::image_clipboard::ImageClipboard,
    pub(crate) photo_browser: crate::photo_browser::PhotoBrowser,
    /// 缺少系統解碼元件時顯示安裝指引的編碼
    pub(crate) codec_help: Option<core_image::heif::Codec>,
    /// 測試用另存對話框替身（原生對話框無法於自動化測試中操作）
    #[cfg(test)]
    pub(crate) test_save_dialog: TestSaveDialog,
    pub(crate) presets: crate::toning_presets::PresetState,
    pub(crate) geometry: Option<crate::geometry_editor::GeometryDraft>,
    pub(crate) export: crate::export_dialog::ExportState,
    pub file_actions: crate::file_actions::FileActions,
    pub slideshow: crate::slideshow::Slideshow,
    pub convenience: crate::convenience::ConvenienceState,
    pub browsing: crate::browsing::BrowsingState,
    pub(crate) animated_source: bool,
    pub(crate) animation_save: Option<crate::animation_save::AnimationSave>,
    pub(crate) leave_guard: crate::navigation_guard::LeaveGuard,
    pub(crate) document_io: crate::document_io::DocumentIo,
    pub(crate) preferences: crate::preferences::PreferenceState,
    pub white_balance_open: bool,
    pub fine_tune_open: bool,
    /// 圖片編輯 Session
    pub session: Option<EditingSession>,
    /// 視口縮放與平移狀態
    pub viewport: ViewportState,
    /// 側邊調整欄開關
    pub show_side_panel: bool,
    /// 底部縮圖列開關
    pub show_filmstrip: bool,
    pub filmstrip_height: f32,
    /// 關於對話框顯示開關
    pub show_about_dialog: bool,
    /// 重複圖片檢查器狀態
    pub duplicate_finder_state: DuplicateFinderState,
    /// GPU 影像紋理快取
    pub texture: Option<TextureHandle>,
    /// 主圖背景顯示預覽，持有來源快照並核對裝置上限。
    active_display: crate::display_texture::DisplayTexture,
    /// 目錄圖片清單與巡迴導覽管理器
    pub playlist: ImagePlaylist,
    /// 非同步縮圖生成與快取管理器
    pub thumbnail_manager: ThumbnailManager,
    /// 縮圖總覽專用的高解析縮圖快取，與膠卷列分開以免互相擠出
    pub(crate) grid_thumbnails: ThumbnailManager,
    /// 側邊微調面板目前滑桿參數
    pub slider_params: AdjustmentParams,
    /// 像素微調防抖背景運算排程器
    pub debouncer: AdjustmentDebouncer,
    pub(crate) pending_adjustment: Option<u64>,
    /// 雙圖比對視圖配置
    pub comparison: ComparisonConfig,
    /// 雙圖比對時左側獨立視口（當未開啟同步時使用）
    pub left_viewport: ViewportState,
    /// 原始底圖 GPU 紋理（用於原圖比對）
    pub original_texture: Option<TextureHandle>,
    /// 原圖與參考圖各自隔離的背景顯示工作。
    original_display: crate::display_texture::DisplayTexture,
    reference_display: crate::display_texture::DisplayTexture,
    /// 外部參考圖 RGBA 快照
    pub reference_image: Option<Arc<image::RgbaImage>>,
    /// 外部參考圖 GPU 紋理
    pub reference_texture: Option<TextureHandle>,
    /// 受管理的壓縮檔瀏覽 Session
    pub archive_session: Option<core_archive::ManagedArchiveSession>,
    /// 待解密之壓縮檔路徑
    pub pending_archive_path: Option<PathBuf>,
    /// 壓縮檔解密密碼輸入緩衝
    pub archive_password_input: String,
    /// 密碼錯誤或解壓錯誤提示
    pub archive_password_error: Option<String>,
    /// 是否以明文顯示密碼
    pub archive_show_password: bool,
    /// 是否顯示密碼輸入彈出視窗
    pub show_password_dialog: bool,
    /// 壓縮檔非同步背景解壓縮排程器
    pub archive_loader: crate::archive_loader::ArchiveLoader,
    /// 最新發起之壓縮檔解壓請求 ID
    pub latest_archive_req_id: u64,
    /// 最後已由介面接收的背景請求，避免等待函式早於結果交付返回
    received_archive_req_id: u64,
    /// 全域通知訊息與產生時間戳記 (訊息, 產生時間)
    pub status_notification: Option<(String, std::time::Instant)>,
    /// 直方圖快取數據
    pub cached_histogram: Option<core_image::HistogramData>,
    /// 最近送往直方圖工作的影像，持有快照避免位址重用誤判
    last_histogram_image: Option<Arc<image::RgbaImage>>,
    histogram_loader: crate::histogram_loader::HistogramLoader,
    histogram_pending: bool,
    /// 直方圖顯示模式 (RGB 疊加、純 R、純 G、純 B、Luma)
    pub histogram_mode: crate::panels::HistogramMode,
    /// 熱門風格強度滑桿保留值（預設 80）。
    pub style_strength: u8,
    pub(crate) style_thumbnails: crate::style_thumbnails::StyleThumbnails,
    /// 是否啟用局部放大鏡 (快捷鍵 M)
    pub magnifier_enabled: bool,
    /// 局部放大鏡縮放倍率 (預設 4x，可切換 2x, 4x, 8x)
    pub magnifier_zoom: u32,
    /// 上一次已送出的視窗標題（未變更時不重複發送 OS 視窗標題指令）
    last_window_title: String,
    /// 是否已將 `egui::Context` 綁定至各背景工作器（事件驅動喚醒）
    repaint_bound: bool,
    /// 主圖與左側圖的不透明狀態快取（以 `Arc::ptr_eq` 命中，避免每幀重掃像素）
    opacity_cache: Option<(Arc<image::RgbaImage>, bool)>,
    left_opacity_cache: Option<(Arc<image::RgbaImage>, bool)>,
    /// 大圖滑桿互動拖曳期間的代理預覽（不寫入 `session.preview_image`）
    pub(crate) proxy_preview: Option<((u64, u64), AdjustmentParams, Arc<image::RgbaImage>)>,
    /// 代理預覽結束拖曳後是否尚需升級為全解析度結果
    pub(crate) needs_full_res_upgrade: bool,
}

impl Default for ImageViewerApp {
    fn default() -> Self {
        Self {
            image_clipboard: Default::default(),
            photo_browser: Default::default(),
            codec_help: None,
            #[cfg(test)]
            test_save_dialog: TestSaveDialog::default(),
            presets: Default::default(),
            geometry: None,
            export: Default::default(),
            file_actions: Default::default(),
            slideshow: Default::default(),
            convenience: Default::default(),
            browsing: Default::default(),
            animated_source: false,
            animation_save: None,
            leave_guard: crate::navigation_guard::LeaveGuard::default(),
            document_io: crate::document_io::DocumentIo::default(),
            preferences: crate::preferences::PreferenceState::default(),
            white_balance_open: true,
            fine_tune_open: true,
            session: None,
            viewport: ViewportState::new(),
            show_side_panel: true,
            show_filmstrip: true,
            filmstrip_height: 110.0,
            show_about_dialog: false,
            duplicate_finder_state: DuplicateFinderState::default(),
            texture: None,
            active_display: Default::default(),
            playlist: ImagePlaylist::new(),
            thumbnail_manager: ThumbnailManager::new(),
            grid_thumbnails: ThumbnailManager::for_grid(),
            slider_params: AdjustmentParams::default(),
            debouncer: AdjustmentDebouncer::new(),
            pending_adjustment: None,
            comparison: ComparisonConfig::default(),
            left_viewport: ViewportState::new(),
            original_texture: None,
            original_display: Default::default(),
            reference_display: Default::default(),
            reference_image: None,
            reference_texture: None,
            archive_session: None,
            pending_archive_path: None,
            archive_password_input: String::new(),
            archive_password_error: None,
            archive_show_password: false,
            show_password_dialog: false,
            archive_loader: crate::archive_loader::ArchiveLoader::new(),
            latest_archive_req_id: 0,
            received_archive_req_id: 0,
            status_notification: None,
            cached_histogram: None,
            last_histogram_image: None,
            histogram_loader: crate::histogram_loader::HistogramLoader::default(),
            histogram_pending: false,
            histogram_mode: crate::panels::HistogramMode::default(),
            style_strength: core_image::filters::DEFAULT_STYLE_STRENGTH,
            style_thumbnails: Default::default(),
            magnifier_enabled: false,
            magnifier_zoom: 4,
            last_window_title: String::new(),
            repaint_bound: false,
            opacity_cache: None,
            left_opacity_cache: None,
            proxy_preview: None,
            needs_full_res_upgrade: false,
        }
    }
}

impl ImageViewerApp {
    fn bind_repaint_ctx(&mut self, ctx: &egui::Context) {
        if self.repaint_bound {
            return;
        }
        self.repaint_bound = true;
        self.active_display.bind_repaint_ctx(ctx);
        self.original_display.bind_repaint_ctx(ctx);
        self.reference_display.bind_repaint_ctx(ctx);
        self.debouncer.bind_repaint_ctx(ctx);
        self.thumbnail_manager.bind_repaint_ctx(ctx);
        self.grid_thumbnails.bind_repaint_ctx(ctx);
        self.histogram_loader.bind_repaint_ctx(ctx);
        self.style_thumbnails.bind_repaint_ctx(ctx);
        self.document_io.bind_repaint_ctx(ctx);
        self.photo_browser.index.bind_repaint_ctx(ctx);
    }

    fn is_image_opaque_cached(
        cache: &mut Option<(Arc<image::RgbaImage>, bool)>,
        image: &Arc<image::RgbaImage>,
    ) -> bool {
        use rayon::prelude::*;
        if let Some((cached, opaque)) = cache
            && Arc::ptr_eq(cached, image)
        {
            return *opaque;
        }
        let opaque = image.as_raw().par_chunks_exact(4).all(|p| p[3] == 255);
        *cache = Some((Arc::clone(image), opaque));
        opaque
    }
    pub(crate) fn is_preview_pending(&self) -> bool {
        self.pending_adjustment.is_some()
            || self.needs_full_res_upgrade
            || self.geometry.as_ref().is_some_and(|d| d.pending.is_some())
    }

    pub(crate) fn clear_proxy_preview(&mut self) {
        self.proxy_preview = None;
        self.needs_full_res_upgrade = false;
    }
    /// 建立應用實例
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // 套用自訂現代暗色主題與微軟正黑體字型
        apply_theme(&cc.egui_ctx);
        crate::theme::apply_windows_dark_titlebar(cc);
        let mut app = Self::default();
        app.bind_repaint_ctx(&cc.egui_ctx);
        app
    }

    /// 開啟指定路徑之影像或壓縮檔（.zip / .7z）
    pub fn open_file_path(&mut self, path: PathBuf) -> Result<(), String> {
        if self.is_document_busy() {
            return Err("儲存進行中，請稍候再開啟檔案".into());
        }
        if self.has_pending_leave() {
            return Ok(());
        }
        self.open_image_path(path)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn start_archive_path(&mut self, path: PathBuf) {
        self.cancel_archive_loading();
        self.latest_archive_req_id = self.archive_loader.load_archive(path, None);
    }

    /// 使用指定密碼在背景解壓並開啟壓縮檔
    pub fn open_archive_with_password(
        &mut self,
        path: PathBuf,
        password: &str,
    ) -> Result<(), String> {
        self.cancel_archive_loading();
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("壓縮檔")
            .to_string();
        self.status_notification = Some((
            format!("正在背景解密 '{}'...", filename),
            std::time::Instant::now(),
        ));
        // 分發至背景執行緒解密
        self.latest_archive_req_id = self
            .archive_loader
            .load_archive(path, Some(password.to_string()));
        Ok(())
    }

    /// 套用已解壓完成之壓縮檔 Session 至播放清單與首張圖片檢視
    pub fn apply_archive_session(
        &mut self,
        session: core_archive::ManagedArchiveSession,
    ) -> Result<(), String> {
        if self.has_pending_leave() {
            return Ok(());
        }
        if self.has_unsaved_changes() {
            self.defer_leave(crate::navigation_guard::LeaveAction::Archive(session));
            return Ok(());
        }
        self.apply_archive_session_unchecked(session)
    }

    pub(crate) fn apply_archive_session_unchecked(
        &mut self,
        session: core_archive::ManagedArchiveSession,
    ) -> Result<(), String> {
        let first_img = session
            .image_paths
            .first()
            .cloned()
            .ok_or_else(|| "壓縮檔內未找到支援的圖片".to_string())?;

        self.cancel_archive_loading();
        self.enqueue_image(first_img, Some(session), false)
    }

    /// 輪詢背景壓縮檔解壓結果並更新應用狀態（回傳是否有狀態變更）
    pub fn poll_archive_loader(&mut self) -> bool {
        if let Some(archive_res) = self.archive_loader.poll() {
            self.received_archive_req_id = archive_res.request_id;
            if archive_res.request_id != self.latest_archive_req_id {
                return true;
            }
            match archive_res.result {
                Ok(session) => {
                    let count = session.image_paths.len();
                    if let Err(e) = self.apply_archive_session(session) {
                        self.status_notification = Some((
                            format!("載入解壓圖片失敗: {}", e),
                            std::time::Instant::now(),
                        ));
                    } else {
                        self.pending_archive_path = None;
                        self.show_password_dialog = false;
                        self.archive_password_error = None;
                        self.archive_password_input.clear();
                        self.status_notification = Some((
                            if self.has_pending_leave() {
                                "解壓完成，等待處理目前未儲存的變更".to_owned()
                            } else {
                                format!("已解壓載入壓縮檔 (共 {} 張圖片)", count)
                            },
                            std::time::Instant::now(),
                        ));
                    }
                }
                Err(core_archive::ArchiveError::PasswordRequired) => {
                    self.pending_archive_path = Some(archive_res.path);
                    self.show_password_dialog = true;
                    self.archive_password_error = None;
                    self.status_notification = Some((
                        "此壓縮檔受密碼保護，請輸入解鎖密碼".to_string(),
                        std::time::Instant::now(),
                    ));
                }
                Err(core_archive::ArchiveError::InvalidPassword) => {
                    self.pending_archive_path = Some(archive_res.path);
                    self.show_password_dialog = true;
                    self.archive_password_error =
                        Some("密碼錯誤或解密失敗，請檢查密碼".to_string());
                    self.status_notification = Some((
                        "密碼錯誤，請重新輸入解鎖密碼".to_string(),
                        std::time::Instant::now(),
                    ));
                }
                Err(e) => {
                    self.remove_recent(archive_res.path);
                    let msg = format!("無法開啟壓縮檔: {}", e);
                    self.archive_password_error = Some(msg.clone());
                    self.status_notification = Some((msg, std::time::Instant::now()));
                }
            }
            return true;
        }
        false
    }

    /// 等候當前背景解壓完成（供測試或精確同步使用，最多等待 timeout）
    pub fn wait_archive_loaded(&mut self, timeout: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            self.poll_archive_loader();
            self.poll_document_io();
            if self.received_archive_req_id >= self.latest_archive_req_id
                && !self.io_needs_repaint()
            {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    }

    /// 開啟指定路徑之影像，並視情況維護播放清單
    pub fn open_image_path(&mut self, path: PathBuf) -> Result<(), core_image::ImageError> {
        if self.file_actions.confirming_delete || self.is_document_busy() {
            return Err(core_image::ImageError::Io(std::io::Error::other(
                "圖片操作進行中，請先完成或取消確認",
            )));
        }
        self.stop_slideshow();
        let preserve_filter = self.playlist.files().contains(&path);
        if self.defer_leave(crate::navigation_guard::LeaveAction::Image(
            path.clone(),
            preserve_filter,
        )) {
            return Ok(());
        }
        self.open_image_path_unchecked(path)
    }

    pub(crate) fn open_image_path_unchecked(
        &mut self,
        path: PathBuf,
    ) -> Result<(), core_image::ImageError> {
        self.cancel_archive_loading();
        self.enqueue_image(path, None, false)
            .map_err(|error| core_image::ImageError::Io(std::io::Error::other(error)))
    }

    pub(crate) fn install_loaded_image(&mut self, loaded: crate::document_io::LoadedImage) {
        if loaded.reference {
            self.reference_image = Some(Arc::new(loaded.pixels));
            self.reference_texture = None;
            self.comparison.reference_path = Some(loaded.path);
            self.comparison.source = ComparisonSource::Reference;
            self.comparison.is_active = true;
            return;
        }
        self.convenience.info = loaded.info;
        self.animated_source = loaded.animated;
        if let Some(archive) = loaded.archive {
            self.archive_session = Some(archive);
        } else if !self
            .archive_session
            .as_ref()
            .is_some_and(|archive| archive.is_from_archive(&loaded.path))
        {
            self.archive_session = None;
        }
        let recent_path = self
            .archive_session
            .as_ref()
            .map_or(loaded.opened_path, |archive| archive.archive_path.clone());
        self.record_recent(recent_path);
        // 開圖期間日期索引或篩選可能已更新；同目錄切圖（playlist == None）或同世代清單直接沿用介面最新狀態。
        match loaded.playlist {
            None => {
                if loaded.preserve_date_filter
                    || self.session.as_ref().and_then(|s| s.source_path())
                        == Some(loaded.path.as_path())
                {
                    self.playlist.try_select_existing(&loaded.path);
                } else {
                    self.playlist.select_opened_file(&loaded.path);
                }
                self.playlist.ensure_sort(self.preferences.current.sort);
            }
            Some(mut playlist) => {
                if playlist.catalog_revision() == self.playlist.catalog_revision() {
                    std::mem::swap(&mut playlist, &mut self.playlist);
                    if loaded.preserve_date_filter
                        || self.session.as_ref().and_then(|s| s.source_path())
                            == Some(loaded.path.as_path())
                    {
                        playlist.try_select_existing(&loaded.path);
                    } else {
                        playlist.select_opened_file(&loaded.path);
                    }
                }
                playlist.ensure_sort(self.preferences.current.sort);
                self.playlist = playlist;
            }
        }
        self.debouncer.cancel_pending();
        self.pending_adjustment = None;
        self.clear_proxy_preview();
        let scope = self.playlist.cache_scope();
        self.thumbnail_manager.set_scope(scope.clone());
        self.grid_thumbnails.set_scope(scope);
        self.photo_browser.grid_open = false;
        self.session = Some(EditingSession::new(loaded.pixels, Some(loaded.path)));
        self.slider_params = AdjustmentParams::default();
        self.viewport.reset_fit_window();
        self.left_viewport = self.viewport;
        self.original_texture = None;
        self.original_display.clear();
        self.reference_texture = None;
        self.reference_image = None;
        self.comparison.reference_path = None;
        self.document_io.cancel_reference();
        self.status_notification = Some(("圖片已載入".into(), std::time::Instant::now()));
    }

    /// 新開檔、導覽或取消時讓所有舊背景結果失效
    pub fn cancel_archive_loading(&mut self) {
        self.document_io.cancel_main();
        self.latest_archive_req_id = 0;
        self.pending_archive_path = None;
        self.show_password_dialog = false;
        self.archive_password_input.clear();
        self.archive_password_error = None;
    }

    /// 彈出原生系統檔案選取對話框
    pub fn open_file_dialog(&mut self) {
        use core_image::formats::{READABLE_EXTENSIONS, filter_label};
        const ARCHIVES: &[&str] = &["zip", "7z"];
        let all: Vec<&str> = READABLE_EXTENSIONS
            .iter()
            .chain(ARCHIVES)
            .copied()
            .collect();
        let file = rfd::FileDialog::new()
            .add_filter(filter_label("支援的檔案", &all), &all)
            .add_filter(
                filter_label("圖片檔案", READABLE_EXTENSIONS),
                READABLE_EXTENSIONS,
            )
            .add_filter(filter_label("壓縮檔案", ARCHIVES), ARCHIVES)
            .add_filter("所有檔案 (*.*)", &["*"])
            .pick_file();

        if let Some(path) = file
            && let Err(e) = self.open_file_path(path)
        {
            self.status_notification = Some((e, std::time::Instant::now()));
        }
    }

    /// 開啟外部參考圖檔案對話框
    pub fn open_reference_image_dialog(&mut self) {
        use core_image::formats::{READABLE_EXTENSIONS, filter_label};
        let file = rfd::FileDialog::new()
            .add_filter(
                filter_label("圖片檔案", READABLE_EXTENSIONS),
                READABLE_EXTENSIONS,
            )
            .add_filter("所有檔案 (*.*)", &["*"])
            .pick_file();

        if let Some(path) = file {
            let _ = self.open_reference_image_path(path);
        }
    }

    pub fn open_reference_image_path(&mut self, path: PathBuf) -> Result<(), String> {
        self.enqueue_image(path, None, true)
    }

    /// 切換雙圖分割比對模式
    pub fn toggle_side_by_side(&mut self) {
        self.comparison.is_active = !self.comparison.is_active;
        if self.comparison.is_active && self.comparison.sync_viewport {
            self.left_viewport = self.viewport;
        }
    }

    /// 切換至上一張圖片
    pub fn navigate_prev(&mut self) {
        if !self.playlist.is_empty() {
            let index = self
                .document_io
                .intended_index(&self.playlist)
                .map(|i| (i + self.playlist.len() - 1) % self.playlist.len())
                .unwrap_or(0);
            self.navigate_to(index);
        }
    }

    /// 切換至下一張圖片
    pub fn navigate_next(&mut self) {
        if !self.playlist.is_empty() {
            let index = self
                .document_io
                .intended_index(&self.playlist)
                .map(|i| (i + 1) % self.playlist.len())
                .unwrap_or(0);
            self.navigate_to(index);
        }
    }

    /// 切換至指定索引之圖片
    pub fn navigate_to(&mut self, index: usize) {
        self.stop_slideshow();
        if let Some(path) = self.playlist.files().get(index).cloned()
            && let Err(error) = self.open_image_path(path)
        {
            self.status_notification = Some((error.to_string(), std::time::Instant::now()));
        }
    }

    /// 更新 GPU 影像紋理（主視口與雙圖左側視口）
    fn sync_texture(&mut self, ctx: &egui::Context) {
        let sampling = self.preferences.current.sampling;
        self.active_display.set_sampling(sampling);
        self.original_display.set_sampling(sampling);
        self.reference_display.set_sampling(sampling);
        if let Some(session) = &self.session {
            let proxy_source = self
                .proxy_preview
                .as_ref()
                .filter(|(id, _, _)| *id == session.identity())
                .map(|(_, _, image)| Arc::clone(image));
            let active_source = proxy_source.unwrap_or_else(|| session.active_image());
            self.active_display.set_document(session.display_layout());
            self.active_display.sync_view(
                ctx,
                active_source,
                &mut self.texture,
                "active_viewport_image",
                &self.viewport,
                if self.comparison.is_active {
                    "right_canvas_viewport"
                } else {
                    "single_canvas_viewport"
                },
            );
            if self.comparison.is_active {
                match self.comparison.source {
                    ComparisonSource::Original => self.original_display.sync_view(
                        ctx,
                        session.original_image(),
                        &mut self.original_texture,
                        "original_viewport_image",
                        if self.comparison.sync_viewport {
                            &self.viewport
                        } else {
                            &self.left_viewport
                        },
                        "left_canvas_viewport",
                    ),
                    ComparisonSource::Reference => {
                        if let Some(image) = &self.reference_image {
                            self.reference_display.sync_view(
                                ctx,
                                Arc::clone(image),
                                &mut self.reference_texture,
                                "reference_viewport_image",
                                if self.comparison.sync_viewport {
                                    &self.viewport
                                } else {
                                    &self.left_viewport
                                },
                                "left_canvas_viewport",
                            );
                        } else {
                            self.reference_texture = None;
                            self.reference_display.clear();
                        }
                    }
                }
            }
        } else {
            self.texture = None;
            self.original_texture = None;
            self.active_display.clear();
            self.original_display.clear();
        }
    }

    /// 提交背景直方圖運算並接收符合目前影像的結果，不等待像素統計
    pub fn sync_histogram(&mut self) {
        if !self.show_side_panel || self.browsing.fullscreen {
            return;
        }
        if let Some(sess) = &self.session {
            let active = sess.active_image();
            if !self
                .last_histogram_image
                .as_ref()
                .is_some_and(|old| Arc::ptr_eq(old, &active))
            {
                self.histogram_loader.request(Arc::clone(&active));
                self.last_histogram_image = Some(Arc::clone(&active));
                self.histogram_pending = true;
            }
            while let Some(result) = self.histogram_loader.poll() {
                if Arc::ptr_eq(&result.image, &active) {
                    self.cached_histogram = Some(result.histogram);
                    self.histogram_pending = false;
                }
            }
        } else {
            self.cached_histogram = None;
            self.last_histogram_image = None;
            self.histogram_pending = false;
            while self.histogram_loader.poll().is_some() {}
        }
    }

    /// 依目前已提交底圖同步風格縮圖卡；側欄調整頁可見時才產生，身分不符立即清空。
    pub(crate) fn sync_style_thumbnails(&mut self, ctx: &egui::Context) {
        let visible = self.show_side_panel
            && !self.browsing.fullscreen
            && !self.convenience.info_tab
            && !self.photo_browser.grid_open
            && self.geometry.is_none();
        let current = self
            .session
            .as_ref()
            .map(|s| (s.identity(), s.committed_image()));
        self.style_thumbnails.sync(ctx, current, visible);
        if visible && self.style_thumbnails.is_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// 僅在背景預覽完成後套用，並同步重設介面參數。
    pub fn apply_current_adjustments(&mut self) -> bool {
        if self.geometry.is_some() {
            return false;
        }
        if self.is_document_busy() {
            return false;
        }
        if self.pending_adjustment.is_some() || self.debouncer.is_computing() {
            return false;
        }
        if self.needs_full_res_upgrade {
            return false;
        }
        let applied = self
            .session
            .as_mut()
            .is_some_and(|session| session.apply_adjustments());
        if applied {
            self.slider_params = AdjustmentParams::default();
            self.clear_proxy_preview();
            self.debouncer.cancel_pending();
        }
        applied
    }

    /// 復原上一動作
    pub fn undo(&mut self) {
        if self.geometry.is_some() {
            return;
        }
        if self.is_document_busy() {
            return;
        }
        self.debouncer.cancel_pending();
        self.pending_adjustment = None;
        self.clear_proxy_preview();
        if let Some(session) = &mut self.session
            && session.undo()
        {
            self.slider_params = AdjustmentParams::default();
        }
    }

    /// 重做下一動作
    pub fn redo(&mut self) {
        if self.geometry.is_some() {
            return;
        }
        if self.is_document_busy() {
            return;
        }
        self.debouncer.cancel_pending();
        self.pending_adjustment = None;
        self.clear_proxy_preview();
        if let Some(session) = &mut self.session
            && session.redo()
        {
            self.slider_params = AdjustmentParams::default();
        }
    }

    /// 檢查目前開啟的圖片是否來自壓縮包暫存目錄
    pub fn is_current_image_from_archive(&self) -> bool {
        if let Some(session) = &self.session
            && let Some(path) = session.source_path()
        {
            return self
                .archive_session
                .as_ref()
                .map(|arc| arc.is_from_archive(path))
                .unwrap_or(false);
        }
        false
    }

    /// 提交原子寫檔；回傳是否已排程，實際成功由背景交付確認。
    pub fn save_image_to(&mut self, target_path: &std::path::Path) -> bool {
        if !self.can_save_committed_image() {
            return false;
        }
        if self
            .archive_session
            .as_ref()
            .is_some_and(|archive| archive.is_from_archive(target_path))
        {
            self.status_notification = Some((
                "壓縮檔內圖片必須另存至外部位置".into(),
                std::time::Instant::now(),
            ));
            return false;
        }
        if self.is_document_busy() || self.is_loading_image() {
            return false;
        }
        if core_image::formats::is_read_only_extension(target_path) {
            self.status_notification = Some((
                "HEIC／HEIF／AVIF 只能讀取，請另存為 JPEG、PNG 等格式".into(),
                std::time::Instant::now(),
            ));
            return false;
        }
        if (self.animated_source
            || target_path.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg")
            }))
            && let Some(session) = &self.session
        {
            self.animation_save = Some(crate::animation_save::AnimationSave {
                path: target_path.to_path_buf(),
                source: session.committed_image(),
            });
            return true;
        }
        self.enqueue_save(target_path.to_path_buf())
    }

    /// 原地原子儲存已提交之影像
    pub fn save_current_image(&mut self) -> bool {
        if !self.can_save_committed_image() {
            return false;
        }
        if self.is_current_image_from_archive() {
            // 若當前檔案來自壓縮包，嚴禁原地覆寫，強制導向另存新檔！
            return self.save_image_as_dialog();
        }

        if let Some(path) = self
            .session
            .as_ref()
            .and_then(|s| s.source_path())
            .map(|p| p.to_path_buf())
        {
            if core_image::formats::is_read_only_extension(&path) {
                // 唯讀來源不得覆寫原檔：改為另存，預設同名 JPEG。
                self.status_notification = Some((
                    "此格式無法覆寫原檔，請另存（預設為 JPEG）；原檔不會被修改".into(),
                    std::time::Instant::now(),
                ));
                let name = core_image::formats::read_only_save_name(&path);
                return self.save_image_as_dialog_named(Some(name));
            }
            self.save_image_to(&path)
        } else {
            self.save_image_as_dialog()
        }
    }

    /// 彈出原生對話框另存新檔
    pub fn save_image_as_dialog(&mut self) -> bool {
        self.save_image_as_dialog_named(None)
    }

    /// 另存新檔；可指定預設檔名。取消對話框回傳 `false`，不改變任何狀態。
    fn save_image_as_dialog_named(&mut self, default_name: Option<String>) -> bool {
        if !self.can_save_committed_image() {
            return false;
        }
        let directory = self
            .session
            .as_ref()
            .and_then(|session| session.source_path())
            .and_then(|source| source.parent())
            .map(std::path::Path::to_path_buf);
        match self.pick_save_target(directory, default_name) {
            Some(target_path) => self.save_image_to(&target_path),
            None => false,
        }
    }

    #[cfg(not(test))]
    fn pick_save_target(
        &mut self,
        directory: Option<PathBuf>,
        default_name: Option<String>,
    ) -> Option<PathBuf> {
        // 只列可寫格式；只能解碼的格式（如 HEIC）不得出現在另存選項。
        let mut dialog = core_image::formats::WRITABLE_FILTERS
            .iter()
            .fold(rfd::FileDialog::new(), |dialog, (name, extensions)| {
                dialog.add_filter(*name, extensions)
            });
        if let Some(directory) = directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = default_name {
            dialog = dialog.set_file_name(name);
        }
        dialog.save_file()
    }

    /// 測試以注入的回應取代原生對話框：記錄預設檔名，回傳預先指定的目標（`None` 代表取消）。
    #[cfg(test)]
    fn pick_save_target(
        &mut self,
        directory: Option<PathBuf>,
        default_name: Option<String>,
    ) -> Option<PathBuf> {
        self.test_save_dialog.requested = Some((directory, default_name));
        self.test_save_dialog.response.take()
    }

    fn can_save_committed_image(&mut self) -> bool {
        let preview = self
            .session
            .as_ref()
            .is_some_and(|s| s.has_active_preview())
            || !self.slider_params.is_identity();
        if preview {
            self.status_notification = Some((
                "請先套用或取消預覽，再儲存圖片".into(),
                std::time::Instant::now(),
            ));
        }
        self.session.is_some() && !preview
    }

    /// 處理鍵盤快捷鍵
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use crate::browsing::Action;
        if self.has_pending_leave()
            || self.is_document_busy()
            || self.file_actions.confirming_delete
        {
            return;
        }
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            if self.browsing.help {
                self.browsing.help = false;
            } else if self.show_about_dialog {
                self.show_about_dialog = false;
            } else if self.duplicate_finder_state.is_open {
                if self.duplicate_finder_state.viewing_large {
                    self.duplicate_finder_state.viewing_large = false;
                } else {
                    self.duplicate_finder_state.close();
                }
            } else if self.show_password_dialog {
                self.cancel_archive_loading();
            } else if self.convenience.info_open && !self.browsing.fullscreen {
                self.convenience.info_open = false;
            } else if self.slideshow.playing {
                self.stop_slideshow();
                if self.browsing.fullscreen {
                    self.toggle_fullscreen(ctx);
                }
            } else if self.browsing.fullscreen {
                self.toggle_fullscreen(ctx);
            }
            return;
        }
        let actions = crate::browsing::actions(ctx);
        if actions.contains(&Action::Fullscreen) {
            self.toggle_fullscreen(ctx);
            return;
        }
        if self.browsing.help {
            if ctx.input(|input| input.key_pressed(Key::F1)) {
                self.browsing.help = false;
            }
            return;
        }
        if self.show_about_dialog
            || self.show_password_dialog
            || (self.duplicate_finder_state.is_open && !self.duplicate_finder_state.viewing_large)
            || ctx.egui_wants_keyboard_input()
        {
            return;
        }
        for action in actions {
            // 標籤選字不會取得鍵盤焦點；其文字輸出要到 egui 幀結束才產生。
            if matches!(action, Action::CopyImage | Action::CopyPath)
                && ctx
                    .plugin::<egui::text_selection::LabelSelectionState>()
                    .lock()
                    .has_selection()
            {
                continue;
            }
            match action {
                Action::Refresh => self.refresh_directory(true),
                Action::Delete => {
                    self.request_delete_current();
                }
                Action::Slideshow => {
                    self.toggle_slideshow(ctx);
                }
                Action::CopyImage => self.copy_image(),
                Action::CopyPath => self.copy_source_path(ctx),
                Action::Open => self.open_file_dialog(),
                Action::Save => {
                    self.save_current_image();
                }
                Action::SaveAs => {
                    self.save_image_as_dialog();
                }
                Action::Undo => self.undo(),
                Action::Redo => self.redo(),
                Action::Compare => self.toggle_side_by_side(),
                Action::Prev => self.navigate_prev(),
                Action::Next => self.navigate_next(),
                Action::First => self.navigate_to(0),
                Action::Last => {
                    if let Some(last) = self.playlist.len().checked_sub(1) {
                        self.navigate_to(last);
                    }
                }
                Action::Fit => self.apply_zoom_action(crate::panels::ZoomAction::Fit),
                Action::Actual => self.apply_zoom_action(crate::panels::ZoomAction::Actual),
                Action::In => self.apply_zoom_action(crate::panels::ZoomAction::In),
                Action::Out => self.apply_zoom_action(crate::panels::ZoomAction::Out),
                Action::Magnifier => self.magnifier_enabled = !self.magnifier_enabled,
                Action::MagnifierZoom => {
                    self.magnifier_zoom = match self.magnifier_zoom {
                        2 => 4,
                        4 => 8,
                        _ => 2,
                    }
                }
                Action::Fullscreen => self.toggle_fullscreen(ctx),
                Action::Help => self.browsing.help = true,
            }
        }
    }
}

impl eframe::App for ImageViewerApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(error) = self.preferences.finish() {
            rfd::MessageDialog::new()
                .set_title("無法儲存偏好設定")
                .set_description(error)
                .set_level(rfd::MessageLevel::Error)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // egui 0.37 起面板必須掛在 Ui 上；其餘邏輯沿用 Context。
        let ctx = &ui.ctx().clone();
        self.bind_repaint_ctx(ctx);
        self.poll_image_clipboard(ctx);
        self.poll_presets();
        self.poll_export();
        if self.geometry.as_ref().is_some_and(|d| {
            self.session
                .as_ref()
                .is_none_or(|s| s.identity() != d.identity)
        }) {
            self.cancel_geometry();
        }
        self.poll_convenience();
        self.poll_file_actions();
        self.handle_focus_refresh(ctx);
        self.update_slideshow(ctx);
        self.update_preferences(ctx);
        self.poll_document_io();
        self.poll_photo_browser(ctx);
        if self.io_needs_repaint() {
            // 背景工作完成時主動喚醒；此處僅作保險備援。
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.leave_guard.close_confirmed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.request_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.has_pending_leave()
            || self.is_document_busy()
            || self.file_actions.confirming_delete
        {
            self.show_guarded_editor(ui);
            return;
        }
        // 0. 更新視窗標題（帶未儲存星號 *）
        let title = match &self.session {
            Some(sess) => {
                let name = sess
                    .source_path()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("未命名圖片");
                let dirty_mark = if sess.is_dirty() { " *" } else { "" };
                let preview_mark = match self.document_status() {
                    crate::panels::DocumentStatus::Preview {
                        computing: true, ..
                    } => " · 預覽運算中",
                    crate::panels::DocumentStatus::Preview { .. } => " · 預覽未套用",
                    _ => "",
                };
                format!("{} - 圖片檢視器{}{}", name, dirty_mark, preview_mark)
            }
            None => "純 Rust 高效能圖片瀏覽器".to_string(),
        };
        if title != self.last_window_title {
            self.last_window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        // 1. 處理全域檔案拖曳放入
        let dropped_file = ctx.input(|i| {
            i.raw
                .dropped_files
                .first()
                .map(|d| d.path().to_path_buf())
                .filter(|path| !path.as_os_str().is_empty())
        });
        if let Some(path) = dropped_file
            && let Err(e) = self.open_file_path(path)
        {
            self.status_notification = Some((e, std::time::Instant::now()));
        }

        // 2. 處理鍵盤快捷鍵
        self.handle_shortcuts(ctx);
        if self.has_pending_leave()
            || self.is_document_busy()
            || self.file_actions.confirming_delete
        {
            self.show_guarded_editor(ui);
            return;
        }

        // 3. 輪詢背景微調防抖計算結果
        if let Some(res) = self.debouncer.poll() {
            self.accept_pixel_result(res);
            ctx.request_repaint();
        }
        if self.pending_adjustment.is_some() || self.debouncer.is_computing() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        // 3.1 輪詢背景壓縮檔解壓結果 (非同步響應，UI 零卡頓)
        if self.poll_archive_loader() {
            ctx.request_repaint();
        }

        // 4. 接收背景縮圖結果並同步 GPU 主紋理與直方圖
        // 總覽與膠卷列不會同時顯示；放棄隱藏那組的排隊工作，避免兩組同時解碼。
        if self.photo_browser.grid_open && !self.browsing.fullscreen {
            self.thumbnail_manager.cancel_pending();
        } else {
            self.grid_thumbnails.cancel_pending();
        }
        self.thumbnail_manager.poll_results(ctx);
        self.grid_thumbnails.poll_results(ctx);
        self.sync_texture(ctx);
        self.sync_histogram();
        self.sync_style_thumbnails(ctx);
        if self.histogram_pending && self.show_side_panel {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        if !self.browsing.fullscreen {
            // 5. 頂部選單列
            let can_undo = self.session.as_ref().map(|s| s.can_undo()).unwrap_or(false);
            let can_redo = self.session.as_ref().map(|s| s.can_redo()).unwrap_or(false);

            let can_copy_image = self.can_copy_image();
            let mut menu_state = crate::panels::MenuBarState {
                can_copy_image,
                sampling: self.preferences.current.sampling,
                slideshow_seconds: self.preferences.current.slideshow_seconds,
                slideshow_loop: self.preferences.current.slideshow_loop,
                slideshow_random: self.preferences.current.slideshow_random,
                confirm_delete: self.preferences.current.confirm_delete,
                recent: &self.preferences.current.recent,
                sort: self.preferences.current.sort,
                can_undo,
                can_redo,
                show_side_panel: &mut self.show_side_panel,
                show_filmstrip: &mut self.show_filmstrip,
                is_side_by_side: &mut self.comparison.is_active,
                sync_viewport: &mut self.comparison.sync_viewport,
                magnifier_enabled: &mut self.magnifier_enabled,
            };

            if let Some(action) = MenuBar::show(ui, &mut menu_state) {
                match action {
                    crate::panels::MenuAction::Crop => {
                        self.begin_geometry(crate::geometry_editor::GeometryTool::Crop);
                    }
                    crate::panels::MenuAction::Resize => {
                        self.begin_geometry(crate::geometry_editor::GeometryTool::Resize);
                    }
                    crate::panels::MenuAction::Export => {
                        self.begin_export();
                    }
                    crate::panels::MenuAction::Sampling(mode) => {
                        self.preferences.current.sampling = mode
                    }
                    crate::panels::MenuAction::Refresh => self.refresh_directory(true),
                    crate::panels::MenuAction::Delete => {
                        self.request_delete_current();
                    }
                    crate::panels::MenuAction::Slideshow => {
                        self.toggle_slideshow(ctx);
                    }
                    crate::panels::MenuAction::SlideInterval(seconds) => {
                        self.preferences.current.slideshow_seconds = seconds;
                        self.stop_slideshow();
                    }
                    crate::panels::MenuAction::SlideLoop => {
                        self.preferences.current.slideshow_loop =
                            !self.preferences.current.slideshow_loop
                    }
                    crate::panels::MenuAction::SlideRandom => {
                        self.preferences.current.slideshow_random =
                            !self.preferences.current.slideshow_random;
                        self.stop_slideshow();
                    }
                    crate::panels::MenuAction::ConfirmDelete => {
                        self.preferences.current.confirm_delete =
                            !self.preferences.current.confirm_delete
                    }
                    crate::panels::MenuAction::Info => {
                        self.convenience.info_tab = true;
                        self.show_side_panel = true;
                    }
                    crate::panels::MenuAction::CopyImage => self.copy_image(),
                    crate::panels::MenuAction::CopyPath => self.copy_source_path(ctx),
                    crate::panels::MenuAction::Transform(transform) => {
                        if !self.transform_image(transform) {
                            self.status_notification = Some((
                                "請先套用或取消預覽，並等待載入完成再旋轉／翻轉".into(),
                                std::time::Instant::now(),
                            ));
                        }
                    }
                    crate::panels::MenuAction::OpenFolder => {
                        if let Some(path) = rfd::FileDialog::new().pick_folder()
                            && let Err(error) = self.open_image_path(path)
                        {
                            self.status_notification =
                                Some((error.to_string(), std::time::Instant::now()));
                        }
                    }
                    crate::panels::MenuAction::OpenRecent(index) => {
                        if let Some(entry) = self.preferences.current.recent.get(index).cloned()
                            && let Err(error) = self.open_file_path(entry.path)
                        {
                            self.status_notification = Some((error, std::time::Instant::now()));
                        }
                    }
                    crate::panels::MenuAction::ClearRecent => self.clear_recent(),
                    crate::panels::MenuAction::Sort(options) => self.set_sort_options(options),
                    crate::panels::MenuAction::Fullscreen => self.toggle_fullscreen(ctx),
                    crate::panels::MenuAction::Shortcuts => self.browsing.help = true,
                    crate::panels::MenuAction::Open => self.open_file_dialog(),
                    crate::panels::MenuAction::Save => {
                        self.save_current_image();
                    }
                    crate::panels::MenuAction::SaveAs => {
                        self.save_image_as_dialog();
                    }
                    crate::panels::MenuAction::Exit => {
                        if self.request_close() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    crate::panels::MenuAction::Undo => self.undo(),
                    crate::panels::MenuAction::Redo => self.redo(),
                    crate::panels::MenuAction::Reset100 => self.viewport.reset_actual_size(),
                    crate::panels::MenuAction::ResetFit => self.viewport.reset_fit_window(),
                    crate::panels::MenuAction::DuplicateFinder => {
                        let cur_dir = self
                            .session
                            .as_ref()
                            .and_then(|s| s.source_path())
                            .and_then(|p| p.parent())
                            .map(|p| p.to_path_buf());
                        self.duplicate_finder_state.open_with_dir(cur_dir);
                    }
                    crate::panels::MenuAction::ImportPreset => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("調色預設集", &["json"])
                            .pick_file()
                        {
                            self.import_toning_preset(path);
                        }
                    }
                    crate::panels::MenuAction::ExportPreset => {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("匯出調色預設集（不含快速修復與熱門風格）")
                            .add_filter("調色預設集", &["json"])
                            .set_file_name("自訂調色.json")
                            .save_file()
                        {
                            self.export_toning_preset(path);
                        }
                    }
                    crate::panels::MenuAction::About => self.show_about_dialog = true,
                }
            }

            if self.has_pending_leave()
                || self.is_document_busy()
                || self.file_actions.confirming_delete
            {
                self.show_guarded_editor(ui);
                return;
            }

            self.show_photo_toolbar(ui);
            let history_details = self.history_details();
            // 6. 底部狀態列
            let (filename, dimensions) = match &self.session {
                Some(sess) => {
                    let name = sess
                        .source_path()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str());
                    let dims = (sess.active_image().width(), sess.active_image().height());
                    (name, Some(dims))
                }
                None => (None, None),
            };

            let playlist_info = self
                .playlist
                .current_index()
                .map(|idx| (idx, self.playlist.len()));

            let status_msg = if self.is_loading_image() {
                Some("正在背景載入圖片…")
            } else if let Some((msg, ts)) = &self.status_notification {
                if ts.elapsed().as_secs() < 8 {
                    Some(msg.as_str())
                } else {
                    None
                }
            } else {
                None
            };

            let zoom_action = StatusBar::show(
                ui,
                &crate::panels::StatusBarState {
                    animated: self.animated_source,
                    filename,
                    dimensions,
                    zoom: self.viewport.zoom,
                    document: self.document_status(),
                    playlist_info: if self.show_filmstrip {
                        None
                    } else {
                        playlist_info
                    },
                    notification: status_msg,
                    history_details: history_details.as_deref(),
                },
            );
            if let Some(action) = zoom_action {
                self.apply_zoom_action(action);
            }

            // 7. 底部 Filmstrip 縮圖列
            let mut nav_to_idx = None;
            let mut do_prev = false;
            let mut do_next = false;

            if !self.photo_browser.grid_open {
                FilmstripPanel::show(
                    ui,
                    &mut self.show_filmstrip,
                    &self.playlist,
                    &mut self.thumbnail_manager,
                    &mut |idx| nav_to_idx = Some(idx),
                    &mut self.filmstrip_height,
                    &mut |direction| {
                        if direction < 0 {
                            do_prev = true;
                        } else {
                            do_next = true;
                        }
                    },
                );
            }
            if let Some(idx) = nav_to_idx {
                self.navigate_to(idx);
            }
            if do_prev {
                self.navigate_prev();
            }
            if do_next {
                self.navigate_next();
            }

            if self.has_pending_leave() {
                self.show_guarded_editor(ui);
                return;
            }

            // 8. 側邊微調面板
            let mut adjustment_action = None;
            if !self.photo_browser.grid_open {
                self.show_inspector(ui, &mut adjustment_action);
            }

            match adjustment_action {
                Some(crate::panels::AdjustmentAction::Change) => {
                    let dragging = ctx.input(|i| i.pointer.any_down());
                    self.queue_toning_preview_mode(dragging);
                }
                Some(crate::panels::AdjustmentAction::Reset)
                | Some(crate::panels::AdjustmentAction::Cancel) => {
                    if adjustment_action == Some(crate::panels::AdjustmentAction::Reset) {
                        self.style_strength = core_image::filters::DEFAULT_STYLE_STRENGTH;
                    }
                    self.debouncer.cancel_pending();
                    self.pending_adjustment = None;
                    self.clear_proxy_preview();
                    self.slider_params = AdjustmentParams::default();
                    if let Some(sess) = &mut self.session {
                        sess.cancel_adjustments();
                    }
                }
                Some(crate::panels::AdjustmentAction::Apply) => {
                    self.apply_current_adjustments();
                }
                None => {}
            }
            // 拖曳放開後，若有尚待升級的代理預覽則立即排入全解析度計算。
            if self.needs_full_res_upgrade
                && !ctx.input(|i| i.pointer.any_down())
                && self.pending_adjustment.is_none()
            {
                self.queue_toning_preview_mode(false);
            }
        }
        if self.geometry.is_some() {
            self.comparison.is_active = false;
        }
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique("crop_active"), self.geometry.is_some())
        });
        self.show_geometry_editor(ui);
        self.show_export_dialog(ctx);
        // 9. 中央 GPU 加速影像畫布 (支援單圖或雙圖分割對比)
        CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                if self.photo_browser.grid_open && !self.browsing.fullscreen {
                    self.show_photo_grid(ui);
                    return;
                }
                let dims = self.session.as_ref().map(|s| {
                    let img = s.active_image();
                    (img.width(), img.height())
                });

                let (left_tex, left_dims) = match self.comparison.source {
                    ComparisonSource::Original => {
                        let l_dims = self.session.as_ref().map(|s| {
                            let img = s.original_image();
                            (img.width(), img.height())
                        });
                        (self.original_texture.as_ref(), l_dims)
                    }
                    ComparisonSource::Reference => {
                        let l_dims = self
                            .reference_image
                            .as_ref()
                            .map(|img| (img.width(), img.height()));
                        (self.reference_texture.as_ref(), l_dims)
                    }
                };

                let active_img_ref = self.session.as_ref().map(|s| s.active_image());
                let is_opaque = active_img_ref
                    .as_ref()
                    .is_some_and(|img| Self::is_image_opaque_cached(&mut self.opacity_cache, img));
                let left_img_ref = if self.comparison.is_active {
                    match self.comparison.source {
                        ComparisonSource::Original => {
                            self.session.as_ref().map(|s| s.original_image())
                        }
                        ComparisonSource::Reference => self.reference_image.clone(),
                    }
                } else {
                    None
                };
                let left_is_opaque = left_img_ref.as_ref().is_some_and(|img| {
                    Self::is_image_opaque_cached(&mut self.left_opacity_cache, img)
                });
                let mut canvas_state = CanvasState {
                    hide_controls: self.browsing.fullscreen,
                    texture_region: self.active_display.region,
                    left_region: match self.comparison.source {
                        ComparisonSource::Original => self.original_display.region,
                        ComparisonSource::Reference => self.reference_display.region,
                    },
                    texture: self.texture.as_ref(),
                    image_dims: dims,
                    is_opaque,
                    viewport: &mut self.viewport,
                    left_texture: left_tex,
                    left_dims,
                    left_is_opaque,
                    left_viewport: &mut self.left_viewport,
                    comparison: &mut self.comparison,
                    image_data: active_img_ref.as_deref(),
                    magnifier_enabled: self.magnifier_enabled && !self.browsing.fullscreen,
                    magnifier_zoom: self.magnifier_zoom,
                };

                let mut comparison_action = None;
                let image_rect = CanvasView::show(ui, &mut canvas_state, &mut comparison_action);
                self.draw_crop_overlay(ui, image_rect);

                if let Some(empty_action) = CanvasView::take_empty_action(ctx) {
                    match empty_action {
                        crate::canvas::EmptyCanvasAction::OpenFile => self.open_file_dialog(),
                        crate::canvas::EmptyCanvasAction::OpenFolder => {
                            if let Some(path) = rfd::FileDialog::new().pick_folder()
                                && let Err(error) = self.open_image_path(path)
                            {
                                self.status_notification =
                                    Some((error.to_string(), std::time::Instant::now()));
                            }
                        }
                    }
                }

                // 畫布右下角非侵入式浮動通知膠囊（不阻擋指標、不影響畫布高度）
                if !self.browsing.fullscreen
                    && let Some((msg, ts)) = &self.status_notification
                    && ts.elapsed().as_secs_f32() < 3.5
                {
                    let elapsed = ts.elapsed().as_secs_f32();
                    let alpha = if elapsed > 2.8 {
                        ((3.5 - elapsed) / 0.7).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let toast_pos = ui.max_rect().right_bottom() - egui::vec2(14.0, 14.0);
                    let content_rb = ctx.content_rect().right_bottom();
                    egui::Area::new(egui::Id::unique("canvas_toast"))
                        .order(egui::Order::Foreground)
                        .interactable(false)
                        .anchor(egui::Align2::RIGHT_BOTTOM, toast_pos - content_rb)
                        .show(ctx, |ui| {
                            egui::Frame::NONE
                                .fill(egui::Color32::from_rgba_unmultiplied(
                                    30,
                                    30,
                                    38,
                                    (228.0 * alpha) as u8,
                                ))
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    egui::Color32::from_white_alpha((24.0 * alpha) as u8),
                                ))
                                .corner_radius(egui::CornerRadius::same(14))
                                .inner_margin(egui::Margin::symmetric(12, 5))
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new(msg.as_str()).size(12.0).color(
                                        egui::Color32::from_rgba_unmultiplied(
                                            238,
                                            240,
                                            248,
                                            (255.0 * alpha) as u8,
                                        ),
                                    ));
                                });
                        });
                    if elapsed > 2.8 {
                        ctx.request_repaint_after(std::time::Duration::from_millis(32));
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                            (2.8 - elapsed).max(0.05),
                        ));
                    }
                }

                match comparison_action {
                    Some(ComparisonAction::ToggleSync) => {
                        self.comparison.sync_viewport = !self.comparison.sync_viewport;
                        if self.comparison.sync_viewport {
                            self.left_viewport = self.viewport;
                        }
                    }
                    Some(ComparisonAction::SetSource(src)) => {
                        self.comparison.source = src;
                    }
                    Some(ComparisonAction::OpenReferenceFile) => {
                        self.open_reference_image_dialog();
                    }
                    Some(ComparisonAction::CloseComparison) => {
                        self.comparison.is_active = false;
                    }
                    None => {}
                }
            });

        // 10. 關於 Rust Image Viewer 彈窗
        AboutDialog::show(ctx, &mut self.show_about_dialog);
        self.show_codec_help(ctx);

        // 11. 重複圖片檢查器彈窗
        if let Some(target_path) =
            DuplicateFinderDialog::show(ctx, &mut self.duplicate_finder_state)
        {
            let _ = self.open_image_path(target_path);
        }

        // 12. 壓縮檔密碼輸入彈窗
        if self.show_password_dialog {
            if let Some(archive_path) = self.pending_archive_path.clone() {
                let mut is_open = self.show_password_dialog;
                let action = crate::panels::ArchivePasswordDialog::new(
                    &archive_path,
                    &mut self.archive_password_input,
                    self.archive_password_error.as_deref(),
                    &mut self.archive_show_password,
                    &mut is_open,
                )
                .show(ctx);

                self.show_password_dialog = is_open;

                match action {
                    crate::panels::ArchivePasswordAction::Confirm(pwd) => {
                        let _ = self.open_archive_with_password(archive_path, &pwd);
                    }
                    crate::panels::ArchivePasswordAction::Cancel => {
                        self.cancel_archive_loading();
                    }
                    crate::panels::ArchivePasswordAction::None => {}
                }
            } else {
                self.show_password_dialog = false;
            }
        }

        // 13. 壓縮檔背景解壓中 HUD 提示視窗（方案 1：即時進度條與動態回饋）
        if self.archive_loader.is_extracting()
            || self.latest_archive_req_id > self.received_archive_req_id
        {
            let loading_name = self
                .archive_loader
                .loading_file_name()
                .unwrap_or_else(|| "壓縮檔".to_string());

            let progress_opt = self.archive_loader.current_progress();

            egui::Window::new("📦 正在安全解壓縮")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(380.0, 136.0))
                .frame(
                    egui::Frame::window(&ctx.global_style())
                        .fill(egui::Color32::from_rgb(26, 26, 32))
                        .stroke(egui::Stroke::new(
                            1.5_f32,
                            crate::theme::ThemeColors::ACCENT,
                        ))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(16)),
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(format!("正在解壓 '{}'...", loading_name))
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            );
                        });

                        ui.add_space(10.0);

                        if let Some(prog) = progress_opt {
                            if prog.total_entries > 0 {
                                let ratio = (prog.current_entry_index as f32
                                    / prog.total_entries as f32)
                                    .clamp(0.0, 1.0);
                                ui.add(
                                    egui::ProgressBar::new(ratio)
                                        .show_percentage()
                                        .animate(true)
                                        .text(format!(
                                            "{}/{} 檔案",
                                            prog.current_entry_index, prog.total_entries
                                        )),
                                );
                            } else {
                                ui.add(
                                    egui::ProgressBar::new(1.0)
                                        .animate(true)
                                        .text("分析與解壓串流中..."),
                                );
                            }

                            if !prog.current_entry.is_empty() {
                                ui.add_space(6.0);
                                let char_count = prog.current_entry.chars().count();
                                let entry_display = if char_count > 32 {
                                    let skip_count = char_count.saturating_sub(30);
                                    let suffix: String =
                                        prog.current_entry.chars().skip(skip_count).collect();
                                    format!("...{}", suffix)
                                } else {
                                    prog.current_entry.clone()
                                };
                                ui.label(
                                    egui::RichText::new(format!("檔案: {}", entry_display))
                                        .color(egui::Color32::LIGHT_GRAY)
                                        .size(11.5),
                                );
                            }
                        } else {
                            ui.add(
                                egui::ProgressBar::new(1.0)
                                    .animate(true)
                                    .text("準備解壓縮引擎..."),
                            );
                        }

                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("已移至背景非同步執行，UI 保持流暢絕不凍結")
                                .color(crate::theme::ThemeColors::TEXT_MUTED)
                                .size(11.5),
                        );
                    });
                });
            ctx.request_repaint();
        }
        self.show_preset_dialog(ctx);
        self.show_leave_dialog(ctx);
        self.show_browsing_overlay(ctx);
        if !self.browsing.fullscreen {
            self.show_image_info(ctx);
        }
        self.update_preferences(ctx);
    }
}

#[cfg(test)]
mod presentation_tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};

    #[test]
    fn folder_open_is_background_guarded_and_remembered() {
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("相片.zip");
        std::fs::create_dir(&folder).unwrap();
        let first = folder.join("圖2.png");
        let second = folder.join("圖10.png");
        image::RgbaImage::new(2, 3).save(&first).unwrap();
        image::RgbaImage::new(3, 2).save(&second).unwrap();
        let mut app = ImageViewerApp::default();
        app.open_file_path(folder.clone()).unwrap();
        assert!(app.wait_document_io(Duration::from_secs(5)));
        assert_eq!(
            app.session.as_ref().unwrap().source_path(),
            Some(first.as_path())
        );
        assert!(crate::recent::same_path(
            &app.preferences.current.recent[0].path,
            &folder.canonicalize().unwrap()
        ));
        app.session
            .as_mut()
            .unwrap()
            .push_action(image::RgbaImage::new(2, 3), "編輯");
        app.open_file_path(dir.path().to_path_buf()).unwrap();
        assert!(app.has_pending_leave());
        assert!(!app.is_loading_image());
    }

    #[test]
    fn duplicate_large_view_allows_zoom_and_escape_restores_list() {
        let mut app = ImageViewerApp {
            session: Some(EditingSession::new(image::RgbaImage::new(4, 4), None)),
            ..Default::default()
        };
        app.duplicate_finder_state.open_with_dir(None);
        let ctx = egui::Context::default();
        let press = |app: &mut ImageViewerApp, key| {
            let _ = ctx.run_test_pass(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                    ..Default::default()
                },
                |ctx| app.handle_shortcuts(ctx),
            );
            let _ = ctx.run_test_pass(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                    ..Default::default()
                },
                |_| {},
            );
        };
        app.viewport.zoom = 0.5;
        press(&mut app, Key::Num1);
        assert_eq!(app.viewport.zoom, 0.5);
        app.duplicate_finder_state.viewing_large = true;
        press(&mut app, Key::Num1);
        assert_eq!(app.viewport.zoom, 1.0);
        press(&mut app, Key::Escape);
        assert!(app.duplicate_finder_state.is_open);
        assert!(!app.duplicate_finder_state.viewing_large);
        press(&mut app, Key::Escape);
        assert!(!app.duplicate_finder_state.is_open);
    }

    #[test]
    fn escape_closes_help_before_fullscreen_and_keeps_layout_flags() {
        let mut app = ImageViewerApp::default();
        let ctx = egui::Context::default();
        app.browsing.fullscreen = true;
        app.browsing.help = true;
        for expected in [true, false] {
            let _ = ctx.run_test_pass(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                    ..Default::default()
                },
                |ctx| app.handle_shortcuts(ctx),
            );
            assert_eq!(app.browsing.fullscreen, expected);
            assert!(!app.browsing.help);
            let _ = ctx.run_test_pass(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: Key::Escape,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                    ..Default::default()
                },
                |_| {},
            );
        }
        assert!(app.show_side_panel && app.show_filmstrip);
    }

    #[test]
    fn all_display_sources_fit_gpu_limit_and_save_full_resolution() {
        use std::time::{Duration, Instant};
        let mut app = ImageViewerApp {
            session: Some(EditingSession::new(image::RgbaImage::new(2000, 4), None)),
            reference_image: Some(Arc::new(image::RgbaImage::new(4, 2000))),
            ..Default::default()
        };
        app.comparison.is_active = true;
        let ctx = egui::Context::default();
        for source in [ComparisonSource::Original, ComparisonSource::Reference] {
            app.comparison.source = source;
            let start = Instant::now();
            loop {
                let _ = ctx.run_test_pass(
                    egui::RawInput {
                        max_texture_side: Some(1024),
                        ..Default::default()
                    },
                    |ctx| app.sync_texture(ctx),
                );
                let left = match source {
                    ComparisonSource::Original => app.original_texture.as_ref(),
                    ComparisonSource::Reference => app.reference_texture.as_ref(),
                };
                if let (Some(main), Some(left)) = (&app.texture, left) {
                    assert_eq!(main.size(), [1024, 2]);
                    assert_eq!(
                        left.size(),
                        if source == ComparisonSource::Original {
                            [1024, 2]
                        } else {
                            [2, 1024]
                        }
                    );
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("full.png");
        assert!(app.save_image_to(&path));
        assert!(app.wait_document_io(Duration::from_secs(5)));
        assert_eq!(image::image_dimensions(path).unwrap(), (2000, 4));
        assert_eq!(
            app.session.as_ref().unwrap().original_image().dimensions(),
            (2000, 4)
        );
    }

    #[test]
    fn high_quality_all_sources_preserve_exact_saved_pixels() {
        use std::time::{Duration, Instant};
        let original =
            image::RgbaImage::from_fn(64, 32, |x, y| image::Rgba([x as u8, y as u8, 91, 255]));
        let mut app = ImageViewerApp {
            session: Some(EditingSession::new(original.clone(), None)),
            reference_image: Some(Arc::new(image::RgbaImage::from_pixel(
                32,
                64,
                image::Rgba([30, 80, 90, 255]),
            ))),
            viewport: ViewportState {
                zoom: 2.5,
                auto_fit: false,
                ..Default::default()
            },
            ..Default::default()
        };
        app.comparison.is_active = true;
        app.comparison.sync_viewport = true;
        let ctx = egui::Context::default();
        let mut time = 0.0;
        for comparison in [ComparisonSource::Original, ComparisonSource::Reference] {
            app.comparison.source = comparison;
            let start = Instant::now();
            loop {
                let _ = ctx.run_test_pass(
                    egui::RawInput {
                        time: Some(time),
                        max_texture_side: Some(1024),
                        ..Default::default()
                    },
                    |ctx| app.sync_texture(ctx),
                );
                let left = match comparison {
                    ComparisonSource::Original => app.original_texture.as_ref(),
                    _ => app.reference_texture.as_ref(),
                };
                if app.texture.as_ref().is_some_and(|t| t.size() == [160, 80])
                    && left.is_some_and(|t| {
                        t.size()
                            == if comparison == ComparisonSource::Original {
                                [160, 80]
                            } else {
                                [80, 160]
                            }
                    })
                {
                    break;
                }
                time += 0.05;
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(!app.has_unsaved_changes());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("高品質顯示後輸出.png");
        assert!(app.save_image_to(&path));
        assert!(app.wait_document_io(Duration::from_secs(5)));
        assert_eq!(image::open(path).unwrap().to_rgba8(), original);
    }

    #[test]
    fn queued_preview_is_reported_as_computing_without_marking_the_base_dirty() {
        let app = ImageViewerApp {
            session: Some(EditingSession::new(image::RgbaImage::new(1, 1), None)),
            pending_adjustment: Some(1),
            ..Default::default()
        };
        assert_eq!(
            app.document_status(),
            crate::panels::DocumentStatus::Preview {
                committed_dirty: false,
                computing: true
            }
        );
    }

    #[test]
    fn editing_a_number_does_not_trigger_zoom_or_navigation_shortcuts() {
        let mut app = ImageViewerApp {
            session: Some(EditingSession::new(image::RgbaImage::new(1, 1), None)),
            ..Default::default()
        };
        app.playlist
            .set_custom_list(vec!["a.png".into(), "b.png".into()]);
        app.viewport.zoom = 0.5;
        let ctx = egui::Context::default();
        let mut text = String::new();
        let _ = ctx.run_test_pass(Default::default(), |ctx| {
            egui::CentralPanel::default().show_root(ctx, |ui| {
                ui.text_edit_singleline(&mut text).request_focus();
            });
        });
        let events = [Key::Num1, Key::ArrowRight]
            .into_iter()
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            })
            .collect();
        let _ = ctx.run_test_pass(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| app.handle_shortcuts(ctx),
        );
        assert_eq!(app.viewport.zoom, 0.5);
        assert!(!app.is_loading_image());
        assert_eq!(app.playlist.current_index(), Some(0));
    }
}

#[cfg(test)]
mod convenience_shortcut_tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};
    fn key(app: &mut ImageViewerApp, ctx: &egui::Context, key: Key) {
        let _ = ctx.run_test_pass(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ctx| app.handle_shortcuts(ctx),
        );
    }
    #[test]
    fn space_starts_and_escape_stops_even_with_hidden_info_window() {
        let mut app = ImageViewerApp {
            session: Some(EditingSession::new(image::RgbaImage::new(2, 3), None)),
            ..Default::default()
        };
        app.playlist
            .set_custom_list(vec![PathBuf::from("1.png"), PathBuf::from("2.png")]);
        app.convenience.info_open = true;
        let ctx = egui::Context::default();
        key(&mut app, &ctx, Key::Space);
        assert!(app.slideshow.playing && app.browsing.fullscreen);
        key(&mut app, &ctx, Key::Escape);
        assert!(!app.slideshow.playing && !app.browsing.fullscreen);
        assert!(app.convenience.info_open);
    }
}

#[cfg(test)]
mod image_copy_shortcut_tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};
    #[test]
    fn 文字欄位取得焦點時不將原生複製事件派送成圖片() {
        let ctx = egui::Context::default();
        // 沒有圖片，測試失敗時也不會觸碰系統剪貼簿。
        let mut app = ImageViewerApp::default();
        let mut text = "選取文字".to_owned();
        let _ = ctx.run_test_pass(Default::default(), |ctx| {
            egui::CentralPanel::default().show_root(ctx, |ui| {
                ui.text_edit_singleline(&mut text).request_focus();
            });
        });
        let _ = ctx.run_test_pass(
            egui::RawInput {
                events: vec![egui::Event::Copy],
                ..Default::default()
            },
            |ctx| {
                assert!(ctx.egui_wants_keyboard_input());
                app.handle_shortcuts(ctx);
            },
        );
        assert!(app.status_notification.is_none());
        assert!(!app.image_clipboard.is_pending());
        assert_eq!(text, "選取文字");
    }
}

#[cfg(test)]
mod selected_label_copy_tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};
    #[test]
    fn 標籤選字後原生複製只輸出文字且不派送圖片() {
        let ctx = egui::Context::default();
        // 無圖片確保舊碼重現時也不觸碰使用者的系統剪貼簿。
        let mut app = ImageViewerApp::default();
        let mut draw = |events| {
            let mut rect = egui::Rect::NOTHING;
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
                    app.handle_shortcuts(ctx);
                    egui::CentralPanel::default().show_root(ctx, |ui| {
                        rect = ui
                            .add(egui::Label::new("Canon EOS 80D").selectable(true))
                            .rect;
                    });
                },
            );
            (output, rect)
        };
        let (_, rect) = draw(vec![]);
        let start = egui::pos2(rect.left() + 1.0, rect.center().y);
        let end = egui::pos2(rect.right() - 1.0, rect.center().y);
        draw(vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        draw(vec![egui::Event::PointerMoved(end)]);
        draw(vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert!(!ctx.egui_wants_keyboard_input());
        let (output, _) = draw(vec![egui::Event::Copy]);
        assert!(
            !output
                .platform_output
                .commands
                .iter()
                .find_map(|command| match command {
                    egui::OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default()
                .is_empty(),
            "測資必須真的選取並複製標籤文字"
        );
        assert!(
            app.status_notification.is_none(),
            "標籤文字複製不得派送為圖片複製"
        );
        assert!(!app.image_clipboard.is_pending());
    }
}

/// 測試用另存對話框替身：`response` 為使用者選擇的目標（`None` 代表取消），
/// `requested` 記錄最近一次開啟時的預設資料夾與檔名。
#[cfg(test)]
#[derive(Default)]
pub(crate) struct TestSaveDialog {
    pub response: Option<PathBuf>,
    pub requested: Option<(Option<PathBuf>, Option<String>)>,
}

#[cfg(test)]
mod filter_keyboard_tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::test_support::{RunTestPass, ShowInRoot};

    fn find_text(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find_text(s, label)),
            _ => None,
        }
    }

    fn run(
        app: &mut ImageViewerApp,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run_test_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                let mut action = None;
                ctx.root_ui(|ui| app.show_inspector(ui, &mut action));
                app.handle_shortcuts(ctx);
            },
        )
    }

    fn arrow_right() -> egui::Event {
        egui::Event::Key {
            key: Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    fn app() -> ImageViewerApp {
        let mut app = ImageViewerApp {
            session: Some(EditingSession::new(image::RgbaImage::new(8, 8), None)),
            show_side_panel: true,
            ..Default::default()
        };
        app.playlist
            .set_custom_list(vec!["a.png".into(), "b.png".into()]);
        app
    }

    #[test]
    fn arrow_keys_do_not_navigate_while_a_filter_control_has_focus() {
        // 對照：沒有焦點時方向鍵會切圖，確保下方斷言不是空轉。
        let ctx = egui::Context::default();
        let mut control = app();
        run(&mut control, &ctx, vec![]);
        run(&mut control, &ctx, vec![arrow_right()]);
        assert!(control.is_loading_image(), "對照組應切到下一張");

        for label in ["暖陽底片", "自動對比"] {
            let ctx = egui::Context::default();
            let mut app = app();
            let mut pos = None;
            for _ in 0..3 {
                let output = run(&mut app, &ctx, vec![]);
                pos = output
                    .shapes
                    .iter()
                    .find_map(|s| find_text(&s.shape, label));
            }
            let pos = pos.unwrap_or_else(|| panic!("找不到「{label}」"));
            run(
                &mut app,
                &ctx,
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
            run(
                &mut app,
                &ctx,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            assert!(!app.slider_params.is_identity(), "{label} 應已選取");
            run(&mut app, &ctx, vec![arrow_right()]);
            assert!(!app.is_loading_image(), "焦點在「{label}」時不得切圖");
            assert_eq!(app.playlist.current_index(), Some(0));
        }
    }
}
