//! A transfer's speed, from its progress: the bytes moved over the last
//! few seconds, so a stall shows as a falling speed and a burst does not
//! read as the line's speed.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How far back the speed looks.
const WINDOW: Duration = Duration::from_secs(4);

/// The shortest span a speed is worked out over: less reads a single
/// buffer handed to the network as the line's speed.
const SHORTEST: Duration = Duration::from_millis(500);

/// A transfer's progress, as it goes to the apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moving {
    /// The transfer.
    pub transfer: i64,
    /// Bytes moved so far (confirmed and under way).
    pub done: i64,
    /// Bytes in all.
    pub size: i64,
    /// Bytes a second over the last few seconds; 0 until there is a span
    /// to tell.
    pub per_second: i64,
}

/// Recent (time, bytes done) samples of one transfer.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    samples: VecDeque<(Instant, i64)>,
    last: i64,
}

impl Meter {
    /// Adds a sample; answers the speed in bytes a second.
    pub(crate) fn add(&mut self, done: i64) -> i64 {
        self.add_at(Instant::now(), done)
    }

    fn add_at(&mut self, now: Instant, done: i64) -> i64 {
        // Fewer bytes than before: the transfer started again.
        if self.samples.back().is_some_and(|&(_, d)| done < d) {
            self.samples.clear();
            self.last = 0;
        }
        self.samples.push_back((now, done));
        // Keep the newest sample older than the window as the span's start.
        while self.samples.len() > 2 && now.duration_since(self.samples[1].0) >= WINDOW {
            self.samples.pop_front();
        }
        let (since, from) = self.samples[0];
        let span = now.duration_since(since);
        if span >= SHORTEST {
            self.last = ((done - from) as f64 / span.as_secs_f64()) as i64;
        }
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_is_over_the_last_seconds_and_resets_on_a_restart() {
        let t0 = Instant::now();
        let mut m = Meter::default();
        assert_eq!(m.add_at(t0, 0), 0, "no span yet");
        assert_eq!(m.add_at(t0 + Duration::from_millis(100), 1_000_000), 0, "too short to tell");
        assert_eq!(m.add_at(t0 + Duration::from_secs(1), 2_000_000), 2_000_000);
        // A stall: the speed falls as the window moves past the burst.
        m.add_at(t0 + Duration::from_secs(2), 2_000_000);
        let later = m.add_at(t0 + Duration::from_secs(9), 2_000_000);
        assert_eq!(later, 0, "nothing moved in the window");
        // Fewer bytes: started again.
        assert_eq!(m.add_at(t0 + Duration::from_secs(10), 10), 0);
    }
}
