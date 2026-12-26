use std::time::Duration;

/// Maps time stamps of one monotonic OS clock to recording time, with the pauses cut out. Video,
/// audio and input events of a recording all go through the same instance.
#[derive(Clone, Debug)]
pub struct Timeline {
    start: Duration,
    paused_total: Duration,
    paused_at: Option<Duration>,
}

impl Timeline {
    /// `start` is the clock value that becomes recording time zero.
    pub fn new(start: Duration) -> Self {
        Self {
            start,
            paused_total: Duration::ZERO,
            paused_at: None,
        }
    }

    pub fn pause(&mut self, now: Duration) {
        self.paused_at.get_or_insert(now);
    }

    pub fn resume(&mut self, now: Duration) {
        if let Some(since) = self.paused_at.take() {
            self.paused_total += now.saturating_sub(since);
        }
    }

    /// `None` for samples from before the start or from the current pause, which are discarded.
    // ponytail: a sample stamped in an earlier pause but handled after the resume is not detected.
    pub fn position(&self, stamp: Duration) -> Option<Duration> {
        if self.paused_at.is_some_and(|since| stamp >= since) {
            return None;
        }
        stamp
            .checked_sub(self.start)?
            .checked_sub(self.paused_total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_are_cut_out() {
        let secs = Duration::from_secs;
        let mut timeline = Timeline::new(secs(10));
        assert_eq!(timeline.position(secs(9)), None);
        timeline.pause(secs(12));
        timeline.pause(secs(13));
        assert_eq!(timeline.position(secs(11)), Some(secs(1)));
        assert_eq!(timeline.position(secs(14)), None);
        timeline.resume(secs(15));
        assert_eq!(timeline.position(secs(16)), Some(secs(3)));
    }
}
