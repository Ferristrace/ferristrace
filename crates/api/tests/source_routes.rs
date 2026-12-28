use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::header::AUTHORIZATION;
use axum::http::{Method, Request, StatusCode};
use ferristrace_api::{AppState, source_router};
use ferristrace_application::registry::{RepoFor, domain};
use ferristrace_application::testing::{Bearers, Inert, Untransacted};
use ferristrace_application::{Adapters, Ferristrace, Stack};
use ferristrace_domain::{
    AccountId, LinkedService, Membership, Memberships, NoPhotos, OrgRole, ProjectId, Session,
    SessionError, SessionStore, SessionToken, SourceLink, SourceLinks, StoreError, TenantId,
    UnixSeconds, WhoamiError,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const TOKEN: &str = "ft.person.0123456789";
const MINE: u128 = 1;
const THEIRS: u128 = 2;
const SHOP: u128 = 7;
const GONE: u128 = 8;

struct OneSession;

impl SessionStore for OneSession {
    async fn resolve(&self, token: &SessionToken) -> Result<Session, SessionError> {
        if token.identity().subject.as_str() == TOKEN {
            Ok(Session {
                account: AccountId::new(Uuid::from_u128(9)),
                email: "person@example.com".try_into().expect("an address"),
                name: None,
                photo: None,
                org: None,
                expires_at: UnixSeconds::new(0),
            })
        } else {
            Err(SessionError::Unknown)
        }
    }
}

struct MemberOfMine(OrgRole);

impl Memberships for MemberOfMine {
    async fn of(&self, _account: AccountId) -> Result<Vec<Membership>, WhoamiError> {
        Ok(vec![Membership {
            org: TenantId::new(Uuid::from_u128(MINE)),
            name: "Acme".into(),
            role: self.0,
        }])
    }
}

#[derive(Debug, Clone, Default)]
struct Shelf(Arc<Mutex<Vec<SourceLink>>>);

fn is_the_shop(project: ProjectId) -> bool {
    project.as_uuid() == Uuid::from_u128(SHOP)
}

impl SourceLinks for Shelf {
    async fn of(
        &self,
        _org: TenantId,
        project: ProjectId,
    ) -> Result<Option<Vec<SourceLink>>, StoreError> {
        Ok(is_the_shop(project).then(|| self.0.lock().expect("the lock").clone()))
    }

    async fn put(
        &self,
        _org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> Result<bool, StoreError> {
        if !is_the_shop(project) {
            return Ok(false);
        }
        let mut held = self.0.lock().expect("the lock");
        held.retain(|one| one.service != link.service);
        held.push(link.clone());
        Ok(true)
    }

    async fn remove(
        &self,
        _org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> Result<bool, StoreError> {
        let mut held = self.0.lock().expect("the lock");
        let before = held.len();
        held.retain(|one| one.service.as_ref() != service);
        Ok(is_the_shop(project) && held.len() < before)
    }
}

struct Fakes {
    role: OrgRole,
    shelf: Shelf,
}

impl Untransacted for Fakes {}

impl RepoFor<domain::Audit> for Fakes {
    type Repo = Inert;

    fn build(&self, (): &()) -> Self::Repo {
        Inert::default()
    }
}

impl RepoFor<domain::Sessions> for Fakes {
    type Repo = OneSession;

    fn build(&self, (): &()) -> Self::Repo {
        OneSession
    }
}

impl RepoFor<domain::Memberships> for Fakes {
    type Repo = MemberOfMine;

    fn build(&self, (): &()) -> Self::Repo {
        MemberOfMine(self.role)
    }
}

impl RepoFor<domain::SourceLinks> for Fakes {
    type Repo = Shelf;

    fn build(&self, (): &()) -> Self::Repo {
        self.shelf.clone()
    }
}

struct TestStack;

impl Stack for TestStack {
    type Repos = Fakes;
    type Clock = Inert;
    type Mailer = Inert;
    type Pusher = Inert;
    type Photos = NoPhotos;
    type SpanStore = Inert;
    type IssueStore = Inert;
    type LogStore = Inert;
    type MetricStore = Inert;
    type Meter = Inert;
    type Users = Bearers;
    type Agents = Inert;
    type Sink = Inert;
    type Quota = Inert;
    type Directory = Inert;
    type Webhooks = Inert;
    type Billing = Inert;
}

fn state(role: OrgRole, shelf: &Shelf) -> AppState<TestStack> {
    let fakes = Fakes {
        role,
        shelf: shelf.clone(),
    };
    let adapters = Adapters {
        clock: Inert::default(),
        mailer: Inert::default(),
        webhooks: Inert::default(),
        billing: None,
        photos: NoPhotos,
        meter: Inert::default(),
        span_store: None,
        issue_store: None,
        log_store: None,
        metric_store: None,
        users: Some(Bearers),
    };
    AppState::new(Arc::new(Ferristrace::new(fakes, adapters)))
}

fn links_of(org: u128, project: u128) -> String {
    format!(
        "/api/orgs/{}/projects/{}/source-links",
        Uuid::from_u128(org),
        Uuid::from_u128(project)
    )
}

async fn served(
    role: OrgRole,
    shelf: &Shelf,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |json| Body::from(json.to_string())))
        .expect("a request");
    let response = source_router(state(role, shelf))
        .oneshot(request)
        .await
        .expect("a response");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("a body");
    (status, String::from_utf8(body.to_vec()).expect("text"))
}

fn read(body: &str) -> Value {
    serde_json::from_str(body).expect("json")
}

fn a_link(service: Option<&str>, url: &str) -> Value {
    json!({
        "service": service,
        "forge": "github",
        "url": url,
        "tag_prefix": "v",
        "runtime_root": "/app",
        "source_root": "services/api",
    })
}

#[tokio::test]
async fn spec_source_2_an_administrator_links_a_project_then_a_service_and_removes_one() {
    let shelf = Shelf::default();
    let uri = links_of(MINE, SHOP);
    let default = a_link(None, "https://github.com/acme/shop");
    let checkout = a_link(Some("check out/api"), "https://github.com/acme/checkout");

    let (first, _) = served(
        OrgRole::Admin,
        &shelf,
        Method::PUT,
        &uri,
        Some(default.clone()),
    )
    .await;
    let (second, both) = served(
        OrgRole::Admin,
        &shelf,
        Method::PUT,
        &uri,
        Some(checkout.clone()),
    )
    .await;
    let (third, left) = served(
        OrgRole::Admin,
        &shelf,
        Method::DELETE,
        &format!("{uri}?service=check%20out%2Fapi"),
        None,
    )
    .await;

    assert_eq!(
        (first, second, third),
        (StatusCode::OK, StatusCode::OK, StatusCode::OK)
    );
    assert_eq!(read(&both), json!({ "links": [default, checkout] }));
    assert_eq!(read(&left), json!({ "links": [default] }));
}

#[tokio::test]
async fn the_folders_and_the_tag_prefix_may_be_left_out() {
    let shelf = Shelf::default();

    let (status, body) = served(
        OrgRole::Owner,
        &shelf,
        Method::PUT,
        &links_of(MINE, SHOP),
        Some(json!({ "forge": "gitlab", "url": "https://git.acme.internal/shop/back/api.git" })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        read(&body)["links"][0],
        json!({
            "service": null,
            "forge": "gitlab",
            "url": "https://git.acme.internal/shop/back/api",
            "tag_prefix": "",
            "runtime_root": "",
            "source_root": "",
        })
    );
}

#[tokio::test]
async fn spec_source_5_a_bad_link_is_refused_with_the_reason_and_nothing_is_kept() {
    let shelf = Shelf::default();
    let good = a_link(None, "https://github.com/acme/shop");
    for (field, value, reason) in [
        ("url", "https://token@github.com/acme/shop", "credentials"),
        (
            "url",
            "https://github.com/acme",
            "the owner and the repository",
        ),
        ("forge", "bitbucket", "github or gitlab"),
        ("source_root", "../other", "a folder of the repository"),
        ("tag_prefix", "v 1", "a tag prefix"),
        ("runtime_root", "/app\n/x", "a runtime root"),
        ("service", " ", "a service name"),
    ] {
        let mut asked = good.clone();
        asked[field] = json!(value);

        let (status, body) = served(
            OrgRole::Admin,
            &shelf,
            Method::PUT,
            &links_of(MINE, SHOP),
            Some(asked),
        )
        .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field}: {value}");
        assert!(body.contains(reason), "{field}: {body}");
    }
    assert!(shelf.0.lock().expect("the lock").is_empty());
}

#[tokio::test]
async fn spec_source_6_a_member_reads_the_links_and_changes_nothing() {
    let shelf = Shelf::default();
    let uri = links_of(MINE, SHOP);
    let link = a_link(None, "https://github.com/acme/shop");
    served(
        OrgRole::Admin,
        &shelf,
        Method::PUT,
        &uri,
        Some(link.clone()),
    )
    .await;

    let (written, _) = served(
        OrgRole::Member,
        &shelf,
        Method::PUT,
        &uri,
        Some(a_link(None, "https://github.com/acme/other")),
    )
    .await;
    let (removed, _) = served(OrgRole::Member, &shelf, Method::DELETE, &uri, None).await;
    let (status, body) = served(OrgRole::Member, &shelf, Method::GET, &uri, None).await;

    assert_eq!(
        (written, removed),
        (StatusCode::FORBIDDEN, StatusCode::FORBIDDEN)
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read(&body), json!({ "links": [link] }));
}

#[tokio::test]
async fn spec_source_1_an_organisation_a_project_or_a_link_that_is_not_there_is_not_found() {
    let shelf = Shelf::default();

    for (method, uri) in [
        (Method::GET, links_of(THEIRS, SHOP)),
        (Method::GET, links_of(MINE, GONE)),
        (Method::DELETE, links_of(MINE, SHOP)),
    ] {
        let (status, _) = served(OrgRole::Owner, &shelf, method.clone(), &uri, None).await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}
