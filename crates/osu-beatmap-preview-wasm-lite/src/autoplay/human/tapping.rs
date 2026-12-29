//! 物件头部的节奏偏差和双键按住区间.

use super::{length, sub, InputTimeline, Kind, Random, Target};

pub(super) fn schedule(
    targets: &mut [Target],
    timeline: &mut InputTimeline,
    rate: f64,
    od: f64,
    rng: &mut Random,
) {
    let window = (80.0 - 6.0 * od - 2.0).clamp(0.0, 16.0);
    let mut last_press = f64::NEG_INFINITY;
    let mut last_key = 0_usize;
    let mut releases = [f64::NEG_INFINITY; 2];
    let mut drift = 0.0;
    let mut aim_lead = 0.0;
    let mut previous = f64::NEG_INFINITY;
    for i in 0..targets.len() {
        let t = targets[i];
        let before = t.time - previous;
        previous = t.time;
        let (press, release) = match t.kind {
            Kind::Head { hold_until, .. } => {
                let after = targets
                    .get(i + 1)
                    .map_or(f64::INFINITY, |n| n.time - t.time);
                let noise = (rng.unit() + rng.unit() + rng.unit() - 1.5) * 9.0;
                drift = if t.reset {
                    noise
                } else if t.flow {
                    drift * 0.72 + noise * 0.65
                } else {
                    drift * 0.45 + noise * 0.85
                };
                let error =
                    (drift * rate).clamp(-window.min(before * 0.35), window.min(after * 0.35));
                let press = t.time + error;
                targets[i].press = press;
                targets[i].time = press;
                if !t.flow && !t.reset && hold_until == t.time && i > 0 {
                    let fast = length(sub(t.pos, targets[i - 1].pos)) * rate > before * 1.1;
                    let lead = if fast && (t.overshoot || rng.unit() < 0.35) {
                        -4.0 - 6.0 * rng.unit()
                    } else {
                        5.0 + 13.0 * rng.unit()
                    };
                    aim_lead = 0.25 * aim_lead + 0.75 * lead;
                    let limit = before.min(after) * 0.1;
                    let shift = (aim_lead * rate).clamp(-limit, limit);
                    targets[i].time -= shift;
                } else {
                    aim_lead = 0.0;
                }
                let release = if hold_until > t.time {
                    hold_until + rate * (5.0 + rng.unit() * 14.0)
                } else {
                    press + rate * (42.0 + rng.unit() * 35.0)
                };
                (press, release)
            }
            Kind::SpinStart { end } => (t.time, end + 8.0 * rate),
            _ => continue,
        };
        let mut key = if press - last_press < 150.0 * rate {
            1 - last_key
        } else {
            0
        };
        if releases[key] >= press && releases[1 - key] < releases[key] {
            key = 1 - key;
        }
        // 延后写入松键, 让同键重用时的松开始终排在下一次按下之前.
        if releases[key].is_finite() {
            timeline.release(releases[key].min(press), 1 << key);
        }
        timeline.press(press, 1 << key);
        releases[key] = release;
        last_press = press;
        last_key = key;
    }
    for (key, release) in releases.into_iter().enumerate() {
        if release.is_finite() {
            timeline.release(release, 1 << key);
        }
    }
}
