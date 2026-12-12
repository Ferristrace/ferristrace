use core::marker::PhantomData;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{Method, Request, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use ferristrace_api::{AppState, push_router};
use ferristrace_application::registry::{RepoFor, domain};
use ferristrace_application::testing::{Bearers, Inert, Untransacted};
use ferristrace_application::{Adapters, Ferristrace, Stack};
use ferristrace_domain::{
    AccountId, Device, Devices, Membership, Memberships, NoPhotos, OrgRole, PushEndpoint, Session,
    SessionError, SessionStore, SessionToken, StoreError, TenantId, UnixSeconds, WhoamiError,
};
use ferristrace_infra::FixedClock;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const TOKEN: &str = "ft.person.0123456789";
const ACCOUNT: u128 = 9;
const NOW: u64 = 1_700_000_000;
const ENDPOINT: &str = "https://fcm.googleapis.com/fcm/send/abc";

fn account(seed: u128) -> AccountId {
    AccountId::new(Uuid::from_u128(seed))
}

#[derive(Clone)]
struct OneSession;

impl SessionStore for OneSession {
    async fn resolve(&self, token: &SessionToken) -> Result<Session, SessionError> {
        if token.identity().subject.as_str() == TOKEN {
            Ok(Session {
                account: account(ACCOUNT),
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

#[derive(Clone)]
struct MemberOfOne;

impl Memberships for MemberOfOne {
    async fn of(&self, _account: AccountId) -> Result<Vec<Membership>, WhoamiError> {
        Ok(vec![Membership {
            org: TenantId::new(Uuid::from_u128(1)),
            name: "Acme".into(),
            role: OrgRole::Member,
        }])
    }
}

type Shelf = Arc<Mutex<Vec<Device>>>;

#[derive(Debug, Clone)]
struct Drawer(Shelf);

impl Devices for Drawer {
    async fn keep(&self, device: &Device) -> Result<(), StoreError> {
        let mut devices = self.0.lock().expect("the lock");
        devices.retain(|kept| kept.endpoint != device.endpoint);
        devices.push(device.clone());
        Ok(())
    }

    async fn forget(
        &self,
        account: AccountId,
        endpoint: &PushEndpoint,
    ) -> Result<bool, StoreError> {
        let mut devices = self.0.lock().expect("the lock");
        let before = devices.len();
        devices.retain(|kept| !(kept.account == account && kept.endpoint == *endpoint));
        Ok(devices.len() != before)
    }

    async fn drop_gone(&self, endpoint: &PushEndpoint) -> Result<(), StoreError> {
        self.0
            .lock()
            .expect("the lock")
            .retain(|kept| kept.endpoint != *endpoint);
        Ok(())
    }

    async fn of(&self, account: AccountId) -> Result<Vec<Device>, StoreError> {
        Ok(self
            .0
            .lock()
            .expect("the lock")
            .iter()
            .filter(|kept| kept.account == account)
            .cloned()
            .collect())
    }
}

#[derive(Debug)]
struct Fakes {
    shelf: Shelf,
}

impl Untransacted for Fakes {}

macro_rules! repo {
    ($marker:ident, $repo:ty, |$fakes:ident| $built:expr) => {
        impl RepoFor<domain::$marker> for Fakes {
            type Repo = $repo;

            fn build(&self, (): &()) -> Self::Repo {
                let $fakes = self;
                $built
            }
        }
    };
}

repo!(Sessions, OneSession, |_fakes| OneSession);
repo!(Memberships, MemberOfOne, |_fakes| MemberOfOne);
repo!(Devices, Drawer, |fakes| Drawer(Arc::clone(&fakes.shelf)));

type Unowned<T> = PhantomData<fn() -> T>;

#[derive(Debug)]
struct Wired(Unowned<()>);

impl Stack for Wired {
    type Repos = Fakes;
    type Clock = FixedClock;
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

fn app(shelf: &Shelf, pusher: Option<Inert>) -> Router {
    let adapters = Adapters {
        clock: FixedClock::at(NOW),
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
    let ferristrace = Ferristrace::<Wired>::new(
        Fakes {
            shelf: Arc::clone(shelf),
        },
        adapters,
    )
    .with_pusher(pusher);
    push_router(AppState::new(Arc::new(ferristrace)))
}

fn request(method: Method, uri: &str, signed_in: bool, body: Option<Value>) -> Request<Body> {
    let mut built = Request::builder().method(method).uri(uri);
    if signed_in {
        built = built.header(AUTHORIZATION, format!("Bearer {TOKEN}"));
    }
    match body {
        Some(body) => built
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => built.body(Body::empty()),
    }
    .expect("a request")
}

async fn served(router: Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.oneshot(request).await.expect("a response");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("a body");
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned()))
    };
    (status, value)
}

fn point() -> Vec<u8> {
    let mut point = vec![0x04];
    point.extend([7_u8; 64]);
    point
}

fn device(endpoint: &str, p256dh: &str, auth: &str) -> Value {
    json!({ "endpoint": endpoint, "keys": { "p256dh": p256dh, "auth": auth } })
}

fn good() -> Value {
    device(
        ENDPOINT,
        &URL_SAFE_NO_PAD.encode(point()),
        &URL_SAFE_NO_PAD.encode([3_u8; 16]),
    )
}

async fn put_device(shelf: &Shelf, body: Value) -> StatusCode {
    served(
        app(shelf, None),
        request(Method::PUT, "/auth/me/push/devices", true, Some(body)),
    )
    .await
    .0
}

async fn delete_device(shelf: &Shelf, endpoint: &str) -> StatusCode {
    served(
        app(shelf, None),
        request(
            Method::DELETE,
            "/auth/me/push/devices",
            true,
            Some(json!({ "endpoint": endpoint })),
        ),
    )
    .await
    .0
}

fn stored(shelf: &Shelf) -> usize {
    shelf.lock().expect("the lock").len()
}

#[tokio::test]
async fn refused_devices_answer_bad_request_and_store_nothing() {
    let shelf = Shelf::default();
    let p256dh = URL_SAFE_NO_PAD.encode(point());
    let auth = URL_SAFE_NO_PAD.encode([3_u8; 16]);
    let refused = [
        device("http://fcm.googleapis.com/fcm/send/abc", &p256dh, &auth),
        device("https://evil.example.com/push", &p256dh, &auth),
        device(ENDPOINT, "not base64 !!", &auth),
        device(ENDPOINT, &p256dh, "***"),
        device(ENDPOINT, &URL_SAFE_NO_PAD.encode([4_u8; 64]), &auth),
        device(ENDPOINT, &p256dh, &URL_SAFE_NO_PAD.encode([3_u8; 15])),
    ];

    for body in refused {
        assert_eq!(
            put_device(&shelf, body.clone()).await,
            StatusCode::BAD_REQUEST,
            "{body}"
        );
    }
    assert_eq!(stored(&shelf), 0);
}

#[tokio::test]
async fn a_valid_device_is_stored_for_the_session_account() {
    let shelf = Shelf::default();

    assert_eq!(put_device(&shelf, good()).await, StatusCode::NO_CONTENT);

    let devices = shelf.lock().expect("the lock");
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].account, account(ACCOUNT));
    assert_eq!(devices[0].endpoint.as_str(), ENDPOINT);
    assert_eq!(devices[0].keys.p256dh().as_slice(), point().as_slice());
}

#[tokio::test]
async fn padded_base64url_keys_are_accepted() {
    let shelf = Shelf::default();
    let body = device(
        ENDPOINT,
        &URL_SAFE.encode(point()),
        &URL_SAFE.encode([3_u8; 16]),
    );

    assert_eq!(put_device(&shelf, body).await, StatusCode::NO_CONTENT);
    assert_eq!(stored(&shelf), 1);
}

#[tokio::test]
async fn deleting_a_device_removes_it_and_is_idempotent() {
    let shelf = Shelf::default();
    put_device(&shelf, good()).await;

    assert_eq!(
        delete_device(&shelf, ENDPOINT).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(stored(&shelf), 0);
    assert_eq!(
        delete_device(&shelf, ENDPOINT).await,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn deleting_an_unparseable_endpoint_is_a_bad_request() {
    let shelf = Shelf::default();

    assert_eq!(
        delete_device(&shelf, "http://nowhere").await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn every_push_route_needs_a_session() {
    let shelf = Shelf::default();
    let calls = [
        request(Method::GET, "/auth/me/push", false, None),
        request(Method::PUT, "/auth/me/push/devices", false, Some(good())),
        request(
            Method::DELETE,
            "/auth/me/push/devices",
            false,
            Some(json!({ "endpoint": ENDPOINT })),
        ),
    ];

    for call in calls {
        let (status, _) = served(app(&shelf, None), call).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(stored(&shelf), 0);
}

#[tokio::test]
async fn the_public_key_is_null_without_a_pusher() {
    let shelf = Shelf::default();

    let (status, body) = served(
        app(&shelf, None),
        request(Method::GET, "/auth/me/push", true, None),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "public_key": null }));
}

#[tokio::test]
async fn the_public_key_is_a_string_with_a_pusher() {
    let shelf = Shelf::default();

    let (status, body) = served(
        app(&shelf, Some(Inert::default())),
        request(Method::GET, "/auth/me/push", true, None),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(body["public_key"].is_string());
}
