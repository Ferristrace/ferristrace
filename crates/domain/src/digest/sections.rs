use core::cmp::Reverse;

use super::entities::{SlowService, TopError};
use super::postman::DIGEST_TOP;
use crate::explore::ServiceSummary;
use crate::issue::Counted;

pub fn top_errors(mut groups: Vec<Counted>) -> Vec<TopError> {
    groups.sort_by_key(|group| (Reverse(group.count), Reverse(group.last_seen_unix_nanos)));
    groups
        .into_iter()
        .take(DIGEST_TOP)
        .map(|group| TopError {
            exception_type: group.exception_type,
            message: group.message,
            service: group.service,
            count: group.count,
        })
        .collect()
}

pub fn slowest(mut services: Vec<ServiceSummary>) -> Vec<SlowService> {
    services.retain(|service| service.requests > 0);
    services.sort_by(|left, right| {
        right
            .p95_nanos
            .cmp(&left.p95_nanos)
            .then_with(|| left.name.cmp(&right.name))
    });
    services
        .into_iter()
        .take(DIGEST_TOP)
        .map(|service| SlowService {
            name: service.name,
            p95_nanos: service.p95_nanos,
            requests: service.requests,
        })
        .collect()
}
