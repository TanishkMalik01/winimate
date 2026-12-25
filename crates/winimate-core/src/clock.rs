use std::time::{Duration, Instant};

/// Monotonic animation clock that clamps large frame stalls so physics never explode.
#[derive(Debug)]
pub struct AnimationClock {
    last_tick: Instant,
    max_dt: f32,
}

impl AnimationClock {
    pub fn new() -> Self {
        Self {
            last_tick: Instant::now(),
            max_dt: 1.0 / 20.0,
        }
    }

    pub fn reset(&mut self) {
        self.last_tick = Instant::now();
    }

    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.0, self.max_dt);
        self.last_tick = now;
        dt
    }

    pub fn frame_budget(fps_cap: u32) -> Duration {
        let fps = fps_cap.clamp(30, 240);
        Duration::from_secs_f64(1.0 / fps as f64)
    }
}

impl Default for AnimationClock {
    fn default() -> Self {
        Self::new()
    }
}
