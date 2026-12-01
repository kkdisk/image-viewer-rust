//! 將 Windows 主執行緒堆疊由預設 1 MB 調為 8 MB。
//!
//! egui 0.37 在未最佳化的除錯建置中，單一幀的呼叫鏈堆疊用量會超過 1 MB，
//! 啟動即觸發 `STATUS_STACK_OVERFLOW`。8 MB 與 Linux／macOS 主執行緒預設值一致，
//! 只保留虛擬位址、不預先配置實體記憶體，發布建置同樣套用以保留餘裕。

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" {
        match env.as_str() {
            "msvc" => println!("cargo:rustc-link-arg-bins=/STACK:8388608"),
            "gnu" => println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"),
            _ => {}
        }
    }
}
