//! 在目标之间采样连续曲线, 转盘单独按实际经过时间积分.

use std::f64::consts::TAU;

use super::{
    length, offset, sub, unit, CursorContext, InputTimeline, Kind, Point, Random, Target, CENTER,
};

// 0 到 1, 越大越集中在跳跃中段移动.
const JUMP_EASING: f64 = 0.7;

fn tangent(a: Target, b: Target, c: Target, lead: f64, rate: f64) -> Point {
    if b.reversal || b.reset || c.reset || c.time - b.time > lead || b.spinner() {
        return [0.0; 2];
    }
    let incoming = sub(b.pos, a.pos);
    let outgoing = sub(c.pos, b.pos);
    let speed = (length(incoming) / (b.time - a.time).max(0.01))
        .min(length(outgoing) / (c.time - b.time).max(0.01));
    let direction = offset(unit(incoming), unit(outgoing), 1.0);
    // 单位方向之和的长度为内角半角正弦的两倍.
    let openness = length(direction) * 0.5;
    let pace = (speed * rate / 2.0).clamp(0.0, 1.0);
    let carry = if b.flow {
        1.0
    } else {
        (0.08 + 0.82 * openness.powi(4)) * (0.8 + 0.3 * pace)
    };
    unit(direction).map(|x| x * speed * carry)
}

fn inside(target: Target, pos: Point, radius: f64) -> bool {
    matches!(target.kind, Kind::Head { center, .. } if length(sub(pos, center)) <= radius * 0.95)
}

fn sample_stroke(
    timeline: &mut InputTimeline,
    a: Target,
    b: Target,
    lead: f64,
    ctx: &CursorContext<'_>,
    position: impl Fn(f64, f64) -> Point,
) {
    let mut start = a.time.max(b.time - lead);
    let mut end = b.time;
    let duration = end - start;
    let radius = ctx.circle_radius();
    // 有按键时差时直接采样按下的瞬间, 高速跳出圈则取消这一段的时差.
    let at = |time| position((time - start) / duration, duration);
    if (a.press > start && !inside(a, at(a.press), radius))
        || (b.press < end && !inside(b, at(b.press), radius))
    {
        start = start.max(a.press);
        end = end.min(b.press);
    }
    if start > a.time {
        timeline.push_position(start, a.pos);
    }
    let duration = end - start;
    let mut from = start;
    for to in [a.press.max(start), b.press.min(end), end] {
        let steps = ((to - from) / (5.0 * ctx.clock_rate())).ceil() as usize;
        for j in 1..steps {
            let time = from + (to - from) * j as f64 / steps as f64;
            timeline.push_position(time, position((time - start) / duration, duration));
        }
        if to > from && to < b.time {
            timeline.push_position(to, position((to - start) / duration, duration));
        }
        from = to;
    }
}

fn follow(pos: Point, ball: Point, reach: f64) -> Point {
    let delta = sub(ball, pos);
    let distance = length(delta);
    if distance <= reach {
        pos
    } else {
        offset(pos, delta, 1.0 - reach / distance)
    }
}

pub(super) fn plan_slider(ctx: &mut CursorContext<'_>, index: usize, checkpoints: &mut [Target]) {
    let reach = 2.35 * ctx.circle_radius();
    let path = ctx.slider_points(index);
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else {
        return;
    };
    if length(sub(first, last)) > 2.0 * reach {
        return;
    }
    let middle = offset(first, sub(last, first), 0.5);
    if ctx.objects()[index].slider_repeats <= 1
        && path.iter().all(|&p| length(sub(p, middle)) <= reach)
    {
        return;
    }
    // C 型滑条的外弧可以离开跟随圈, 只要求公共落点覆盖两端和实际判定点.
    let points = [first, last]
        .into_iter()
        .chain(checkpoints.iter().map(|t| t.pos));
    let mut center = middle;
    for _ in 0..8 {
        if points.clone().all(|p| length(sub(p, center)) <= reach) {
            break;
        }
        for p in points.clone() {
            center = follow(center, p, reach * 0.995);
        }
    }
    let margin = points
        .map(|p| reach - length(sub(p, center)))
        .fold(reach, f64::min);
    if margin < 0.0 {
        center = middle;
    }
    let drift = if ctx.objects()[index].slider_repeats > 1 {
        (ctx.circle_radius() * 0.035).min(1.2).min(margin.max(0.0))
    } else {
        0.0
    };
    for t in checkpoints {
        center = follow(center, t.pos, reach);
        t.pos = center;
        t.kind = Kind::Shared { drift };
    }
}

fn sample_repeat(
    ctx: &mut CursorContext<'_>,
    timeline: &mut InputTimeline,
    index: usize,
    a: Target,
    b: Target,
) -> Point {
    let reach = 2.35 * ctx.circle_radius();
    let duration = b.time - a.time;
    let steps = ((duration / (5.0 * ctx.clock_rate())).ceil() as usize).max(1);
    let mut pos = a.pos;
    for j in 1..steps {
        let t = j as f64 / steps as f64;
        let time = a.time + duration * t;
        if let Some(ball) = ctx.slider_position(index, time) {
            pos = follow(pos, ball, reach);
            timeline.push_position(time, pos);
        }
    }
    follow(pos, b.pos, reach)
}

pub(super) fn sample(
    targets: &[Target],
    timeline: &mut InputTimeline,
    ctx: &mut CursorContext<'_>,
    rng: &mut Random,
) {
    let Some(first) = targets.first() else { return };
    let rate = ctx.clock_rate();
    let radius = ctx.circle_radius();
    let lead = ctx.preempt_ms().clamp(150.0 * rate, 440.0 * rate);
    let mut a = Target::new(first.time - lead, CENTER, Kind::Lead);
    timeline.push_position(a.time, a.pos);
    let mut incoming = [0.0; 2];
    let mut side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
    for (i, mut b) in targets.iter().copied().enumerate() {
        // 过冲回拉和滑条省移动都会改变实际停点, 到采样时再判断是否已经在圈内.
        if let Kind::Head { center, .. } = b.kind {
            if !a.flow
                && !b.flow
                && !a.spinner()
                && !matches!(a.kind, Kind::Lead)
                && length(sub(a.pos, center)) <= radius
            {
                let angle = rng.unit() * TAU;
                let step = radius * (0.03 + 0.05 * rng.unit());
                let pos = offset(a.pos, [angle.cos(), angle.sin()], step);
                b.pos = follow(pos, center, radius * 0.95);
                b.overshoot = false;
                incoming = [0.0; 2];
            }
        }
        let next = targets.get(i + 1);
        let recover = b.overshoot
            && !b.reversal
            && next.is_some_and(|c| {
                let gap = (c.time - b.time) / rate;
                matches!(c.kind, Kind::Head { .. })
                    && gap >= 150.0
                    && length(sub(c.pos, b.pos)) < 1.6 * gap
            });
        let mut outgoing = if recover {
            [0.0; 2]
        } else {
            next.map_or([0.0; 2], |&c| tangent(a, b, c, lead, rate))
        };
        if let Kind::Shared { drift } = b.kind {
            outgoing = [0.0; 2];
            let entering = !matches!(a.kind, Kind::Shared { .. });
            let start = if entering {
                (a.time + 60.0 * rate).min(b.time)
            } else {
                a.time
            };
            // 漂移只随实际时间变化, 不在折返点重置或跟着滑条球换向.
            let center = b.pos;
            let at = |time: f64| {
                let ms = time / rate;
                let x = 0.5 * (ms / 137.0).sin() + 0.2 * (ms / 53.0).cos();
                let y = 0.5 * (ms / 181.0).cos() + 0.2 * (ms / 71.0).sin();
                offset(center, [x, y], drift)
            };
            if entering && start < b.time {
                timeline.push_position(start, at(start));
            }
            if drift > 0.0 {
                let steps = ((b.time - start) / (20.0 * rate)).ceil() as usize;
                for j in 1..steps {
                    let time = start + (b.time - start) * j as f64 / steps as f64;
                    timeline.push_position(time, at(time));
                }
                b.pos = at(b.time);
            }
        } else if let Kind::Checkpoint { index } = b.kind {
            if ctx.objects()[index].slider_repeats > 1 {
                b.pos = sample_repeat(ctx, timeline, index, a, b);
                outgoing = [0.0; 2];
            } else {
                // 沿滑条时间轴匀速跟随, 只在首段逐渐消除按下时的瞄准偏差.
                let duration = b.time - a.time;
                let steps = (duration / (5.0 * rate)).ceil() as usize;
                let bias = sub(a.pos, ctx.slider_position(index, a.time).unwrap_or(a.pos));
                for j in 1..steps {
                    let t = j as f64 / steps as f64;
                    let time = a.time + duration * t;
                    if let Some(pos) = ctx.slider_position(index, time) {
                        timeline.push_position(time, offset(pos, bias, 1.0 - t));
                    }
                }
            }
        } else if !matches!(a.kind, Kind::SpinStart { .. }) && b.time > a.time {
            let delta = sub(b.pos, a.pos);
            let distance = length(delta);
            let axis = unit(delta);
            let normal = [-axis[1], axis[0]];
            if rng.unit() < 0.18 {
                side = -side;
            }
            let flow = a.flow && b.flow;
            let jump = !flow && matches!(b.kind, Kind::Head { .. });
            let bend = side
                * if flow {
                    0.02 + 0.035 * rng.unit()
                } else {
                    0.02 * rng.unit()
                };
            let skew = if jump { 0.25 + 0.7 * rng.unit() } else { 0.0 };
            sample_stroke(timeline, a, b, lead, ctx, |t, duration| {
                let v = 1.0 - t;
                let envelope = (t * v).powi(2);
                // 四次包络在两端的导数为零, 调整峰速时不改变相邻两跳共享的速度.
                let mut progress = t * t * (3.0 - 2.0 * t);
                if jump {
                    progress +=
                        envelope * (skew + 2.0 * JUMP_EASING.clamp(0.0, 1.0) * (2.0 * t - 1.0));
                }
                let mut pos = offset(a.pos, delta, progress);
                pos = offset(pos, incoming, duration * t * v * v);
                pos = offset(pos, outgoing, -duration * t * t * v);
                let d = sub(pos, a.pos);
                let lateral = d[0] * normal[0] + d[1] * normal[1];
                let bend = distance * bend * 16.0 * envelope;
                let width = if a.reversal || b.reversal {
                    0.0
                } else if flow {
                    lateral + bend
                } else {
                    let limit = (0.05 * distance).max(1e-6);
                    limit * ((lateral + bend) / limit).tanh()
                };
                offset(pos, normal, width - lateral)
            });
        }
        timeline.push_position(b.time, b.pos);
        incoming = outgoing;
        let direction = unit(sub(b.pos, a.pos));
        a = b;
        if recover {
            let duration = rate * (15.0 + 20.0 * rng.unit());
            let distance = radius * (0.05 + 0.1 * rng.unit());
            let steps = (duration / (5.0 * rate)).ceil() as usize;
            for j in 1..=steps {
                let t = j as f64 / steps as f64;
                a.time = b.time + duration * t;
                a.pos = offset(b.pos, direction, -distance * t * t * (3.0 - 2.0 * t));
                timeline.push_position(a.time, a.pos);
            }
        }
    }
}

pub(super) fn spin(
    timeline: &mut InputTimeline,
    start: f64,
    end: f64,
    exit: Point,
    rate: f64,
    rng: &mut Random,
) -> (Point, Point) {
    let duration = (end - start) / rate;
    let speed = TAU * (5.8 + rng.unit() * 0.65) / 1000.0;
    let phase =
        |ms: f64| speed * (ms - 85.0 * (1.0 - (-ms / 85.0).exp())) + 0.16 * (ms / 97.0).sin();
    let [x, y] = sub(exit, CENTER);
    let initial = y.atan2(x) - phase(duration);
    let point = |ms: f64| {
        let angle = initial + phase(ms);
        let radius = 53.0 + 4.0 * (ms / 118.0).sin();
        offset(CENTER, [angle.cos(), 0.91 * angle.sin()], radius)
    };
    let steps = (duration / 5.0).ceil().min(100_000.0) as usize;
    for i in 1..steps {
        let ms = duration * i as f64 / steps as f64;
        timeline.push_position(start + ms * rate, point(ms));
    }
    (point(0.0), point(duration))
}
