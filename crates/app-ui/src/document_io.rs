//! 圖片解碼、目錄掃描與原子寫檔的背景工作及交付狀態。

use crate::{app::ImageViewerApp, playlist::ImagePlaylist};
use core_archive::ManagedArchiveSession;
use image::RgbaImage;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub(crate) struct LoadedImage {
    pub preserve_date_filter: bool,
    pub opened_path: PathBuf,
    pub path: PathBuf,
    pub pixels: RgbaImage,
    /// `None` 代表沿用介面既有同目錄清單（零深拷貝切圖）。
    pub playlist: Option<ImagePlaylist>,
    pub archive: Option<ManagedArchiveSession>,
    pub reference: bool,
    pub animated: bool,
    pub info: crate::convenience::FileInfo,
}

struct ReadTask {
    preserve_date_filter: bool,
    sort: crate::playlist::SortOptions,
    id: u64,
    path: PathBuf,
    /// 僅在需要建立或變更目錄範圍時傳入完整清單；同目錄切圖傳 `None`。
    playlist: Option<ImagePlaylist>,
    /// 背景閒置時可預先解碼的相鄰下一張圖片路徑。
    prefetch_next: Option<PathBuf>,
    archive: Option<ManagedArchiveSession>,
    reference: bool,
}

/// 有界背景預解碼快取上限：最多 2 張且總像素緩衝 ≤ 128 MiB。
const PREFETCH_MAX_ITEMS: usize = 2;
const PREFETCH_MAX_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

fn file_stamp(path: &std::path::Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

struct CachedDecode {
    path: PathBuf,
    stamp: FileStamp,
    pixels: RgbaImage,
    animated: bool,
    metadata: core_image::exif::PhotoMetadata,
    bytes: usize,
}

struct DecodeCache {
    entries: std::collections::VecDeque<CachedDecode>,
    total_bytes: usize,
}

impl DecodeCache {
    fn new() -> Self {
        Self {
            entries: std::collections::VecDeque::new(),
            total_bytes: 0,
        }
    }

    fn take(&mut self, path: &std::path::Path, stamp: FileStamp) -> Option<CachedDecode> {
        let pos = self
            .entries
            .iter()
            .position(|entry| entry.path == path && entry.stamp == stamp)?;
        let entry = self.entries.remove(pos)?;
        self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
        Some(entry)
    }

    fn contains(&self, path: &std::path::Path, stamp: FileStamp) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.path == path && entry.stamp == stamp)
    }

    fn insert(&mut self, entry: CachedDecode) {
        if entry.bytes > PREFETCH_MAX_BYTES {
            return;
        }
        if let Some(pos) = self.entries.iter().position(|e| e.path == entry.path)
            && let Some(old) = self.entries.remove(pos)
        {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        while self.entries.len() >= PREFETCH_MAX_ITEMS
            || self.total_bytes + entry.bytes > PREFETCH_MAX_BYTES
        {
            match self.entries.pop_front() {
                Some(old) => self.total_bytes = self.total_bytes.saturating_sub(old.bytes),
                None => break,
            }
        }
        self.total_bytes += entry.bytes;
        self.entries.push_back(entry);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

fn load_or_take_cached(
    cache: &mut DecodeCache,
    path: &std::path::Path,
) -> Result<(RgbaImage, bool, core_image::exif::PhotoMetadata), core_image::ImageError> {
    if let Some(stamp) = file_stamp(path)
        && let Some(hit) = cache.take(path, stamp)
    {
        return Ok((hit.pixels, hit.animated, hit.metadata));
    }
    let bundle = core_image::io::load_image_bundle(path, core_image::MAX_SAFE_PIXELS)?;
    Ok((bundle.image.to_rgba8(), bundle.animated, bundle.metadata))
}

fn try_prefetch_into_cache(cache: &mut DecodeCache, path: &std::path::Path) {
    let Some(stamp) = file_stamp(path) else {
        return;
    };
    if cache.contains(path, stamp) {
        return;
    }
    if let Ok(bundle) = core_image::io::load_image_bundle(path, core_image::MAX_SAFE_PIXELS) {
        let pixels = bundle.image.to_rgba8();
        let bytes = pixels.as_raw().len();
        if file_stamp(path) == Some(stamp) {
            cache.insert(CachedDecode {
                path: path.to_path_buf(),
                stamp,
                pixels,
                animated: bundle.animated,
                metadata: bundle.metadata,
                bytes,
            });
        }
    }
}

enum Task {
    Read(Box<ReadTask>),
    Write {
        id: u64,
        path: PathBuf,
        image: Arc<RgbaImage>,
    },
}

enum Completion {
    ArchivePath {
        id: u64,
        path: PathBuf,
    },
    Read {
        id: u64,
        reference: bool,
        result: Result<Box<LoadedImage>, String>,
        /// 失敗原因為缺少系統解碼元件時的編碼，用於顯示安裝指引。
        missing_codec: Option<core_image::heif::Codec>,
    },
    Write {
        id: u64,
        path: PathBuf,
        image: Arc<RgbaImage>,
        result: Result<Box<ImagePlaylist>, String>,
        info: Box<crate::convenience::FileInfo>,
    },
}

struct PendingRead {
    id: u64,
    path: PathBuf,
    origin: Option<Arc<RgbaImage>>,
    params: core_image::AdjustmentParams,
}

pub(crate) struct DocumentIo {
    sender: mpsc::Sender<Task>,
    receiver: mpsc::Receiver<Completion>,
    counter: u64,
    main_version: Arc<AtomicU64>,
    reference_version: Arc<AtomicU64>,
    repaint: Arc<std::sync::OnceLock<egui::Context>>,
    pending_main: Option<PendingRead>,
    pending_reference: Option<u64>,
    pending_save: Option<u64>,
}

impl Default for DocumentIo {
    fn default() -> Self {
        let (sender, tasks) = mpsc::channel::<Task>();
        let (results, receiver) = mpsc::channel();
        let main_version = Arc::new(AtomicU64::new(0));
        let reference_version = Arc::new(AtomicU64::new(0));
        let repaint = Arc::new(std::sync::OnceLock::<egui::Context>::new());
        let main = Arc::clone(&main_version);
        let reference = Arc::clone(&reference_version);
        let rp = Arc::clone(&repaint);
        std::thread::spawn(move || {
            let mut decode_cache = DecodeCache::new();
            let mut queued_task: Option<Task> = None;
            loop {
                let task = match queued_task.take() {
                    Some(task) => task,
                    None => match tasks.recv() {
                        Ok(task) => task,
                        Err(_) => break,
                    },
                };
                let mut prefetch_candidate: Option<PathBuf> = None;
                let completion = match task {
                    Task::Read(task) => {
                        let mut task = *task;
                        let version = if task.reference { &reference } else { &main };
                        if version.load(Ordering::SeqCst) != task.id {
                            continue;
                        }
                        if !task.reference
                            && task.archive.is_none()
                            && task.path.extension().is_some_and(|extension| {
                                extension.eq_ignore_ascii_case("zip")
                                    || extension.eq_ignore_ascii_case("7z")
                            })
                            && !task.path.is_dir()
                        {
                            if results
                                .send(Completion::ArchivePath {
                                    id: task.id,
                                    path: task.path,
                                })
                                .is_err()
                            {
                                break;
                            }
                            if let Some(ctx) = rp.get() {
                                ctx.request_repaint();
                            }
                            continue;
                        }
                        let opened_path = task.archive.as_ref().map_or_else(
                            || task.path.clone(),
                            |archive| archive.archive_path.clone(),
                        );
                        let preparation: Result<(), core_image::ImageError> = (|| {
                            if let Some(playlist) = &mut task.playlist {
                                playlist.set_sort(task.sort);
                                if task.path.is_dir() {
                                    playlist.scan_directory(&task.path)?;
                                    task.path =
                                        playlist.current_file().cloned().ok_or_else(|| {
                                            std::io::Error::other("資料夾內沒有支援的圖片")
                                        })?;
                                } else if task.archive.is_some() {
                                    playlist.refresh_metadata();
                                    task.path =
                                        playlist.files().first().cloned().ok_or_else(|| {
                                            std::io::Error::other("壓縮檔內沒有支援的圖片")
                                        })?;
                                }
                            }
                            Ok(())
                        })(
                        );
                        let result = preparation
                            .and_then(|()| load_or_take_cached(&mut decode_cache, &task.path))
                            .map(|(pixels, animated, metadata)| {
                                // 解碼無法中途停止；過期後不再掃描目錄或交付大型影像。
                                if version.load(Ordering::SeqCst) != task.id {
                                    return None;
                                }
                                if !task.reference
                                    && let Some(playlist) = &mut task.playlist
                                    && !playlist.try_select_existing(&task.path)
                                    && !playlist.contains_source(&task.path)
                                {
                                    playlist.scan_from_file(&task.path);
                                }
                                let info =
                                    crate::convenience::FileInfo::from_loaded(&task.path, metadata);
                                if !task.reference {
                                    prefetch_candidate = task.prefetch_next.take().or_else(|| {
                                        let pl = task.playlist.as_ref()?;
                                        let idx = pl.current_index()?;
                                        pl.files().get(idx + 1).cloned()
                                    });
                                }
                                Some(LoadedImage {
                                    preserve_date_filter: task.preserve_date_filter,
                                    info,
                                    opened_path: opened_path.canonicalize().unwrap_or(opened_path),
                                    path: task.path,
                                    pixels,
                                    playlist: task.playlist,
                                    archive: task.archive,
                                    reference: task.reference,
                                    animated,
                                })
                            });
                        let missing_codec = match &result {
                            Err(core_image::ImageError::CodecMissing { codec }) => Some(*codec),
                            _ => None,
                        };
                        let result = match result {
                            Ok(Some(loaded)) => Ok(loaded),
                            Ok(None) => continue,
                            Err(error) => Err(error.to_string()),
                        };
                        Completion::Read {
                            id: task.id,
                            reference: task.reference,
                            result: result.map(Box::new),
                            missing_codec,
                        }
                    }
                    Task::Write { id, path, image } => {
                        let result = core_image::save_image_atomic(
                            &image::DynamicImage::ImageRgba8((*image).clone()),
                            &path,
                        )
                        .map(|()| {
                            let mut playlist = ImagePlaylist::new();
                            playlist.scan_from_file(&path);
                            playlist
                        })
                        .map_err(|error| error.to_string());
                        Completion::Write {
                            id,
                            info: Box::new(crate::convenience::FileInfo::read(&path)),
                            path,
                            image,
                            result: result.map(Box::new),
                        }
                    }
                };
                if results.send(completion).is_err() {
                    break;
                }
                if let Some(ctx) = rp.get() {
                    ctx.request_repaint();
                }
                // 僅在佇列無新請求時於背景預解碼相鄰下一張圖片，不阻塞使用者連按切圖。
                if let Some(next_path) = prefetch_candidate {
                    match tasks.try_recv() {
                        Ok(next_task) => queued_task = Some(next_task),
                        Err(mpsc::TryRecvError::Empty) => {
                            try_prefetch_into_cache(&mut decode_cache, &next_path);
                        }
                        Err(mpsc::TryRecvError::Disconnected) => break,
                    }
                }
            }
        });
        Self {
            sender,
            receiver,
            counter: 0,
            main_version,
            reference_version,
            repaint,
            pending_main: None,
            pending_reference: None,
            pending_save: None,
        }
    }
}

impl DocumentIo {
    pub fn bind_repaint_ctx(&self, ctx: &egui::Context) {
        let _ = self.repaint.set(ctx.clone());
    }
    pub fn intended_index(&self, playlist: &ImagePlaylist) -> Option<usize> {
        self.pending_main
            .as_ref()
            .and_then(|pending| {
                playlist
                    .files()
                    .iter()
                    .position(|path| path == &pending.path)
            })
            .or_else(|| playlist.current_index())
    }
    pub fn cancel_reference(&mut self) {
        self.reference_version.store(0, Ordering::SeqCst);
        self.pending_reference = None;
    }
    pub fn cancel_main(&mut self) {
        self.main_version.store(0, Ordering::SeqCst);
        self.pending_main = None;
    }

    fn next_id(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }
}

impl ImageViewerApp {
    pub fn is_saving(&self) -> bool {
        self.document_io.pending_save.is_some() || self.animation_save.is_some()
    }
    pub fn is_document_busy(&self) -> bool {
        self.is_saving() || self.is_transforming() || self.is_recycling() || self.export.is_busy()
    }
    pub fn is_loading_image(&self) -> bool {
        self.document_io.pending_main.is_some()
    }

    pub(crate) fn enqueue_image(
        &mut self,
        path: PathBuf,
        archive: Option<ManagedArchiveSession>,
        reference: bool,
    ) -> Result<(), String> {
        self.enqueue_image_with_filter(path, archive, reference, false)
    }

    pub(crate) fn enqueue_image_with_filter(
        &mut self,
        path: PathBuf,
        archive: Option<ManagedArchiveSession>,
        reference: bool,
        preserve_date_filter: bool,
    ) -> Result<(), String> {
        if self.is_document_busy() {
            return Err("儲存進行中，請稍候再開啟圖片".into());
        }
        let id = self.document_io.next_id();
        // 同目錄切圖不深拷貝整份清單，亦不在 UI 執行緒複製萬筆路徑；改由背景只解碼圖片並計算預讀目標。
        let (playlist, prefetch_next) = if reference {
            (None, None)
        } else if let Some(archive) = &archive {
            let mut pl = ImagePlaylist::new();
            pl.set_sort(self.preferences.current.sort);
            pl.set_custom_list(archive.image_paths.clone());
            (Some(pl), None)
        } else if !path.is_dir() && self.playlist.contains_source(&path) {
            let prefetch = self
                .playlist
                .files()
                .iter()
                .position(|p| p == &path)
                .and_then(|idx| self.playlist.files().get(idx + 1).cloned());
            (None, prefetch)
        } else {
            let mut pl = ImagePlaylist::new();
            pl.set_sort(self.preferences.current.sort);
            (Some(pl), None)
        };
        if reference {
            self.document_io
                .reference_version
                .store(id, Ordering::SeqCst);
            self.document_io.pending_reference = Some(id);
        } else {
            self.document_io.main_version.store(id, Ordering::SeqCst);
            self.document_io.pending_main = Some(PendingRead {
                id,
                path: path.clone(),
                origin: self.session.as_ref().map(|s| s.active_image()),
                params: self.slider_params,
            });
        }
        if self
            .document_io
            .sender
            .send(Task::Read(Box::new(ReadTask {
                preserve_date_filter,
                sort: self.preferences.current.sort,
                id,
                path,
                playlist,
                prefetch_next,
                archive,
                reference,
            })))
            .is_err()
        {
            if reference {
                self.document_io.pending_reference = None;
            } else {
                self.document_io.cancel_main();
            }
            return Err("圖片背景工作已停止".into());
        }
        // 主圖載入中由狀態列持續顯示，不另發浮動通知；同時清除前一個操作的訊息。
        self.status_notification =
            reference.then(|| ("正在背景載入參考圖…".into(), Instant::now()));
        Ok(())
    }

    pub(crate) fn enqueue_save(&mut self, path: PathBuf) -> bool {
        if self.is_document_busy() || self.is_loading_image() {
            return false;
        }
        let Some(image) = self.session.as_ref().map(|s| s.committed_image()) else {
            return false;
        };
        let id = self.document_io.next_id();
        if self
            .document_io
            .sender
            .send(Task::Write { id, path, image })
            .is_err()
        {
            return false;
        }
        self.document_io.pending_save = Some(id);
        self.status_notification = Some(("正在背景儲存圖片…".into(), Instant::now()));
        true
    }

    /// 非阻塞交付；回傳的成功或錯誤只影響目前仍有效的請求。
    pub fn poll_document_io(&mut self) {
        while let Ok(completion) = self.document_io.receiver.try_recv() {
            match completion {
                Completion::ArchivePath { id, path } => {
                    if !self
                        .document_io
                        .pending_main
                        .as_ref()
                        .is_some_and(|pending| pending.id == id)
                    {
                        continue;
                    }
                    let Some(pending) = self.document_io.pending_main.take() else {
                        continue;
                    };
                    let changed = self.slider_params != pending.params
                        || match (pending.origin, self.session.as_ref()) {
                            (Some(origin), Some(session)) => {
                                !Arc::ptr_eq(&origin, &session.active_image())
                            }
                            (None, None) => false,
                            _ => true,
                        };
                    if changed && self.has_unsaved_changes() {
                        self.defer_leave(crate::navigation_guard::LeaveAction::ArchivePath(path));
                    } else {
                        self.start_archive_path(path);
                    }
                }
                Completion::Read {
                    id,
                    reference,
                    result,
                    missing_codec,
                } => {
                    let valid = if reference {
                        self.document_io.pending_reference == Some(id)
                    } else {
                        self.document_io
                            .pending_main
                            .as_ref()
                            .is_some_and(|p| p.id == id)
                    };
                    if !valid {
                        continue;
                    }
                    let attempted_path = if reference {
                        None
                    } else {
                        self.document_io
                            .pending_main
                            .as_ref()
                            .map(|pending| pending.path.clone())
                    };
                    let changed = if reference {
                        self.document_io.pending_reference = None;
                        false
                    } else {
                        let pending = self.document_io.pending_main.take();
                        pending.is_some_and(|p| {
                            self.slider_params != p.params
                                || match (p.origin, self.session.as_ref()) {
                                    (Some(origin), Some(session)) => {
                                        !Arc::ptr_eq(&origin, &session.active_image())
                                    }
                                    (None, None) => false,
                                    _ => true,
                                }
                        })
                    };
                    if !reference {
                        self.slideshow_loaded(result.is_ok(), Instant::now());
                    }
                    match result {
                        Ok(loaded) if !reference && changed && self.has_unsaved_changes() => {
                            self.defer_leave(crate::navigation_guard::LeaveAction::Loaded(loaded));
                        }
                        Ok(loaded) => self.install_loaded_image(*loaded),
                        Err(error) => {
                            // 缺少系統解碼元件時檔案本身無誤：保留最近清單並提供安裝指引。
                            if let Some(codec) = missing_codec {
                                self.codec_help = Some(codec);
                            } else if let Some(path) = attempted_path {
                                self.remove_recent(path);
                            }
                            let message = if self.slideshow.playing {
                                format!(
                                    "載入失敗：{error}；幻燈片已略過 {} 張",
                                    self.slideshow.failures
                                )
                            } else {
                                format!("載入失敗：{error}")
                            };
                            self.status_notification = Some((message, Instant::now()))
                        }
                    }
                }
                Completion::Write {
                    id,
                    path,
                    image,
                    result,
                    info,
                } => {
                    if self.document_io.pending_save != Some(id) {
                        continue;
                    }
                    self.document_io.pending_save = None;
                    match result {
                        Ok(mut playlist) => {
                            playlist.ensure_sort(self.preferences.current.sort);
                            let matches_current = self.session.as_ref().is_some_and(|session| {
                                Arc::ptr_eq(&image, &session.committed_image())
                            });
                            if let Some(session) = &mut self.session
                                && matches_current
                            {
                                // 同目錄儲存仍屬同一瀏覽範圍；新索引完成前也不得顯示其他日期。
                                if session.source_path().and_then(|source| source.parent())
                                    == path.parent()
                                {
                                    playlist.set_date_filter(
                                        self.playlist.date_filter().clone(),
                                        Some(&path),
                                    );
                                }
                                session.set_source_path(path);
                                session.mark_saved();
                                self.animated_source = false;
                                self.convenience.info = *info;
                                self.playlist = *playlist;
                            }
                            if !matches_current {
                                self.leave_guard.save_then_leave = false;
                                self.leave_guard.error =
                                    Some("快照已儲存，但目前內容已變更，已取消離開。".into());
                                self.status_notification =
                                    Some(("快照已儲存，目前變更仍未儲存".into(), Instant::now()));
                                continue;
                            }
                            self.status_notification = Some(("圖片已儲存".into(), Instant::now()));
                            if self.leave_guard.save_then_leave {
                                self.leave_guard.save_then_leave = false;
                                let _ = self.finish_pending_leave();
                            }
                        }
                        Err(error) => {
                            self.leave_guard.save_then_leave = false;
                            self.leave_guard.error =
                                Some(format!("儲存失敗，已保留目前工作：{error}"));
                            self.status_notification =
                                Some((format!("儲存失敗：{error}"), Instant::now()));
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn io_needs_repaint(&self) -> bool {
        self.is_loading_image()
            || self.document_io.pending_reference.is_some()
            || self.is_document_busy()
    }

    /// 僅供測試及非介面同步流程使用；畫面更新只呼叫非阻塞輪詢。
    pub fn wait_document_io(&mut self, timeout: Duration) -> bool {
        let start = Instant::now();
        loop {
            self.poll_export();
            self.poll_convenience();
            self.poll_file_actions();
            self.poll_document_io();
            if !self.io_needs_repaint() {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn decode_cache_hits_and_evicts_by_item_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for i in 0..3 {
            let p = dir.path().join(format!("img_{i}.png"));
            RgbaImage::from_pixel(8, 8, image::Rgba([i as u8 * 40, 20, 30, 255]))
                .save(&p)
                .unwrap();
            paths.push(p);
        }
        let mut cache = DecodeCache::new();
        for p in &paths {
            try_prefetch_into_cache(&mut cache, p);
        }
        assert_eq!(cache.len(), PREFETCH_MAX_ITEMS);
        let hit_stamp = file_stamp(&paths[2]).unwrap();
        assert!(cache.take(&paths[2], hit_stamp).is_some());
        assert_eq!(cache.len(), 1);
    }
}
