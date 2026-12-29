//! 将独立采样的光标位置和按键事件合并为输入帧.

use super::CursorInputFrame;

#[derive(Default)]
pub struct InputTimeline {
    positions: Vec<(f64, [f64; 2])>,
    keys: Vec<(f64, u32, bool)>,
}

impl InputTimeline {
    pub fn push_position(&mut self, time_ms: f64, position: [f64; 2]) {
        self.positions.push((time_ms, position));
    }

    pub fn press(&mut self, time_ms: f64, mask: u32) {
        self.keys.push((time_ms, mask, true));
    }

    pub fn release(&mut self, time_ms: f64, mask: u32) {
        self.keys.push((time_ms, mask, false));
    }

    /// 按键不吸附到采样点. 轨迹范围外沿用最近的坐标, 同时刻的按键保持写入顺序.
    pub fn finish(mut self) -> Vec<CursorInputFrame> {
        self.positions.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(_, first)) = self.positions.first() else {
            return Vec::new();
        };
        self.keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut frames = Vec::with_capacity(self.positions.len() + self.keys.len());
        let mut positions = self.positions.into_iter().peekable();
        let mut actions = 0;
        let mut previous = None;
        for (time_ms, mask, pressed) in self.keys {
            while let Some(&(time, position)) = positions.peek() {
                if time > time_ms {
                    break;
                }
                previous = positions.next();
                if time < time_ms {
                    frames.push(CursorInputFrame {
                        time_ms: time,
                        position,
                        actions,
                    });
                }
            }
            let position = match (previous, positions.peek()) {
                (Some((start, from)), Some(&(end, to))) => {
                    let t = (time_ms - start) / (end - start);
                    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t)
                }
                (Some((_, position)), None) => position,
                (None, _) => first,
            };
            actions = if pressed {
                actions | mask
            } else {
                actions & !mask
            };
            frames.push(CursorInputFrame {
                time_ms,
                position,
                actions,
            });
        }
        frames.extend(positions.map(|(time_ms, position)| CursorInputFrame {
            time_ms,
            position,
            actions,
        }));
        frames
    }
}
