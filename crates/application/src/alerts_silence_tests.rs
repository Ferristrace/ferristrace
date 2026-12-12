use ferristrace_domain::{
    AccountId, AlertRules, AlertSeverity, AlertStatus, Comparison, Condition, CulpritReader,
    Culprits, Definition, DefinitionParts, Evaluator, Followers, Labels, NoDataPolicy, Paging,
    PlacementReader, Placements, ProjectId, RuleDraft, RuleName, ServiceEdge, ServiceFilter,
    ServicePulse, ServiceSeries, ServiceSummary, Signal, SilenceSignal, Span, SpanPages,
    SpanReader, StoreError, TenantId, Tick, TraceFilter, TraceId, TraceSummary, UnixSeconds,
    Window,
};
use uuid::Uuid;

use crate::SignalReaders;
use crate::testing::{AlertLedger, IncidentLedger, Inert, OncallLedger, PriceLedger};

const NOW: u64 = 1_700_003_600;

fn org() -> TenantId {
    TenantId::new(Uuid::from_u128(1))
}

fn by() -> AccountId {
    AccountId::new(Uuid::from_u128(9))
}

struct Pulse {
    heard: u64,
}

impl ServicePulse for Pulse {
    async fn heard(
        &self,
        tenant: TenantId,
        _project: Option<ProjectId>,
        service: &str,
        window: Window,
    ) -> Result<u64, StoreError> {
        assert_eq!(tenant, org());
        assert_eq!(service, "checkout");
        assert!(window.to_unix_nanos() > window.from_unix_nanos());
        Ok(self.heard)
    }
}

impl CulpritReader for Pulse {
    async fn culprits(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
        _signal: &Signal,
        _window: Window,
    ) -> Result<Culprits, StoreError> {
        Ok(Culprits::default())
    }
}

impl PlacementReader for Pulse {
    async fn placements(
        &self,
        _tenant: TenantId,
        _window: Window,
        _project: Option<ProjectId>,
    ) -> Result<Placements, StoreError> {
        Ok(Placements::default())
    }
}

impl SpanPages for Pulse {
    async fn page(
        &self,
        org: TenantId,
        after: Option<&ferristrace_domain::SpanCursor>,
        limit: u32,
    ) -> Result<ferristrace_domain::SpanPage, StoreError> {
        Inert::default().page(org, after, limit).await
    }
}

impl SpanReader for Pulse {
    async fn services(
        &self,
        tenant: TenantId,
        filter: &ServiceFilter,
    ) -> Result<Vec<ServiceSummary>, StoreError> {
        Inert::default().services(tenant, filter).await
    }

    async fn operations(
        &self,
        tenant: TenantId,
        service: &str,
        filter: &ServiceFilter,
    ) -> Result<Vec<ServiceSummary>, StoreError> {
        Inert::default().operations(tenant, service, filter).await
    }

    async fn dependencies(
        &self,
        tenant: TenantId,
        filter: &ServiceFilter,
    ) -> Result<Vec<ServiceEdge>, StoreError> {
        Inert::default().dependencies(tenant, filter).await
    }

    async fn series(
        &self,
        tenant: TenantId,
        service: Option<&str>,
        filter: &ServiceFilter,
    ) -> Result<ServiceSeries, StoreError> {
        Inert::default().series(tenant, service, filter).await
    }

    async fn traces(
        &self,
        tenant: TenantId,
        filter: &TraceFilter,
    ) -> Result<Vec<TraceSummary>, StoreError> {
        Inert::default().traces(tenant, filter).await
    }

    async fn trace(
        &self,
        tenant: TenantId,
        id: TraceId,
        project: Option<ProjectId>,
    ) -> Result<Vec<Span>, StoreError> {
        Inert::default().trace(tenant, id, project).await
    }
}

async fn quiet_rule(ledger: &AlertLedger, no_data: NoDataPolicy) {
    AlertRules::create(
        ledger,
        org(),
        &RuleDraft {
            name: RuleName::try_from("checkout went quiet").expect("a name"),
            project: None,
            enabled: true,
            definition: Definition::new(DefinitionParts {
                signal: Signal::Silence(SilenceSignal {
                    service: "checkout".into(),
                }),
                condition: Condition::new(Comparison::Below, 1.0).expect("a threshold"),
                window_secs: 600,
                pending_secs: 0,
                severity: AlertSeverity::Critical,
                no_data,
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

async fn ticked(ledger: &AlertLedger, pulse: Option<&Pulse>) -> Tick {
    let prices = PriceLedger::default();
    let probe = SignalReaders::<Pulse, Inert, Inert, Inert, PriceLedger>::new(
        pulse, None, None, None, &prices,
    );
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
async fn a_service_that_was_not_heard_over_the_window_fires_at_once() {
    let ledger = AlertLedger::default();
    quiet_rule(&ledger, NoDataPolicy::Ok).await;

    let tick = ticked(&ledger, Some(&Pulse { heard: 0 })).await;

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
    let rules = ledger.rules();
    let condition = rules[0].definition.condition();
    assert_eq!(condition.op(), Comparison::Below);
    assert_eq!(condition.threshold(), 1.0);
    assert_eq!(rules[0].definition.pending_secs(), 0);
    let events = ledger.events();
    let firing = events.last().expect("an event");
    assert_eq!(firing.to, AlertStatus::Firing);
    assert_eq!(firing.value, Some(0.0));
}

#[tokio::test]
async fn a_service_that_was_heard_stays_ok() {
    let ledger = AlertLedger::default();
    quiet_rule(&ledger, NoDataPolicy::Ok).await;

    ticked(&ledger, Some(&Pulse { heard: 3 })).await;

    assert_eq!(statuses(&ledger), vec![(Labels::none(), AlertStatus::Ok)]);
    assert!(
        ledger
            .events()
            .iter()
            .all(|event| event.to != AlertStatus::Firing)
    );
}

#[tokio::test]
async fn a_silent_service_fires_even_when_no_data_is_the_policy() {
    let ledger = AlertLedger::default();
    quiet_rule(&ledger, NoDataPolicy::NoData).await;

    ticked(&ledger, Some(&Pulse { heard: 0 })).await;

    assert_eq!(
        statuses(&ledger),
        vec![(Labels::none(), AlertStatus::Firing)]
    );
}

#[tokio::test]
async fn a_deployment_without_a_span_store_keeps_the_silence_rule_unread() {
    let ledger = AlertLedger::default();
    quiet_rule(&ledger, NoDataPolicy::Ok).await;

    let tick = ticked(&ledger, None).await;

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
