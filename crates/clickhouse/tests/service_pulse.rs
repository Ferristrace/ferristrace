use std::collections::BTreeMap;
use std::time::Duration;

use clickhouse::Client;
use ferristrace_application::SignalReaders;
use ferristrace_application::testing::{Inert, PriceLedger};
use ferristrace_clickhouse::{
    BatchLimits, ClickhouseLogSink, ClickhouseMetricSink, ClickhouseMigrator, ClickhouseReader,
    ClickhouseSink,
};
use ferristrace_domain::{
    HistogramPoint, LogRecord, LogSink, Metric, MetricData, MetricPoint, MetricSink, ProjectId,
    Scope, ServicePulse, Severity, Signal, SignalProbe, SilenceSignal, Span, SpanId, SpanKind,
    SpanSink, SpanStatus, Temporality, TenantId, TraceId, Window,
};
use ferristrace_infra::FixedClock;
use uuid::Uuid;

mod backend;

const NOW: u64 = 4_000_000_000;
const BASE_SECONDS: u64 = 1_700_000_000;
const SECOND: u64 = 1_000_000_000;
const DAY: u64 = 86_400;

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

fn org(seed: u128) -> TenantId {
    TenantId::new(Uuid::from_u128(seed))
}

fn project(seed: u128) -> ProjectId {
    ProjectId::new(Uuid::from_u128(seed))
}

fn scope(tenant: TenantId, project: Option<ProjectId>) -> Scope {
    Scope {
        tenant,
        project,
        retention: None,
    }
}

fn nanos(second: u64) -> u64 {
    (BASE_SECONDS + second) * SECOND
}

fn window(from_second: u64, to_second: u64) -> Window {
    Window::new(nanos(from_second), nanos(to_second)).expect("a window")
}

fn limits() -> BatchLimits {
    BatchLimits {
        max_rows: 100_000,
        period: Duration::from_secs(60),
    }
}

fn a_span(seed: u32, service: &str, second: u64) -> Span {
    let id = seed.to_be_bytes();
    let mut trace = [5u8; 16];
    trace[12..].copy_from_slice(&id);
    let mut span = [6u8; 8];
    span[4..].copy_from_slice(&id);
    Span {
        trace_id: TraceId::try_from(trace.as_slice()).expect("sixteen bytes"),
        span_id: SpanId::try_from(span.as_slice()).expect("eight bytes"),
        parent: None,
        name: "GET /".into(),
        service_name: service.into(),
        kind: SpanKind::Server,
        status: SpanStatus::Ok,
        start_unix_nanos: nanos(second),
        end_unix_nanos: nanos(second) + 1_000_000,
        attributes: BTreeMap::new(),
        events: Vec::new(),
    }
}

fn a_log(service: &str, second: u64) -> LogRecord {
    LogRecord {
        time_unix_nanos: nanos(second),
        observed_unix_nanos: nanos(second),
        severity: Severity::Info,
        severity_number: 9,
        service_name: service.into(),
        body: "hello".into(),
        attributes: BTreeMap::new(),
        resource: BTreeMap::new(),
        trace_id: None,
        span_id: None,
    }
}

fn a_point(second: u64) -> MetricPoint {
    MetricPoint {
        time_unix_nanos: nanos(second),
        value: 1.0,
        attributes: BTreeMap::new(),
        exemplars: Vec::new(),
    }
}

fn a_gauge(service: &str, seconds: &[u64]) -> Metric {
    Metric {
        name: "queue.depth".into(),
        unit: "{message}".into(),
        description: "depth".into(),
        service_name: service.into(),
        data: MetricData::Gauge(seconds.iter().map(|second| a_point(*second)).collect()),
    }
}

fn a_histogram(service: &str, seconds: &[u64]) -> Metric {
    Metric {
        name: "latency".into(),
        unit: "ms".into(),
        description: "latency".into(),
        service_name: service.into(),
        data: MetricData::Histogram {
            temporality: Temporality::Delta,
            points: seconds
                .iter()
                .map(|second| HistogramPoint {
                    time_unix_nanos: nanos(*second),
                    count: 1,
                    sum: 1.0,
                    min: None,
                    max: None,
                    bounds: vec![1.0],
                    counts: vec![1, 0],
                    attributes: BTreeMap::new(),
                    exemplars: Vec::new(),
                })
                .collect(),
        },
    }
}

async fn spans(client: &Client, scope: Scope, spans: Vec<Span>) {
    let sink = ClickhouseSink::new(
        client,
        limits(),
        Duration::from_secs(7 * DAY),
        FixedClock::at(NOW),
    );
    sink.accept(scope, spans).await.expect("the sink accepts");
    sink.flush().await.expect("the sink flushes");
}

async fn logs(client: &Client, scope: Scope, records: Vec<LogRecord>) {
    let sink = ClickhouseLogSink::new(
        client,
        limits(),
        Duration::from_secs(7 * DAY),
        FixedClock::at(NOW),
    );
    sink.accept_logs(scope, records)
        .await
        .expect("the sink accepts");
    sink.flush().await.expect("the sink flushes");
}

async fn metrics(client: &Client, scope: Scope, metrics: Vec<Metric>) {
    let sink = ClickhouseMetricSink::new(
        client,
        limits(),
        Duration::from_secs(7 * DAY),
        FixedClock::at(NOW),
    );
    sink.accept_metrics(scope, metrics)
        .await
        .expect("the sink accepts");
    sink.flush().await.expect("the sink flushes");
}

async fn heard(
    reader: &ClickhouseReader,
    tenant: TenantId,
    narrowed: Option<ProjectId>,
    service: &str,
    over: Window,
) -> u64 {
    reader
        .heard(tenant, narrowed, service, over)
        .await
        .expect("the store answers")
}

#[tokio::test]
async fn a_service_with_nothing_in_the_window_is_silent() {
    let Some(client) = prepared("ferristrace_pulse_silent").await else {
        return;
    };
    let reader = ClickhouseReader::new(client);

    assert_eq!(
        heard(&reader, org(1), None, "checkout", window(0, 60)).await,
        0
    );
}

#[tokio::test]
async fn every_signal_counts_and_the_window_edges_are_half_open() {
    let Some(client) = prepared("ferristrace_pulse_counts").await else {
        return;
    };
    let tenant = scope(org(1), None);
    spans(
        &client,
        tenant,
        vec![a_span(1, "checkout", 9), a_span(2, "checkout", 10)],
    )
    .await;
    let reader = ClickhouseReader::new(client.clone());
    let over = window(10, 60);
    assert_eq!(heard(&reader, org(1), None, "checkout", over).await, 1);

    logs(
        &client,
        tenant,
        vec![a_log("checkout", 59), a_log("checkout", 60)],
    )
    .await;
    assert_eq!(heard(&reader, org(1), None, "checkout", over).await, 2);

    metrics(&client, tenant, vec![a_gauge("checkout", &[30, 60, 5])]).await;
    assert_eq!(heard(&reader, org(1), None, "checkout", over).await, 3);

    metrics(&client, tenant, vec![a_histogram("checkout", &[20, 61])]).await;
    assert_eq!(heard(&reader, org(1), None, "checkout", over).await, 4);
}

#[tokio::test]
async fn other_tenants_services_and_projects_do_not_count() {
    let Some(client) = prepared("ferristrace_pulse_isolation").await else {
        return;
    };
    let mine = scope(org(1), Some(project(7)));
    spans(&client, mine, vec![a_span(1, "checkout", 20)]).await;
    logs(&client, mine, vec![a_log("checkout", 20)]).await;
    spans(
        &client,
        scope(org(2), Some(project(7))),
        vec![a_span(2, "checkout", 20)],
    )
    .await;
    spans(&client, mine, vec![a_span(3, "billing", 20)]).await;
    logs(&client, mine, vec![a_log("billing", 20)]).await;
    let sibling = scope(org(1), Some(project(8)));
    spans(&client, sibling, vec![a_span(4, "checkout", 20)]).await;
    metrics(&client, sibling, vec![a_gauge("checkout", &[20])]).await;
    let reader = ClickhouseReader::new(client);
    let over = window(0, 60);

    assert_eq!(heard(&reader, org(1), None, "checkout", over).await, 4);
    assert_eq!(
        heard(&reader, org(1), Some(project(7)), "checkout", over).await,
        2
    );
    assert_eq!(
        heard(&reader, org(1), Some(project(8)), "checkout", over).await,
        2
    );
    assert_eq!(
        heard(&reader, org(1), Some(project(9)), "checkout", over).await,
        0
    );
    assert_eq!(heard(&reader, org(2), None, "checkout", over).await, 1);
    assert_eq!(heard(&reader, org(3), None, "checkout", over).await, 0);
    assert_eq!(heard(&reader, org(1), None, "payments", over).await, 0);
}

#[tokio::test]
async fn the_probe_observes_silence_as_a_zero_and_a_heard_service_as_its_count() {
    let Some(client) = prepared("ferristrace_pulse_probe").await else {
        return;
    };
    spans(
        &client,
        scope(org(1), None),
        vec![a_span(1, "checkout", 20), a_span(2, "checkout", 30)],
    )
    .await;
    let reader = ClickhouseReader::new(client);
    let prices = PriceLedger::default();
    let probe = SignalReaders::<_, Inert, Inert, Inert, PriceLedger>::new(
        Some(&reader),
        None,
        None,
        None,
        &prices,
    );
    let silence = |service: &str| {
        Signal::Silence(SilenceSignal {
            service: service.into(),
        })
    };

    let loud = probe
        .observe(org(1), None, &silence("checkout"), window(0, 60))
        .await
        .expect("the probe reads");
    let quiet = probe
        .observe(org(1), None, &silence("billing"), window(0, 60))
        .await
        .expect("the probe reads");

    assert_eq!(loud.len(), 1);
    assert!(loud[0].labels.is_empty());
    assert_eq!(loud[0].value, Some(2.0));
    assert_eq!(quiet.len(), 1);
    assert!(quiet[0].labels.is_empty());
    assert_eq!(quiet[0].value, Some(0.0));
}
