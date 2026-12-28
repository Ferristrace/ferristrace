use std::fmt;
use std::io;
use std::path::Path;

use axum::Router;
use axum::body::Bytes;
use axum::extract::Request;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use serde::{Deserialize, Serialize};
use tower_http::services::ServeDir;

const HASHED: &str = "public, max-age=31536000, immutable";
const REVALIDATED: &str = "no-cache";
const SERVER_PREFIXES: [&str; 2] = ["/auth/", "/api/"];
const PLACEHOLDER: &str = "<base href=\"/\"";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BasePathError {
    #[error("the base path must start with a slash")]
    NotAbsolute,
    #[error("the base path has an empty segment")]
    EmptySegment,
    #[error("the base path has a segment that is a dot or a double dot")]
    DotSegment,
    #[error("the base path may only hold letters, digits and - . _ ~")]
    ForbiddenCharacter,
}

#[derive(Debug, thiserror::Error)]
pub enum WebPageError {
    #[error("reading index.html failed: {0}")]
    Read(#[from] io::Error),
    #[error("index.html carries no <base href=\"/\" /> to rewrite for a base path other than /")]
    MissingPlaceholder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BasePath(String);

impl BasePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn is_root(&self) -> bool {
        self.0 == "/"
    }
}

impl Default for BasePath {
    fn default() -> Self {
        Self("/".to_owned())
    }
}

impl fmt::Display for BasePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<&str> for BasePath {
    type Error = BasePathError;

    fn try_from(raw: &str) -> Result<Self, Self::Error> {
        if !raw.starts_with('/') {
            return Err(BasePathError::NotAbsolute);
        }
        let trimmed = raw.trim_matches('/');
        if trimmed.is_empty() {
            return Ok(Self::default());
        }
        for segment in trimmed.split('/') {
            if segment.is_empty() {
                return Err(BasePathError::EmptySegment);
            }
            if segment == "." || segment == ".." {
                return Err(BasePathError::DotSegment);
            }
            let allowed = segment.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
            });
            if !allowed {
                return Err(BasePathError::ForbiddenCharacter);
            }
        }
        Ok(Self(format!("/{trimmed}/")))
    }
}

impl TryFrom<String> for BasePath {
    type Error = BasePathError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::try_from(raw.as_str())
    }
}

impl From<BasePath> for String {
    fn from(base: BasePath) -> Self {
        base.0
    }
}

pub fn web_router(root: &Path, base: &BasePath) -> Result<Router, WebPageError> {
    let source = std::fs::read_to_string(root.join("index.html"))?;
    let page = if base.is_root() {
        source
    } else if source.contains(PLACEHOLDER) {
        source.replacen(PLACEHOLDER, &format!("<base href=\"{base}\""), 1)
    } else {
        return Err(WebPageError::MissingPlaceholder);
    };
    let page = Bytes::from(page);
    let served = Router::new().fallback(get({
        let page = page.clone();
        move || async move { Html(page) }
    }));
    Ok(Router::new()
        .route(
            "/",
            get({
                let page = page.clone();
                move || async move { Html(page) }
            }),
        )
        .route("/index.html", get(move || async move { Html(page) }))
        .fallback_service(ServeDir::new(root).fallback(served))
        .layer(from_fn(cached)))
}

async fn cached(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    if SERVER_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let hashed = path.starts_with("/assets/");
    let mut response = next.run(request).await;
    if response.status().is_success() {
        let policy = if hashed { HASHED } else { REVALIDATED };
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static(policy));
    }
    response
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    use super::{BasePath, WebPageError, web_router};

    async fn asked(named: &str, uri: &str) -> (StatusCode, String) {
        let (status, _, body) = answered(named, uri).await;
        (status, body)
    }

    async fn answered(named: &str, uri: &str) -> (StatusCode, Option<String>, String) {
        answered_under(named, "/", uri).await
    }

    async fn answered_under(
        named: &str,
        base: &str,
        uri: &str,
    ) -> (StatusCode, Option<String>, String) {
        let root = std::env::temp_dir().join(format!("ferristrace-web-{named}"));
        std::fs::create_dir_all(root.join("assets")).expect("a directory");
        std::fs::write(
            root.join("index.html"),
            "<!doctype html><head><meta charset=\"UTF-8\" /><base href=\"/\" /></head>the app",
        )
        .expect("the page");
        std::fs::write(root.join("assets").join("app.js"), "console.log(1)").expect("a bundle");

        let request = Request::builder()
            .uri(uri)
            .body(Body::empty())
            .expect("a request");
        let base = BasePath::try_from(base).expect("a base path");
        let response = web_router(&root, &base)
            .expect("a router")
            .oneshot(request)
            .await
            .expect("a response");
        let status = response.status();
        let policy = response
            .headers()
            .get(axum::http::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("a body");
        (status, policy, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn the_page_is_revalidated_so_a_deploy_reaches_every_browser() {
        for uri in ["/", "/traces", "/index.html"] {
            let (_, policy, _) = answered("revalidated", uri).await;

            assert_eq!(policy.as_deref(), Some("no-cache"), "{uri}");
        }
    }

    #[tokio::test]
    async fn a_hashed_asset_is_kept_for_a_year() {
        let (_, policy, _) = answered("hashed", "/assets/app.js").await;

        assert_eq!(
            policy.as_deref(),
            Some("public, max-age=31536000, immutable")
        );
    }

    #[tokio::test]
    async fn the_root_serves_the_page() {
        let (status, body) = asked("root", "/").await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("the app"), "{body}");
    }

    #[tokio::test]
    async fn a_built_asset_is_served_as_itself() {
        let (status, body) = asked("asset", "/assets/app.js").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "console.log(1)");
    }

    #[tokio::test]
    async fn a_path_only_the_browser_knows_still_serves_the_page() {
        for deep in [
            "/traces",
            "/traces/abc123",
            "/settings/organization/members",
        ] {
            let (status, body) = asked("deep", deep).await;

            assert_eq!(status, StatusCode::OK, "{deep} should reach the app");
            assert!(body.contains("the app"), "{deep} served {body}");
        }
    }

    #[tokio::test]
    async fn a_server_path_nobody_answers_is_not_found_rather_than_the_page() {
        for gone in [
            "/auth/sign-in",
            "/auth/reset/confirm",
            "/auth/2fa/verify",
            "/api/nothing",
        ] {
            let (status, body) = asked("server", gone).await;

            assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");
            assert!(!body.contains("the app"), "{gone} served {body}");
        }
    }

    #[test]
    fn a_base_path_is_normalized_or_refused() {
        for (raw, normal) in [
            ("/", "/"),
            ("//", "/"),
            ("/observability", "/observability/"),
            ("/observability/", "/observability/"),
            ("/a/b", "/a/b/"),
            ("/a-b._~9", "/a-b._~9/"),
        ] {
            let base = BasePath::try_from(raw).expect(raw);
            assert_eq!(base.as_str(), normal, "{raw}");
        }
        for raw in [
            "",
            "observability",
            "/a//b",
            "/a/../b",
            "/./a",
            "/a b",
            "/a\"b",
            "/<x>",
        ] {
            assert!(BasePath::try_from(raw).is_err(), "{raw:?}");
        }
        assert_eq!(BasePath::default().as_str(), "/");
    }

    #[test]
    fn a_base_path_round_trips_through_serde_in_its_normal_form() {
        let base: BasePath = serde_json::from_str("\"/observability\"").expect("a base");

        assert_eq!(
            serde_json::to_string(&base).expect("json"),
            "\"/observability/\""
        );
        assert!(serde_json::from_str::<BasePath>("\"observability\"").is_err());
    }

    #[tokio::test]
    async fn every_page_path_carries_the_base_path_under_a_prefix() {
        for uri in ["/", "/index.html", "/traces/abc"] {
            let (status, policy, body) = answered_under("prefixed", "/observability", uri).await;

            assert_eq!(status, StatusCode::OK, "{uri}");
            assert_eq!(policy.as_deref(), Some("no-cache"), "{uri}");
            assert!(
                body.contains("<base href=\"/observability/\""),
                "{uri} {body}"
            );
            assert!(body.contains("the app"), "{uri} {body}");
        }
    }

    #[tokio::test]
    async fn the_root_base_leaves_the_page_as_built() {
        let (_, _, body) = answered_under("unprefixed", "/", "/").await;

        assert!(body.contains("<base href=\"/\""), "{body}");
    }

    #[tokio::test]
    async fn a_hashed_asset_keeps_its_policy_under_a_prefix() {
        let (status, policy, body) =
            answered_under("prefixed-asset", "/observability", "/assets/app.js").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "console.log(1)");
        assert_eq!(
            policy.as_deref(),
            Some("public, max-age=31536000, immutable")
        );
    }

    #[test]
    fn a_page_without_the_placeholder_is_refused_under_a_prefix_only() {
        let root = std::env::temp_dir().join("ferristrace-web-bare");
        std::fs::create_dir_all(&root).expect("a directory");
        std::fs::write(root.join("index.html"), "<!doctype html>bare").expect("the page");

        let prefixed = BasePath::try_from("/observability").expect("a base");
        assert!(matches!(
            web_router(&root, &prefixed),
            Err(WebPageError::MissingPlaceholder)
        ));
        assert!(web_router(&root, &BasePath::default()).is_ok());
    }
}
