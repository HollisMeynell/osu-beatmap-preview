//! 模式支持的 Mod 查询接口。

use osu_beatmap_preview_core::model::mods::{supported_mod_tokens_for_level, ModSupportLevel};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInfo {
    pub token: String,
    pub parameterized: bool,
}

/// 返回指定模式在实时预览下支持的 Mod 列表（展示顺序即数组顺序）。
///
/// `mode` 接受 `standard` / `taiko` / `catch` / `mania`（也接受 `std` 与 `ctb`）。
#[wasm_bindgen(js_name = supportedMods)]
pub fn supported_mods(mode: &str) -> Result<JsValue, JsValue> {
    let mode_index = match mode.trim().to_ascii_lowercase().as_str() {
        "standard" | "std" => 0,
        "taiko" => 1,
        "catch" | "ctb" => 2,
        "mania" => 3,
        _ => {
            return Err(JsValue::from_str(&format!(
                "未知模式 '{mode}'，可选 standard/taiko/catch/mania"
            )))
        }
    };
    let items: Vec<ModInfo> = supported_mod_tokens_for_level(mode_index, ModSupportLevel::Realtime)
        .into_iter()
        .map(|token| {
            let parameterized = token == "DA";
            ModInfo {
                token,
                parameterized,
            }
        })
        .collect();
    let serializer = serde_wasm_bindgen::Serializer::new()
        .serialize_maps_as_objects(true)
        .serialize_missing_as_null(true);
    serde::Serialize::serialize(&items, &serializer).map_err(crate::js_error)
}
