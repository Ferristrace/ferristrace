use std::sync::Mutex;

use super::errors::IssueError;
use super::issues::Issues;
use super::ports::{IssueDecisions, IssueHistories, IssueReader};
use super::value_objects::{
    Counted, Decision, Fingerprint, History, IssueFilter, Lookback, Occurrence, Recalled, Recorded,
    Regression, Status,
};
use crate::access::key_ring_tests::{
    MINE, MemberOfMine, OURS, OneSession, Ring, THEIRS, a_project, an_org, scopes, token,
};
use crate::access::{KeyScope, Reader, Readers};
use crate::audit::{Action, Actor, Target};
use crate::catalogue::ProjectId;
use crate::clock::{Clock, UnixSeconds};
use crate::explore::Window;
use crate::identity::AccountId;
use crate::organisation::{OrgRole, Whoami};
use crate::store::StoreError;
use crate::telemetry::TenantId;
use crate::testing::Notebook;

const OTHER: u128 = 40;

#[derive(Default)]
struct Asked {
    projects: Mutex<Vec<Option<ProjectId>>>,
    counted: Vec<Counted>,
    lookbacks: Mutex<Vec<Lookback>>,
}

impl Asked {
    fn projects(&self) -> Vec<Option<ProjectId>> {
        self.projects.lock().expect("the lock").clone()
    }
}

impl IssueReader for &Asked {
    async fn issues(
        &self,
        _tenant: TenantId,
        filter: &IssueFilter,
    ) -> Result<Vec<Counted>, StoreError> {
        self.projects.lock().expect("the lock").push(filter.project);
        Ok(self.counted.clone())
    }

    async fn occurrences(
        &self,
        _tenant: TenantId,
        project: ProjectId,
        _print: Fingerprint,
        _window: Window,
        _limit: u32,
    ) -> Result<Vec<Occurrence>, StoreError> {
        self.projects.lock().expect("the lock").push(Some(project));
        Ok(Vec::new())
    }
}

impl IssueHistories for &Asked {
    async fn histories(
        &self,
        _tenant: TenantId,
        of: &[Lookback],
        _window: Window,
    ) -> Result<Vec<Recalled>, StoreError> {
        self.lookbacks.lock().expect("the lock").extend(of);
        Ok(of
            .iter()
            .rev()
            .map(|asked| Recalled {
                project: asked.project,
                print: asked.print,
                history: History {
                    introduced_in: Some(format!("1.{}", asked.print.as_bytes()[0]).into()),
                    returned_in: asked.returned_after_unix_nanos.map(|_| "2.0".into()),
                    deploys: Vec::new(),
                },
            })
            .collect())
    }
}

struct NoDecisions(Vec<Recorded>);

impl IssueDecisions for NoDecisions {
    async fn read_many(
        &self,
        _of: &[(ProjectId, Fingerprint)],
    ) -> Result<Vec<Recorded>, StoreError> {
        Ok(self.0.clone())
    }

    async fn decide(
        &self,
        _project: ProjectId,
        _print: Fingerprint,
        _status: Status,
        _by: AccountId,
        _at_unix_nanos: u64,
    ) -> Result<(), StoreError> {
        Ok(())
    }

    async fn assign(
        &self,
        _project: ProjectId,
        _print: Fingerprint,
        _owner: Option<AccountId>,
        _by: AccountId,
        _at_unix_nanos: u64,
    ) -> Result<(), StoreError> {
        Ok(())
    }
}

struct Still;

impl Clock for Still {
    fn now(&self) -> UnixSeconds {
        UnixSeconds::new(1)
    }
}

fn issues<'a>(
    keys: &'a Ring,
    asked: &'a Asked,
) -> Issues<OneSession, MemberOfMine, &'a Ring, &'a Asked, NoDecisions, Notebook, Still> {
    noting(keys, asked, &Notebook::default())
}

fn noting<'a>(
    keys: &'a Ring,
    asked: &'a Asked,
    notebook: &Notebook,
) -> Issues<OneSession, MemberOfMine, &'a Ring, &'a Asked, NoDecisions, Notebook, Still> {
    Issues::new(
        Readers::new(Whoami::new(OneSession, MemberOfMine(OrgRole::Member)), keys),
        asked,
        NoDecisions(Vec::new()),
        notebook.clone(),
        Still,
    )
}

fn a_window() -> Window {
    Window::new(0, 1000).expect("a window")
}

fn a_print() -> Fingerprint {
    Fingerprint::new([5; 16])
}

fn bound_to_ours(keys: &Ring) -> Reader {
    Reader::Key(keys.holding(
        an_org(MINE),
        Some(a_project(OURS)),
        scopes(&[KeyScope::Read]),
    ))
}

#[tokio::test]
async fn a_project_bound_read_key_lists_only_the_issues_of_its_project() {
    let keys = Ring::default();
    let asked = Asked::default();

    issues(&keys, &asked)
        .list(
            &bound_to_ours(&keys),
            an_org(MINE),
            &IssueFilter::over(a_window()),
        )
        .await
        .expect("a read key may list its project");

    assert_eq!(asked.projects(), vec![Some(a_project(OURS))]);
}

#[tokio::test]
async fn a_project_bound_read_key_naming_another_project_is_refused_like_a_stranger() {
    let keys = Ring::default();
    let asked = Asked::default();
    let reader = bound_to_ours(&keys);
    let mut filter = IssueFilter::over(a_window());
    filter.project = Some(a_project(OTHER));

    let listed = issues(&keys, &asked)
        .list(&reader, an_org(MINE), &filter)
        .await;
    let one = issues(&keys, &asked)
        .one(
            &reader,
            an_org(MINE),
            Some(a_project(OTHER)),
            a_print(),
            a_window(),
        )
        .await;
    let seen = issues(&keys, &asked)
        .occurrences(
            &reader,
            an_org(MINE),
            a_project(OTHER),
            a_print(),
            a_window(),
            10,
        )
        .await;

    assert_eq!(listed, Err(IssueError::NotYours));
    assert_eq!(one, Err(IssueError::NotYours));
    assert_eq!(seen, Err(IssueError::NotYours));
    assert!(asked.projects().is_empty(), "the store is never asked");
}

#[tokio::test]
async fn a_project_bound_read_key_reads_the_occurrences_of_its_project() {
    let keys = Ring::default();
    let asked = Asked::default();

    issues(&keys, &asked)
        .occurrences(
            &bound_to_ours(&keys),
            an_org(MINE),
            a_project(OURS),
            a_print(),
            a_window(),
            10,
        )
        .await
        .expect("its own project");

    assert_eq!(asked.projects(), vec![Some(a_project(OURS))]);
}

#[tokio::test]
async fn a_read_key_reads_no_issue_of_another_organisation() {
    let keys = Ring::default();
    let asked = Asked::default();

    let refused = issues(&keys, &asked)
        .list(
            &bound_to_ours(&keys),
            an_org(THEIRS),
            &IssueFilter::over(a_window()),
        )
        .await;

    assert_eq!(refused, Err(IssueError::NotYours));
    assert!(asked.projects().is_empty());
}

#[tokio::test]
async fn a_member_session_still_reads_and_decides_as_before() {
    let keys = Ring::default();
    let asked = Asked::default();
    let mut filter = IssueFilter::over(a_window());
    filter.project = Some(a_project(OTHER));

    issues(&keys, &asked)
        .list(&Reader::Session(token()), an_org(MINE), &filter)
        .await
        .expect("a member reads any project");
    issues(&keys, &asked)
        .decide(
            &token(),
            an_org(MINE),
            a_project(OTHER),
            a_print(),
            Status::Resolved,
        )
        .await
        .expect("a member decides");

    assert_eq!(asked.projects(), vec![Some(a_project(OTHER))]);
}

#[tokio::test]
async fn deciding_and_assigning_an_issue_record_one_entry_each() {
    let keys = Ring::default();
    let asked = Asked::default();
    let notebook = Notebook::default();
    let issues = noting(&keys, &asked, &notebook);
    let owner = AccountId::new(uuid::Uuid::from_u128(12));

    issues
        .decide(
            &token(),
            an_org(MINE),
            a_project(OTHER),
            a_print(),
            Status::Resolved,
        )
        .await
        .expect("a member decides");
    issues
        .assign(
            &token(),
            an_org(MINE),
            a_project(OTHER),
            a_print(),
            Some(owner),
        )
        .await
        .expect("a member assigns");

    let entries = notebook.entries();
    let actions: Vec<Action> = entries.iter().map(|entry| entry.action).collect();
    assert_eq!(actions, vec![Action::IssueDecided, Action::IssueAssigned]);
    assert!(
        entries
            .iter()
            .all(|entry| entry.target == Target::issue(a_print()))
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry.actor == Actor::Account(AccountId::new(uuid::Uuid::from_u128(9))))
    );
    let project = a_project(OTHER).to_string();
    assert_eq!(
        entries[0].detail.get("project"),
        Some(Some(project.as_str()))
    );
    assert_eq!(entries[0].detail.get("status"), Some(Some("resolved")));
    let owner = owner.to_string();
    assert_eq!(entries[1].detail.get("owner"), Some(Some(owner.as_str())));
}

#[tokio::test]
async fn a_refused_decision_records_nothing() {
    let keys = Ring::default();
    let asked = Asked::default();
    let notebook = Notebook::default();

    let refused = noting(&keys, &asked, &notebook)
        .decide(
            &token(),
            an_org(THEIRS),
            a_project(OTHER),
            a_print(),
            Status::Resolved,
        )
        .await;

    assert_eq!(refused, Err(IssueError::NotYours));
    assert!(notebook.entries().is_empty());
}

fn seen_until(seed: u8, last_seen_unix_nanos: u64) -> Counted {
    Counted {
        project: a_project(OURS),
        print: Fingerprint::new([seed; 16]),
        exception_type: "Boom".into(),
        message: "it broke".into(),
        service: "checkout".into(),
        count: 1,
        first_seen_unix_nanos: 1,
        last_seen_unix_nanos,
    }
}

fn resolved(seed: u8, decided_at_unix_nanos: u64) -> Recorded {
    Recorded {
        project: a_project(OURS),
        print: Fingerprint::new([seed; 16]),
        decision: Decision {
            status: Status::Resolved,
            owner: None,
            decided_at_unix_nanos,
            decided_by: None,
        },
    }
}

#[tokio::test]
async fn each_issue_gets_its_own_history_and_only_a_returned_one_is_looked_up_after_its_resolution()
{
    let keys = Ring::default();
    let asked = Asked {
        counted: vec![seen_until(1, 50), seen_until(2, 50), seen_until(3, 50)],
        ..Asked::default()
    };
    let issues = Issues::new(
        Readers::new(
            Whoami::new(OneSession, MemberOfMine(OrgRole::Member)),
            &keys,
        ),
        &asked,
        NoDecisions(vec![resolved(2, 40), resolved(3, 60)]),
        Notebook::default(),
        Still,
    );

    let listed = issues
        .list(
            &Reader::Session(token()),
            an_org(MINE),
            &IssueFilter::over(a_window()),
        )
        .await
        .expect("a member lists");

    let introduced: Vec<Option<&str>> = listed
        .iter()
        .map(|issue| issue.introduced_in.as_deref())
        .collect();
    let regressions: Vec<Option<Regression>> = listed
        .iter()
        .map(|issue| issue.regression.clone())
        .collect();
    let since: Vec<Option<u64>> = asked
        .lookbacks
        .lock()
        .expect("the lock")
        .iter()
        .map(|asked| asked.returned_after_unix_nanos)
        .collect();
    assert_eq!(introduced, vec![Some("1.1"), Some("1.2"), Some("1.3")]);
    assert_eq!(
        regressions,
        vec![
            None,
            Some(Regression {
                version: Some("2.0".into())
            }),
            None
        ]
    );
    assert_eq!(since, vec![None, Some(40), None]);
}
