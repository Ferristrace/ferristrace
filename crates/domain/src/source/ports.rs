use core::future::Future;

use super::entities::SourceLink;
use super::value_objects::LinkedService;
use crate::catalogue::ProjectId;
use crate::store::StoreError;
use crate::telemetry::TenantId;

pub trait SourceLinks {
    fn of(
        &self,
        org: TenantId,
        project: ProjectId,
    ) -> impl Future<Output = Result<Option<Vec<SourceLink>>, StoreError>> + Send;

    fn put(
        &self,
        org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> impl Future<Output = Result<bool, StoreError>> + Send;

    fn remove(
        &self,
        org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> impl Future<Output = Result<bool, StoreError>> + Send;
}

impl<T: SourceLinks + Sync> SourceLinks for &T {
    fn of(
        &self,
        org: TenantId,
        project: ProjectId,
    ) -> impl Future<Output = Result<Option<Vec<SourceLink>>, StoreError>> + Send {
        (*self).of(org, project)
    }

    fn put(
        &self,
        org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> impl Future<Output = Result<bool, StoreError>> + Send {
        (*self).put(org, project, link)
    }

    fn remove(
        &self,
        org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> impl Future<Output = Result<bool, StoreError>> + Send {
        (*self).remove(org, project, service)
    }
}
