use ferristrace_domain::{
    ApiKey, Clock, IssuedKey, KeyError, KeyExpiry, KeyId, KeyName, KeyRing, KeyScopes, ProjectId,
    SessionToken, TenantId, Whoami,
};

use crate::registry::AccessRepos;
use crate::{Ferristrace, Stack, transactional};

impl<S: Stack> Ferristrace<S>
where
    S::Repos: AccessRepos,
{
    #[transactional(sessions, memberships, api_keys, projects, audit, unavailable = KeyError::StoreUnreachable)]
    pub async fn list_keys(
        &self,
        token: &SessionToken,
        org: TenantId,
    ) -> Result<Vec<ApiKey>, KeyError> {
        KeyRing::new(
            Whoami::new(sessions, memberships),
            api_keys,
            projects,
            audit,
        )
        .list(token, org)
        .await
    }

    #[transactional(sessions, memberships, api_keys, projects, audit, unavailable = KeyError::StoreUnreachable)]
    pub async fn issue_key(
        &self,
        token: &SessionToken,
        org: TenantId,
        project: Option<ProjectId>,
        name: &KeyName,
        scopes: &KeyScopes,
        expires_at_ms: Option<u64>,
    ) -> Result<IssuedKey, KeyError> {
        let expiry = expires_at_ms
            .map(|at| KeyExpiry::after(at, self.clock.now()))
            .transpose()?;
        KeyRing::new(
            Whoami::new(sessions, memberships),
            api_keys,
            projects,
            audit,
        )
        .issue(token, org, project, name, scopes, expiry)
        .await
    }

    #[transactional(sessions, memberships, api_keys, projects, audit, unavailable = KeyError::StoreUnreachable)]
    pub async fn revoke_key(
        &self,
        token: &SessionToken,
        org: TenantId,
        id: KeyId,
    ) -> Result<(), KeyError> {
        KeyRing::new(
            Whoami::new(sessions, memberships),
            api_keys,
            projects,
            audit,
        )
        .revoke(token, org, id)
        .await
    }
}
