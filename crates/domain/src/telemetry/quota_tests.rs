use std::collections::BTreeMap;
use std::sync::Mutex;

use uuid::Uuid;

use super::ports::{QuotaPolicy, UsageMeter, UsageReader};
use super::quota::{Allowance, Allowances, StaticQuota};
use super::value_objects::{Admission, Carried, DecompressedBytes, TenantId};
use crate::catalogue::ProjectId;

#[derive(Debug, Default)]
struct MemoryMeter(Mutex<BTreeMap<TenantId, u64>>);

impl UsageMeter for MemoryMeter {
    fn record_ingest(
        &self,
        tenant: TenantId,
        _project: Option<ProjectId>,
        decompressed: DecompressedBytes,
        _carried: Carried,
    ) -> impl core::future::Future<Output = ()> + Send {
        *self
            .0
            .lock()
            .expect("meter totals")
            .entry(tenant)
            .or_default() += decompressed.get();
        async {}
    }
}

impl UsageReader for MemoryMeter {
    fn used(
        &self,
        tenant: TenantId,
    ) -> impl core::future::Future<Output = DecompressedBytes> + Send {
        let total = self
            .0
            .lock()
            .expect("meter totals")
            .get(&tenant)
            .copied()
            .unwrap_or_default();
        async move { DecompressedBytes::new(total) }
    }
}

fn bytes(count: u64) -> DecompressedBytes {
    DecompressedBytes::new(count)
}

#[tokio::test]
async fn a_tenant_without_an_allowance_is_never_capped() {
    let tenant = TenantId::new(Uuid::from_u128(1));
    let quota = StaticQuota::unlimited(MemoryMeter::default());

    assert_eq!(
        quota.admit(tenant, bytes(u64::MAX)).await,
        Admission::Within
    );
}

#[tokio::test]
async fn a_hard_cap_refuses_the_payload_that_crosses_it() {
    let tenant = TenantId::new(Uuid::from_u128(2));
    let meter = MemoryMeter::default();
    meter
        .record_ingest(tenant, None, bytes(900), Carried::spans(900))
        .await;
    let quota = StaticQuota::new(&meter, [(tenant, Allowance::Capped(bytes(1000)))]);

    assert_eq!(quota.admit(tenant, bytes(50)).await, Admission::Within);
    assert_eq!(
        quota.admit(tenant, bytes(500)).await,
        Admission::Capped {
            allowance: bytes(1000)
        }
    );
}

#[tokio::test]
async fn an_overage_plan_reports_how_far_past_the_limit_it_goes() {
    let tenant = TenantId::new(Uuid::from_u128(3));
    let meter = MemoryMeter::default();
    meter
        .record_ingest(tenant, None, bytes(900), Carried::spans(900))
        .await;
    let quota = StaticQuota::new(&meter, [(tenant, Allowance::Overage(bytes(1000)))]);

    assert_eq!(
        quota.admit(tenant, bytes(500)).await,
        Admission::Overage {
            over_by: bytes(400)
        }
    );
}

#[tokio::test]
async fn a_replaced_allowance_is_visible_without_a_restart() {
    let tenant = TenantId::new(Uuid::from_u128(6));
    let quota = StaticQuota::new(
        MemoryMeter::default(),
        [(tenant, Allowance::Capped(bytes(100)))],
    );

    assert_eq!(
        quota.admit(tenant, bytes(200)).await,
        Admission::Capped {
            allowance: bytes(100)
        }
    );

    quota
        .allowances()
        .replace([(tenant, Allowance::Capped(bytes(1000)))]);

    assert_eq!(quota.admit(tenant, bytes(200)).await, Admission::Within);
}

#[tokio::test]
async fn two_identical_refreshes_leave_the_decision_unchanged() {
    let tenant = TenantId::new(Uuid::from_u128(7));
    let quota = StaticQuota::new(
        MemoryMeter::default(),
        [(tenant, Allowance::Capped(bytes(100)))],
    );
    let handle = quota.allowances();

    handle.replace([(tenant, Allowance::Capped(bytes(100)))]);
    handle.replace([(tenant, Allowance::Capped(bytes(100)))]);

    assert_eq!(
        quota.admit(tenant, bytes(200)).await,
        Admission::Capped {
            allowance: bytes(100)
        }
    );
}

#[tokio::test]
async fn one_tenant_allowance_does_not_bind_another() {
    let capped = TenantId::new(Uuid::from_u128(4));
    let free = TenantId::new(Uuid::from_u128(5));
    let quota = StaticQuota::new(
        MemoryMeter::default(),
        [(capped, Allowance::Capped(bytes(1)))],
    );

    assert_eq!(
        quota.admit(capped, bytes(2)).await,
        Admission::Capped {
            allowance: bytes(1)
        }
    );
    assert_eq!(quota.admit(free, bytes(u64::MAX)).await, Admission::Within);
}

#[test]
fn an_unlimited_allowance_has_no_percentage_used() {
    assert_eq!(Allowance::Unlimited.percent_used(bytes(80)), None);
}

#[test]
fn a_capped_allowance_reports_the_share_used() {
    assert_eq!(
        Allowance::Capped(bytes(100)).percent_used(bytes(80)),
        Some(80.0)
    );
}

#[test]
fn an_overage_allowance_reports_more_than_100_past_its_limit() {
    assert_eq!(
        Allowance::Overage(bytes(100)).percent_used(bytes(150)),
        Some(150.0)
    );
}

#[test]
fn an_allowance_of_zero_is_always_fully_used() {
    assert_eq!(
        Allowance::Capped(bytes(0)).percent_used(bytes(0)),
        Some(100.0)
    );
    assert_eq!(
        Allowance::Overage(bytes(0)).percent_used(bytes(5)),
        Some(100.0)
    );
}

#[tokio::test]
async fn a_quota_sharing_the_allowances_sees_what_is_replaced_through_the_handle() {
    let tenant = TenantId::new(Uuid::from_u128(8));
    let allowances = Allowances::new([(tenant, Allowance::Capped(bytes(100)))]);
    let quota = StaticQuota::sharing(MemoryMeter::default(), allowances.clone());

    assert_eq!(
        quota.admit(tenant, bytes(200)).await,
        Admission::Capped {
            allowance: bytes(100)
        }
    );
    assert_eq!(allowances.of(tenant), Some(Allowance::Capped(bytes(100))));

    allowances.replace([(tenant, Allowance::Capped(bytes(1000)))]);

    assert_eq!(quota.admit(tenant, bytes(200)).await, Admission::Within);
    assert_eq!(allowances.of(tenant), Some(Allowance::Capped(bytes(1000))));
    assert_eq!(
        quota.allowances().of(tenant),
        Some(Allowance::Capped(bytes(1000)))
    );
}
