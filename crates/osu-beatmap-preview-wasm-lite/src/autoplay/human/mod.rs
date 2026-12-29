//! 按整谱排列规划拟人光标和按键, 时间均为谱面绝对毫秒.

mod aim;
mod movement;
mod tapping;

use osu_beatmap_preview_core::render::cpu::modes::standard::context::RenderContext;

use super::{CursorContext, CursorInputFrame, InputTimeline};

type Point = [f64; 2];
const CENTER: Point = [256.0, 192.0];

#[derive(Clone, Copy)]
enum Kind {
    Head { hold_until: f64, center: Point },
    Lead,
    Checkpoint { index: usize },
    Shared { drift: f64 },
    SoloTail,
    SpinStart { end: f64 },
    SpinEnd,
}

#[derive(Clone, Copy)]
struct Target {
    time: f64,
    press: f64,
    pos: Point,
    kind: Kind,
    reset: bool,
    flow: bool,
    reversal: bool,
    overshoot: bool,
}

impl Target {
    fn new(time: f64, pos: Point, kind: Kind) -> Self {
        Self {
            time,
            press: time,
            pos,
            kind,
            reset: false,
            flow: false,
            reversal: false,
            overshoot: false,
        }
    }

    fn spinner(self) -> bool {
        matches!(self.kind, Kind::SpinStart { .. } | Kind::SpinEnd)
    }
}

struct Random(u64);

impl Random {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as f64 / 4294967296.0
    }
}

pub(super) fn generate(render: &RenderContext) -> Vec<CursorInputFrame> {
    let mut ctx = CursorContext::new(render);
    let rate = ctx.clock_rate();
    let seed = ctx.objects().iter().fold(17_u64, |seed, object| {
        seed.wrapping_mul(31)
            ^ object.start_time as u64
            ^ (object.x as u64).rotate_left(32)
            ^ object.y as u64
    });
    let mut rng = Random(seed);
    let mut timeline = InputTimeline::default();
    let mut targets = Vec::new();
    let mut breaks: Vec<_> = render.break_periods.iter().map(|b| b.end_time).collect();
    breaks.sort_unstable();
    let mut breaks = breaks.into_iter().peekable();
    let mut last_end = i64::MIN;
    for (i, object) in render.hit_objects.iter().enumerate() {
        let start = object.start_time as f64;
        let end = start.max(object.end_time as f64);
        let mut reset = i == 0 || start - last_end as f64 >= 1500.0 * rate;
        while let Some(time) = breaks.next_if(|&end| end <= object.start_time) {
            reset |= time > last_end;
        }
        last_end = last_end.max(object.end_time.max(object.start_time));
        if object.hit_type & 8 != 0 {
            let exit = render
                .hit_objects
                .get(i + 1)
                .map_or(CENTER, |_| ctx.object_position(i + 1));
            let (first, last) = movement::spin(&mut timeline, start, end, exit, rate, &mut rng);
            targets.push(Target::new(start, first, Kind::SpinStart { end }));
            targets.push(Target::new(end, last, Kind::SpinEnd));
            continue;
        }
        let slider = object.hit_type & 2 != 0 && end > start;
        let shortcut = slider
            && render.hit_objects.get(i + 1).is_some_and(|next| {
                next.hit_type & 8 == 0 && next.start_time as f64 - end < 120.0 * rate
            });
        let tail = if shortcut {
            (end - 36.0).max((start + end) * 0.5)
        } else if slider {
            end
        } else {
            start
        };
        let center = ctx.object_position(i);
        let mut head = Target::new(
            start,
            center,
            Kind::Head {
                hold_until: tail,
                center,
            },
        );
        head.reset = reset;
        targets.push(head);
        if slider {
            let first = targets.len();
            let times = ctx.slider_checkpoints(i, tail);
            let kind = if shortcut && times.len() == 1 && object.slider_repeats <= 1 {
                Kind::SoloTail
            } else {
                Kind::Checkpoint { index: i }
            };
            for time in times {
                if let Some(pos) = ctx.slider_position(i, time) {
                    targets.push(Target::new(time, pos, kind));
                }
            }
            movement::plan_slider(&mut ctx, i, &mut targets[first..]);
        }
    }
    targets.sort_by(|a, b| a.time.total_cmp(&b.time));
    aim::plan(&mut targets, ctx.circle_radius(), rate, &mut rng);
    tapping::schedule(
        &mut targets,
        &mut timeline,
        rate,
        render.spinner_od,
        &mut rng,
    );
    movement::sample(&targets, &mut timeline, &mut ctx, &mut rng);
    timeline.finish()
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn offset(a: Point, v: Point, scale: f64) -> Point {
    [a[0] + v[0] * scale, a[1] + v[1] * scale]
}

fn length(v: Point) -> f64 {
    v[0].hypot(v[1])
}

fn unit(v: Point) -> Point {
    let size = length(v).max(1e-6);
    v.map(|x| x / size)
}
