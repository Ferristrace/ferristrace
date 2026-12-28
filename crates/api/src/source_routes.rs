use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ferristrace_application::Stack;
use ferristrace_application::registry::SourceRepos;
use ferristrace_domain::{
    BadSourceLink, Forge, LinkedService, ProjectId, Repository, RuntimeRoot, SourceError,
    SourceLink, SourceRoot, TagPrefix, TenantId,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::carried::{NotCarried, carried};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct Shelf {
    links: Vec<Shown>,
}

#[derive(Debug, Serialize)]
struct Shown {
    service: Option<String>,
    forge: &'static str,
    url: String,
    tag_prefix: String,
    runtime_root: String,
    source_root: String,
}

impl From<SourceLink> for Shown {
    fn from(link: SourceLink) -> Self {
        Self {
            service: link.service.map(|service| service.as_str().to_owned()),
            forge: link.repository.forge().as_str(),
            url: link.repository.url().to_owned(),
            tag_prefix: link.tag_prefix.as_str().to_owned(),
            runtime_root: link.runtime_root.as_str().to_owned(),
            source_root: link.source_root.as_str().to_owned(),
        }
    }
}

fn shelf(links: Vec<SourceLink>) -> Json<Shelf> {
    Json(Shelf {
        links: links.into_iter().map(Shown::from).collect(),
    })
}

#[derive(Debug, Deserialize)]
pub struct Linking {
    #[serde(default)]
    service: Option<String>,
    forge: String,
    url: String,
    #[serde(default)]
    tag_prefix: String,
    #[serde(default)]
    runtime_root: String,
    #[serde(default)]
    source_root: String,
}

impl TryFrom<Linking> for SourceLink {
    type Error = BadSourceLink;

    fn try_from(asked: Linking) -> Result<Self, Self::Error> {
        Ok(Self {
            service: asked
                .service
                .as_deref()
                .map(LinkedService::try_from)
                .transpose()?,
            repository: Repository::at(Forge::try_from(asked.forge.as_str())?, &asked.url)?,
            tag_prefix: TagPrefix::try_from(asked.tag_prefix.as_str())?,
            runtime_root: RuntimeRoot::try_from(asked.runtime_root.as_str())?,
            source_root: SourceRoot::try_from(asked.source_root.as_str())?,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct Unlinking {
    #[serde(default)]
    service: Option<String>,
}

pub fn source_router<S: Stack>(state: AppState<S>) -> Router
where
    S::Repos: SourceRepos,
{
    Router::new()
        .route(
            "/api/orgs/{org}/projects/{project}/source-links",
            get(links::<S>).put(link::<S>).delete(unlink::<S>),
        )
        .with_state(state)
}

async fn links<S: Stack>(
    State(state): State<AppState<S>>,
    Path((org, project)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Shelf>, SourceRefused>
where
    S::Repos: SourceRepos,
{
    let token = carried(&state, &headers).await?;
    Ok(shelf(
        state
            .app
            .list_source_links(&token, TenantId::new(org), ProjectId::new(project))
            .await?,
    ))
}

async fn link<S: Stack>(
    State(state): State<AppState<S>>,
    Path((org, project)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Json(asked): Json<Linking>,
) -> Result<Json<Shelf>, SourceRefused>
where
    S::Repos: SourceRepos,
{
    let token = carried(&state, &headers).await?;
    let link = SourceLink::try_from(asked)?;
    let kept = state
        .app
        .link_source(&token, TenantId::new(org), ProjectId::new(project), &link)
        .await?;
    tracing::info!(org = %org, project = %project, "a repository was linked");
    Ok(shelf(kept))
}

async fn unlink<S: Stack>(
    State(state): State<AppState<S>>,
    Path((org, project)): Path<(Uuid, Uuid)>,
    Query(asked): Query<Unlinking>,
    headers: HeaderMap,
) -> Result<Json<Shelf>, SourceRefused>
where
    S::Repos: SourceRepos,
{
    let token = carried(&state, &headers).await?;
    let service = asked
        .service
        .as_deref()
        .map(LinkedService::try_from)
        .transpose()?;
    let kept = state
        .app
        .unlink_source(
            &token,
            TenantId::new(org),
            ProjectId::new(project),
            service.as_ref(),
        )
        .await?;
    tracing::info!(org = %org, project = %project, "a repository was unlinked");
    Ok(shelf(kept))
}

#[derive(Debug, thiserror::Error)]
pub enum SourceRefused {
    #[error(transparent)]
    Reaching(#[from] NotCarried),
    #[error(transparent)]
    Link(#[from] BadSourceLink),
    #[error("no such organisation")]
    NoSuchOrg,
    #[error("no such project")]
    NoSuchProject,
    #[error("no repository is linked there")]
    NotLinked,
    #[error("the repositories of a project are an administrator's to link")]
    NotAnAdministrator,
    #[error("the linked repositories could not be read")]
    Unavailable,
}

impl From<SourceError> for SourceRefused {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::NoSession => Self::Reaching(NotCarried::NoSession),
            SourceError::NotYours => Self::NoSuchOrg,
            SourceError::NotYoursToChange => Self::NotAnAdministrator,
            SourceError::NoSuchProject => Self::NoSuchProject,
            SourceError::NotLinked => Self::NotLinked,
            SourceError::StoreUnreachable => Self::Unavailable,
        }
    }
}

impl IntoResponse for SourceRefused {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Reaching(refused) => return refused.into_response(),
            Self::Link(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::NoSuchOrg | Self::NoSuchProject | Self::NotLinked => StatusCode::NOT_FOUND,
            Self::NotAnAdministrator => StatusCode::FORBIDDEN,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        };
        if status.is_server_error() {
            tracing::error!(error = %self, "the linked repositories could not be served");
        }
        (status, self.to_string()).into_response()
    }
}
