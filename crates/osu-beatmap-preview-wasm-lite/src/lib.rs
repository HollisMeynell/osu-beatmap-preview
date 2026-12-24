//! 轻量级 WebAssembly 预览入口：仅解析单个 `.osu` 并按外部传入的绝对毫秒渲染。
//!
//! 不包含 `.osz` 解包、音频解码、PCM 混音、打击音、背景视频、故事板或 OSR 回放。

#[cfg(target_arch = "wasm32")]
mod gpu;
#[cfg(target_arch = "wasm32")]
mod mods;
#[cfg(target_arch = "wasm32")]
mod options;
#[cfg(target_arch = "wasm32")]
mod session;
#[cfg(target_arch = "wasm32")]
mod skin;

#[cfg(target_arch = "wasm32")]
pub use mods::supported_mods;
#[cfg(target_arch = "wasm32")]
pub use session::PreviewSession;

#[cfg(target_arch = "wasm32")]
use osu_beatmap_preview_core::{parse_beatmap_bytes, BeatmapInfo};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// 解析单个 `.osu` 字节并返回谱面基础信息。
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = beatmapInfo)]
pub fn beatmap_info(bytes: Vec<u8>) -> Result<JsValue, JsValue> {
    let beatmap = parse_beatmap_bytes(&bytes).map_err(js_error)?;
    let info = BeatmapInfo::from_beatmap(&beatmap);
    let serializer = serde_wasm_bindgen::Serializer::new()
        .serialize_maps_as_objects(true)
        .serialize_missing_as_null(true);
    serde::Serialize::serialize(&info, &serializer).map_err(js_error)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}
