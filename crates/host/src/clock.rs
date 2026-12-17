//! Frame pacing: a deadline-based clock that never busy-waits.
//!
//! `wait_time` is a pure function of `now`, which makes the pacing logic
//! testable without sleeping in tests.

use std::time::{Duration, Instant};

pub struct FrameClock {
    interval: Duration,
    last: Option<Instant>,
}

impl FrameClock {
    pub fn new(fps: u32) -> Self {
        Self {
            interval: interval_for(fps),
            last: None,
        }
    }

    pub fn set_fps(&mut self, fps: u32) {
        self.interval = interval_for(fps);
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// How long to wait before drawing the next frame (zero when due or late).
    /// Advances the internal deadline when it returns a positive wait.
    pub fn wait_time(&mut self, now: Instant) -> Duration {
        match self.last {
            None => {
                self.last = Some(now);
                Duration::ZERO
            }
            Some(last) => {
                let due = last + self.interval;
                if now >= due {
                    self.last = Some(now);
                    Duration::ZERO
                } else {
                    self.last = Some(due);
                    due - now
                }
            }
        }
    }

    /// Block until the next frame is due. The only sleeping primitive the
    /// render loop should use.
    #[cfg(windows)]
    pub fn tick(&mut self) {
        let wait = self.wait_time(Instant::now());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
}

fn interval_for(fps: u32) -> Duration {
    Duration::from_secs_f64(1.0 / fps.max(1) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_is_immediate() {
        let start = Instant::now();
        let mut clock = FrameClock::new(30);
        assert_eq!(clock.wait_time(start), Duration::ZERO);
    }

    #[test]
    fn paces_frames_by_deadline() {
        let start = Instant::now();
        let mut clock = FrameClock::new(1000); // 1 ms per frame

        clock.wait_time(start); // frame 1: immediate

        // Exactly on time: draw now.
        assert_eq!(
            clock.wait_time(start + Duration::from_millis(1)),
            Duration::ZERO
        );

        // Half a frame late relative to the next deadline: wait the remainder.
        let wait = clock.wait_time(start + Duration::from_micros(1500));
        assert_eq!(wait, Duration::from_micros(500));

        // Late frames never accumulate debt: they draw immediately, and the
        // next frame is paced from that moment (a full interval again).
        assert_eq!(
            clock.wait_time(start + Duration::from_millis(50)),
            Duration::ZERO
        );
        assert_eq!(
            clock.wait_time(start + Duration::from_millis(50)),
            Duration::from_millis(1)
        );
    }

    #[test]
    fn changing_fps_changes_the_interval() {
        let mut clock = FrameClock::new(60);
        assert_eq!(clock.interval(), Duration::from_secs_f64(1.0 / 60.0));
        clock.set_fps(15);
        assert_eq!(clock.interval(), Duration::from_secs_f64(1.0 / 15.0));
    }

    #[test]
    fn zero_fps_is_clamped() {
        let clock = FrameClock::new(0);
        assert_eq!(clock.interval(), Duration::from_secs(1));
    }
}
