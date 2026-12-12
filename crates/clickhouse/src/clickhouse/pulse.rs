use clickhouse::Row;
use ferristrace_domain::{ProjectId, ServicePulse, StoreError, TenantId, Window};
use serde::Deserialize;

use crate::clickhouse::read::{ClickhouseReader, nanos, refused, uuid_of};

const COUNT: &str = "(SELECT count() FROM {table} \
   WHERE tenant_id = ? \
     AND {time} >= fromUnixTimestamp64Nano(?) \
     AND {time} < fromUnixTimestamp64Nano(?) \
     AND (? = 0 OR project_id = ?) \
     AND service_name = ?)";

const SOURCES: [(&str, &str); 4] = [
    ("spans FINAL", "start_time"),
    ("logs", "time"),
    ("metric_points", "time"),
    ("metric_histograms", "time"),
];

#[derive(Debug, Row, Deserialize)]
struct HeardRow {
    total: u64,
}

fn sql() -> String {
    let counts: Vec<String> = SOURCES
        .iter()
        .map(|(table, time)| COUNT.replace("{table}", table).replace("{time}", time))
        .collect();
    format!(
        "SELECT toUInt64(ifNull({}, 0)) AS total",
        counts.join(" + ")
    )
}

impl ServicePulse for ClickhouseReader {
    async fn heard(
        &self,
        org: TenantId,
        project: Option<ProjectId>,
        service: &str,
        window: Window,
    ) -> Result<u64, StoreError> {
        let mut query = self.client().query(&sql());
        for _ in SOURCES {
            query = query
                .bind(org.as_uuid())
                .bind(nanos(window.from_unix_nanos()))
                .bind(nanos(window.to_unix_nanos()))
                .bind(u8::from(project.is_some()))
                .bind(uuid_of(project))
                .bind(service);
        }
        let heard: HeardRow = query.fetch_one().await.map_err(|error| refused(&error))?;
        Ok(heard.total)
    }
}
