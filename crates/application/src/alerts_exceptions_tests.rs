use ferristrace_domain::{
    AccountId, AlertRules, AlertSeverity, AlertStatus, CallPage, CallQuery, Comparison, Condition,
    Counted, Definition, DefinitionParts, Evaluator, ExceptionSignal, Fingerprint, Followers,
    Labels, LlmReader, NewIssues, NoDataPolicy, Paging, ProjectId, RuleDraft, RuleName, SeenModel,
    Signal, SpendQuery, SpendRead, StoreError, TenantId, Tick, UnixSeconds, Window,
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

fn group(seed: u8, service: &str, kind: &str, message: &str) -> Counted {
    Counted {
        project: ProjectId::new(Uuid::from_u128(7)),
        print: Fingerprint::new([seed; 16]),
        exception_type: kind.into(),
        message: message.into(),
        service: service.into(),
        count: 0,
        first_seen_unix_nanos: NOW * 1_000_000_000,
        last_seen_unix_nanos: NOW * 1_000_000_000,
    }
}

#[derive(Default)]
struct Groups {
    fresh: Vec<Counted>,
}

impl NewIssues for Groups {
    async fn first_seen(
        &self,
        tenant: TenantId,
        _project: Option<ProjectId>,
        service: Option<&str>,
        window: Window,
    ) -> Result<Vec<Counted>, StoreError> {
        assert_eq!(tenant, org());
        assert_eq!(service, None);
        assert!(window.to_unix_nanos() > window.from_unix_nanos());
        Ok(self.fresh.clone())
    }
}

impl LlmReader for Groups {
    async fn calls(&self, org: TenantId, query: &CallQuery) -> Result<CallPage, StoreError> {
        Inert::default().calls(org, query).await
    }

    async fn spend(&self, org: TenantId, query: &SpendQuery) -> Result<SpendRead, StoreError> {
        Inert::default().spend(org, query).await
    }

    async fn models(
        &self,
        org: TenantId,
        window: Window,
        project: Option<ProjectId>,
    ) -> Result<Vec<SeenModel>, StoreError> {
        Inert::default().models(org, window, project).await
    }
}

async fn watching(ledger: &AlertLedger, no_data: NoDataPolicy) {
    AlertRules::create(
        ledger,
        org(),
        &RuleDraft {
            name: RuleName::try_from("new exception groups").expect("a name"),
            project: None,
            enabled: true,
            definition: Definition::new(DefinitionParts {
                signal: Signal::Exceptions(ExceptionSignal { service: None }),
                condition: Condition::new(Comparison::Above, 0.0).expect("a threshold"),
                window_secs: 300,
                pending_secs: 0,
                severity: AlertSeverity::Warning,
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

async fn ticked(ledger: &AlertLedger, groups: Option<&Groups>) -> Tick {
    let prices = PriceLedger::default();
    let probe = SignalReaders::<Inert, Inert, Inert, Groups, PriceLedger>::new(
        None, None, None, groups, &prices,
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
async fn two_new_groups_fire_the_rule_with_a_value_of_two_and_the_culprits_name_them() {
    let ledger = AlertLedger::default();
    watching(&ledger, NoDataPolicy::Ok).await;
    let groups = Groups {
        fresh: vec![
            group(1, "checkout", "TimeoutError", "deadline exceeded"),
            group(2, "billing", "CardDeclined", "insufficient funds"),
        ],
    };

    let tick = ticked(&ledger, Some(&groups)).await;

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
    assert_eq!(firing.value, Some(2.0));
    let culprits = firing.context.as_ref().expect("culprits");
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
async fn no_new_group_keeps_the_rule_ok() {
    let ledger = AlertLedger::default();
    watching(&ledger, NoDataPolicy::NoData).await;

    ticked(&ledger, Some(&Groups::default())).await;

    assert_eq!(statuses(&ledger), vec![(Labels::none(), AlertStatus::Ok)]);
    assert!(
        ledger
            .events()
            .iter()
            .all(|event| event.to != AlertStatus::Firing)
    );
}

#[tokio::test]
async fn a_deployment_without_an_issue_store_keeps_the_exceptions_rule_unread() {
    let ledger = AlertLedger::default();
    watching(&ledger, NoDataPolicy::Ok).await;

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
