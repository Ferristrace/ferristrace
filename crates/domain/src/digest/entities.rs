use jiff::civil::Date;

use crate::identity::{AccountId, Email};
use crate::telemetry::TenantId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub account: AccountId,
    pub email: Email,
    pub org: TenantId,
    pub org_name: Box<str>,
    pub timezone: Option<Box<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Claim {
    pub account: AccountId,
    pub org: TenantId,
    pub week: Date,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopError {
    pub exception_type: Box<str>,
    pub message: Box<str>,
    pub service: Box<str>,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlowService {
    pub name: Box<str>,
    pub p95_nanos: u64,
    pub requests: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub used_bytes: u64,
    pub included_bytes: Option<u64>,
}

impl Usage {
    pub fn percent(self) -> Option<f64> {
        self.included_bytes
            .filter(|included| *included > 0)
            .map(|included| self.used_bytes as f64 * 100.0 / included as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Section<T> {
    Ready(T),
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sections {
    pub errors: Section<Vec<TopError>>,
    pub slowest: Section<Vec<SlowService>>,
    pub usage: Usage,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Digest {
    pub org_name: Box<str>,
    pub from_ms: u64,
    pub to_ms: u64,
    pub sections: Sections,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mailed {
    Skipped,
    Worked {
        sent: usize,
        retried: usize,
        abandoned: usize,
    },
}
