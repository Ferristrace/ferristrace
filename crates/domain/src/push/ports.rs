use core::future::Future;

use super::entities::Device;
use super::errors::PushRefused;
use super::value_objects::PushEndpoint;
use crate::identity::AccountId;
use crate::oncall::PageDispatch;
use crate::store::StoreError;

pub trait Devices {
    fn keep(&self, device: &Device) -> impl Future<Output = Result<(), StoreError>> + Send;

    fn forget(
        &self,
        account: AccountId,
        endpoint: &PushEndpoint,
    ) -> impl Future<Output = Result<bool, StoreError>> + Send;

    fn drop_gone(
        &self,
        endpoint: &PushEndpoint,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;

    fn of(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<Device>, StoreError>> + Send;
}

pub trait Pusher {
    fn public_key(&self) -> &str;

    fn send_page(
        &self,
        to: &Device,
        dispatch: &PageDispatch,
    ) -> impl Future<Output = Result<(), PushRefused>> + Send;
}
