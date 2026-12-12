use uuid::Uuid;

use super::entities::Usage;
use super::sections::{slowest, top_errors};
use crate::catalogue::ProjectId;
use crate::explore::ServiceSummary;
use crate::issue::{Counted, Fingerprint};

fn group(kind: &str, count: u64, last_seen: u64) -> Counted {
    Counted {
        project: ProjectId::new(Uuid::from_u128(1)),
        print: Fingerprint::new([0; 16]),
        exception_type: kind.into(),
        message: "boom".into(),
        service: "checkout".into(),
        count,
        first_seen_unix_nanos: 1,
        last_seen_unix_nanos: last_seen,
    }
}

fn service(name: &str, requests: u64, p95_nanos: u64) -> ServiceSummary {
    ServiceSummary {
        name: name.into(),
        requests,
        errors: 0,
        p50_nanos: 0,
        p95_nanos,
        p99_nanos: 0,
        last_seen_unix_nanos: 0,
    }
}

#[test]
fn the_errors_are_the_five_groups_seen_most_the_latest_first_on_a_tie() {
    let groups = vec![
        group("A", 3, 1),
        group("B", 9, 1),
        group("C", 1, 1),
        group("D", 9, 2),
        group("E", 5, 1),
        group("F", 2, 1),
    ];

    let kinds: Vec<_> = top_errors(groups)
        .into_iter()
        .map(|error| (error.exception_type, error.count))
        .collect();

    assert_eq!(
        kinds,
        vec![
            ("D".into(), 9),
            ("B".into(), 9),
            ("E".into(), 5),
            ("A".into(), 3),
            ("F".into(), 2)
        ]
    );
}

#[test]
fn the_slowest_services_are_the_five_highest_p95_among_those_that_served() {
    let services = vec![
        service("api", 10, 300),
        service("idle", 0, 9_000),
        service("web", 10, 500),
        service("auth", 10, 100),
        service("mail", 10, 500),
        service("db", 10, 50),
        service("queue", 10, 10),
    ];

    let names: Vec<_> = slowest(services)
        .into_iter()
        .map(|service| service.name)
        .collect();

    assert_eq!(
        names,
        vec![
            "mail".into(),
            "web".into(),
            "api".into(),
            "auth".into(),
            "db".into()
        ]
    );
}

#[test]
fn usage_reads_a_percent_only_against_an_included_volume() {
    let used = |included_bytes| Usage {
        used_bytes: 250,
        included_bytes,
    };

    assert_eq!(used(None).percent(), None);
    assert_eq!(used(Some(0)).percent(), None);
    assert_eq!(used(Some(1_000)).percent(), Some(25.0));
}
