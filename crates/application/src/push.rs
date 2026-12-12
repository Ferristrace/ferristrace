use ferristrace_domain::{
    Clock, DeviceDesk, PushEndpoint, PushError, PushKeys, Pusher, SessionToken, Whoami,
};

use crate::registry::PushRepos;
use crate::{Ferristrace, Stack, transactional};

const MILLIS_PER_SECOND: u64 = 1_000;

impl<S: Stack> Ferristrace<S> {
    pub fn push_key(&self) -> Option<&str> {
        self.pusher.as_ref().map(Pusher::public_key)
    }
}

impl<S: Stack> Ferristrace<S>
where
    S::Repos: PushRepos,
{
    #[transactional(sessions, memberships, devices, unavailable = PushError::StoreUnreachable)]
    pub async fn keep_device(
        &self,
        token: &SessionToken,
        endpoint: PushEndpoint,
        keys: PushKeys,
    ) -> Result<(), PushError> {
        let now_ms = self.clock.now().get().saturating_mul(MILLIS_PER_SECOND);
        DeviceDesk::new(Whoami::new(sessions, memberships), devices)
            .keep(token, endpoint, keys, now_ms)
            .await
    }

    #[transactional(sessions, memberships, devices, unavailable = PushError::StoreUnreachable)]
    pub async fn forget_device(
        &self,
        token: &SessionToken,
        endpoint: &PushEndpoint,
    ) -> Result<(), PushError> {
        DeviceDesk::new(Whoami::new(sessions, memberships), devices)
            .forget(token, endpoint)
            .await
    }
}
