use super::errors::BadLogQuery;
use super::patterns::{LONGEST_BASELINE_NANOS, LogPattern, PatternLimit, baseline_of};
use crate::explore::Window;
use crate::telemetry::Severity;

fn a_window(from: u64, to: u64) -> Window {
    Window::new(from, to).expect("a window")
}

fn a_pattern(earlier: u64) -> LogPattern {
    LogPattern {
        template: "payment <n> refused".into(),
        count: 38_000,
        earlier,
        first_seen_unix_nanos: 1,
        last_seen_unix_nanos: 2,
        severity: Severity::Error,
        sample: "payment 42 refused".into(),
    }
}

#[test]
fn the_baseline_is_the_period_of_the_same_length_just_before() {
    assert_eq!(
        baseline_of(a_window(10_000, 13_000)),
        Some(a_window(7_000, 10_000))
    );
}

#[test]
fn the_baseline_of_a_long_window_is_the_day_before_it() {
    let from = 10 * LONGEST_BASELINE_NANOS;
    let week = a_window(from, from + 7 * LONGEST_BASELINE_NANOS);

    assert_eq!(
        baseline_of(week),
        Some(a_window(from - LONGEST_BASELINE_NANOS, from))
    );
}

#[test]
fn a_window_that_starts_at_the_epoch_has_no_baseline() {
    assert_eq!(baseline_of(a_window(0, 100)), None);
}

#[test]
fn a_baseline_cut_by_the_epoch_keeps_what_there_is() {
    assert_eq!(baseline_of(a_window(40, 100)), Some(a_window(0, 40)));
}

#[test]
fn a_pattern_is_new_when_the_baseline_never_held_it() {
    assert!(a_pattern(0).is_new());
    assert!(!a_pattern(1).is_new());
}

#[test]
fn a_pattern_list_holds_fifty_until_told_otherwise_and_at_most_two_hundred() {
    assert_eq!(PatternLimit::default().count(), 50);
    assert_eq!(
        PatternLimit::try_from(200).map(PatternLimit::count),
        Ok(200)
    );
    assert_eq!(
        PatternLimit::try_from(0),
        Err(BadLogQuery::Patterns { max: 200 })
    );
    assert_eq!(
        PatternLimit::try_from(201),
        Err(BadLogQuery::Patterns { max: 200 })
    );
}
