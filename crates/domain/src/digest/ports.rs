use core::future::Future;

use super::entities::{Claim, Digest, Reader, Sections};
use crate::alerts::{DeliveryError, Settlement};
use crate::explore::Window;
use crate::identity::Email;
use crate::store::StoreError;
use crate::telemetry::TenantId;

pub trait DigestBook {
    fn readers(&self) -> impl Future<Output = Result<Vec<Reader>, StoreError>> + Send;

    fn claim(
        &self,
        claim: &Claim,
        now_ms: u64,
    ) -> impl Future<Output = Result<Option<u32>, StoreError>> + Send;

    fn settle(
        &self,
        claim: &Claim,
        attempts: u32,
        settlement: &Settlement,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

pub trait DigestSource {
    fn sections(
        &self,
        org: TenantId,
        window: Window,
    ) -> impl Future<Output = Result<Sections, StoreError>> + Send;
}

pub trait DigestMailer {
    fn send_digest(
        &self,
        to: &Email,
        digest: &Digest,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send;
}

impl<T: DigestMailer + Send + Sync> DigestMailer for std::sync::Arc<T> {
    fn send_digest(
        &self,
        to: &Email,
        digest: &Digest,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send {
        self.as_ref().send_digest(to, digest)
    }
}
