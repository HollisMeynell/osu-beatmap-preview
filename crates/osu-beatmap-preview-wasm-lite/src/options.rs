//! Lite 预览选项解析。

use osu_beatmap_preview_core::RealtimeOptions;
use wasm_bindgen::prelude::*;

pub(crate) struct ParsedOptions {
    pub(crate) realtime: RealtimeOptions,
    pub(crate) backend: String,
}

pub(crate) fn parse_preview_options(options: Option<JsValue>) -> ParsedOptions {
    let options = options.unwrap_or(JsValue::UNDEFINED);
    let mut realtime = RealtimeOptions::default();
    // Lite 不在 WASM 内混音，关闭打击音与故事板。
    realtime.audio.hitsound_enabled = false;
    realtime.storyboard_enabled = false;

    let mut backend = "webgpu".to_owned();

    if !options.is_undefined() && !options.is_null() {
        if let Some(enabled) = option_bool(&options, "showCursor") {
            std::sync::Arc::make_mut(&mut realtime.core_config)
                .render
                .standard
                .mp4
                .style
                .SHOW_CURSOR = enabled;
        }
        if let Some(enabled) = option_bool(&options, "showCatcher") {
            std::sync::Arc::make_mut(&mut realtime.core_config)
                .render
                .catch
                .mp4
                .style
                .SHOW_CATCHER = enabled;
        }
        if let Some(convert) = option_string(&options, "convert") {
            realtime.convert = Some(convert);
        }
        if let Ok(value) = js_sys::Reflect::get(&options, &JsValue::from_str("mods")) {
            if let Ok(values) = serde_wasm_bindgen::from_value::<Vec<String>>(value) {
                realtime.mods = values;
            }
        }
        if let Some(width) = option_u32(&options, "width") {
            realtime.render.width = width;
        }
        if let Some(height) = option_u32(&options, "height") {
            realtime.render.height = height;
        }
        if let Some(b) = option_string(&options, "backend") {
            backend = b;
        }
    }

    ParsedOptions { realtime, backend }
}

fn option_string(options: &JsValue, key: &str) -> Option<String> {
    js_sys::Reflect::get(options, &JsValue::from_str(key))
        .ok()
        .and_then(|value| value.as_string())
}

fn option_bool(options: &JsValue, key: &str) -> Option<bool> {
    js_sys::Reflect::get(options, &JsValue::from_str(key))
        .ok()
        .and_then(|value| value.as_bool())
}

fn option_u32(options: &JsValue, key: &str) -> Option<u32> {
    js_sys::Reflect::get(options, &JsValue::from_str(key))
        .ok()
        .and_then(|value| value.as_f64())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value as u32)
}
