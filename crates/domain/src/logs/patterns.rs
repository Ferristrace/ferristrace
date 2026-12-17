use super::errors::BadLogQuery;
use crate::explore::Window;
use crate::telemetry::Severity;

pub const DEFAULT_PATTERNS: u32 = 50;
pub const MAX_PATTERNS: u32 = 200;
pub const LONGEST_BASELINE_NANOS: u64 = 24 * 60 * 60 * 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatternLimit(u32);

impl Default for PatternLimit {
    fn default() -> Self {
        Self(DEFAULT_PATTERNS)
    }
}

impl TryFrom<u32> for PatternLimit {
    type Error = BadLogQuery;

    fn try_from(asked: u32) -> Result<Self, BadLogQuery> {
        if (1..=MAX_PATTERNS).contains(&asked) {
            Ok(Self(asked))
        } else {
            Err(BadLogQuery::Patterns { max: MAX_PATTERNS })
        }
    }
}

impl PatternLimit {
    pub fn count(self) -> u32 {
        self.0
    }
}

pub fn baseline_of(window: Window) -> Option<Window> {
    let from = window.from_unix_nanos();
    let length = (window.to_unix_nanos() - from).min(LONGEST_BASELINE_NANOS);
    Window::new(from.saturating_sub(length), from).ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogPattern {
    pub template: Box<str>,
    pub count: u64,
    pub earlier: u64,
    pub first_seen_unix_nanos: u64,
    pub last_seen_unix_nanos: u64,
    pub severity: Severity,
    pub sample: Box<str>,
}

impl LogPattern {
    pub fn is_new(&self) -> bool {
        self.earlier == 0
    }
}
