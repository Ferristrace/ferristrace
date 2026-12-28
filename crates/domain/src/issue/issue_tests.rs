use uuid::Uuid;

use super::entities::Issue;
use super::errors::BadFingerprint;
use super::fingerprint::{fingerprint, normalise};
use super::value_objects::{
    AroundDeploy, Counted, Decision, Fingerprint, History, Occurrence, Regression, Status,
};
use crate::catalogue::ProjectId;
use crate::identity::AccountId;
use crate::telemetry::{SpanId, TraceId};

fn an_occurrence(service: &str, kind: &str, message: &str) -> Occurrence {
    Occurrence {
        service: service.into(),
        exception_type: kind.into(),
        message: message.into(),
        stacktrace: None,
        version: None,
        revision: None,
        trace_id: TraceId::try_from([7u8; 16].as_slice()).expect("a trace id"),
        span_id: SpanId::try_from([3u8; 8].as_slice()).expect("a span id"),
        time_unix_nanos: 1,
    }
}

fn same(left: &str, right: &str) -> bool {
    fingerprint(&an_occurrence("checkout", "PspTimeoutError", left))
        == fingerprint(&an_occurrence("checkout", "PspTimeoutError", right))
}

#[test]
fn digits_do_not_separate_two_instances_of_one_error() {
    assert!(same(
        "upstream psp-gateway timed out after 3000 ms",
        "upstream psp-gateway timed out after 812 ms"
    ));
    assert!(
        !same(
            "upstream psp-gateway timed out",
            "upstream psp-gateway refused the charge"
        ),
        "different prose is a different error"
    );
}

#[test]
fn a_uuid_or_a_hex_blob_does_not_separate_them() {
    assert!(same(
        "order 6f1c9a52-0e44-4f0a-9f6f-0a5f6f0a5f6f was not found",
        "order 11112222-3333-4444-5555-666677778888 was not found"
    ));
    assert!(same(
        "span 4bf92f3577b34da6 is orphaned",
        "span 45c48cce2e2d7fbd is orphaned"
    ));
    assert!(
        !same("order abc was not found", "order abcd was not found"),
        "a short word is prose, not an identifier"
    );
}

#[test]
fn a_quoted_value_does_not_separate_them() {
    assert!(same(
        "Cannot read properties of undefined (reading 'token')",
        "Cannot read properties of undefined (reading 'session')"
    ));
    assert!(same(
        r#"column "created_at" does not exist"#,
        r#"column "deleted_at" does not exist"#
    ));
}

#[test]
fn only_the_last_segment_of_a_path_is_kept() {
    assert!(same(
        "cannot open /var/lib/ferristrace/queue.db",
        "cannot open /tmp/queue.db"
    ));
    assert!(
        !same(
            "cannot open /var/lib/ferristrace/queue.db",
            "cannot open /var/lib/ferristrace/spool.db"
        ),
        "a different file is a different error"
    );
}

#[test]
fn whitespace_and_case_do_not_separate_them() {
    assert!(same("Pool   exhausted\n", "pool exhausted"));
}

#[test]
fn the_exception_type_separates_two_errors_with_one_message() {
    let timeout = an_occurrence("checkout", "PspTimeoutError", "the call failed");
    let refused = an_occurrence("checkout", "PspRefusedError", "the call failed");

    assert_ne!(fingerprint(&timeout), fingerprint(&refused));
}

#[test]
fn the_service_separates_the_same_exception_in_two_places() {
    let here = an_occurrence("checkout", "PspTimeoutError", "the call failed");
    let there = an_occurrence("payments", "PspTimeoutError", "the call failed");

    assert_ne!(fingerprint(&here), fingerprint(&there));
}

#[test]
fn a_field_boundary_cannot_be_moved_to_collide() {
    let split = an_occurrence("checkout", "Psp", "Timeout the call failed");
    let other = an_occurrence("checkout", "PspTimeout", "the call failed");

    assert_ne!(fingerprint(&split), fingerprint(&other));
}

#[test]
fn a_fingerprint_is_stable_and_sixteen_bytes() {
    let once = fingerprint(&an_occurrence("checkout", "Boom", "it broke 7 times"));
    let twice = fingerprint(&an_occurrence("checkout", "Boom", "it broke 9 times"));

    assert_eq!(once, twice);
    assert_eq!(once.as_bytes().len(), 16);
    assert_eq!(once.to_string().len(), 32);
}

#[test]
fn a_fingerprint_round_trips_through_hex() {
    let print = fingerprint(&an_occurrence("checkout", "Boom", "it broke"));

    let read = Fingerprint::try_from(print.to_string().as_str()).expect("it reads back");

    assert_eq!(read, print);
    assert_eq!(Fingerprint::try_from("abcd"), Err(BadFingerprint));
    assert_eq!(
        Fingerprint::try_from("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"),
        Err(BadFingerprint)
    );
    assert_eq!(Fingerprint::try_from(""), Err(BadFingerprint));
}

#[test]
fn normalising_keeps_the_shape_a_reader_would_recognise() {
    assert_eq!(
        normalise("POST /api/checkout returned 502 after 1200 ms"),
        "post checkout returned 0 after 0 ms"
    );
}

fn counted(last_seen: u64) -> Counted {
    Counted {
        project: ProjectId::new(Uuid::from_u128(4)),
        print: fingerprint(&an_occurrence("checkout", "Boom", "it broke")),
        exception_type: "Boom".into(),
        message: "it broke".into(),
        service: "checkout".into(),
        count: 3,
        first_seen_unix_nanos: 10,
        last_seen_unix_nanos: last_seen,
    }
}

fn returned_in(version: &str) -> History {
    History {
        returned_in: Some(version.into()),
        ..History::default()
    }
}

fn regression_in(version: &str) -> Regression {
    Regression {
        version: Some(version.into()),
    }
}

fn deploy(version: &str, at_unix_nanos: u64, before: u64, after: u64) -> AroundDeploy {
    AroundDeploy {
        version: version.into(),
        at_unix_nanos,
        before,
        after,
    }
}

fn resolved_at(moment: u64) -> Decision {
    Decision {
        status: Status::Resolved,
        owner: None,
        decided_at_unix_nanos: moment,
        decided_by: Some(AccountId::new(Uuid::from_u128(9))),
    }
}

#[test]
fn an_issue_nobody_touched_is_unresolved_and_not_regressed() {
    let issue = Issue::of(counted(20), Decision::default(), History::default());

    assert_eq!(issue.decision.status, Status::Unresolved);
    assert_eq!(issue.regression, None);
    assert_eq!(issue.introduced_in, None);
    assert_eq!(issue.decision.decided_by, None);
}

#[test]
fn an_occurrence_after_a_resolution_is_a_regression_that_keeps_its_status() {
    let regressed = Issue::of(counted(300), resolved_at(200), returned_in("2.0"));
    let quiet = Issue::of(counted(100), resolved_at(200), returned_in("2.0"));

    assert_eq!(regressed.regression, Some(regression_in("2.0")));
    assert_eq!(
        regressed.decision.status,
        Status::Resolved,
        "a regression does not reopen the issue on its own"
    );
    assert_eq!(quiet.regression, None);
}

#[test]
fn a_return_without_a_known_version_is_still_a_regression() {
    let issue = Issue::of(counted(300), resolved_at(200), History::default());

    assert_eq!(issue.regression, Some(Regression { version: None }));
}

#[test]
fn an_exception_spikes_when_it_at_least_doubles_and_reaches_ten() {
    for (before, after, spiked) in [
        (0, 9, false),
        (0, 10, true),
        (5, 10, true),
        (6, 11, false),
        (6, 12, true),
        (100, 199, false),
        (100, 200, true),
        (u64::MAX, 10, false),
    ] {
        assert_eq!(
            deploy("2.0", 100, before, after).spiked(),
            spiked,
            "{before} before, {after} after"
        );
    }
}

#[test]
fn an_unresolved_issue_that_spikes_after_a_deploy_regressed_in_the_latest_one() {
    let history = History {
        introduced_in: Some("1.0".into()),
        returned_in: None,
        deploys: vec![
            deploy("2.1", 200, 5, 40),
            deploy("2.0", 100, 5, 40),
            deploy("2.2", 300, 40, 41),
        ],
    };

    let issue = Issue::of(counted(400), Decision::default(), history);

    assert_eq!(issue.regression, Some(regression_in("2.1")));
    assert_eq!(issue.introduced_in.as_deref(), Some("1.0"));
}

#[test]
fn the_release_that_introduced_an_exception_did_not_regress_it() {
    let history = History {
        introduced_in: Some("2.0".into()),
        returned_in: None,
        deploys: vec![deploy("2.0", 100, 0, 40)],
    };

    let issue = Issue::of(counted(400), Decision::default(), history);

    assert_eq!(issue.regression, None);
    assert_eq!(issue.introduced_in.as_deref(), Some("2.0"));
}

#[test]
fn a_spike_older_than_the_resolution_and_an_ignored_issue_are_not_regressions() {
    let spiked = || History {
        introduced_in: None,
        returned_in: None,
        deploys: vec![deploy("2.0", 100, 0, 40)],
    };
    let ignored = Decision {
        status: Status::Ignored,
        ..resolved_at(10)
    };

    assert_eq!(
        Issue::of(counted(150), resolved_at(200), spiked()).regression,
        None
    );
    assert_eq!(Issue::of(counted(150), ignored, spiked()).regression, None);
}

#[test]
fn a_status_round_trips_through_its_wire_name() {
    for status in [Status::Unresolved, Status::Resolved, Status::Ignored] {
        assert_eq!(Status::parse(status.as_str()), Some(status));
    }
    assert_eq!(Status::parse("wontfix"), None);
}
