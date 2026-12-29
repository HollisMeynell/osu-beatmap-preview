//! 用原始间隔和夹角识别串, 再确定实际落点.

use std::f64::consts::TAU;

use super::{length, offset, sub, unit, Kind, Point, Random, Target};

fn short(a: Target, b: Target, rate: f64) -> bool {
    !b.reset && !a.spinner() && !b.spinner() && b.time - a.time < 150.0 * rate
}

fn big_jump(a: Target, b: Target, rate: f64) -> bool {
    let ms = (b.time - a.time) / rate;
    let distance = length(sub(b.pos, a.pos));
    matches!(b.kind, Kind::Head { .. })
        && !a.spinner()
        && ms > 0.0
        && ms <= 240.0
        && distance >= 160.0
        && distance >= 0.8 * ms
}

fn mark_flow(targets: &mut [Target], rate: f64) {
    let mut acute = 0;
    for i in 1..targets.len().saturating_sub(1) {
        let (a, b, c) = (targets[i - 1], targets[i], targets[i + 1]);
        let u = sub(a.pos, b.pos);
        let v = sub(c.pos, b.pos);
        let dot = u[0] * v[0] + u[1] * v[1];
        targets[i].reversal = !b.reset
            && !c.reset
            && !a.spinner()
            && !b.spinner()
            && !c.spinner()
            && dot > length(u) * length(v) * 20_f64.to_radians().cos();
        let flow = short(a, b, rate)
            && short(b, c, rate)
            && !big_jump(a, b, rate)
            && !big_jump(b, c, rate)
            && !targets[i].reversal;
        targets[i].flow = flow;
        if flow && dot > 0.0 {
            acute += 1;
            if acute >= 3 {
                targets[i - 2..=i].iter_mut().for_each(|t| t.flow = false);
            }
        } else {
            acute = 0;
        }
    }
}

fn disk(rng: &mut Random, radius: f64) -> Point {
    let angle = rng.unit() * TAU;
    let r = radius * rng.unit().sqrt();
    [angle.cos() * r, angle.sin() * r]
}

pub(super) fn plan(targets: &mut [Target], radius: f64, rate: f64, rng: &mut Random) {
    mark_flow(targets, rate);
    let mut bias = [0.0; 2];
    let mut previous = None;
    for i in 0..targets.len() {
        let current = targets[i];
        let prev = previous;
        previous = Some(current);
        let Kind::Head { hold_until, .. } = current.kind else {
            continue;
        };
        if current.reset {
            bias = disk(rng, radius * 0.8);
            targets[i].pos = offset(current.pos, bias, 1.0);
            continue;
        }
        let Some(a) = prev else { continue };
        let next = targets
            .get(i + 1)
            .copied()
            .filter(|t| !t.reset && !t.spinner());
        bias = offset(disk(rng, radius * 0.19), bias, 0.55);
        let mut aim = bias;
        let delta = sub(current.pos, a.pos);
        let distance = length(delta);
        let ms = (current.time - a.time) / rate;
        let speed = distance / ms.max(1.0);
        if big_jump(a, current, rate) && rng.unit() < (distance * speed / 1400.0).clamp(0.1, 0.7) {
            targets[i].overshoot = hold_until == current.time;
            let direction = unit(sub(current.pos, targets[i - 1].pos));
            let normal = [-direction[1], direction[0]];
            let lateral = bias[0] * normal[0] + bias[1] * normal[1];
            let overshoot = radius * (0.15 + 0.35 * rng.unit());
            aim = offset(direction.map(|x| x * overshoot), normal, lateral);
        } else if short(a, current, rate) {
            let back = sub(a.pos, current.pos);
            let ahead = next.map_or([0.0; 2], |c| sub(c.pos, current.pos));
            if distance < radius * 2.0 {
                let mut middle = sub(targets[i - 1].pos, current.pos);
                if length(ahead) < radius * 2.0 {
                    middle = offset(middle, ahead, 0.65);
                }
                aim = offset(middle.map(|x| x * 0.45), bias, 0.32);
            } else if current.time - a.time <= 100.0 * rate || current.flow {
                let inside = offset(unit(back), unit(ahead), 1.0);
                aim = offset(bias.map(|x| x * 0.45), inside, radius * 0.34);
            }
        }
        targets[i].pos = offset(
            current.pos,
            aim,
            (0.78 * radius / length(aim).max(1e-6)).min(1.0),
        );
    }

    // 没有中间检查点时, 能在跟随圈内直接去下一跳就不追球.
    for i in 1..targets.len() {
        if !matches!(targets[i].kind, Kind::SoloTail) {
            continue;
        }
        let a = targets[i - 1];
        let b = targets[i];
        let delta = sub(a.pos, b.pos);
        let reach = 2.35 * radius;
        if length(delta) <= reach {
            let mut pos = a.pos;
            if let Some(c) = targets.get(i + 1).filter(|c| !c.reset && c.time > a.time) {
                let fraction = (b.time - a.time) / (c.time - a.time);
                let projected = offset(a.pos, sub(c.pos, a.pos), fraction);
                let drift = sub(projected, b.pos);
                pos = offset(b.pos, drift, (reach / length(drift).max(1e-6)).min(1.0));
            }
            targets[i].pos = pos;
        } else {
            // 抄近路脱离跟随区后, 重新进入需要落在一倍半径内.
            targets[i].pos = offset(b.pos, unit(delta), 0.85 * radius);
        }
    }
}
