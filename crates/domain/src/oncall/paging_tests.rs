use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

use uuid::Uuid;

use super::ack::AckKey;
use super::entities::Notice;
use super::entities::{Origin, PageSource, Paged};
use super::fixtures::{ADA, BOB, BOSS, ME, at, crew, ms, oncall, person, weekly};
use super::paging::{Pager, Paging};
use super::value_objects::{ESCALATE_AFTER_SECS, PageChannel, PageState, ScheduleId};
use crate::access::key_ring_tests::{MINE, THEIRS, an_org};
use crate::alerts::{
    AlertRules, AlertSeverity, Comparison, Condition, Culprits, Definition, DefinitionParts,
    DeliveryStatus, Evaluator, Labels, NoDataPolicy, Observation, ProbeError, RuleDraft, RuleName,
    Signal, SignalProbe, TraceMeasure, TraceSignal,
};
use crate::alerts::{DeliveryError, RETRY_AFTER_SECS};
use crate::audit::{Action, Actor, TargetKind};
use crate::catalogue::ProjectId;
use crate::explore::Window;
use crate::identity::AccountId;
use crate::incidents::{
    Author, Change, Followers, Incident, IncidentId, IncidentSeverity, IncidentStatus,
    IncidentTitle,
};
use crate::push::{Device, Devices, PushEndpoint, PushKeys, PushRefused};
use crate::telemetry::TenantId;
use crate::testing::{
    AlertLedger, Beeper, Couriered, Crew, IncidentLedger, Notebook, OncallLedger,
};

#[derive(Default)]
struct Scripted(Mutex<VecDeque<Vec<Observation>>>);

impl Scripted {
    fn series(ticks: &[&[(&str, f64)]]) -> Self {
        let scripted = Self::default();
        for tick in ticks {
            scripted.0.lock().expect("the lock").push_back(
                tick.iter()
                    .map(|(label, value)| Observation {
                        labels: if label.is_empty() {
                            Labels::none()
                        } else {
                            Labels::new(BTreeMap::from([("queue".into(), (*label).into())]))
                        },
                        value: Some(*value),
                    })
                    .collect(),
            );
        }
        scripted
    }
}

impl SignalProbe for &Scripted {
    async fn observe(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
        _signal: &Signal,
        _window: Window,
    ) -> Result<Vec<Observation>, ProbeError> {
        Ok(self
            .0
            .lock()
            .expect("the lock")
            .pop_front()
            .unwrap_or_default())
    }

    async fn culprits(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
        _signal: &Signal,
        _window: Window,
        _labels: &Labels,
    ) -> Result<Culprits, ProbeError> {
        Ok(Culprits::default())
    }
}

struct World {
    alerts: AlertLedger,
    incidents: IncidentLedger,
    oncall: OncallLedger,
    crew: Crew,
    notebook: Notebook,
    mail: Couriered,
    beeper: Beeper,
    key: AckKey,
}

impl World {
    fn new() -> Self {
        Self {
            alerts: AlertLedger::default(),
            incidents: IncidentLedger::default(),
            oncall: oncall(),
            crew: crew(),
            notebook: Notebook::default(),
            mail: Couriered::default(),
            beeper: Beeper::default(),
            key: AckKey::derive(&[3_u8; 32]),
        }
    }

    fn paging(&self) -> Paging<OncallLedger, OncallLedger> {
        Paging::new(self.oncall.clone(), self.oncall.clone())
    }

    async fn a_paging_rule(&self, page: Option<ScheduleId>) {
        AlertRules::create(
            &self.alerts,
            an_org(MINE),
            &RuleDraft {
                name: RuleName::try_from("Checkout errors").expect("a name"),
                project: None,
                enabled: true,
                definition: Definition::new(DefinitionParts {
                    runbook: None,
                    signal: Signal::Traces(TraceSignal {
                        service: Some("checkout".into()),
                        operation: None,
                        environment: None,
                        measure: TraceMeasure::ErrorRate,
                        placement: crate::placement::Placement::default(),
                    }),
                    condition: Condition::new(Comparison::Above, 5.0).expect("a threshold"),
                    window_secs: 300,
                    pending_secs: 0,
                    severity: AlertSeverity::Critical,
                    no_data: NoDataPolicy::Ok,
                    channels: Vec::new(),
                    page,
                    mentions: crate::Mentions::default(),
                })
                .expect("a definition"),
            },
            person(ME),
        )
        .await
        .expect("kept")
        .expect("fresh");
    }

    async fn evaluate(&self, probe: &Scripted, at_secs: u64) {
        Evaluator::new(
            self.alerts.clone(),
            self.alerts.clone(),
            self.alerts.clone(),
            self.alerts.clone(),
            self.alerts.clone(),
            probe,
            Followers::new(self.incidents.clone(), self.incidents.clone()),
            self.paging(),
        )
        .tick(at(at_secs))
        .await
        .expect("a tick");
    }

    async fn page_tick(&self, at_secs: u64) -> Paged {
        Pager::new(
            self.paging(),
            self.alerts.clone(),
            self.crew.clone(),
            self.incidents.clone(),
            self.notebook.clone(),
            &self.mail,
            Some(&self.key),
            self.oncall.clone(),
            Some(&self.beeper),
        )
        .tick(at(at_secs))
        .await
        .expect("a page tick")
    }

    fn mailed(&self) -> Vec<(String, u32)> {
        self.mail
            .paged()
            .into_iter()
            .map(|(to, dispatch)| (to.to_string(), dispatch.step))
            .collect()
    }
}

fn primary() -> ScheduleId {
    weekly().id
}

#[tokio::test]
async fn spec_l2_5_a_firing_alert_pages_the_on_call_and_escalates_until_acknowledged() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)], &[("", 9.0)], &[("", 9.0)]]);

    world.evaluate(&probe, 0).await;
    let first = world.page_tick(0).await;
    let mut ticks = Vec::new();
    for second in (30..=ESCALATE_AFTER_SECS).step_by(30) {
        ticks.push(world.page_tick(second).await);
    }

    let pages = world.oncall.pages();
    assert_eq!(pages.len(), 1, "one page for one firing");
    let page = &pages[0];
    assert!(matches!(page.source, PageSource::Alert { .. }));
    assert_eq!(page.headline.as_ref(), "Checkout errors");
    assert_eq!(
        first,
        Paged::Worked {
            escalated: 0,
            sent: 2,
            retried: 0,
            abandoned: 0,
        }
    );
    assert_eq!(
        ticks.last(),
        Some(&Paged::Worked {
            escalated: 1,
            sent: 2,
            retried: 0,
            abandoned: 0,
        }),
        "the page escalates once the delay has passed, not before"
    );
    assert_eq!(page.target, person(ADA), "the next person in the rotation");
    assert_eq!(page.state, PageState::Escalated);
    assert_eq!(page.step, 1);
    assert_eq!(
        world.mailed(),
        vec![
            ("me@example.com".to_owned(), 0),
            ("ada@example.com".to_owned(), 1)
        ],
        "one email per step"
    );
}

#[tokio::test]
async fn spec_l2_5_the_page_goes_to_whoever_is_on_call_when_the_alert_fires() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)]]);
    let next_week = 7 * 86_400;

    world.evaluate(&probe, next_week).await;

    assert_eq!(world.oncall.pages()[0].target, person(ADA));
    assert_eq!(world.oncall.pages()[0].created_ms, ms(next_week));
}

#[tokio::test]
async fn a_rule_without_a_schedule_pages_nobody() {
    let world = World::new();
    world.a_paging_rule(None).await;
    let probe = Scripted::series(&[&[("", 9.0)]]);

    world.evaluate(&probe, 0).await;

    assert!(world.oncall.pages().is_empty());
}

#[tokio::test]
async fn a_series_firing_while_a_page_is_open_raises_no_second_page() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[
        &[("mail", 9.0), ("sms", 1.0)],
        &[("mail", 9.0), ("sms", 9.0)],
    ]);

    world.evaluate(&probe, 0).await;
    world.evaluate(&probe, 60).await;

    assert_eq!(world.oncall.pages().len(), 1);
    assert_eq!(
        world.oncall.notices().len(),
        2,
        "one email and one push, and no second pair"
    );
}

#[tokio::test]
async fn the_alert_recovering_resolves_its_page_and_a_new_firing_pages_again() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)], &[("", 1.0)], &[("", 9.0)]]);

    world.evaluate(&probe, 0).await;
    world.evaluate(&probe, 60).await;
    let after_recovery = world.oncall.pages();
    world.page_tick(2 * ESCALATE_AFTER_SECS).await;
    world.evaluate(&probe, 3 * ESCALATE_AFTER_SECS).await;

    assert_eq!(after_recovery.len(), 1);
    assert_eq!(after_recovery[0].state, PageState::Resolved);
    assert_eq!(after_recovery[0].resolved_ms, Some(ms(60)));
    let pages = world.oncall.pages();
    assert_eq!(pages.len(), 2, "a fresh firing after recovery pages again");
    assert_eq!(
        pages[0].state,
        PageState::Resolved,
        "a resolved page never escalates"
    );
    assert_eq!(pages[0].step, 0);
    assert_eq!(pages[1].state, PageState::Triggered);
}

#[tokio::test]
async fn one_series_recovering_while_another_fires_keeps_the_page_open() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[
        &[("mail", 9.0), ("sms", 9.0)],
        &[("mail", 1.0), ("sms", 9.0)],
    ]);

    world.evaluate(&probe, 0).await;
    world.evaluate(&probe, 60).await;

    assert_eq!(world.oncall.pages()[0].state, PageState::Triggered);
}

#[tokio::test]
async fn nobody_on_call_means_no_page() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)]]);
    let before_the_rotation = 0_u64;

    Evaluator::new(
        world.alerts.clone(),
        world.alerts.clone(),
        world.alerts.clone(),
        world.alerts.clone(),
        world.alerts.clone(),
        &probe,
        Followers::new(world.incidents.clone(), world.incidents.clone()),
        world.paging(),
    )
    .tick(crate::clock::UnixSeconds::new(before_the_rotation + 60))
    .await
    .expect("a tick");

    assert!(world.oncall.pages().is_empty());
}

#[tokio::test]
async fn an_exhausted_rotation_pages_every_administrator_once_and_records_it() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)]]);
    world.evaluate(&probe, 0).await;

    for second in (0..=10 * ESCALATE_AFTER_SECS).step_by(30) {
        world.page_tick(second).await;
    }

    let page = &world.oncall.pages()[0];
    assert_eq!(page.step, 3);
    assert_eq!(page.escalate_at_ms, None);
    assert_eq!(page.target, person(BOB));
    assert_eq!(
        world.mailed(),
        vec![
            ("me@example.com".to_owned(), 0),
            ("ada@example.com".to_owned(), 1),
            ("bob@example.com".to_owned(), 2),
            ("boss@example.com".to_owned(), 3),
        ]
    );
    let escalations: Vec<_> = world
        .notebook
        .entries()
        .into_iter()
        .filter(|entry| entry.action == Action::PageEscalated)
        .collect();
    assert_eq!(escalations.len(), 3);
    assert!(escalations.iter().all(|entry| entry.actor == Actor::System
        && entry.target.kind == TargetKind::Page
        && entry.org == an_org(MINE)));
    assert_eq!(
        escalations[2].detail.get("to"),
        Some(Some(person(BOSS).to_string().as_str()))
    );
}

#[tokio::test]
async fn the_mail_carries_a_link_that_acknowledges_as_its_recipient() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)]]);
    world.evaluate(&probe, 0).await;

    world.page_tick(0).await;

    let (_, dispatch) = world.mail.paged().remove(0);
    let token = dispatch.ack.expect("a link");
    let claim = world.key.open(&token, at(60)).expect("it opens");
    assert_eq!(claim.account, person(ME));
    assert_eq!(claim.page, world.oncall.pages()[0].id);
    assert_eq!(claim.org, an_org(MINE));
}

#[tokio::test]
async fn a_failed_page_mail_is_retried_then_sent() {
    let world = World::new();
    world.a_paging_rule(Some(primary())).await;
    let probe = Scripted::series(&[&[("", 9.0)]]);
    world.evaluate(&probe, 0).await;
    world.mail.fail(true);

    let failed = world.page_tick(0).await;
    world.mail.fail(false);
    let early = world.page_tick(30).await;
    let retried = world.page_tick(60).await;

    assert!(matches!(failed, Paged::Worked { retried: 1, .. }));
    assert!(matches!(early, Paged::Worked { sent: 0, .. }));
    assert!(matches!(retried, Paged::Worked { sent: 1, .. }));
    assert_eq!(world.oncall.notices()[0].status, DeliveryStatus::Sent);
}

#[tokio::test]
async fn a_slot_is_worked_once_and_a_held_lock_skips_it() {
    let world = World::new();

    let once = world.page_tick(0).await;
    let again = world.page_tick(10).await;
    world.alerts.hold_the_lock(true);
    let held = world.page_tick(60).await;

    assert!(matches!(once, Paged::Worked { .. }));
    assert_eq!(again, Paged::Skipped);
    assert_eq!(held, Paged::Skipped);
}

fn an_incident(org: TenantId) -> Incident {
    Incident {
        id: IncidentId::fresh(),
        org,
        project: None,
        title: IncidentTitle::try_from("Checkout down").expect("a title"),
        severity: IncidentSeverity::Sev2,
        status: IncidentStatus::Investigating,
        owner: None,
        public: false,
        opened_ms: ms(0),
        resolved_ms: None,
        opened_from_alert: None,
        paged_schedule: Some(primary()),
    }
}

#[tokio::test]
async fn an_incident_page_escalates_into_its_timeline() {
    let world = World::new();
    let incident = an_incident(an_org(MINE));
    world.incidents.put(incident.clone());
    world
        .paging()
        .raise(
            an_org(MINE),
            weekly().id,
            PageSource::Incident(incident.id),
            incident.title.as_str(),
            ms(0),
        )
        .await
        .expect("raised");

    world.page_tick(ESCALATE_AFTER_SECS).await;

    let page = world.oncall.pages()[0].clone();
    let told: Vec<_> = world
        .incidents
        .timeline()
        .into_iter()
        .map(|entry| (entry.author, entry.change))
        .collect();
    assert_eq!(
        told,
        vec![(
            Author::System,
            Change::Paged {
                page: page.id,
                step: 1,
                target: Some(person(ADA)),
            }
        )]
    );
}

#[tokio::test]
async fn resolving_pages_touches_only_the_open_pages_of_that_origin_and_organisation() {
    let world = World::new();
    let mine = an_incident(an_org(MINE));
    let paging = world.paging();
    paging
        .raise(
            an_org(MINE),
            weekly().id,
            PageSource::Incident(mine.id),
            "Mine",
            ms(0),
        )
        .await
        .expect("raised");

    let foreign = paging
        .resolve(an_org(THEIRS), Origin::Incident(mine.id), ms(5))
        .await
        .expect("resolved");
    let other = paging
        .resolve(an_org(MINE), Origin::Incident(IncidentId::fresh()), ms(5))
        .await
        .expect("resolved");
    let resolved = paging
        .resolve(an_org(MINE), Origin::Incident(mine.id), ms(5))
        .await
        .expect("resolved");

    assert!(foreign.is_empty());
    assert!(other.is_empty());
    assert_eq!(resolved.len(), 1);
    assert_eq!(world.oncall.pages()[0].state, PageState::Resolved);
}

#[tokio::test]
async fn a_schedule_of_another_organisation_pages_nobody() {
    let world = World::new();

    let raised = world
        .paging()
        .raise(
            an_org(THEIRS),
            weekly().id,
            PageSource::Incident(IncidentId::new(Uuid::from_u128(5))),
            "Theirs",
            ms(0),
        )
        .await
        .expect("asked");

    assert_eq!(raised, None);
}

fn endpoint(name: &str) -> PushEndpoint {
    PushEndpoint::try_from(format!("https://fcm.googleapis.com/fcm/send/{name}").as_str())
        .expect("an endpoint")
}

async fn a_device(world: &World, owner: AccountId, name: &str) -> PushEndpoint {
    let endpoint = endpoint(name);
    world
        .oncall
        .keep(&Device {
            account: owner,
            endpoint: endpoint.clone(),
            keys: PushKeys::new(&[&[4_u8], &[7_u8; 64][..]].concat(), &[9_u8; 16]).expect("keys"),
            created_ms: 1,
        })
        .await
        .expect("kept");
    endpoint
}

fn on(notices: &[Notice], channel: PageChannel) -> Vec<&Notice> {
    notices
        .iter()
        .filter(|notice| notice.channel == channel)
        .collect()
}

async fn raised_for_me(world: &World) {
    world
        .paging()
        .raise(
            an_org(MINE),
            weekly().id,
            PageSource::Incident(IncidentId::new(Uuid::from_u128(5))),
            "Checkout down",
            ms(0),
        )
        .await
        .expect("raised")
        .expect("a page");
}

#[tokio::test]
async fn raising_a_page_enqueues_one_email_and_one_push_notice_for_the_target() {
    let world = World::new();

    raised_for_me(&world).await;

    let notices = world.oncall.notices();
    assert_eq!(notices.len(), 2);
    for channel in [PageChannel::Email, PageChannel::Push] {
        let found = on(&notices, channel);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].to, person(ME));
    }
    assert_ne!(notices[0].id, notices[1].id);
}

#[tokio::test]
async fn escalating_to_the_next_person_and_to_the_admins_enqueues_both_channels_each() {
    let world = World::new();
    raised_for_me(&world).await;

    for second in (0..=10 * ESCALATE_AFTER_SECS).step_by(30) {
        world.page_tick(second).await;
    }

    let notices = world.oncall.notices();
    for recipient in [ME, ADA, BOB, BOSS] {
        for channel in [PageChannel::Email, PageChannel::Push] {
            let found: Vec<_> = on(&notices, channel)
                .into_iter()
                .filter(|notice| notice.to == person(recipient))
                .collect();
            assert_eq!(found.len(), 1, "{recipient} on {channel:?}");
        }
    }
    assert_eq!(notices.len(), 8);
}

#[tokio::test]
async fn a_push_notice_with_two_devices_sends_two_pushes_and_settles_sent() {
    let world = World::new();
    let first = a_device(&world, person(ME), "one").await;
    let second = a_device(&world, person(ME), "two").await;
    raised_for_me(&world).await;

    let paged = world.page_tick(0).await;

    let sent: Vec<_> = world
        .beeper
        .beeped()
        .into_iter()
        .map(|(endpoint, _)| endpoint)
        .collect();
    assert_eq!(sent, vec![first, second]);
    assert_eq!(
        paged,
        Paged::Worked {
            escalated: 0,
            sent: 2,
            retried: 0,
            abandoned: 0,
        }
    );
    assert!(
        world
            .oncall
            .notices()
            .iter()
            .all(|notice| notice.status == DeliveryStatus::Sent)
    );
}

#[tokio::test]
async fn a_device_answered_gone_is_dropped_and_the_notice_still_settles_sent() {
    let world = World::new();
    let gone = a_device(&world, person(ME), "gone").await;
    let alive = a_device(&world, person(ME), "alive").await;
    world.beeper.answer(&gone, Err(PushRefused::Gone));
    raised_for_me(&world).await;

    world.page_tick(0).await;

    let kept: Vec<_> = world
        .oncall
        .of(person(ME))
        .await
        .expect("devices")
        .into_iter()
        .map(|device| device.endpoint)
        .collect();
    assert_eq!(kept, vec![alive]);
    let notices = world.oncall.notices();
    assert_eq!(
        on(&notices, PageChannel::Push)[0].status,
        DeliveryStatus::Sent
    );
}

#[tokio::test]
async fn a_push_notice_whose_every_device_failed_is_retried_then_abandoned_like_mail() {
    let world = World::new();
    let device = a_device(&world, person(ME), "down").await;
    world
        .beeper
        .answer(&device, Err(PushRefused::Failed(DeliveryError::new("503"))));
    world.mail.fail(true);
    raised_for_me(&world).await;

    let mut last = None;
    for second in (0..=RETRY_AFTER_SECS.iter().sum::<u64>()).step_by(30) {
        world.page_tick(second).await;
        let notices = world.oncall.notices();
        let mail = on(&notices, PageChannel::Email)[0];
        let push = on(&notices, PageChannel::Push)[0];
        last = Some((mail.attempt, mail.status, push.attempt, push.status));
        if push.status == DeliveryStatus::Abandoned && mail.status == DeliveryStatus::Abandoned {
            break;
        }
    }

    let (mail_attempts, mail_status, push_attempts, push_status) = last.expect("ticks");
    assert_eq!(push_status, DeliveryStatus::Abandoned);
    assert_eq!(mail_status, DeliveryStatus::Abandoned);
    assert_eq!(push_attempts, mail_attempts);
    let notices = world.oncall.notices();
    assert_eq!(
        on(&notices, PageChannel::Push)[0].last_error.as_deref(),
        Some("503")
    );
}

#[tokio::test]
async fn a_push_notice_that_fails_once_is_retried_not_settled() {
    let world = World::new();
    let device = a_device(&world, person(ME), "flaky").await;
    world
        .beeper
        .answer(&device, Err(PushRefused::Failed(DeliveryError::new("503"))));
    raised_for_me(&world).await;

    let paged = world.page_tick(0).await;

    assert!(matches!(
        paged,
        Paged::Worked {
            sent: 1,
            retried: 1,
            ..
        }
    ));
    let notices = world.oncall.notices();
    let push = on(&notices, PageChannel::Push)[0];
    assert_eq!(push.status, DeliveryStatus::Pending);
    assert_eq!(push.attempt, 1);
}

#[tokio::test]
async fn a_push_notice_without_a_device_settles_sent_and_sends_nothing() {
    let world = World::new();
    raised_for_me(&world).await;

    world.page_tick(0).await;

    assert!(world.beeper.beeped().is_empty());
    let notices = world.oncall.notices();
    assert_eq!(
        on(&notices, PageChannel::Push)[0].status,
        DeliveryStatus::Sent
    );
}

#[tokio::test]
async fn a_failing_mail_relay_does_not_stop_the_push_and_the_reverse() {
    let world = World::new();
    let device = a_device(&world, person(ME), "phone").await;
    raised_for_me(&world).await;
    world.mail.fail(true);

    world.page_tick(0).await;

    let notices = world.oncall.notices();
    assert_eq!(
        on(&notices, PageChannel::Push)[0].status,
        DeliveryStatus::Sent
    );
    assert_eq!(
        on(&notices, PageChannel::Email)[0].status,
        DeliveryStatus::Pending
    );
    assert_eq!(world.beeper.beeped().len(), 1);

    world.mail.fail(false);
    world
        .beeper
        .answer(&device, Err(PushRefused::Failed(DeliveryError::new("503"))));
    world.page_tick(60).await;

    let notices = world.oncall.notices();
    assert_eq!(
        on(&notices, PageChannel::Email)[0].status,
        DeliveryStatus::Sent
    );
    assert_eq!(world.beeper.beeped().len(), 1, "no push repeated");
}

#[tokio::test]
async fn the_push_carries_an_ack_token_for_its_recipient_like_the_mail() {
    let world = World::new();
    a_device(&world, person(ME), "phone").await;
    raised_for_me(&world).await;

    world.page_tick(0).await;

    let page = world.oncall.pages()[0].id;
    let (_, pushed) = world.beeper.beeped().remove(0);
    let (_, mailed) = world.mail.paged().remove(0);
    for token in [pushed.ack, mailed.ack] {
        let claim = world
            .key
            .open(&token.expect("a token"), at(60))
            .expect("it opens");
        assert_eq!(claim.account, person(ME));
        assert_eq!(claim.page, page);
    }
}

#[tokio::test]
async fn devices_without_a_configured_pusher_make_the_push_notice_retry() {
    let world = World::new();
    a_device(&world, person(ME), "phone").await;
    raised_for_me(&world).await;

    let paged = Pager::new(
        world.paging(),
        world.alerts.clone(),
        world.crew.clone(),
        world.incidents.clone(),
        world.notebook.clone(),
        &world.mail,
        Some(&world.key),
        world.oncall.clone(),
        None::<&Beeper>,
    )
    .tick(at(0))
    .await
    .expect("a page tick");

    assert!(matches!(
        paged,
        Paged::Worked {
            sent: 1,
            retried: 1,
            ..
        }
    ));
    let notices = world.oncall.notices();
    let push = on(&notices, PageChannel::Push)[0];
    assert_eq!(push.status, DeliveryStatus::Pending);
    assert_eq!(push.last_error.as_deref(), Some("push is not configured"));
}
