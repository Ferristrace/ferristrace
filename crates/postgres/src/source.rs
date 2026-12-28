use ferristrace_application::repository;
use ferristrace_domain::{
    BadSourceLink, Forge, LinkedService, ProjectId, Repository, RuntimeRoot, SourceLink,
    SourceLinks, SourceRoot, StoreError, TagPrefix, TenantId,
};
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::unit_of_work::{Postgres, SharedTx};

#[repository(domain = SourceLinks, backend = Postgres<C>, generics = <C: Send + Sync + 'static>)]
#[derive(Debug)]
pub struct PostgresSourceLinks {
    tx: SharedTx,
}

impl PostgresSourceLinks {
    pub fn new<C>(_backend: &Postgres<C>, tx: &SharedTx) -> Self {
        Self { tx: tx.clone() }
    }
}

impl SourceLinks for PostgresSourceLinks {
    async fn of(
        &self,
        org: TenantId,
        project: ProjectId,
    ) -> Result<Option<Vec<SourceLink>>, StoreError> {
        let mut tx = self.tx.lock().await;
        let there = sqlx::query("SELECT 1 AS one FROM projects WHERE org_id = $1 AND id = $2")
            .bind(org.as_uuid())
            .bind(project.as_uuid())
            .fetch_optional(&mut **tx)
            .await
            .map_err(|error| unreachable(&error, "look a project up"))?;
        if there.is_none() {
            return Ok(None);
        }

        let rows = sqlx::query(
            "SELECT service, forge, url, tag_prefix, runtime_root, source_root \
             FROM project_source_links WHERE project_id = $1 \
             ORDER BY service NULLS FIRST",
        )
        .bind(project.as_uuid())
        .fetch_all(&mut **tx)
        .await
        .map_err(|error| unreachable(&error, "read the source links"))?;

        rows.iter()
            .map(read_link)
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
            .map_err(|error| {
                tracing::error!(%error, project = %project, "a stored source link does not read");
                StoreError::Unreachable
            })
    }

    async fn put(
        &self,
        org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> Result<bool, StoreError> {
        let mut tx = self.tx.lock().await;
        sqlx::query(
            "INSERT INTO project_source_links \
               (project_id, service, forge, url, tag_prefix, runtime_root, source_root) \
             SELECT id, $3, $4, $5, $6, $7, $8 FROM projects WHERE org_id = $1 AND id = $2 \
             ON CONFLICT (project_id, (COALESCE(service, ''))) DO UPDATE SET \
               forge = EXCLUDED.forge, url = EXCLUDED.url, tag_prefix = EXCLUDED.tag_prefix, \
               runtime_root = EXCLUDED.runtime_root, source_root = EXCLUDED.source_root",
        )
        .bind(org.as_uuid())
        .bind(project.as_uuid())
        .bind(link.service.as_ref().map(LinkedService::as_str))
        .bind(link.repository.forge().as_str())
        .bind(link.repository.url())
        .bind(link.tag_prefix.as_str())
        .bind(link.runtime_root.as_str())
        .bind(link.source_root.as_str())
        .execute(&mut **tx)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(|error| unreachable(&error, "link a repository"))
    }

    async fn remove(
        &self,
        org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.tx.lock().await;
        sqlx::query(
            "DELETE FROM project_source_links l USING projects p \
             WHERE p.org_id = $1 AND p.id = $2 AND l.project_id = p.id \
               AND l.service IS NOT DISTINCT FROM $3",
        )
        .bind(org.as_uuid())
        .bind(project.as_uuid())
        .bind(service.map(LinkedService::as_str))
        .execute(&mut **tx)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(|error| unreachable(&error, "unlink a repository"))
    }
}

fn read_link(row: &PgRow) -> Result<SourceLink, BadSourceLink> {
    let forge = Forge::try_from(row.get::<&str, _>("forge"))?;
    Ok(SourceLink {
        service: row
            .get::<Option<&str>, _>("service")
            .map(LinkedService::try_from)
            .transpose()?,
        repository: Repository::at(forge, row.get("url"))?,
        tag_prefix: TagPrefix::try_from(row.get::<&str, _>("tag_prefix"))?,
        runtime_root: RuntimeRoot::try_from(row.get::<&str, _>("runtime_root"))?,
        source_root: SourceRoot::try_from(row.get::<&str, _>("source_root"))?,
    })
}

fn unreachable(error: &sqlx::Error, what: &str) -> StoreError {
    tracing::error!(%error, "the control plane refused to {what}");
    StoreError::Unreachable
}
