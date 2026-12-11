use ferristrace_application::repository;
use ferristrace_domain::{
    AccountId, Device, Devices, MAX_DEVICES, PushEndpoint, PushKeys, StoreError,
};
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::unit_of_work::{Postgres, SharedTx};

fn unreachable(doing: &'static str) -> impl FnOnce(sqlx::Error) -> StoreError {
    move |error| {
        tracing::error!(%error, "the control plane refused to {doing}");
        StoreError::Unreachable
    }
}

fn refused(what: &str) -> StoreError {
    tracing::error!(what, "a stored device carries a value the domain refuses");
    StoreError::Unreachable
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn unsigned(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

fn read_device(row: &PgRow) -> Result<Device, StoreError> {
    Ok(Device {
        account: AccountId::new(row.get("account_id")),
        endpoint: PushEndpoint::try_from(row.get::<&str, _>("endpoint"))
            .map_err(|_| refused("endpoint"))?,
        keys: PushKeys::new(row.get::<&[u8], _>("p256dh"), row.get::<&[u8], _>("auth"))
            .map_err(|_| refused("keys"))?,
        created_ms: unsigned(row.get("created_ms")),
    })
}

#[repository(domain = Devices, backend = Postgres<C>, generics = <C: Send + Sync + 'static>)]
#[derive(Debug)]
pub struct PostgresDevices {
    tx: SharedTx,
}

impl PostgresDevices {
    pub fn new<C>(_backend: &Postgres<C>, tx: &SharedTx) -> Self {
        Self { tx: tx.clone() }
    }
}

impl Devices for PostgresDevices {
    async fn keep(&self, device: &Device) -> Result<(), StoreError> {
        let mut tx = self.tx.lock().await;
        sqlx::query(
            "INSERT INTO push_devices (endpoint, account_id, p256dh, auth, created_ms) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (endpoint) DO UPDATE SET account_id = EXCLUDED.account_id, \
             p256dh = EXCLUDED.p256dh, auth = EXCLUDED.auth, created_ms = EXCLUDED.created_ms",
        )
        .bind(device.endpoint.as_str())
        .bind(device.account.as_uuid())
        .bind(device.keys.p256dh().as_slice())
        .bind(device.keys.auth().as_slice())
        .bind(signed(device.created_ms))
        .execute(&mut **tx)
        .await
        .map_err(unreachable("keep a device"))?;
        sqlx::query(
            "DELETE FROM push_devices WHERE account_id = $1 AND endpoint NOT IN \
             (SELECT endpoint FROM push_devices WHERE account_id = $1 \
              ORDER BY endpoint = $3 DESC, created_ms DESC, endpoint DESC LIMIT $2)",
        )
        .bind(device.account.as_uuid())
        .bind(i64::try_from(MAX_DEVICES).unwrap_or(i64::MAX))
        .bind(device.endpoint.as_str())
        .execute(&mut **tx)
        .await
        .map_err(unreachable("trim the devices of an account"))?;
        Ok(())
    }

    async fn forget(
        &self,
        account: AccountId,
        endpoint: &PushEndpoint,
    ) -> Result<bool, StoreError> {
        let mut tx = self.tx.lock().await;
        let done = sqlx::query("DELETE FROM push_devices WHERE account_id = $1 AND endpoint = $2")
            .bind(account.as_uuid())
            .bind(endpoint.as_str())
            .execute(&mut **tx)
            .await
            .map_err(unreachable("forget a device"))?;
        Ok(done.rows_affected() == 1)
    }

    async fn drop_gone(&self, endpoint: &PushEndpoint) -> Result<(), StoreError> {
        let mut tx = self.tx.lock().await;
        sqlx::query("DELETE FROM push_devices WHERE endpoint = $1")
            .bind(endpoint.as_str())
            .execute(&mut **tx)
            .await
            .map_err(unreachable("drop a gone device"))?;
        Ok(())
    }

    async fn of(&self, account: AccountId) -> Result<Vec<Device>, StoreError> {
        let mut tx = self.tx.lock().await;
        let rows = sqlx::query(
            "SELECT account_id, endpoint, p256dh, auth, created_ms FROM push_devices \
             WHERE account_id = $1 ORDER BY created_ms, endpoint",
        )
        .bind(account.as_uuid())
        .fetch_all(&mut **tx)
        .await
        .map_err(unreachable("list the devices of an account"))?;
        rows.iter().map(read_device).collect()
    }
}
