use std::collections::BTreeMap;
use std::time::Duration;

use clickhouse::Client;
use ferristrace_clickhouse::{BatchLimits, ClickhouseIssues, ClickhouseMigrator, ClickhouseSink};
use ferristrace_domain::{
    AroundDeploy, Fingerprint, History, IssueHistories, Lookback, ProjectId, Scope, Span,
    SpanEvent, SpanId, SpanKind, SpanSink, SpanStatus, TenantId, TraceId, Window,
};
use ferristrace_infra::FixedClock;
use uuid::Uuid;

mod backend;

const NOW: u64 = 4_000_000_000;
const A_SECOND: u64 = 1_000_000_000;
const A_MINUTE: u64 = 60 * A_SECOND;
const AN_HOUR: u64 = 60 * A_MINUTE;
const T0: u64 = 1_700_000_000_000_000_000;
const BEFORE_MIGRATION: u32 = 13;
const SERVICE: &str = "checkout";
const KIND: &str = "TimeoutError";
const MESSAGE: &str = "deadline exceeded";

fn tenant(seed: u128) -> TenantId {
    TenantId::new(Uuid::from_u128(seed))
}

fn project(seed: u128) -> ProjectId {
    ProjectId::new(Uuid::from_u128(seed))
}

fn ours() -> Scope {
    Scope::of(tenant(1)).in_project(Some(project(10)))
}

fn a_print() -> Fingerprint {
    Fingerprint::of(SERVICE, KIND, MESSAGE)
}

fn lookback(returned_after_unix_nanos: Option<u64>) -> Lookback {
    Lookback {
        project: project(10),
        print: a_print(),
        returned_after_unix_nanos,
    }
}

fn a_day_around_t0() -> Window {
    Window::new(T0 - 12 * AN_HOUR, T0 + 12 * AN_HOUR).expect("a window")
}

fn thrown(seed: u16, at: u64, version: &str) -> Span {
    let mut trace = [0_u8; 16];
    trace[..2].copy_from_slice(&seed.to_be_bytes());
    trace[15] = 1;
    let mut attributes = BTreeMap::new();
    if !version.is_empty() {
        attributes.insert("service.version".into(), version.into());
    }
    Span {
        trace_id: TraceId::try_from(trace.as_slice()).expect("sixteen bytes"),
        span_id: SpanId::try_from([1_u8; 8].as_slice()).expect("eight bytes"),
        parent: None,
        name: "work".into(),
        service_name: SERVICE.into(),
        kind: SpanKind::Server,
        status: SpanStatus::Error,
        start_unix_nanos: at,
        end_unix_nanos: at + A_SECOND,
        attributes,
        events: vec![SpanEvent {
            time_unix_nanos: at,
            name: "exception".into(),
            attributes: BTreeMap::from([
                ("exception.type".into(), KIND.into()),
                ("exception.message".into(), MESSAGE.into()),
            ]),
        }],
    }
}

fn healthy(seed: u16, at: u64, version: &str, environment: &str) -> Span {
    let mut span = thrown(seed, at, version);
    span.status = SpanStatus::Ok;
    span.events.clear();
    span.attributes
        .insert("deployment.environment.name".into(), environment.into());
    span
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

async fn prepared(name: &str) -> Option<Client> {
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
    let client = connected(&url).with_database(name);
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
            period: Duration::from_secs(60 * 60),
        },
        Duration::from_secs(7 * 24 * 60 * 60),
        FixedClock::at(NOW),
    );
    sink.accept(scope, spans)
        .await
        .expect("the batch is accepted");
    sink.flush().await.expect("the sink flushes");
}

async fn history(client: &Client, asked: Lookback, window: Window) -> History {
    let mut found = ClickhouseIssues::new(client.clone())
        .histories(tenant(1), &[asked], window)
        .await
        .expect("the history is read");
    assert!(found.len() <= 1, "one issue was asked for");
    found.pop().map(|held| held.history).unwrap_or_default()
}

fn many(first_seed: u16, count: u16, from: u64, version: &str) -> Vec<Span> {
    (0..count)
        .map(|nth| thrown(first_seed + nth, from + u64::from(nth) * A_SECOND, version))
        .collect()
}

#[tokio::test]
async fn the_version_of_the_earliest_exception_introduced_it_whatever_order_they_land_in() {
    let Some(client) = prepared("ferristrace_versions_introduced").await else {
        return;
    };
    stored(&client, ours(), vec![thrown(1, T0 + AN_HOUR, "2.1")]).await;
    stored(&client, ours(), vec![thrown(2, T0, "2.0")]).await;
    stored(&client, ours(), vec![thrown(3, T0 + 2 * AN_HOUR, "2.2")]).await;

    let found = history(&client, lookback(None), a_day_around_t0()).await;

    assert_eq!(found.introduced_in.as_deref(), Some("2.0"));
    assert_eq!(found.returned_in, None, "nobody resolved it");
}

#[tokio::test]
async fn an_exception_first_thrown_without_a_version_names_no_release() {
    let Some(client) = prepared("ferristrace_versions_unversioned").await else {
        return;
    };
    stored(
        &client,
        ours(),
        vec![thrown(1, T0, ""), thrown(2, T0 + A_MINUTE, "2.0")],
    )
    .await;

    let found = history(&client, lookback(None), a_day_around_t0()).await;

    assert_eq!(found.introduced_in, None);
}

#[tokio::test]
async fn the_first_occurrence_after_the_resolution_names_the_release_it_returned_in() {
    let Some(client) = prepared("ferristrace_versions_returned").await else {
        return;
    };
    let resolved_at = T0 + AN_HOUR;
    stored(
        &client,
        ours(),
        vec![
            thrown(1, T0, "2.0"),
            thrown(2, resolved_at, "2.0"),
            thrown(3, resolved_at + A_SECOND, "2.1"),
            thrown(4, resolved_at + AN_HOUR, "2.2"),
        ],
    )
    .await;

    let found = history(&client, lookback(Some(resolved_at)), a_day_around_t0()).await;

    assert_eq!(found.returned_in.as_deref(), Some("2.1"));
    assert_eq!(found.introduced_in.as_deref(), Some("2.0"));
}

#[tokio::test]
async fn a_deploy_counts_the_hour_before_and_only_what_its_own_version_threw_in_the_hour_after() {
    let Some(client) = prepared("ferristrace_versions_around").await else {
        return;
    };
    let mut spans = many(100, 3, T0 - AN_HOUR - A_MINUTE, "2.0");
    spans.extend(many(200, 5, T0 - 30 * A_MINUTE, "2.0"));
    spans.push(healthy(300, T0, "2.1", ""));
    spans.extend(many(400, 7, T0 + A_MINUTE, "2.0"));
    spans.extend(many(500, 12, T0 + 2 * A_MINUTE, "2.1"));
    spans.extend(many(600, 4, T0 + AN_HOUR, "2.1"));
    stored(&client, ours(), spans).await;
    let since_the_deploy = Window::new(T0 - A_MINUTE, T0 + 12 * AN_HOUR).expect("a window");

    let found = history(&client, lookback(None), since_the_deploy).await;

    assert_eq!(
        found.deploys,
        vec![AroundDeploy {
            version: "2.1".into(),
            at_unix_nanos: T0,
            before: 5,
            after: 12,
        }]
    );
    assert!(found.deploys[0].spiked());
}

#[tokio::test]
async fn a_version_that_reaches_production_after_staging_is_counted_around_each_deploy() {
    let Some(client) = prepared("ferristrace_versions_environments").await else {
        return;
    };
    let mut spans = vec![
        healthy(1, T0, "2.1", "staging"),
        healthy(2, T0 + 5 * AN_HOUR, "2.1", "production"),
        thrown(3, T0 + A_MINUTE, "2.1"),
    ];
    spans[2]
        .attributes
        .insert("deployment.environment.name".into(), "staging".into());
    let mut busy = many(100, 11, T0 + 5 * AN_HOUR + A_MINUTE, "2.1");
    for span in &mut busy {
        span.attributes
            .insert("deployment.environment.name".into(), "production".into());
    }
    spans.extend(busy);
    stored(&client, ours(), spans).await;

    let mut deploys = history(&client, lookback(None), a_day_around_t0())
        .await
        .deploys;
    deploys.sort_by_key(|deploy| deploy.at_unix_nanos);

    let counted: Vec<(u64, u64, u64)> = deploys
        .iter()
        .map(|deploy| (deploy.at_unix_nanos, deploy.before, deploy.after))
        .collect();
    assert_eq!(counted, vec![(T0, 0, 1), (T0 + 5 * AN_HOUR, 0, 11)]);
}

#[tokio::test]
async fn another_tenant_or_project_lends_no_version_and_no_count() {
    let Some(client) = prepared("ferristrace_versions_isolation").await else {
        return;
    };
    stored(&client, ours(), vec![thrown(1, T0, "")]).await;
    stored(
        &client,
        Scope::of(tenant(1)).in_project(Some(project(11))),
        many(100, 12, T0 - A_MINUTE, "9.0"),
    )
    .await;
    stored(
        &client,
        Scope::of(tenant(2)).in_project(Some(project(10))),
        many(200, 12, T0 - A_MINUTE, "9.1"),
    )
    .await;

    let found = history(
        &client,
        lookback(Some(T0 - 2 * A_MINUTE)),
        a_day_around_t0(),
    )
    .await;

    assert_eq!(found, History::default());
}

#[tokio::test]
async fn an_exception_older_than_the_migration_never_claims_the_next_release() {
    let Some(client) = prepared("ferristrace_versions_migrated").await else {
        return;
    };
    let migrator = ClickhouseMigrator::new(client.clone());
    let reverted = migrator
        .down_to(BEFORE_MIGRATION)
        .await
        .expect("the migration reverts");
    client
        .query(
            "INSERT INTO span_events (tenant_id, project_id, service_name, time, trace_id, \
             span_id, name, fingerprint, attributes, expire_at) \
             SELECT ?, ?, ?, fromUnixTimestamp64Nano(?), toFixedString('old', 16), \
             toFixedString('old', 8), 'exception', toFixedString(unhex(?), 16), \
             map('exception.type', ?, 'exception.message', ?), toDateTime('2099-01-01 00:00:00')",
        )
        .bind(tenant(1).as_uuid())
        .bind(project(10).as_uuid())
        .bind(SERVICE)
        .bind(i64::try_from(T0).expect("a moment"))
        .bind(a_print().to_string())
        .bind(KIND)
        .bind(MESSAGE)
        .execute()
        .await
        .expect("an exception stored by the previous version");
    let applied = migrator.up().await.expect("the migration applies again");
    stored(&client, ours(), vec![thrown(1, T0 + A_MINUTE, "2.0")]).await;

    let found = history(&client, lookback(None), a_day_around_t0()).await;

    assert_eq!(reverted, vec![15, 14]);
    assert_eq!(applied, vec![14, 15]);
    assert_eq!(found.introduced_in, None);
}
