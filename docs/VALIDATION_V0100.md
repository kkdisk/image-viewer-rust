# 0.10.0 驗證紀錄

日期：2026-11-30 起。範圍：快速修復與熱門風格濾鏡，規格 [SPEC_FILTER_PRESETS.md](SPEC_FILTER_PRESETS.md)。B1–B4、檢查點 1、2 與原生桌面驗收完成；已交付 0.10.0（見文末 Git 交付）。

## B1：演算法

- 新增 `core_image::filters`：6 種內建風格、快速修復（自動對比、自動白平衡、兩者合成、自動增強）、清晰度、融合核心與階段 A 快取。
- 黃金樣本 `crates/core-image/tests/data/filter_golden_v1.json`：31 個案例（6 風格 × 強度 {0, 40, 80, 100}、4 種快速修復、3 種「風格＋白平衡＋細部調整」組合），來源為 PyQt6 版提交 `afb4c3cb22cd2b8e9e7cc5d17d7c658443cd1e28` 的 NumPy 路徑，最大逐像素差 1（NumPy `rint` 與 `f32::round` 的取整差異）。
- D6：`ops.rs` 抽出白平衡與細部調整的單像素函式供舊 API 與融合核心共用；以 0.9.1 原始程式碼對照，210 組參數逐位元組相同（暫時測試，驗證後移除）。
- D5：清晰度模糊採自寫 Rayon 三次框形近似 `box_blur_rgb`，與真高斯內部差異 ≤ 5 階。

## B2：整合

- `AdjustmentParams` 新增 `quick_fix`、`style`；`is_identity` 計入濾鏡（風格強度 0 視為未套用）。
- `apply_adjustments_rgba` 改為「清晰度 → 融合核心 → 色調曲線」，只複製一次緩衝區；未啟用濾鏡時與 0.9.1 管線逐位元組相同（線性／平滑曲線 × 3 組參數回歸）。
- 預覽工作執行緒以 `session.identity()` 快取階段 A；計數測試確認拖動滑桿與強度不重算，換自動旗標只重算 LUT，換歷史節點或 `cancel_pending`（切圖、套用、取消、重設）整批失效並釋放。
- 調色預設集維持結構版本 1；匯入保留目前濾鏡選取，匯出檔不含濾鏡欄位，匯出對話框標題、選單提示與完成訊息皆註明。
- 套用一次只產生一個歷史節點（「套用濾鏡與調色」）；預覽、套用、PNG 輸出、Undo、Redo 像素一致。

## B3：介面

- 側欄調整頁：直方圖 → 快速修復 2×2 → 熱門風格 2×3 縮圖卡 → 強度滑桿 → 可收合的白平衡／細部調整／色調曲線 → 固定的重設／取消／套用。
- 縮圖卡由獨立背景工作依已提交底圖身分產生（112×76 置中裁切、強度 80），身分不符立即清空；全解析度縮小只在背景執行緒。
- 自動化測試：內寬 216／256／396 px 搭配 1×／1.5×／2× DPI 無超出或裁切；點選選取／取消並保留強度；互斥規則；強度只在選取風格時送出；快速切圖、套用後與清圖不顯示舊縮圖；焦點在風格卡或快速修復按鈕時方向鍵不切圖（含無焦點對照組）。
- 全工作區 254 項通過、0 失敗；Clippy、格式通過。原生桌面外觀與操作待使用者驗收。

## B4：原生回報與修正

- 使用者 2026-11-30 回報「按下濾鏡後主畫面閃一下顯示無影像資料、縮圖列也像重新載入」並附錄影。逐格分析錄影：
  - 錄影使用的是除錯建置（`target/debug`，未最佳化；當時發布建置仍是 0.9.1，不含濾鏡），切圖後主畫面空白 4.5–8.8 秒、縮圖列沙漏久留皆源於此。
  - 確認的缺陷：顯示紋理在來源換成另一張影像時立即清空，預覽結果交付到背景重採樣完成之間畫布顯示「無影像資料」（調色滑桿亦有，濾鏡運算較久而明顯）。修正：同一文件、相同尺寸的新來源（預覽、套用、復原）保留舊紋理到新紋理完成；換文件或尺寸改變（裁切）仍立即清空。新增回歸測試涵蓋四種情況。
  - 縮圖列：濾鏡流程不會清除縮圖快取（快取每 2 秒只以檔案時間戳記複查，未變更不重新解碼）；錄影中固定位置的沙漏屬單一檔案縮圖載入問題，與濾鏡無關，另行追蹤。
- 文件：CHANGELOG、README、FEATURE_CHECKLIST、ROADMAP、RESOURCE_MEASUREMENTS 已更新。

## 原生桌面

- 使用者於 2026-11-30 以發布建置重測回報沒有問題（預覽不再閃爍、切圖顯示、24MP 拖動強度體感），D4 維持去抖即時預覽。

## 檢查點 2

- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`git diff --check` 通過。
- `cargo test --workspace --locked --offline`：255 項通過、0 失敗、10 項忽略。
- 發布建置 `cargo build --release -p app-ui --locked --offline` 通過；執行檔 7,450,624 位元組（0.9.1 為 7,348,224），低於 15,000,000 位元組限制。
- 五個工作區套件同步 0.10.0；Cargo.lock 只變更這五個套件版本，另有 core-image 測試用 `serde_json` 引用（版本沿用 app-ui 已鎖定的 1.0.151）。改版後重跑格式、Clippy、全工作區測試（255 項通過）與發布建置。
- `scripts/package_windows.ps1` 通過；ZIP 只含 `app-ui.exe`（7,450,624 位元組，低於 15,000,000 位元組限制），內嵌版本字串 `v0.10.0` 核對通過（執行檔中的 `0.9.1` 僅為相依套件 `miniz_oxide-0.9.1` 原始碼路徑）。
- EXE SHA-256：`1888cc2ae3927bf3a36c46a7e743df795a11488de2e661deb32ab2567bdf7e40`。
- ZIP SHA-256：`2c171c0705df191d3e16c81407a28e90b200b441fb7447e978574ffd41e8b025`（`dist/rust-image-viewer-0.10.0-windows-x64.zip`）。

## 檢查點 1

- `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings` 通過。
- `cargo test --workspace`：247 項通過、0 失敗、10 項忽略（含 3 項手動量測）。

### 效能量測

環境：Intel Core i5-1235U（12 執行緒），發布建置，合成漸層圖。量測期間另有 IDE 等背景程序占用 CPU，三次執行間差異達 2–4 倍，下表列最佳與最差值；B4 需在空閒環境重測。重跑指令：`cargo test -p core-image --release --test filters_measure -- --ignored --nocapture --test-threads=1`。

| 項目 | 12MP（4000×3000） | 24MP（6000×4000） |
| :--- | ---: | ---: |
| 清晰度首次計算 | 156–936 ms | 302–1663 ms |
| 自動增強 LUT | 13–81 ms | 24–134 ms |
| 首次預覽（自動增強＋清晰度＋風格，含階段 A） | 415–1143 ms | 957–1885 ms |
| 拖動強度（快取命中） | 139–347 ms | 313–590 ms |
| 僅白平衡＋細部調整（對照） | 44–146 ms | 104–252 ms |

24MP、σ=12 模糊比較：`imageops::fast_blur` 1310–2669 ms、`imageops::blur` 2034–7273 ms、`box_blur_rgb` 244–1034 ms。

### 資源

- 階段 A 快取在預覽工作執行緒內持有一張清晰度輸出（24MP 約 96 MB），`cancel_pending` 後釋放。
- `box_blur_rgb` 計算期間另需兩個同尺寸暫存緩衝區（24MP 約 192 MB），計算結束即釋放。`RESOURCE_MEASUREMENTS.md` 於 B4 更新。

## Git 交付完成

- 交付提交 `3b6e61d2a050c3ecad8bd51c2c53cd0ee6d8a29f` 已推送 main；[該提交 CI](https://github.com/kkdisk/image-viewer-rust/actions/runs/46367278274) 通過（quality 成功，release 僅標籤觸發而略過）後才建立標籤。
- 附註標籤 `v0.10.0` 已推送；標籤物件 `cefe84d12c9dd378307c0bb093f34b8981ead5f2`，遠端解析正確指向上述提交。
- [標籤 CI](https://github.com/kkdisk/image-viewer-rust/actions/runs/46368365371) 完整通過（quality、release 皆成功），已建立 Release **草稿** `v0.10.0`，附 `rust-image-viewer-0.10.0-windows-x64.zip` 與 `.sha256`；尚未公開發布。
- CI 產物 ZIP SHA-256：`a4656fcfb309baed14968862a46053ad8e0886d8a00f92f88335bde8cfb8b40c`。與上方本機封裝雜湊不同屬預期（各自建置與壓縮時間戳記不同）。
- 本節為後續文件提交，保留 v0.10.0 指向已通過 CI 的交付提交。
