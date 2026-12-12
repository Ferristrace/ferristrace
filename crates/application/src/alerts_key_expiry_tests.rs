use ferristrace_domain::{
    AccountId, AlertRules, AlertSeverity, AlertStatus, Comparison, Condition, Definition,
    DefinitionParts, Evaluator, Followers, KeyExpiries, Labels, NoDataPolicy, Observation, Paging,
    ProbeError, ProjectId, RuleDraft, RuleName, Signal, SignalProbe, StoreError, TenantId, Tick,
    UnixSeconds, Window,
};
use uuid::Uuid;

use crate::SignalReaders;
use crate::testing::{AlertLedger, IncidentLedger, Inert, OncallLedger, PriceLedger};

const NOW: u64 = 1_700_003_600;
const NANOS_PER_DAY: u64 = 86_400_000_000_000;
const WINDOW_END: u64 = NOW * 1_000_000_000;

fn org() -> TenantId {
    TenantId::new(Uuid::from_u128(1))
}

fn by() -> AccountId {
    AccountId::new(Uuid::from_u128(9))
}

struct Keys(Option<u64>);

impl KeyExpiries for Keys {
    async fn soonest_expiry(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
    ) -> Result<Option<u64>, StoreError> {
        Ok(self.0)
    }
}

type Readers<'a> = SignalReaders<'a, Inert, Inert, Inert, Inert, PriceLedger>;

fn window() -> Window {
    Window::new(WINDOW_END - 300_000_000_000, WINDOW_END).expect("a window")
}

fn in_days(days: u64) -> u64 {
    WINDOW_END + days * NANOS_PER_DAY
}

async fn read(keys: &Keys) -> Result<Vec<Observation>, ProbeError> {
    let prices = PriceLedger::default();
    Readers::new(None, None, None, None, &prices)
        .with_keys(keys)
        .observe(org(), None, &Signal::KeyExpiry, window())
        .await
}

fn reading(value: Option<f64>) -> Vec<Observation> {
    vec![Observation {
        labels: Labels::none(),
        value,
    }]
}

async fn expiry_rule(ledger: &AlertLedger, comparison: Comparison, threshold: f64) {
    AlertRules::create(
        ledger,
        org(),
        &RuleDraft {
            name: RuleName::try_from("key close to its expiry").expect("a name"),
            project: None,
            enabled: true,
            definition: Definition::new(DefinitionParts {
                signal: Signal::KeyExpiry,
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

async fn ticked(ledger: &AlertLedger, keys: &Keys) -> Tick {
    let prices = PriceLedger::default();
    let probe = Readers::new(None, None, None, None, &prices).with_keys(keys);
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
async fn a_key_expiring_5_days_after_the_window_end_reads_5() {
    let observed = read(&Keys(Some(in_days(5)))).await;

    assert_eq!(observed, Ok(reading(Some(5.0))));
}

#[tokio::test]
async fn a_key_expiring_half_a_day_after_the_window_end_reads_a_fraction() {
    let keys = Keys(Some(WINDOW_END + NANOS_PER_DAY / 2));

    assert_eq!(read(&keys).await, Ok(reading(Some(0.5))));
}

#[tokio::test]
async fn an_expired_key_not_yet_revoked_reads_negative() {
    let keys = Keys(Some(WINDOW_END - NANOS_PER_DAY));

    assert_eq!(read(&keys).await, Ok(reading(Some(-1.0))));
}

#[tokio::test]
async fn no_key_with_an_expiry_reads_no_data() {
    assert_eq!(read(&Keys(None)).await, Ok(reading(None)));
}

#[tokio::test]
async fn a_deployment_without_the_keys_keeps_the_key_expiry_rule_unread() {
    let prices = PriceLedger::default();
    let probe = Readers::new(None, None, None, None, &prices);

    let observed = probe
        .observe(org(), None, &Signal::KeyExpiry, window())
        .await;

    assert_eq!(observed, Err(ProbeError::Unavailable));
}

#[tokio::test]
async fn a_rule_at_most_7_fires_on_a_key_expiring_in_5_days() {
    let ledger = AlertLedger::default();
    expiry_rule(&ledger, Comparison::AtMost, 7.0).await;

    let tick = ticked(&ledger, &Keys(Some(in_days(5)))).await;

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
    assert_eq!(firing.value, Some(5.0));
}

#[tokio::test]
async fn a_rule_at_most_3_stays_ok_on_a_key_expiring_in_5_days() {
    let ledger = AlertLedger::default();
    expiry_rule(&ledger, Comparison::AtMost, 3.0).await;

    ticked(&ledger, &Keys(Some(in_days(5)))).await;

    assert_eq!(statuses(&ledger), vec![(Labels::none(), AlertStatus::Ok)]);
    assert!(
        ledger
            .events()
            .iter()
            .all(|event| event.to != AlertStatus::Firing)
    );
}

#[tokio::test]
async fn a_rule_on_no_key_expiry_stays_ok_under_the_ok_policy() {
    let ledger = AlertLedger::default();
    expiry_rule(&ledger, Comparison::AtMost, 7.0).await;

    ticked(&ledger, &Keys(None)).await;

    assert_eq!(statuses(&ledger), vec![(Labels::none(), AlertStatus::Ok)]);
}

#[tokio::test]
async fn a_key_expiry_rule_without_keys_is_left_unread_by_the_evaluator() {
    let ledger = AlertLedger::default();
    expiry_rule(&ledger, Comparison::AtMost, 7.0).await;
    let prices = PriceLedger::default();
    let probe = Readers::new(None, None, None, None, &prices);

    let tick = Evaluator::new(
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
    .expect("a tick");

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
