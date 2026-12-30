//! app-ui 桌面程式核心模組

mod animation_save;
pub mod app;
pub mod archive_loader;
pub mod browsing;
pub mod canvas;
mod codec_help;
pub mod convenience;
pub mod debounce_queue;
mod display_texture;
mod document_io;
mod duplicate_preview_loader;
pub mod file_actions;
pub mod histogram_loader;
pub mod icons;
pub mod navigation_guard;
mod original_peek;
pub mod panels;
pub mod playlist;
pub mod preferences;
#[cfg(test)]
mod read_only_save_tests;
pub mod recent;
pub mod slideshow;
pub mod startup;
pub mod style_thumbnails;
#[doc(hidden)]
pub mod test_support;
pub mod theme;
pub mod thumbnail_loader;
mod toast;
pub mod widgets;

mod export_dialog;
pub mod geometry_editor;

pub mod toning_presets;

mod photo_browser;
mod photo_index;

mod image_clipboard;
