use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ferristrace_application::Stack;
use ferristrace_application::registry::PushRepos;
use ferristrace_domain::{BadDevice, PushEndpoint, PushError, PushKeys};
use serde::{Deserialize, Serialize};

use crate::carried::{NotCarried, carried};
use crate::state::AppState;

#[derive(Debug, Serialize)]
struct PushKeyBody<'a> {
    public_key: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
struct KeysAsked {
    p256dh: String,
    auth: String,
}

#[derive(Debug, Deserialize)]
struct DeviceAsked {
    endpoint: String,
    keys: KeysAsked,
}

#[derive(Debug, Deserialize)]
struct DeviceNamed {
    endpoint: String,
}

pub fn push_router<S: Stack>(state: AppState<S>) -> Router
where
    S::Repos: PushRepos,
{
    Router::new()
        .route("/auth/me/push", get(key::<S>))
        .route("/auth/me/push/devices", put(keep::<S>).delete(forget::<S>))
        .with_state(state)
}

fn decoded(given: &str) -> Result<Vec<u8>, PushRefused> {
    URL_SAFE_NO_PAD
        .decode(given.trim().trim_end_matches('='))
        .map_err(|_| PushRefused::Device(BadDevice::Keys))
}

async fn key<S: Stack>(
    State(state): State<AppState<S>>,
    headers: HeaderMap,
) -> Result<Response, PushRefused>
where
    S::Repos: PushRepos,
{
    carried(&state, &headers).await?;
    let public_key = state.app.push_key();
    Ok(Json(PushKeyBody { public_key }).into_response())
}

async fn keep<S: Stack>(
    State(state): State<AppState<S>>,
    headers: HeaderMap,
    Json(asked): Json<DeviceAsked>,
) -> Result<StatusCode, PushRefused>
where
    S::Repos: PushRepos,
{
    let token = carried(&state, &headers).await?;
    let endpoint = PushEndpoint::try_from(asked.endpoint.as_str())?;
    let keys = PushKeys::new(&decoded(&asked.keys.p256dh)?, &decoded(&asked.keys.auth)?)?;

    state.app.keep_device(&token, endpoint, keys).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn forget<S: Stack>(
    State(state): State<AppState<S>>,
    headers: HeaderMap,
    Json(asked): Json<DeviceNamed>,
) -> Result<StatusCode, PushRefused>
where
    S::Repos: PushRepos,
{
    let token = carried(&state, &headers).await?;
    let endpoint = PushEndpoint::try_from(asked.endpoint.as_str())?;

    state.app.forget_device(&token, &endpoint).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, thiserror::Error)]
enum PushRefused {
    #[error(transparent)]
    Reaching(#[from] NotCarried),
    #[error(transparent)]
    Device(#[from] BadDevice),
    #[error("the request carries no live session")]
    NoSession,
    #[error("the devices could not be reached")]
    Unavailable,
}

impl From<PushError> for PushRefused {
    fn from(error: PushError) -> Self {
        match error {
            PushError::NoSession => Self::NoSession,
            PushError::StoreUnreachable => Self::Unavailable,
        }
    }
}

impl IntoResponse for PushRefused {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Reaching(ref reaching) => return reaching.into_response(),
            Self::Device(_) => StatusCode::BAD_REQUEST,
            Self::NoSession => StatusCode::UNAUTHORIZED,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        };
        if status.is_server_error() {
            tracing::error!(error = %self, "a push device could not be served");
        }
        (status, self.to_string()).into_response()
    }
}
