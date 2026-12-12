use clickhouse::Row;
use ferristrace_domain::{
    Counted, Fingerprint, NewIssues, ProjectId, StoreError, TenantId, Window,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::clickhouse::issues::ClickhouseIssues;
use crate::clickhouse::read::{held, nanos, refused, unsigned, uuid_of};

const FRESH: &str = "SELECT \
     toString(project_id) AS project_id, \
     lower(hex(fingerprint)) AS fingerprint, \
     anyLast(exception_type) AS kind, \
     anyLast(message) AS text, \
     anyLast(service_name) AS service, \
     toUnixTimestamp64Nano(min(first_seen)) AS earliest \
   FROM exception_groups \
   WHERE tenant_id = ? \
     AND (? = 0 OR project_id = ?) \
   GROUP BY project_id, fingerprint \
   HAVING min(first_seen) >= fromUnixTimestamp64Nano(?) \
     AND min(first_seen) < fromUnixTimestamp64Nano(?) \
     AND (? = '' OR anyLast(service_name) = ?) \
   ORDER BY earliest, fingerprint";

#[derive(Debug, Row, Deserialize)]
struct FreshRow {
    project_id: String,
    fingerprint: String,
    kind: String,
    text: String,
    service: String,
    earliest: i64,
}

impl NewIssues for ClickhouseIssues {
    async fn first_seen(
        &self,
        tenant: TenantId,
        project: Option<ProjectId>,
        service: Option<&str>,
        window: Window,
    ) -> Result<Vec<Counted>, StoreError> {
        let service = service.unwrap_or_default();
        let rows: Vec<FreshRow> = self
            .client()
            .query(FRESH)
            .bind(tenant.as_uuid())
            .bind(u8::from(project.is_some()))
            .bind(uuid_of(project))
            .bind(nanos(window.from_unix_nanos()))
            .bind(nanos(window.to_unix_nanos()))
            .bind(service)
            .bind(service)
            .fetch_all()
            .await
            .map_err(|error| refused(&error))?;

        rows.into_iter().map(read_fresh).collect()
    }
}

fn read_fresh(row: FreshRow) -> Result<Counted, StoreError> {
    let earliest = unsigned(row.earliest);
    Ok(Counted {
        project: ProjectId::new(Uuid::parse_str(&row.project_id).map_err(|error| held(&error))?),
        print: Fingerprint::try_from(row.fingerprint.as_str()).map_err(|error| held(&error))?,
        exception_type: row.kind.into(),
        message: row.text.into(),
        service: row.service.into(),
        count: 0,
        first_seen_unix_nanos: earliest,
        last_seen_unix_nanos: earliest,
    })
}

#[cfg(test)]
mod tests {
    use super::FRESH;

    #[test]
    fn the_query_reads_one_tenant_and_the_kept_groups_never_the_events() {
        assert!(FRESH.contains("FROM exception_groups"));
        assert!(FRESH.contains("WHERE tenant_id = ?"));
        assert!(!FRESH.contains("span_events"));
    }

    #[test]
    fn the_window_applies_to_the_earliest_sighting_of_each_group() {
        assert!(FRESH.contains("GROUP BY project_id, fingerprint"));
        assert!(FRESH.contains("HAVING min(first_seen) >= "));
        assert!(FRESH.contains("AND min(first_seen) < "));
    }
}
