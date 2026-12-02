use ferroshot_core::naming::DateTimeParts;
use jiff::ZonedDateTime;

pub fn now() -> DateTimeParts {
    let t = ZonedDateTime::now();
    DateTimeParts {
        year: i32::from(t.year()),
        month: t.month().unsigned_abs(),
        day: t.day().unsigned_abs(),
        hour: t.hour().unsigned_abs(),
        minute: t.minute().unsigned_abs(),
        second: t.second().unsigned_abs(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reports_a_valid_calendar_time() {
        let t = now();
        assert!(t.year >= 2024);
        assert!((1..=12).contains(&t.month));
        assert!((1..=31).contains(&t.day));
        assert!(t.hour < 24 && t.minute < 60 && t.second < 61);
    }
}
