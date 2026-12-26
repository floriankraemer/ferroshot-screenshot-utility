//! Per-stage timings, printed at the end of a recording when `FERROSHOT_RECORD_STATS` is set.
//! They time the CPU side of each call, which is what competes with the recorded programs.

use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) enum Stage {
    Capture,
    Effects,
    Draw,
    Convert,
    Encode,
    Write,
}

const NAMES: [&str; 6] = ["capture", "effects", "draw", "convert", "encode", "write"];

#[derive(Default)]
pub(super) struct Stats {
    total: [Duration; 6],
    longest: [Duration; 6],
    count: [u32; 6],
}

impl Stats {
    pub(super) fn time<T>(&mut self, stage: Stage, task: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = task();
        let took = start.elapsed();
        let i = stage as usize;
        self.total[i] += took;
        self.longest[i] = self.longest[i].max(took);
        self.count[i] += 1;
        result
    }

    pub(super) fn report(&self, encoder: &str) {
        if std::env::var_os("FERROSHOT_RECORD_STATS").is_none() {
            return;
        }
        eprintln!("encoder: {encoder}");
        for (i, name) in NAMES.iter().enumerate() {
            let average = self.total[i].checked_div(self.count[i]).unwrap_or_default();
            eprintln!(
                "{name:>8}: {} calls, average {average:?}, longest {:?}",
                self.count[i], self.longest[i]
            );
        }
    }
}
