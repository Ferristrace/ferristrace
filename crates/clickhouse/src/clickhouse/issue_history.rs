use std::collections::BTreeMap;

use clickhouse::Row;
use ferristrace_domain::{
    AroundDeploy, Fingerprint, History, IssueHistories, Lookback, ProjectId, Recalled, StoreError,
    TRAFFIC_HOUR_NANOS, TenantId, Window,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::clickhouse::issues::ClickhouseIssues;
use crate::clickhouse::read::{held, nanos, refused, unsigned};

const INTRODUCED: &str = "SELECT \
     toString(project_id) AS project, \
     lower(hex(fingerprint)) AS print, \
     tupleElement(min(introduced), 2) AS version \
   FROM exception_groups \
   WHERE tenant_id = ? \
     AND (project_id, fingerprint) IN ( \
       SELECT toUUID(tupleElement(asked, 1)), toFixedString(unhex(tupleElement(asked, 2)), 16) \
       FROM (SELECT arrayJoin(arrayZip(?, ?)) AS asked)) \
   GROUP BY project_id, fingerprint \
   HAVING version != ''";

const RETURNED: &str = "SELECT \
     toString(seen.project_id) AS project, \
     lower(hex(seen.fingerprint)) AS print, \
     toString(argMin(seen.service_version, seen.time)) AS version \
   FROM span_events AS seen \
   INNER JOIN ( \
     SELECT \
       toUUID(tupleElement(asked, 1)) AS project_id, \
       toFixedString(unhex(tupleElement(asked, 2)), 16) AS fingerprint, \
       fromUnixTimestamp64Nano(tupleElement(asked, 3)) AS resolved_at \
     FROM (SELECT arrayJoin(arrayZip(?, ?, ?)) AS asked)) AS resolved \
   ON seen.project_id = resolved.project_id AND seen.fingerprint = resolved.fingerprint \
   WHERE seen.tenant_id = ? \
     AND seen.name = 'exception' \
     AND seen.time > fromUnixTimestamp64Nano(?) \
     AND seen.time > resolved.resolved_at \
   GROUP BY seen.project_id, seen.fingerprint \
   HAVING version != ''";

const AROUND: &str = "WITH deployed AS ( \
     SELECT project_id, service_name, version, environment, min(first_seen) AS at \
     FROM releases \
     WHERE tenant_id = ? \
     GROUP BY project_id, service_name, version, environment \
     HAVING at >= fromUnixTimestamp64Nano(?) AND at < fromUnixTimestamp64Nano(?) \
     ORDER BY at DESC \
     LIMIT {deploys} BY project_id, service_name) \
   SELECT \
     toString(seen.project_id) AS project, \
     lower(hex(seen.fingerprint)) AS print, \
     deployed.version AS version, \
     toUnixTimestamp64Nano(deployed.at) AS at_nanos, \
     countIf(seen.time < deployed.at) AS before, \
     countIf(seen.time >= deployed.at AND seen.service_version = deployed.version) AS after \
   FROM span_events AS seen \
   INNER JOIN deployed \
   ON seen.project_id = deployed.project_id AND seen.service_name = deployed.service_name \
   WHERE seen.tenant_id = ? \
     AND seen.name = 'exception' \
     AND seen.time >= fromUnixTimestamp64Nano(?) \
     AND seen.time < fromUnixTimestamp64Nano(?) \
     AND (seen.project_id, seen.fingerprint) IN ( \
       SELECT toUUID(tupleElement(asked, 1)), toFixedString(unhex(tupleElement(asked, 2)), 16) \
       FROM (SELECT arrayJoin(arrayZip(?, ?)) AS asked)) \
     AND seen.time >= deployed.at - toIntervalHour(1) \
     AND seen.time < deployed.at + toIntervalHour(1) \
   GROUP BY seen.project_id, seen.fingerprint, deployed.version, deployed.environment, deployed.at \
   HAVING after > 0";

const DEPLOYS_PER_SERVICE: u32 = 20;

#[derive(Debug, Row, Deserialize)]
struct VersionRow {
    project: String,
    print: String,
    version: String,
}

#[derive(Debug, Row, Deserialize)]
struct AroundRow {
    project: String,
    print: String,
    version: String,
    at_nanos: i64,
    before: u64,
    after: u64,
}

type Key = (ProjectId, Fingerprint);

fn key_of(project: &str, print: &str) -> Result<Key, StoreError> {
    Ok((
        ProjectId::new(Uuid::parse_str(project).map_err(|error| held(&error))?),
        Fingerprint::try_from(print).map_err(|error| held(&error))?,
    ))
}

impl ClickhouseIssues {
    async fn introduced(
        &self,
        tenant: TenantId,
        projects: &[String],
        prints: &[String],
    ) -> Result<Vec<VersionRow>, StoreError> {
        self.client()
            .query(INTRODUCED)
            .bind(tenant.as_uuid())
            .bind(projects)
            .bind(prints)
            .fetch_all()
            .await
            .map_err(|error| refused(&error))
    }

    async fn returned(
        &self,
        tenant: TenantId,
        of: &[Lookback],
    ) -> Result<Vec<VersionRow>, StoreError> {
        let mut projects = Vec::new();
        let mut prints = Vec::new();
        let mut moments = Vec::new();
        for asked in of {
            if let Some(after) = asked.returned_after_unix_nanos {
                projects.push(asked.project.to_string());
                prints.push(asked.print.to_string());
                moments.push(nanos(after));
            }
        }
        let Some(earliest) = moments.iter().min().copied() else {
            return Ok(Vec::new());
        };
        self.client()
            .query(RETURNED)
            .bind(projects)
            .bind(prints)
            .bind(moments)
            .bind(tenant.as_uuid())
            .bind(earliest)
            .fetch_all()
            .await
            .map_err(|error| refused(&error))
    }

    async fn around_deploys(
        &self,
        tenant: TenantId,
        projects: &[String],
        prints: &[String],
        window: Window,
    ) -> Result<Vec<AroundRow>, StoreError> {
        let from = window.from_unix_nanos();
        let to = window.to_unix_nanos();
        self.client()
            .query(&AROUND.replace("{deploys}", &DEPLOYS_PER_SERVICE.to_string()))
            .bind(tenant.as_uuid())
            .bind(nanos(from))
            .bind(nanos(to))
            .bind(tenant.as_uuid())
            .bind(nanos(from.saturating_sub(TRAFFIC_HOUR_NANOS)))
            .bind(nanos(to.saturating_add(TRAFFIC_HOUR_NANOS)))
            .bind(projects)
            .bind(prints)
            .fetch_all()
            .await
            .map_err(|error| refused(&error))
    }
}

impl IssueHistories for ClickhouseIssues {
    async fn histories(
        &self,
        tenant: TenantId,
        of: &[Lookback],
        window: Window,
    ) -> Result<Vec<Recalled>, StoreError> {
        let projects: Vec<String> = of.iter().map(|asked| asked.project.to_string()).collect();
        let prints: Vec<String> = of.iter().map(|asked| asked.print.to_string()).collect();
        let mut histories: BTreeMap<Key, History> = BTreeMap::new();
        for row in self.introduced(tenant, &projects, &prints).await? {
            let key = key_of(&row.project, &row.print)?;
            histories.entry(key).or_default().introduced_in = Some(row.version.into());
        }
        for row in self.returned(tenant, of).await? {
            let key = key_of(&row.project, &row.print)?;
            histories.entry(key).or_default().returned_in = Some(row.version.into());
        }
        for row in self
            .around_deploys(tenant, &projects, &prints, window)
            .await?
        {
            let key = key_of(&row.project, &row.print)?;
            histories
                .entry(key)
                .or_default()
                .deploys
                .push(AroundDeploy {
                    version: row.version.into(),
                    at_unix_nanos: unsigned(row.at_nanos),
                    before: row.before,
                    after: row.after,
                });
        }
        Ok(histories
            .into_iter()
            .map(|((project, print), history)| Recalled {
                project,
                print,
                history,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{AROUND, INTRODUCED, RETURNED};

    #[test]
    fn no_query_reads_across_tenants() {
        for query in [INTRODUCED, RETURNED, AROUND] {
            assert!(query.contains("tenant_id = ?"), "{query}");
        }
        assert_eq!(AROUND.matches("tenant_id = ?").count(), 2);
    }

    #[test]
    fn the_first_version_is_read_from_the_kept_groups_never_the_events() {
        assert!(INTRODUCED.contains("FROM exception_groups"));
        assert!(!INTRODUCED.contains("span_events"));
    }
}
