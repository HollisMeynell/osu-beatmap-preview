//! Lite 预览会话：接受单个 `.osu` 字节，由宿主传入绝对毫秒时间驱动 GPU 渲染。

use osu_beatmap_preview_core::{parse_beatmap_bytes, RealtimeSession, ResourceBundle};
use wasm_bindgen::prelude::*;

use crate::gpu::WebRenderer;
use crate::options::parse_preview_options;

/// 连续拿不到 surface 超过这个时长就报错，不再静默黑屏。
const SURFACE_FAILURE_LIMIT_MS: f64 = 1000.0;

fn wall_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map(|performance| performance.now())
        .unwrap_or_else(js_sys::Date::now)
}

#[wasm_bindgen]
pub struct PreviewSession {
    inner: RealtimeSession,
    gpu: WebRenderer,
    surface_failure_since: Option<f64>,
}

#[wasm_bindgen]
impl PreviewSession {
    /// 用单个 `.osu` 文件的字节和 Canvas 创建轻量预览会话。
    ///
    /// `options`：`{ width?, height?, backend?, mods?, convert?, showCursor?, showCatcher? }`。
    #[wasm_bindgen(js_name = create)]
    pub async fn create(
        bytes: Vec<u8>,
        canvas: web_sys::HtmlCanvasElement,
        options: Option<JsValue>,
    ) -> Result<PreviewSession, JsValue> {
        let beatmap = parse_beatmap_bytes(&bytes).map_err(crate::js_error)?;
        let parsed = parse_preview_options(options);
        let bundle = ResourceBundle::new(beatmap);
        let session = RealtimeSession::from_bundle(bundle, parsed.realtime).map_err(crate::js_error)?;

        let (width, height) = session.options().render.dimensions();
        let gpu = WebRenderer::create(canvas, width, height, &parsed.backend).await?;

        Ok(Self {
            inner: session,
            gpu,
            surface_failure_since: None,
        })
    }

    /// 按谱面绝对毫秒时间渲染一帧到 Canvas。
    ///
    /// 拒绝非有限值。成功提交返回 `true`，GPU 忙碌或画布暂时不可绘制返回 `false`；
    /// 永久错误抛出异常。
    #[wasm_bindgen(js_name = renderAt)]
    pub fn render_at(&mut self, chart_ms: f64) -> Result<bool, JsValue> {
        if !chart_ms.is_finite() {
            return Err(JsValue::from_str("渲染时间必须是有限数字"));
        }
        if self.gpu.renderer.frame_pending() {
            return Ok(false);
        }
        let scene = self
            .inner
            .scene_at_absolute(chart_ms.round() as i64)
            .map_err(crate::js_error)?;
        let Some(frame) = self.acquire_surface()? else {
            return Ok(false);
        };
        let view = frame.texture.create_view(&Default::default());
        self.gpu
            .renderer
            .render_to_view(&scene, &view)
            .map_err(crate::js_error)?;
        frame.present();
        Ok(true)
    }

    fn acquire_surface(&mut self) -> Result<Option<wgpu::SurfaceTexture>, JsValue> {
        let mut last_reason = "surface 不可用";
        for attempt in 0..2 {
            match self.gpu.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    self.surface_failure_since = None;
                    return Ok(Some(frame));
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    last_reason = "surface 过期或丢失";
                    self.gpu
                        .surface
                        .configure(self.gpu.renderer.device(), &self.gpu.config);
                    if attempt == 1 {
                        break;
                    }
                }
                wgpu::CurrentSurfaceTexture::Timeout => {
                    last_reason = "GPU 取帧超时";
                    if attempt == 1 {
                        break;
                    }
                }
                wgpu::CurrentSurfaceTexture::Occluded => {
                    self.surface_failure_since = None;
                    return Ok(None);
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err(JsValue::from_str("GPU surface 获取当前帧时发生验证错误"));
                }
            }
        }
        let now = wall_ms();
        let Some(since) = self.surface_failure_since else {
            self.surface_failure_since = Some(now);
            return Ok(None);
        };
        if now - since >= SURFACE_FAILURE_LIMIT_MS {
            self.surface_failure_since = None;
            return Err(JsValue::from_str(&format!(
                "GPU 画布已连续 {:.1} 秒无法出帧（{last_reason}），画面已停止；\
                 请刷新页面重新加载预览",
                (now - since) / 1000.0
            )));
        }
        Ok(None)
    }

    /// 热切换当前会话的 Mod 列表；校验失败时保留原组合并抛出错误。
    #[wasm_bindgen(js_name = setMods)]
    pub fn set_mods(&mut self, mods: JsValue) -> Result<(), JsValue> {
        let values = serde_wasm_bindgen::from_value::<Vec<String>>(mods)
            .map_err(|error| JsValue::from_str(&format!("mod 参数无效：{error}")))?;
        self.inner
            .set_mods(values, wall_ms())
            .map_err(crate::js_error)
    }

    /// 切换 Standard 预览的自动光标显示。
    #[wasm_bindgen(js_name = setShowCursor)]
    pub fn set_show_cursor(&mut self, enabled: bool) -> Result<(), JsValue> {
        self.inner.set_show_cursor(enabled).map_err(crate::js_error)
    }

    /// 切换 Catch 预览的自动接盘显示。
    #[wasm_bindgen(js_name = setShowCatcher)]
    pub fn set_show_catcher(&mut self, enabled: bool) -> Result<(), JsValue> {
        self.inner
            .set_show_catcher(enabled)
            .map_err(crate::js_error)
    }

    /// 调整 Canvas 渲染尺寸并同步更新 core 合成尺寸。
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        if width == 0 || height == 0 {
            return Err(JsValue::from_str("Canvas 尺寸必须为正数"));
        }
        let limits = self.gpu.renderer.device().limits();
        if width > limits.max_texture_dimension_2d || height > limits.max_texture_dimension_2d {
            return Err(JsValue::from_str("输出尺寸超出当前 GPU 后端的纹理尺寸限制"));
        }
        self.gpu.config.width = width;
        self.gpu.config.height = height;
        self.gpu
            .surface
            .configure(self.gpu.renderer.device(), &self.gpu.config);
        self.gpu
            .renderer
            .resize(width, height)
            .map_err(crate::js_error)?;
        self.inner
            .set_render_size(width, height)
            .map_err(crate::js_error)
    }

    #[wasm_bindgen(js_name = durationMs)]
    pub fn duration_ms(&self) -> f64 {
        self.inner.timeline().duration_ms as f64
    }

    #[wasm_bindgen(js_name = absoluteStartMs)]
    pub fn absolute_start_ms(&self) -> f64 {
        self.inner.timeline().absolute_start_ms as f64
    }

    #[wasm_bindgen(js_name = beatmapSpeed)]
    pub fn beatmap_speed(&self) -> f64 {
        self.inner.timeline().beatmap_speed
    }

    pub fn width(&self) -> u32 {
        self.gpu.config.width
    }

    pub fn height(&self) -> u32 {
        self.gpu.config.height
    }

    pub fn mode(&self) -> String {
        format!("{:?}", self.inner.mode()).to_lowercase()
    }

    pub fn backend(&self) -> String {
        self.gpu.backend()
    }
}
