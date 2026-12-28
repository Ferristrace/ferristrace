use ferristrace_domain::{
    LinkedService, ProjectId, SessionToken, SourceDesk, SourceError, SourceLink, TenantId, Whoami,
};

use crate::registry::SourceRepos;
use crate::{Ferristrace, Stack, transactional};

impl<S: Stack> Ferristrace<S>
where
    S::Repos: SourceRepos,
{
    #[transactional(sessions, memberships, source_links, audit, unavailable = SourceError::StoreUnreachable)]
    pub async fn list_source_links(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: ProjectId,
    ) -> Result<Vec<SourceLink>, SourceError> {
        SourceDesk::new(Whoami::new(sessions, memberships), source_links, audit)
            .links(token, org, project)
            .await
    }

    #[transactional(sessions, memberships, source_links, audit, unavailable = SourceError::StoreUnreachable)]
    pub async fn link_source(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> Result<Vec<SourceLink>, SourceError> {
        SourceDesk::new(Whoami::new(sessions, memberships), source_links, audit)
            .link(token, org, project, link)
            .await
    }

    #[transactional(sessions, memberships, source_links, audit, unavailable = SourceError::StoreUnreachable)]
    pub async fn unlink_source(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> Result<Vec<SourceLink>, SourceError> {
        SourceDesk::new(Whoami::new(sessions, memberships), source_links, audit)
            .unlink(token, org, project, service)
            .await
    }
}
