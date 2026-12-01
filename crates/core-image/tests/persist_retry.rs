//! 原子替換遇到 Windows 暫時性鎖定（防毒、搜尋索引、雲端同步開著目標檔）時的重試行為。
#![cfg(windows)]

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use core_image::io::{persist_noclobber_with_retry, persist_with_retry};
use tempfile::NamedTempFile;

/// 只允許讀取共用、不允許刪除共用：與防毒掃描開檔相同，會讓替換失敗。
const FILE_SHARE_READ: u32 = 0x1;

fn lock(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .unwrap()
}

fn temp_with(dir: &Path, bytes: &[u8]) -> NamedTempFile {
    let mut temp = NamedTempFile::new_in(dir).unwrap();
    temp.write_all(bytes).unwrap();
    temp
}

#[test]
fn short_lock_is_retried_until_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("a.png");
    std::fs::write(&target, b"old").unwrap();
    let handle = lock(&target);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(handle);
    });
    persist_with_retry(temp_with(dir.path(), b"new"), &target).unwrap();
    release.join().unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
}

#[test]
fn persistent_lock_fails_and_keeps_original() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("a.png");
    std::fs::write(&target, b"old").unwrap();
    let _handle = lock(&target);
    let error = persist_with_retry(temp_with(dir.path(), b"new"), &target).unwrap_err();
    assert!(matches!(error.raw_os_error(), Some(5 | 32)), "{error:?}");
    drop(_handle);
    assert_eq!(std::fs::read(&target).unwrap(), b"old");
    // 失敗時暫存檔隨錯誤刪除，不殘留在目標資料夾。
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn noclobber_does_not_retry_existing_target() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("preset.json");
    std::fs::write(&target, b"old").unwrap();
    let start = std::time::Instant::now();
    let error = persist_noclobber_with_retry(temp_with(dir.path(), b"new"), &target).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "已存在不應重試"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"old");
}
