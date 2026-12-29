//! 为生成策略提供应用 Mod 和 stacking 后的场地坐标.

use osu_beatmap_preview_core::domain::shared::slider_path::path_position_at;
use osu_beatmap_preview_core::render::cpu::modes::standard::{
    alpha::slider_path_progress,
    constants::OBJECT_RADIUS,
    context::{stacked_position, RenderCache, RenderContext, VisibleIndexCache},
    slider::get_slider_render_data,
};
use osu_beatmap_preview_core::StandardHitObject;

pub struct CursorContext<'a> {
    render: &'a RenderContext,
    visible: VisibleIndexCache,
    sliders: RenderCache,
}

impl<'a> CursorContext<'a> {
    pub fn new(render: &'a RenderContext) -> Self {
        Self {
            render,
            visible: VisibleIndexCache::new(&render.hit_objects, &render.settings),
            sliders: RenderCache::default(),
        }
    }

    pub fn objects(&self) -> &[StandardHitObject] {
        &self.render.hit_objects
    }

    pub fn object_position(&self, index: usize) -> [f64; 2] {
        let (x, y) = stacked_position(&self.objects()[index], &self.render.settings);
        [x, y]
    }

    /// 渲染生命周期内的候选索引, 包含淡出中的物件.
    pub fn visible_objects(&self, time_ms: f64) -> Vec<usize> {
        self.visible.at(time_ms.floor() as i64)
    }

    pub fn slider_position(&mut self, index: usize, time_ms: f64) -> Option<[f64; 2]> {
        let object = self.render.hit_objects.get(index)?;
        if object.hit_type & 2 == 0 || object.hit_type & 8 != 0 {
            return None;
        }
        let start = object.start_time as f64;
        let duration = object.end_time as f64 - start;
        let completion = if duration > 0.0 {
            ((time_ms - start) / duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let progress = slider_path_progress(object.slider_repeats.max(1) as i64, completion);
        let data = get_slider_render_data(&mut self.sliders, self.render, index);
        let (x, y) = path_position_at(&data.timing_path, progress);
        let layout = &self.render.frame_layout;
        Some([
            (x - layout.playfield_left) / layout.scale,
            (y - layout.playfield_top) / layout.scale,
        ])
    }

    pub(super) fn slider_points(&mut self, index: usize) -> Vec<[f64; 2]> {
        let data = get_slider_render_data(&mut self.sliders, self.render, index);
        let layout = &self.render.frame_layout;
        data.timing_path
            .points
            .iter()
            .map(|&(x, y)| {
                [
                    (x - layout.playfield_left) / layout.scale,
                    (y - layout.playfield_top) / layout.scale,
                ]
            })
            .collect()
    }

    pub(super) fn slider_checkpoints(&mut self, index: usize, tail: f64) -> Vec<f64> {
        let object = &self.render.hit_objects[index];
        let start = object.start_time as f64;
        let repeats = object.slider_repeats.max(1);
        let span = (object.end_time as f64 - start) / f64::from(repeats);
        let data = get_slider_render_data(&mut self.sliders, self.render, index);
        let mut times: Vec<_> = data.ticks.iter().map(|tick| tick.time).collect();
        times.extend((1..repeats).map(|i| start + span * f64::from(i)));
        times.retain(|&time| start < time && time < tail);
        times.sort_unstable_by(f64::total_cmp);
        times.dedup();
        times.push(tail);
        times
    }

    pub fn circle_radius(&self) -> f64 {
        OBJECT_RADIUS * self.render.settings.object_scale
    }

    pub fn preempt_ms(&self) -> f64 {
        self.render.settings.preempt_ms as f64
    }

    pub fn clock_rate(&self) -> f64 {
        self.render.spinner_rate
    }
}
