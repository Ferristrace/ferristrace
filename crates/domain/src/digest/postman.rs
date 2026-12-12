use jiff::Timestamp;
use jiff::civil::{Date, Weekday};
use jiff::tz::{TimeZone, TimeZoneDatabase};

use super::entities::{Claim, Digest, Mailed, Reader};
use super::ports::{DigestBook, DigestMailer, DigestSource};
use crate::alerts::{AlertDuty, DRAIN_BATCH, DeliveryError, Duty, Settlement, settlement_after};
use crate::clock::UnixSeconds;
use crate::explore::Window;
use crate::store::StoreError;

pub const DIGEST_TICK_SECS: u64 = 60;
pub const DIGEST_HOUR: i8 = 9;
pub const DIGEST_WINDOW_DAYS: u64 = 7;
pub const DIGEST_TOP: usize = 5;

const MILLIS_PER_SECOND: u64 = 1_000;
const NANOS_PER_MILLI: u64 = 1_000_000;
const SECONDS_PER_DAY: u64 = 86_400;

pub fn due_week(timezone: Option<&str>, now: UnixSeconds) -> Option<Date> {
    let zone = timezone
        .and_then(|name| TimeZoneDatabase::bundled().get(name).ok())
        .unwrap_or(TimeZone::UTC);
    let instant = Timestamp::from_second(i64::try_from(now.get()).ok()?).ok()?;
    let local = zone.to_datetime(instant);
    (local.weekday() == Weekday::Monday && local.hour() >= DIGEST_HOUR).then(|| local.date())
}

#[derive(Debug)]
pub struct Postman<'a, B, D, S, M> {
    book: B,
    duty: D,
    source: &'a S,
    mailer: &'a M,
}

impl<'a, B, D, S, M> Postman<'a, B, D, S, M>
where
    B: DigestBook,
    D: AlertDuty,
    S: DigestSource + Sync,
    M: DigestMailer + Sync,
{
    pub fn new(book: B, duty: D, source: &'a S, mailer: &'a M) -> Self {
        Self {
            book,
            duty,
            source,
            mailer,
        }
    }

    pub async fn tick(&self, now: UnixSeconds) -> Result<Mailed, StoreError> {
        if !self
            .duty
            .lead(Duty::Digest, now.get() / DIGEST_TICK_SECS)
            .await?
        {
            return Ok(Mailed::Skipped);
        }
        let now_ms = now.get().saturating_mul(MILLIS_PER_SECOND);
        let (mut sent, mut retried, mut abandoned) = (0, 0, 0);
        let mut taken = 0;
        for reader in self.book.readers().await? {
            if taken >= DRAIN_BATCH {
                break;
            }
            let Some(week) = due_week(reader.timezone.as_deref(), now) else {
                continue;
            };
            let claim = Claim {
                account: reader.account,
                org: reader.org,
                week,
            };
            let Some(previous) = self.book.claim(&claim, now_ms).await? else {
                continue;
            };
            taken += 1;
            let attempts = previous + 1;
            let settlement = match self.deliver(&reader, now_ms).await {
                Ok(()) => Settlement::Sent,
                Err(error) => settlement_after(attempts, now_ms, &error),
            };
            match settlement {
                Settlement::Sent => sent += 1,
                Settlement::Retry { .. } => retried += 1,
                Settlement::Abandoned { .. } => abandoned += 1,
            }
            self.book.settle(&claim, attempts, &settlement).await?;
        }
        Ok(Mailed::Worked {
            sent,
            retried,
            abandoned,
        })
    }

    async fn deliver(&self, reader: &Reader, now_ms: u64) -> Result<(), DeliveryError> {
        let from_ms =
            now_ms.saturating_sub(DIGEST_WINDOW_DAYS * SECONDS_PER_DAY * MILLIS_PER_SECOND);
        let window = Window::new(
            from_ms.saturating_mul(NANOS_PER_MILLI),
            now_ms.saturating_mul(NANOS_PER_MILLI),
        )
        .map_err(|_| DeliveryError::new("the digest window is empty"))?;
        let sections = self
            .source
            .sections(reader.org, window)
            .await
            .map_err(|_| DeliveryError::new("the digest could not be read"))?;
        let digest = Digest {
            org_name: reader.org_name.clone(),
            from_ms,
            to_ms: now_ms,
            sections,
        };
        self.mailer.send_digest(&reader.email, &digest).await
    }
}
