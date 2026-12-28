use super::entities::SourceLink;
use super::errors::SourceError;
use super::ports::SourceLinks;
use super::value_objects::LinkedService;
use crate::audit::{Action, Actor, AuditEntry, AuditTrail, Detail, Target};
use crate::catalogue::ProjectId;
use crate::identity::{AccountId, SessionStore};
use crate::organisation::{Memberships, OrgRole, Whoami};
use crate::secret::SessionToken;
use crate::telemetry::TenantId;

#[derive(Debug)]
pub struct SourceDesk<S, G, L, A> {
    whoami: Whoami<S, G>,
    links: L,
    trail: A,
}

impl<S, G, L, A> SourceDesk<S, G, L, A>
where
    S: SessionStore,
    G: Memberships,
    L: SourceLinks,
    A: AuditTrail,
{
    pub fn new(whoami: Whoami<S, G>, links: L, trail: A) -> Self {
        Self {
            whoami,
            links,
            trail,
        }
    }

    pub async fn links(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: ProjectId,
    ) -> Result<Vec<SourceLink>, SourceError> {
        self.standing(token, org, OrgRole::Member).await?;
        self.listed(org, project).await
    }

    pub async fn link(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> Result<Vec<SourceLink>, SourceError> {
        let by = self.standing(token, org, OrgRole::Admin).await?;
        if !self.links.put(org, project, link).await? {
            return Err(SourceError::NoSuchProject);
        }
        self.note(
            org,
            by,
            Action::ProjectRepositoryLinked,
            project,
            Detail::default()
                .with_maybe("service", link.service.as_ref())
                .with("url", link.repository.url()),
        )
        .await?;
        self.listed(org, project).await
    }

    pub async fn unlink(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> Result<Vec<SourceLink>, SourceError> {
        let by = self.standing(token, org, OrgRole::Admin).await?;
        if !self.links.remove(org, project, service).await? {
            return Err(SourceError::NotLinked);
        }
        self.note(
            org,
            by,
            Action::ProjectRepositoryUnlinked,
            project,
            Detail::default().with_maybe("service", service),
        )
        .await?;
        self.listed(org, project).await
    }

    async fn standing(
        &self,
        token: &SessionToken,
        org: TenantId,
        floor: OrgRole,
    ) -> Result<AccountId, SourceError> {
        let who = self.whoami.of(token).await?;
        match who.role_in(org) {
            None => Err(SourceError::NotYours),
            Some(role) if !role.at_least(floor) => Err(SourceError::NotYoursToChange),
            Some(_) => Ok(who.account),
        }
    }

    async fn listed(
        &self,
        org: TenantId,
        project: ProjectId,
    ) -> Result<Vec<SourceLink>, SourceError> {
        self.links
            .of(org, project)
            .await?
            .ok_or(SourceError::NoSuchProject)
    }

    async fn note(
        &self,
        org: TenantId,
        by: AccountId,
        action: Action,
        project: ProjectId,
        detail: Detail,
    ) -> Result<(), SourceError> {
        Ok(self
            .trail
            .record(&AuditEntry {
                org,
                actor: Actor::Account(by),
                action,
                target: Target::project(project),
                detail,
            })
            .await?)
    }
}
