//! 有界像素工作：一項執行、一項最新等待，調色與幾何共用同一工作執行緒。
//!
//! 調色工作帶有底圖身分（文件 id、歷史節點 id）時，工作執行緒內以該身分快取階段 A
//! （快速修復 LUT、清晰度輸出）；身分改變或 `cancel_pending` 時整批丟棄。
use core_image::{
    AdjustmentParams, apply_adjustments_rgba, apply_adjustments_rgba_cached,
    filters::BaseStageCache, geometry::EditOperation,
};
use image::RgbaImage;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};

/// 滑桿拖曳期間使用的互動代理預覽長邊上限（像素）。
pub const PROXY_MAX_SIDE: u32 = 1600;
/// 啟用互動代理預覽的最小來源總像素數（4MP 以上）。
pub const PROXY_MIN_PIXELS: usize = 4_000_000;

#[derive(Clone, Copy)]
pub enum PixelOperation {
    Adjust(AdjustmentParams),
    /// 互動拖曳期間使用的縮小代理預覽；絕不可直接寫入 `session.preview_image`。
    AdjustProxy(AdjustmentParams),
    Geometry(EditOperation),
}
struct Task {
    id: u64,
    source: Arc<RgbaImage>,
    identity: Option<(u64, u64)>,
    operation: PixelOperation,
}
pub struct AdjustmentResult {
    pub request_id: u64,
    pub identity: Option<(u64, u64)>,
    pub operation: PixelOperation,
    pub pixels: Result<Arc<RgbaImage>, String>,
}
pub struct AdjustmentDebouncer {
    version: Arc<AtomicU64>,
    pending: Arc<Mutex<Option<Task>>>,
    wake: mpsc::SyncSender<()>,
    result: Arc<Mutex<Option<AdjustmentResult>>>,
    busy: Arc<AtomicBool>,
    release_cache: Arc<AtomicBool>,
    stats: Arc<StageStats>,
    repaint: Arc<std::sync::OnceLock<egui::Context>>,
}
/// 工作執行緒實際計算階段 A 的累計次數與目前快取持有量（供測試與資源量測）。
#[derive(Default)]
pub struct StageStats {
    pub quick_fix_runs: AtomicU64,
    pub clarity_runs: AtomicU64,
    pub retained_bytes: AtomicU64,
}
impl Default for AdjustmentDebouncer {
    fn default() -> Self {
        Self::new()
    }
}
impl AdjustmentDebouncer {
    pub fn new() -> Self {
        let version = Arc::new(AtomicU64::new(0));
        let pending = Arc::new(Mutex::new(None::<Task>));
        let busy = Arc::new(AtomicBool::new(false));
        let (wake, requests) = mpsc::sync_channel(1);
        let result = Arc::new(Mutex::new(None));
        let output = result.clone();
        let release_cache = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(StageStats::default());
        let repaint = Arc::new(std::sync::OnceLock::<egui::Context>::new());
        let (v, p, b) = (version.clone(), pending.clone(), busy.clone());
        let (release, st, rp) = (release_cache.clone(), stats.clone(), repaint.clone());
        std::thread::spawn(move || {
            let mut stage: Option<((u64, u64), BaseStageCache)> = None;
            let mut proxy_stage: Option<((u64, u64), Arc<RgbaImage>, BaseStageCache)> = None;
            while requests.recv().is_ok() {
                if release.swap(false, Ordering::SeqCst) {
                    stage = None;
                    proxy_stage = None;
                    st.retained_bytes.store(0, Ordering::SeqCst);
                }
                let task = match p.lock() {
                    Ok(mut slot) => {
                        let task = slot.take();
                        // 取走等待工作時即標記，讓取消後切換工具仍能看見尚在執行的工作。
                        if task.is_some() {
                            b.store(true, Ordering::SeqCst);
                        }
                        task
                    }
                    Err(_) => break,
                };
                let Some(task) = task else {
                    continue;
                };
                if task.id != v.load(Ordering::SeqCst) {
                    b.store(false, Ordering::SeqCst);
                    continue;
                }
                let pixels = match task.operation {
                    PixelOperation::Adjust(params) => Ok(match task.identity {
                        Some(identity) => {
                            if stage.as_ref().is_none_or(|(key, _)| *key != identity) {
                                stage = Some((identity, BaseStageCache::default()));
                            }
                            let cache = &mut stage.as_mut().expect("剛建立的快取").1;
                            let (quick, clarity) = (cache.quick_fix_runs(), cache.clarity_runs());
                            let out = apply_adjustments_rgba_cached(&task.source, &params, cache);
                            st.quick_fix_runs
                                .fetch_add(cache.quick_fix_runs() - quick, Ordering::SeqCst);
                            st.clarity_runs
                                .fetch_add(cache.clarity_runs() - clarity, Ordering::SeqCst);
                            let proxy_bytes = proxy_stage
                                .as_ref()
                                .map_or(0, |(_, img, c)| img.as_raw().len() + c.retained_bytes());
                            st.retained_bytes.store(
                                (cache.retained_bytes() + proxy_bytes) as u64,
                                Ordering::SeqCst,
                            );
                            out
                        }
                        None => apply_adjustments_rgba(&task.source, &params),
                    }),
                    PixelOperation::AdjustProxy(params) => Ok(match task.identity {
                        Some(identity) => {
                            if proxy_stage
                                .as_ref()
                                .is_none_or(|(key, _, _)| *key != identity)
                            {
                                let proxy_base =
                                    Arc::new(core_image::display_preview::display_preview(
                                        task.source.as_ref(),
                                        PROXY_MAX_SIDE,
                                    ));
                                proxy_stage =
                                    Some((identity, proxy_base, BaseStageCache::default()));
                            }
                            let (_, proxy_base, cache) = proxy_stage.get_or_insert_with(|| {
                                let proxy_base =
                                    Arc::new(core_image::display_preview::display_preview(
                                        task.source.as_ref(),
                                        PROXY_MAX_SIDE,
                                    ));
                                (identity, proxy_base, BaseStageCache::default())
                            });
                            let out = apply_adjustments_rgba_cached(proxy_base, &params, cache);
                            let full_bytes = stage.as_ref().map_or(0, |(_, c)| c.retained_bytes());
                            let proxy_bytes = proxy_base.as_raw().len() + cache.retained_bytes();
                            st.retained_bytes
                                .store((full_bytes + proxy_bytes) as u64, Ordering::SeqCst);
                            out
                        }
                        None => {
                            let proxy_base = core_image::display_preview::display_preview(
                                task.source.as_ref(),
                                PROXY_MAX_SIDE,
                            );
                            apply_adjustments_rgba(&proxy_base, &params)
                        }
                    }),
                    PixelOperation::Geometry(op) => {
                        op.apply(&task.source).map_err(|e| e.to_string())
                    }
                }
                .map(Arc::new);
                b.store(false, Ordering::SeqCst);
                if let Ok(mut slot) = output.lock()
                    && task.id == v.load(Ordering::SeqCst)
                {
                    *slot = Some(AdjustmentResult {
                        request_id: task.id,
                        identity: task.identity,
                        operation: task.operation,
                        pixels,
                    });
                    if let Some(ctx) = rp.get() {
                        ctx.request_repaint();
                    }
                }
            }
        });
        Self {
            version,
            pending,
            wake,
            result,
            busy,
            release_cache,
            stats,
            repaint,
        }
    }
    pub fn bind_repaint_ctx(&self, ctx: &egui::Context) {
        let _ = self.repaint.set(ctx.clone());
    }
    pub fn request(&self, source: Arc<RgbaImage>, params: AdjustmentParams) -> u64 {
        self.submit(source, None, PixelOperation::Adjust(params))
    }
    pub fn submit(
        &self,
        source: Arc<RgbaImage>,
        identity: Option<(u64, u64)>,
        operation: PixelOperation,
    ) -> u64 {
        // 先排除已完成舊結果，讓最新工作有交付空間。
        if let Ok(mut slot) = self.result.lock() {
            *slot = None;
        }
        let id = self.version.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut slot) = self.pending.lock() {
            *slot = Some(Task {
                id,
                source,
                identity,
                operation,
            });
        }
        let _ = self.wake.try_send(());
        id
    }
    pub fn latest_request_id(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }
    /// 取消等待與未交付結果，並請工作執行緒釋放階段 A 快取（切圖、套用、取消、重設皆經此處）。
    pub fn cancel_pending(&self) {
        // 先使舊工作失效並清空佇列，最後才喚醒工作執行緒釋放快取；
        // 否則執行緒可能在空窗中取走 id 仍有效的舊工作並白算一次。
        self.version.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut slot) = self.pending.lock() {
            *slot = None;
        }
        if let Ok(mut slot) = self.result.lock() {
            *slot = None;
        }
        self.release_cache.store(true, Ordering::SeqCst);
        let _ = self.wake.try_send(());
    }
    pub fn poll(&self) -> Option<AdjustmentResult> {
        let item = self.result.lock().ok()?.take()?;
        (item.request_id == self.latest_request_id()).then_some(item)
    }
    pub fn is_computing(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    pub fn stage_stats(&self) -> &StageStats {
        &self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_image::filters::{QuickFixFlags, StyleId, StyleSelection};

    fn wait_for(worker: &AdjustmentDebouncer, id: u64) -> AdjustmentResult {
        let start = std::time::Instant::now();
        loop {
            if let Some(result) = worker.poll() {
                assert_eq!(result.request_id, id);
                return result;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(10));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn stage_a_is_cached_per_identity_and_released_on_cancel() {
        let worker = AdjustmentDebouncer::new();
        let source = Arc::new(RgbaImage::from_fn(96, 64, |x, y| {
            image::Rgba([(x * 2) as u8, (y * 3) as u8, ((x + y) * 2) as u8, 255])
        }));
        let mut params = AdjustmentParams {
            quick_fix: QuickFixFlags {
                auto_enhance: true,
                clarity: true,
                ..Default::default()
            },
            style: Some(StyleSelection::new(StyleId::FujiFilm, 80)),
            ..Default::default()
        };
        let stats = worker.stage_stats();
        // 拖動其他滑桿與強度：階段 A 只算一次，結果與無快取管線一致。
        for step in 0..6 {
            params.brightness = 1.0 + step as f32 * 0.05;
            params.style = Some(StyleSelection::new(StyleId::FujiFilm, 50 + step * 10));
            let id = worker.submit(source.clone(), Some((1, 1)), PixelOperation::Adjust(params));
            let result = wait_for(&worker, id);
            assert_eq!(
                *result.pixels.unwrap(),
                apply_adjustments_rgba(&source, &params)
            );
        }
        assert_eq!(stats.quick_fix_runs.load(Ordering::SeqCst), 1);
        assert_eq!(stats.clarity_runs.load(Ordering::SeqCst), 1);
        assert_eq!(
            stats.retained_bytes.load(Ordering::SeqCst),
            source.as_raw().len() as u64
        );

        // 換一組自動旗標只重算 LUT，不重算清晰度。
        params.quick_fix = params
            .quick_fix
            .toggled(core_image::filters::QuickFixItem::AutoContrast, true);
        let id = worker.submit(source.clone(), Some((1, 1)), PixelOperation::Adjust(params));
        wait_for(&worker, id);
        assert_eq!(stats.quick_fix_runs.load(Ordering::SeqCst), 2);
        assert_eq!(stats.clarity_runs.load(Ordering::SeqCst), 1);

        // 歷史節點改變（如套用後）：整批失效。
        let id = worker.submit(source.clone(), Some((1, 2)), PixelOperation::Adjust(params));
        wait_for(&worker, id);
        assert_eq!(stats.quick_fix_runs.load(Ordering::SeqCst), 3);
        assert_eq!(stats.clarity_runs.load(Ordering::SeqCst), 2);

        // 取消（切圖、取消、重設）：釋放快取，同身分再次請求須重算。
        worker.cancel_pending();
        let start = std::time::Instant::now();
        while stats.retained_bytes.load(Ordering::SeqCst) != 0 {
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let id = worker.submit(source.clone(), Some((1, 2)), PixelOperation::Adjust(params));
        wait_for(&worker, id);
        assert_eq!(stats.clarity_runs.load(Ordering::SeqCst), 3);
    }
    #[test]
    fn rapid_requests_keep_bounded_sources_and_deliver_latest() {
        let worker = AdjustmentDebouncer::new();
        let source = Arc::new(RgbaImage::new(64, 64));
        let mut last = 0;
        for _ in 0..1000 {
            last = worker.submit(
                source.clone(),
                Some((7, 3)),
                PixelOperation::Geometry(EditOperation::Resize {
                    width: 32,
                    height: 32,
                    filter: core_image::geometry::ResizeFilter::Pixel,
                }),
            );
        }
        assert!(
            Arc::strong_count(&source) <= 3,
            "來源只應由呼叫端、執行中及最新等待工作持有"
        );
        let start = std::time::Instant::now();
        loop {
            if let Some(result) = worker.poll() {
                assert_eq!(result.request_id, last);
                assert_eq!(result.identity, Some((7, 3)));
                assert_eq!(result.pixels.unwrap().dimensions(), (32, 32));
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        worker.submit(
            source,
            Some((7, 3)),
            PixelOperation::Adjust(AdjustmentParams::default()),
        );
        worker.cancel_pending();
        let start = std::time::Instant::now();
        while worker.is_computing() {
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(worker.poll().is_none());
    }

    #[test]
    fn proxy_preview_returns_downscaled_result_without_changing_source() {
        let worker = AdjustmentDebouncer::new();
        let source = Arc::new(RgbaImage::from_pixel(
            2400,
            1800,
            image::Rgba([100, 120, 140, 255]),
        ));
        let params = AdjustmentParams {
            brightness: 1.25,
            ..Default::default()
        };
        let id = worker.submit(
            Arc::clone(&source),
            Some((9, 1)),
            PixelOperation::AdjustProxy(params),
        );
        let result = wait_for(&worker, id);
        let proxy = result.pixels.unwrap();
        assert_eq!(proxy.dimensions(), (PROXY_MAX_SIDE, 1200));
        assert_eq!(source.get_pixel(0, 0).0, [100, 120, 140, 255]);
    }
}
