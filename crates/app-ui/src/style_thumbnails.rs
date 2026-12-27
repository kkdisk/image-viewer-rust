//! 熱門風格縮圖卡：背景以已提交底圖產生 6 張樣本，結果依底圖身分（文件 id、歷史節點 id）核對。
//!
//! 全解析度底圖的縮小只在背景執行緒進行；等待中的工作只保留最新一筆。

use core_image::filters::{
    ColorPipeline, DEFAULT_STYLE_STRENGTH, StyleId, StyleSelection, apply_color_pipeline,
};
use image::RgbaImage;
use std::sync::{Arc, Mutex, mpsc};

/// 縮圖卡樣本尺寸（寬 × 高）。
pub const SAMPLE_WIDTH: u32 = 112;
pub const SAMPLE_HEIGHT: u32 = 76;

type Identity = (u64, u64);
type PendingJob = Arc<Mutex<Option<(Identity, Arc<RgbaImage>)>>>;

/// 縮小並置中裁切為 112×76 樣本（短邊不足時放大）。
pub fn sample_from_base(base: &RgbaImage) -> RgbaImage {
    let (w, h) = base.dimensions();
    if w == 0 || h == 0 {
        return RgbaImage::new(SAMPLE_WIDTH, SAMPLE_HEIGHT);
    }
    let scale = (SAMPLE_WIDTH as f64 / w as f64).max(SAMPLE_HEIGHT as f64 / h as f64);
    let tw = ((w as f64 * scale).ceil() as u32).max(SAMPLE_WIDTH);
    let th = ((h as f64 * scale).ceil() as u32).max(SAMPLE_HEIGHT);
    let scaled = if tw <= w && th <= h {
        image::imageops::thumbnail(base, tw, th)
    } else {
        image::imageops::resize(base, tw, th, image::imageops::FilterType::Triangle)
    };
    let x = (tw - SAMPLE_WIDTH) / 2;
    let y = (th - SAMPLE_HEIGHT) / 2;
    image::imageops::crop_imm(&scaled, x, y, SAMPLE_WIDTH, SAMPLE_HEIGHT).to_image()
}

/// 依 `StyleId::ALL` 順序對樣本套用各風格（強度 80，不疊加滑桿、快速修復或曲線）。
pub fn render_style_samples(sample: &RgbaImage) -> Vec<RgbaImage> {
    StyleId::ALL
        .iter()
        .map(|&id| {
            apply_color_pipeline(
                sample,
                &ColorPipeline {
                    style: Some(StyleSelection::new(id, DEFAULT_STYLE_STRENGTH)),
                    ..Default::default()
                },
            )
        })
        .collect()
}

pub struct StyleThumbnailResult {
    pub identity: Identity,
    pub images: Vec<RgbaImage>,
}

pub struct StyleThumbnailLoader {
    pending: PendingJob,
    wake: mpsc::SyncSender<()>,
    results: mpsc::Receiver<StyleThumbnailResult>,
    repaint: Arc<std::sync::OnceLock<egui::Context>>,
}

impl Default for StyleThumbnailLoader {
    fn default() -> Self {
        let pending: PendingJob = Arc::new(Mutex::new(None));
        let worker_pending = Arc::clone(&pending);
        let repaint = Arc::new(std::sync::OnceLock::<egui::Context>::new());
        let rp = Arc::clone(&repaint);
        let (wake, receiver) = mpsc::sync_channel(1);
        let (sender, results) = mpsc::channel();
        std::thread::spawn(move || {
            while receiver.recv().is_ok() {
                let job = match worker_pending.lock() {
                    Ok(mut slot) => slot.take(),
                    Err(_) => break,
                };
                let Some((identity, base)) = job else {
                    continue;
                };
                let sample = sample_from_base(&base);
                // 縮小後即釋放底圖參照，避免切圖後仍持有大圖。
                drop(base);
                let images = render_style_samples(&sample);
                if sender
                    .send(StyleThumbnailResult { identity, images })
                    .is_err()
                {
                    break;
                }
                if let Some(ctx) = rp.get() {
                    ctx.request_repaint();
                }
            }
        });
        Self {
            pending,
            wake,
            results,
            repaint,
        }
    }
}

impl StyleThumbnailLoader {
    pub fn bind_repaint_ctx(&self, ctx: &egui::Context) {
        let _ = self.repaint.set(ctx.clone());
    }
    pub fn request(&self, identity: Identity, base: Arc<RgbaImage>) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = Some((identity, base));
        }
        let _ = self.wake.try_send(());
    }

    /// 捨棄尚未開始的工作（切圖、清圖時避免持有舊底圖）。
    pub fn cancel(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = None;
        }
    }

    pub fn poll(&self) -> Option<StyleThumbnailResult> {
        self.results.try_recv().ok()
    }
}

/// 介面端狀態：只顯示與目前底圖身分相符的縮圖。
#[derive(Default)]
pub struct StyleThumbnails {
    loader: StyleThumbnailLoader,
    requested: Option<Identity>,
    textures: Option<(Identity, Vec<egui::TextureHandle>)>,
}

impl StyleThumbnails {
    pub fn bind_repaint_ctx(&self, ctx: &egui::Context) {
        self.loader.bind_repaint_ctx(ctx);
    }
    /// 依目前底圖同步：身分改變立即清空舊縮圖，`visible` 時才排入背景工作。
    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        current: Option<(Identity, Arc<RgbaImage>)>,
        visible: bool,
    ) {
        let Some((identity, base)) = current else {
            self.clear();
            return;
        };
        if self
            .textures
            .as_ref()
            .is_some_and(|(id, _)| *id != identity)
        {
            self.textures = None;
        }
        if visible && self.textures.is_none() && self.requested != Some(identity) {
            self.loader.request(identity, base);
            self.requested = Some(identity);
        }
        while let Some(result) = self.loader.poll() {
            if result.identity != identity {
                continue;
            }
            let textures = result
                .images
                .iter()
                .zip(StyleId::ALL)
                .map(|(image, id)| {
                    ctx.load_texture(
                        format!("style_thumbnail_{id:?}"),
                        egui::ColorImage::from_rgba_unmultiplied(
                            [image.width() as usize, image.height() as usize],
                            image.as_raw(),
                        ),
                        egui::TextureOptions::LINEAR,
                    )
                })
                .collect();
            self.textures = Some((identity, textures));
        }
    }

    pub fn clear(&mut self) {
        self.loader.cancel();
        self.requested = None;
        self.textures = None;
        while self.loader.poll().is_some() {}
    }

    /// 等待背景結果中（供排程重繪）。
    pub fn is_pending(&self) -> bool {
        self.requested.is_some() && self.textures.is_none()
    }

    /// 與目前底圖相符的 6 張縮圖（依 `StyleId::ALL` 順序）。
    pub fn textures(&self, identity: Option<Identity>) -> Option<&[egui::TextureHandle]> {
        self.textures
            .as_ref()
            .filter(|(id, _)| Some(*id) == identity)
            .map(|(_, textures)| textures.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(
        thumbs: &mut StyleThumbnails,
        ctx: &egui::Context,
        current: (Identity, Arc<RgbaImage>),
    ) {
        let start = std::time::Instant::now();
        while thumbs.textures(Some(current.0)).is_none() {
            thumbs.sync(ctx, Some(current.clone()), true);
            assert!(start.elapsed() < std::time::Duration::from_secs(10));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn samples_are_center_cropped_and_match_style_pipeline() {
        let wide = RgbaImage::from_fn(1000, 200, |x, _| image::Rgba([(x / 4) as u8, 0, 0, 255]));
        let sample = sample_from_base(&wide);
        assert_eq!(sample.dimensions(), (SAMPLE_WIDTH, SAMPLE_HEIGHT));
        // 置中裁切：中央像素來自原圖中央附近。
        assert!((sample.get_pixel(56, 38)[0] as i32 - 125).abs() <= 6);
        let tiny = RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        assert_eq!(sample_from_base(&tiny).dimensions(), (112, 76));
        let rendered = render_style_samples(&sample);
        assert_eq!(rendered.len(), 6);
        assert_ne!(rendered[0], rendered[5]);
    }

    #[test]
    fn stale_identity_is_cleared_and_never_shown() {
        let ctx = egui::Context::default();
        let mut thumbs = StyleThumbnails::default();
        let a = (
            (1, 1),
            Arc::new(RgbaImage::from_pixel(
                64,
                48,
                image::Rgba([200, 30, 30, 255]),
            )),
        );
        let b = (
            (2, 1),
            Arc::new(RgbaImage::from_pixel(
                64,
                48,
                image::Rgba([30, 30, 200, 255]),
            )),
        );
        // 不可見時不排工作。
        thumbs.sync(&ctx, Some(a.clone()), false);
        assert!(!thumbs.is_pending());
        wait(&mut thumbs, &ctx, a.clone());
        // 快速切到 B：立刻不再提供 A 的縮圖。
        thumbs.sync(&ctx, Some(b.clone()), true);
        assert!(thumbs.textures(Some(a.0)).is_none());
        assert!(thumbs.textures(Some(b.0)).is_none());
        wait(&mut thumbs, &ctx, b.clone());
        // 同文件新歷史節點（套用後）亦視為新底圖。
        let b2 = ((2, 2), b.1.clone());
        thumbs.sync(&ctx, Some(b2.clone()), true);
        assert!(thumbs.textures(Some(b2.0)).is_none());
        // 清圖：全部清空。
        thumbs.sync(&ctx, None, true);
        assert!(thumbs.textures(Some(b2.0)).is_none() && !thumbs.is_pending());
    }
}
