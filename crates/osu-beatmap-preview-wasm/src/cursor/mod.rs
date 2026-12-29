//! Web 会话的拟人光标和外部预测轨迹对比.

#[path = "../../../osu-beatmap-preview-wasm-lite/src/autoplay/context.rs"]
mod context;
#[path = "../../../osu-beatmap-preview-wasm-lite/src/autoplay/human/mod.rs"]
mod human;
#[path = "../../../osu-beatmap-preview-wasm-lite/src/autoplay/timeline.rs"]
mod timeline;

use std::{cell::RefCell, rc::Rc};

use context::CursorContext;
use osu_beatmap_preview_core::render::cpu::modes::standard::{
    autoplay::{with_cursor_generator, CursorInputFrame},
    context::RenderContext,
};
use timeline::InputTimeline;
use wasm_bindgen::JsValue;

type Segment = (f64, f64, [[f64; 2]; 16]);

#[derive(Default)]
pub enum Strategy {
    #[default]
    Core,
    Human,
    Neural(Rc<Vec<Segment>>),
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<Vec<Segment>>>> = const { RefCell::new(None) };
}

impl Strategy {
    pub fn parse(name: &str, data: JsValue) -> Result<Self, JsValue> {
        match name {
            "default" => return Ok(Self::Core),
            "human" => return Ok(Self::Human),
            "neural" => (),
            _ => return Err(JsValue::from_str("未知光标策略")),
        }
        let segments: Vec<Segment> = serde_wasm_bindgen::from_value(data)
            .map_err(|_| JsValue::from_str("每段轨迹需要起止时间和 16 个坐标点"))?;
        let mut previous = f64::NEG_INFINITY;
        if segments.is_empty() || segments.iter().any(|(start, end, points)| {
            let invalid = !start.is_finite() || !end.is_finite() || start >= end
                || *start < previous || points.iter().flatten().any(|v| !v.is_finite());
            previous = *end;
            invalid
        }) {
            return Err(JsValue::from_str("轨迹为空, 数值无效或区间重叠"));
        }
        Ok(Self::Neural(Rc::new(segments)))
    }

    pub fn run<T>(&self, build: impl FnOnce() -> T) -> T {
        match self {
            Self::Core => build(),
            Self::Human => with_cursor_generator(human::generate, build),
            Self::Neural(segments) => {
                // Core 只接收函数指针, 仅在同步生成帧源期间借用当前会话的预测.
                let previous = ACTIVE.replace(Some(Rc::clone(segments)));
                let result = with_cursor_generator(neural, build);
                ACTIVE.replace(previous);
                result
            }
        }
    }
}

fn neural(render: &RenderContext) -> Vec<CursorInputFrame> {
    let segments = ACTIVE.with_borrow(|active| Rc::clone(active.as_ref().unwrap()));
    let mut timeline = InputTimeline::default();
    let mut actions = 0;
    let mut remaining = segments.iter().peekable();
    for frame in human::generate(render) {
        let t = frame.time_ms;
        while remaining.next_if(|segment| segment.1 < t).is_some() {}
        if remaining.peek().is_none_or(|segment| t < segment.0) {
            timeline.push_position(t, frame.position);
        }
        if actions != frame.actions {
            let released = actions & !frame.actions;
            let pressed = frame.actions & !actions;
            if released != 0 {
                timeline.release(t, released);
            }
            if pressed != 0 {
                timeline.press(t, pressed);
            }
            actions = frame.actions;
        }
    }
    for &(start, end, points) in segments.iter() {
        for (i, point) in points.into_iter().enumerate() {
            let t = if i == 15 { end } else { start + (end - start) * i as f64 / 15.0 };
            timeline.push_position(t, point);
        }
    }
    timeline.finish()
}
