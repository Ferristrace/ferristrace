use super::entities::Device;
use super::errors::PushError;
use super::ports::Devices;
use super::value_objects::{PushEndpoint, PushKeys};
use crate::identity::SessionStore;
use crate::organisation::{Memberships, Whoami};
use crate::secret::SessionToken;

#[derive(Debug)]
pub struct DeviceDesk<S, G, D> {
    whoami: Whoami<S, G>,
    devices: D,
}

impl<S, G, D> DeviceDesk<S, G, D>
where
    S: SessionStore,
    G: Memberships,
    D: Devices,
{
    pub fn new(whoami: Whoami<S, G>, devices: D) -> Self {
        Self { whoami, devices }
    }

    pub async fn keep(
        &self,
        token: &SessionToken,
        endpoint: PushEndpoint,
        keys: PushKeys,
        now_ms: u64,
    ) -> Result<(), PushError> {
        let account = self.whoami.of(token).await?.account;
        self.devices
            .keep(&Device {
                account,
                endpoint,
                keys,
                created_ms: now_ms,
            })
            .await?;
        Ok(())
    }

    pub async fn forget(
        &self,
        token: &SessionToken,
        endpoint: &PushEndpoint,
    ) -> Result<(), PushError> {
        let account = self.whoami.of(token).await?.account;
        self.devices.forget(account, endpoint).await?;
        Ok(())
    }
}
