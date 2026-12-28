use std::collections::BTreeMap;
use std::time::Duration;

use clickhouse::Client;
use ferristrace_application::SignalReaders;
use ferristrace_application::testing::{Inert, PriceLedger};
use ferristrace_clickhouse::{
    BatchLimits, ClickhouseIssues, ClickhouseMigrator, ClickhouseReader, ClickhouseSink,
};
use ferristrace_domain::{
    Counted, ExceptionSignal, Fingerprint, Labels, NewIssues, ProjectId, Scope, Signal,
    SignalProbe, Span, SpanEvent, SpanId, SpanKind, SpanSink, SpanStatus, TenantId, TraceId,
    Window,
};
use ferristrace_infra::FixedClock;
use uuid::Uuid;

mod backend;

const NOW: u64 = 4_000_000_000;
const A_SECOND: u64 = 1_000_000_000;
const AN_HOUR: u64 = 3_600 * A_SECOND;
const T0: u64 = 1_700_000_000_000_000_000;
const BEFORE_MIGRATION: u32 = 12;

fn tenant(seed: u128) -> TenantId {
    TenantId::new(Uuid::from_u128(seed))
}

fn project(seed: u128) -> ProjectId {
    ProjectId::new(Uuid::from_u128(seed))
}

fn around_t0() -> Window {
    Window::new(T0 - 10 * A_SECOND, T0 + 10 * A_SECOND).expect("a window")
}

fn thrown(seed: u8, service: &str, at: u64, kind: &str, message: &str) -> Span {
    Span {
        trace_id: TraceId::try_from([seed; 16].as_slice()).expect("sixteen bytes"),
        span_id: SpanId::try_from([seed; 8].as_slice()).expect("eight bytes"),
        parent: None,
        name: "work".into(),
        service_name: service.into(),
        kind: SpanKind::Server,
        status: SpanStatus::Error,
        start_unix_nanos: at,
        end_unix_nanos: at + A_SECOND,
        attributes: BTreeMap::new(),
        events: vec![SpanEvent {
            time_unix_nanos: at,
            name: "exception".into(),
            attributes: BTreeMap::from([
                ("exception.type".into(), kind.into()),
                ("exception.message".into(), message.into()),
                ("exception.stacktrace".into(), "at charge".into()),
            ]),
        }],
    }
}

fn connected(url: &str) -> Client {
    let mut client = Client::default().with_url(url);
    if let Ok(user) = std::env::var("CLICKHOUSE_USER") {
        client = client.with_user(user);
    }
    if let Ok(password) = std::env::var("CLICKHOUSE_PASSWORD") {
        client = client.with_password(password);
    }
    client
}

async fn database(name: &str) -> Option<Client> {
    let url = backend::clickhouse_url()?;
    let root = connected(&url);
    root.query(&format!("DROP DATABASE IF EXISTS {name}"))
        .execute()
        .await
        .expect("dropping a leftover database");
    root.query(&format!("CREATE DATABASE {name}"))
        .execute()
        .await
        .expect("creating the test database");
    Some(connected(&url).with_database(name))
}

async fn prepared(name: &str) -> Option<Client> {
    let client = database(name).await?;
    ClickhouseMigrator::new(client.clone())
        .up()
        .await
        .expect("the migrations apply");
    Some(client)
}

async fn stored(client: &Client, scope: Scope, spans: Vec<Span>) {
    let sink = ClickhouseSink::new(
        client,
        BatchLimits {
            max_rows: 1_000,
            period: Duration::from_secs(3_600),
        },
        Duration::from_secs(7 * 24 * 3_600),
        FixedClock::at(NOW),
    );
    sink.accept(scope, spans)
        .await
        .expect("the batch is accepted");
    sink.flush().await.expect("the sink flushes");
}

async fn fresh(
    issues: &ClickhouseIssues,
    org: TenantId,
    narrowed: Option<ProjectId>,
    service: Option<&str>,
    over: Window,
) -> Vec<Counted> {
    issues
        .first_seen(org, narrowed, service, over)
        .await
        .expect("the store answers")
}

fn kinds(groups: &[Counted]) -> Vec<&str> {
    let mut kinds: Vec<&str> = groups
        .iter()
        .map(|group| group.exception_type.as_ref())
        .collect();
    kinds.sort_unstable();
    kinds
}

type Probe<'a> = SignalReaders<'a, ClickhouseReader, Inert, Inert, ClickhouseIssues, PriceLedger>;

#[tokio::test]
async fn a_group_first_seen_inside_the_window_is_new_and_carries_its_last_words() {
    let Some(client) = prepared("ferristrace_new_issues_inside").await else {
        return;
    };
    let scope = Scope::of(tenant(1)).in_project(Some(project(10)));
    stored(
        &client,
        scope,
        vec![thrown(
            1,
            "checkout",
            T0,
            "TimeoutError",
            "deadline exceeded",
        )],
    )
    .await;
    let issues = ClickhouseIssues::new(client);

    let groups = fresh(&issues, tenant(1), None, None, around_t0()).await;

    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].project, project(10));
    assert_eq!(groups[0].service.as_ref(), "checkout");
    assert_eq!(groups[0].exception_type.as_ref(), "TimeoutError");
    assert_eq!(groups[0].message.as_ref(), "deadline exceeded");
    assert_eq!(groups[0].first_seen_unix_nanos, T0);
}

#[tokio::test]
async fn the_window_is_half_open_on_the_first_sighting() {
    let Some(client) = prepared("ferristrace_new_issues_edges").await else {
        return;
    };
    stored(
        &client,
        Scope::of(tenant(1)),
        vec![
            thrown(1, "checkout", T0 - 10 * A_SECOND, "AtStart", "m"),
            thrown(2, "checkout", T0 + 10 * A_SECOND, "AtEnd", "m"),
        ],
    )
    .await;
    let issues = ClickhouseIssues::new(client);

    let groups = fresh(&issues, tenant(1), None, None, around_t0()).await;

    assert_eq!(kinds(&groups), vec!["AtStart"]);
}

#[tokio::test]
async fn a_group_first_seen_before_the_window_is_not_new_even_when_it_occurs_again_inside() {
    let Some(client) = prepared("ferristrace_new_issues_returning").await else {
        return;
    };
    stored(
        &client,
        Scope::of(tenant(1)),
        vec![
            thrown(1, "checkout", T0 - AN_HOUR, "Old", "same"),
            thrown(2, "checkout", T0, "Old", "same"),
            thrown(3, "checkout", T0, "Fresh", "other"),
        ],
    )
    .await;
    let issues = ClickhouseIssues::new(client);

    let groups = fresh(&issues, tenant(1), None, None, around_t0()).await;

    assert_eq!(kinds(&groups), vec!["Fresh"]);
}

#[tokio::test]
async fn a_group_seen_again_after_the_window_is_still_new_for_the_window_of_its_first_sighting() {
    let Some(client) = prepared("ferristrace_new_issues_later").await else {
        return;
    };
    stored(
        &client,
        Scope::of(tenant(1)),
        vec![
            thrown(1, "checkout", T0, "Once", "same"),
            thrown(2, "checkout", T0 + AN_HOUR, "Once", "same"),
        ],
    )
    .await;
    let issues = ClickhouseIssues::new(client);

    let groups = fresh(&issues, tenant(1), None, None, around_t0()).await;

    assert_eq!(kinds(&groups), vec!["Once"]);
}

#[tokio::test]
async fn other_tenants_projects_and_services_are_not_counted() {
    let Some(client) = prepared("ferristrace_new_issues_isolation").await else {
        return;
    };
    stored(
        &client,
        Scope::of(tenant(1)).in_project(Some(project(10))),
        vec![
            thrown(1, "checkout", T0, "Mine", "m"),
            thrown(2, "billing", T0, "Billing", "m"),
        ],
    )
    .await;
    stored(
        &client,
        Scope::of(tenant(1)).in_project(Some(project(11))),
        vec![thrown(3, "checkout", T0, "Sibling", "m")],
    )
    .await;
    stored(
        &client,
        Scope::of(tenant(2)).in_project(Some(project(10))),
        vec![thrown(4, "checkout", T0, "Stranger", "m")],
    )
    .await;
    let issues = ClickhouseIssues::new(client);
    let over = around_t0();

    let everything = fresh(&issues, tenant(1), None, None, over).await;
    let one_project = fresh(&issues, tenant(1), Some(project(10)), None, over).await;
    let one_service = fresh(
        &issues,
        tenant(1),
        Some(project(10)),
        Some("checkout"),
        over,
    )
    .await;
    let nothing = fresh(&issues, tenant(1), None, Some("payments"), over).await;
    let stranger = fresh(&issues, tenant(2), None, None, over).await;
    let nobody = fresh(&issues, tenant(3), None, None, over).await;

    assert_eq!(kinds(&everything), vec!["Billing", "Mine", "Sibling"]);
    assert_eq!(kinds(&one_project), vec!["Billing", "Mine"]);
    assert_eq!(kinds(&one_service), vec!["Mine"]);
    assert!(nothing.is_empty());
    assert_eq!(kinds(&stranger), vec!["Stranger"]);
    assert!(nobody.is_empty());
}

async fn stored_before_the_migration(client: &Client, at: u64, kind: &str, message: &str) {
    client
        .query(
            "INSERT INTO span_events (tenant_id, service_name, time, name, fingerprint, \
             attributes, expire_at) \
             SELECT ?, 'checkout', fromUnixTimestamp64Nano(?), 'exception', \
             toFixedString(unhex(?), 16), map('exception.type', ?, 'exception.message', ?), \
             toDateTime('2099-01-01 00:00:00')",
        )
        .bind(tenant(1).as_uuid())
        .bind(i64::try_from(at).expect("a moment"))
        .bind(Fingerprint::of("checkout", kind, message).to_string())
        .bind(kind)
        .bind(message)
        .execute()
        .await
        .expect("an exception stored by an older version");
}

#[tokio::test]
async fn groups_stored_before_the_migration_keep_their_first_sighting() {
    let Some(client) = database("ferristrace_new_issues_backfill").await else {
        return;
    };
    let migrator = ClickhouseMigrator::new(client.clone());
    migrator.up().await.expect("the migrations apply");
    migrator
        .down_to(BEFORE_MIGRATION)
        .await
        .expect("the migration reverts");
    for (at, kind, message) in [
        (T0 - AN_HOUR, "Old", "same"),
        (T0, "Old", "same"),
        (T0, "Fresh", "other"),
    ] {
        stored_before_the_migration(&client, at, kind, message).await;
    }
    assert_eq!(
        migrator.up().await.expect("the migration applies again"),
        vec![13, 14, 15]
    );
    stored(
        &client,
        Scope::of(tenant(1)),
        vec![
            thrown(4, "checkout", T0 + A_SECOND, "Old", "same"),
            thrown(5, "checkout", T0 + A_SECOND, "Later", "new"),
        ],
    )
    .await;
    let issues = ClickhouseIssues::new(client);

    let groups = fresh(&issues, tenant(1), None, None, around_t0()).await;

    assert_eq!(kinds(&groups), vec!["Fresh", "Later"]);
}

#[tokio::test]
async fn the_probe_observes_the_number_of_new_groups_and_the_culprits_name_them() {
    let Some(client) = prepared("ferristrace_new_issues_probe").await else {
        return;
    };
    stored(
        &client,
        Scope::of(tenant(1)),
        vec![
            thrown(1, "checkout", T0, "TimeoutError", "deadline exceeded"),
            thrown(2, "billing", T0, "CardDeclined", "insufficient funds"),
            thrown(3, "checkout", T0 - AN_HOUR, "Old", "same"),
            thrown(4, "checkout", T0, "Old", "same"),
        ],
    )
    .await;
    let issues = ClickhouseIssues::new(client.clone());
    let reader = ClickhouseReader::new(client);
    let prices = PriceLedger::default();
    let probe = Probe::new(Some(&reader), None, None, Some(&issues), &prices);
    let signal = Signal::Exceptions(ExceptionSignal { service: None });

    let observed = probe
        .observe(tenant(1), None, &signal, around_t0())
        .await
        .expect("the probe reads");
    let culprits = probe
        .culprits(tenant(1), None, &signal, around_t0(), &Labels::none())
        .await
        .expect("the probe names them");

    assert_eq!(observed.len(), 1);
    assert!(observed[0].labels.is_empty());
    assert_eq!(observed[0].value, Some(2.0));
    let named: Vec<(&str, &str)> = culprits
        .labels()
        .pairs()
        .iter()
        .map(|(label, message)| (label.as_ref(), message.as_ref()))
        .collect();
    assert_eq!(
        named,
        vec![
            ("billing CardDeclined", "insufficient funds"),
            ("checkout TimeoutError", "deadline exceeded"),
        ]
    );
}

#[tokio::test]
async fn the_probe_observes_zero_groups_as_a_value_not_as_no_data() {
    let Some(client) = prepared("ferristrace_new_issues_none").await else {
        return;
    };
    let issues = ClickhouseIssues::new(client.clone());
    let reader = ClickhouseReader::new(client);
    let prices = PriceLedger::default();
    let probe = Probe::new(Some(&reader), None, None, Some(&issues), &prices);
    let signal = Signal::Exceptions(ExceptionSignal {
        service: Some("checkout".into()),
    });

    let observed = probe
        .observe(tenant(1), None, &signal, around_t0())
        .await
        .expect("the probe reads");

    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].value, Some(0.0));
}
