use std::collections::BTreeMap;

use ferristrace_domain::telemetry::{Allowance, Allowances};
use ferristrace_domain::{
    AccountId, AlertRules, AlertSeverity, AlertStatus, Comparison, Condition, DecompressedBytes,
    Definition, DefinitionParts, Evaluator, Followers, Labels, NoDataPolicy, Observation, Paging,
    ProbeError, RuleDraft, RuleName, Signal, SignalProbe, TenantId, Tick, UnixSeconds, UsageReader,
    Window,
};
use uuid::Uuid;

use crate::SignalReaders;
use crate::testing::{AlertLedger, IncidentLedger, Inert, OncallLedger, PriceLedger};

const NOW: u64 = 1_700_003_600;

fn org() -> TenantId {
    TenantId::new(Uuid::from_u128(1))
}

fn other() -> TenantId {
    TenantId::new(Uuid::from_u128(2))
}

fn by() -> AccountId {
    AccountId::new(Uuid::from_u128(9))
}

fn bytes(count: u64) -> DecompressedBytes {
    DecompressedBytes::new(count)
}

struct Usage(BTreeMap<TenantId, u64>);

impl Usage {
    fn of(used: impl IntoIterator<Item = (TenantId, u64)>) -> Self {
        Self(used.into_iter().collect())
    }
}

impl UsageReader for Usage {
    async fn used(&self, tenant: TenantId) -> DecompressedBytes {
        bytes(self.0.get(&tenant).copied().unwrap_or_default())
    }
}

type Readers<'a> = SignalReaders<'a, Inert, Inert, Inert, Inert, PriceLedger>;

fn window() -> Window {
    Window::new(1, 2).expect("a window")
}

async fn read(
    tenant: TenantId,
    allowances: Option<&Allowances>,
    usage: &Usage,
) -> Result<Vec<Observation>, ProbeError> {
    let prices = PriceLedger::default();
    Readers::new(None, None, None, None, &prices)
        .with_quota(allowances, usage)
        .observe(tenant, None, &Signal::Quota, window())
        .await
}

fn reading(value: Option<f64>) -> Vec<Observation> {
    vec![Observation {
        labels: Labels::none(),
        value,
    }]
}

async fn quota_rule(ledger: &AlertLedger, comparison: Comparison, threshold: f64) {
    AlertRules::create(
        ledger,
        org(),
        &RuleDraft {
            name: RuleName::try_from("quota nearly used").expect("a name"),
            project: None,
            enabled: true,
            definition: Definition::new(DefinitionParts {
                signal: Signal::Quota,
                condition: Condition::new(comparison, threshold).expect("a threshold"),
                window_secs: 300,
                pending_secs: 0,
                severity: AlertSeverity::Warning,
                no_data: NoDataPolicy::Ok,
                channels: Vec::new(),
                page: None,
                runbook: None,
                mentions: ferristrace_domain::Mentions::default(),
            })
            .expect("a definition"),
        },
        by(),
    )
    .await
    .expect("kept")
    .expect("fresh");
}

async fn ticked(ledger: &AlertLedger, allowances: Option<&Allowances>, usage: &Usage) -> Tick {
    let prices = PriceLedger::default();
    let probe = Readers::new(None, None, None, None, &prices).with_quota(allowances, usage);
    Evaluator::new(
        ledger.clone(),
        ledger.clone(),
        ledger.clone(),
        ledger.clone(),
        ledger.clone(),
        probe,
        Followers::new(IncidentLedger::default(), IncidentLedger::default()),
        Paging::new(OncallLedger::default(), OncallLedger::default()),
    )
    .tick(UnixSeconds::new(NOW))
    .await
    .expect("a tick")
}

fn statuses(ledger: &AlertLedger) -> Vec<(Labels, AlertStatus)> {
    ledger
        .states()
        .into_iter()
        .map(|(_, series)| (series.labels, series.state.status))
        .collect()
}

#[tokio::test]
async fn an_organisation_that_used_80_of_its_100_bytes_reads_80() {
    let allowances = Allowances::new([(org(), Allowance::Capped(bytes(100)))]);

    let observed = read(org(), Some(&allowances), &Usage::of([(org(), 80)])).await;

    assert_eq!(observed, Ok(reading(Some(80.0))));
}

#[tokio::test]
async fn a_rule_at_least_80_fires_on_an_organisation_at_80_percent() {
    let ledger = AlertLedger::default();
    quota_rule(&ledger, Comparison::AtLeast, 80.0).await;
    let allowances = Allowances::new([(org(), Allowance::Capped(bytes(100)))]);

    let tick = ticked(&ledger, Some(&allowances), &Usage::of([(org(), 80)])).await;

    assert!(
        matches!(
            tick,
            Tick::Evaluated {
                rules: 1,
                failed: 0,
                ..
            }
        ),
        "{tick:?}"
    );
    assert_eq!(
        statuses(&ledger),
        vec![(Labels::none(), AlertStatus::Firing)]
    );
    let events = ledger.events();
    let firing = events.last().expect("an event");
    assert_eq!(firing.to, AlertStatus::Firing);
    assert_eq!(firing.value, Some(80.0));
}

#[tokio::test]
async fn a_rule_at_least_90_stays_ok_on_an_organisation_at_80_percent() {
    let ledger = AlertLedger::default();
    quota_rule(&ledger, Comparison::AtLeast, 90.0).await;
    let allowances = Allowances::new([(org(), Allowance::Capped(bytes(100)))]);

    ticked(&ledger, Some(&allowances), &Usage::of([(org(), 80)])).await;

    assert_eq!(statuses(&ledger), vec![(Labels::none(), AlertStatus::Ok)]);
    assert!(
        ledger
            .events()
            .iter()
            .all(|event| event.to != AlertStatus::Firing)
    );
}

#[tokio::test]
async fn an_organisation_past_its_overage_limit_reads_more_than_100() {
    let allowances = Allowances::new([(org(), Allowance::Overage(bytes(100)))]);

    let observed = read(org(), Some(&allowances), &Usage::of([(org(), 150)])).await;

    assert_eq!(observed, Ok(reading(Some(150.0))));
}

#[tokio::test]
async fn an_unlimited_organisation_reads_no_data() {
    let allowances = Allowances::new([(org(), Allowance::Unlimited)]);

    let observed = read(org(), Some(&allowances), &Usage::of([(org(), 80)])).await;

    assert_eq!(observed, Ok(reading(None)));
}

#[tokio::test]
async fn an_organisation_without_an_allowance_reads_no_data() {
    let allowances = Allowances::new([(other(), Allowance::Capped(bytes(100)))]);

    let observed = read(org(), Some(&allowances), &Usage::of([(org(), 80)])).await;

    assert_eq!(observed, Ok(reading(None)));
}

#[tokio::test]
async fn another_organisation_usage_does_not_count() {
    let allowances = Allowances::new([
        (org(), Allowance::Capped(bytes(100))),
        (other(), Allowance::Capped(bytes(100))),
    ]);
    let usage = Usage::of([(org(), 10), (other(), 90)]);

    assert_eq!(
        read(org(), Some(&allowances), &usage).await,
        Ok(reading(Some(10.0)))
    );
    assert_eq!(
        read(other(), Some(&allowances), &usage).await,
        Ok(reading(Some(90.0)))
    );
}

#[tokio::test]
async fn a_deployment_without_a_quota_keeps_the_quota_rule_unread() {
    let prices = PriceLedger::default();
    let probe = Readers::new(None, None, None, None, &prices);

    let observed = probe.observe(org(), None, &Signal::Quota, window()).await;

    assert_eq!(observed, Err(ProbeError::Unavailable));
}

#[tokio::test]
async fn a_quota_rule_without_allowances_is_left_unread_by_the_evaluator() {
    let ledger = AlertLedger::default();
    quota_rule(&ledger, Comparison::AtLeast, 80.0).await;

    let tick = ticked(&ledger, None, &Usage::of([(org(), 80)])).await;

    assert!(
        matches!(
            tick,
            Tick::Evaluated {
                rules: 1,
                failed: 1,
                ..
            }
        ),
        "{tick:?}"
    );
    assert!(statuses(&ledger).is_empty());
}
