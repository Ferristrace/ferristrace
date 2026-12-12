use std::sync::Mutex;

use jiff::Timestamp;
use jiff::civil::date;
use uuid::Uuid;

use super::entities::{Claim, Digest, Mailed, Reader, Section, Sections, Usage};
use super::ports::{DigestBook, DigestMailer, DigestSource};
use super::postman::{Postman, due_week};
use crate::alerts::{DRAIN_BATCH, DeliveryError, RETRY_AFTER_SECS, Settlement};
use crate::clock::UnixSeconds;
use crate::explore::Window;
use crate::identity::{AccountId, Email};
use crate::store::StoreError;
use crate::telemetry::TenantId;
use crate::testing::AlertLedger;

const WEEK_MS: u64 = 7 * 86_400 * 1_000;

fn at(instant: &str) -> UnixSeconds {
    let seconds = instant
        .parse::<Timestamp>()
        .expect("an instant")
        .as_second();
    UnixSeconds::new(u64::try_from(seconds).expect("after the epoch"))
}

fn reader(n: u128, timezone: Option<&str>) -> Reader {
    Reader {
        account: AccountId::new(Uuid::from_u128(n)),
        email: Email::try_from(format!("reader{n}@example.com").as_str()).expect("an address"),
        org: TenantId::new(Uuid::from_u128(1_000)),
        org_name: "Acme".into(),
        timezone: timezone.map(Into::into),
    }
}

#[derive(Debug, Default)]
struct Book {
    readers: Vec<Reader>,
    kept: Mutex<Vec<(Claim, u32, Option<u64>)>>,
}

impl Book {
    fn of(readers: Vec<Reader>) -> Self {
        Self {
            readers,
            kept: Mutex::default(),
        }
    }

    fn kept(&self) -> Vec<(Claim, u32, Option<u64>)> {
        self.kept.lock().expect("the book lock").clone()
    }
}

impl DigestBook for &Book {
    async fn readers(&self) -> Result<Vec<Reader>, StoreError> {
        Ok(self.readers.clone())
    }

    async fn claim(&self, claim: &Claim, now_ms: u64) -> Result<Option<u32>, StoreError> {
        let mut kept = self.kept.lock().expect("the book lock");
        match kept.iter().find(|(kept, ..)| kept == claim) {
            None => {
                kept.push((*claim, 0, Some(now_ms)));
                Ok(Some(0))
            }
            Some((_, attempts, Some(due))) if *due <= now_ms => Ok(Some(*attempts)),
            Some(_) => Ok(None),
        }
    }

    async fn settle(
        &self,
        claim: &Claim,
        attempts: u32,
        settlement: &Settlement,
    ) -> Result<(), StoreError> {
        let mut kept = self.kept.lock().expect("the book lock");
        let entry = kept
            .iter_mut()
            .find(|(kept, ..)| kept == claim)
            .expect("a claimed digest");
        entry.1 = attempts;
        entry.2 = match settlement {
            Settlement::Retry { next_at_ms, .. } => Some(*next_at_ms),
            Settlement::Sent | Settlement::Abandoned { .. } => None,
        };
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Source {
    broken: bool,
    asked: Mutex<Vec<Window>>,
}

impl DigestSource for Source {
    async fn sections(&self, _org: TenantId, window: Window) -> Result<Sections, StoreError> {
        self.asked.lock().expect("the source lock").push(window);
        if self.broken {
            return Err(StoreError::Unreachable);
        }
        Ok(Sections {
            errors: Section::Ready(Vec::new()),
            slowest: Section::Unavailable,
            usage: Usage {
                used_bytes: 42,
                included_bytes: None,
            },
        })
    }
}

#[derive(Debug, Default)]
struct Mailbox {
    failures: Mutex<u32>,
    sent: Mutex<Vec<(Email, Digest)>>,
}

impl Mailbox {
    fn failing(times: u32) -> Self {
        Self {
            failures: Mutex::new(times),
            sent: Mutex::default(),
        }
    }

    fn sent(&self) -> Vec<(Email, Digest)> {
        self.sent.lock().expect("the mailbox lock").clone()
    }
}

impl DigestMailer for Mailbox {
    async fn send_digest(&self, to: &Email, digest: &Digest) -> Result<(), DeliveryError> {
        {
            let mut failures = self.failures.lock().expect("the mailbox lock");
            if *failures > 0 {
                *failures -= 1;
                return Err(DeliveryError::new("the relay refused"));
            }
        }
        self.sent
            .lock()
            .expect("the mailbox lock")
            .push((to.clone(), digest.clone()));
        Ok(())
    }
}

#[test]
fn a_digest_is_due_from_nine_on_the_local_monday_until_the_day_ends() {
    let paris = Some("Europe/Paris");
    assert_eq!(due_week(paris, at("2026-12-14T07:59:59Z")), None);
    assert_eq!(
        due_week(paris, at("2026-12-14T08:00:00Z")),
        Some(date(2026, 12, 14))
    );
    assert_eq!(
        due_week(paris, at("2026-12-14T22:59:59Z")),
        Some(date(2026, 12, 14))
    );
    assert_eq!(due_week(paris, at("2026-12-14T23:00:00Z")), None);
    assert_eq!(due_week(paris, at("2026-12-15T08:00:00Z")), None);

    let new_york = Some("America/New_York");
    assert_eq!(due_week(new_york, at("2026-12-14T13:59:59Z")), None);
    assert_eq!(
        due_week(new_york, at("2026-12-14T14:00:00Z")),
        Some(date(2026, 12, 14))
    );
}

#[test]
fn no_timezone_or_an_unknown_one_reads_as_utc() {
    for timezone in [None, Some("Mars/Olympus_Mons")] {
        assert_eq!(due_week(timezone, at("2026-12-14T08:59:59Z")), None);
        assert_eq!(
            due_week(timezone, at("2026-12-14T09:00:00Z")),
            Some(date(2026, 12, 14))
        );
    }
}

#[tokio::test]
async fn a_reader_gets_one_digest_on_monday_covering_the_last_seven_days() {
    let book = Book::of(vec![reader(1, Some("Europe/Paris"))]);
    let (duty, source, mailbox) = (
        AlertLedger::default(),
        Source::default(),
        Mailbox::default(),
    );

    let sunday = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-13T08:00:00Z"))
        .await;
    let monday = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T08:00:00Z"))
        .await;
    let later = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T10:00:00Z"))
        .await;

    let nothing = Mailed::Worked {
        sent: 0,
        retried: 0,
        abandoned: 0,
    };
    assert_eq!(sunday, Ok(nothing));
    assert_eq!(
        monday,
        Ok(Mailed::Worked {
            sent: 1,
            retried: 0,
            abandoned: 0
        })
    );
    assert_eq!(later, Ok(nothing));
    let sent = mailbox.sent();
    assert_eq!(sent.len(), 1);
    let (to, digest) = &sent[0];
    assert_eq!(to.as_str(), "reader1@example.com");
    assert_eq!(&*digest.org_name, "Acme");
    let to_ms = at("2026-12-14T08:00:00Z").get() * 1_000;
    assert_eq!((digest.from_ms, digest.to_ms), (to_ms - WEEK_MS, to_ms));
    let asked = source.asked.lock().expect("the source lock").clone();
    assert_eq!(
        asked
            .iter()
            .map(|window| (window.from_unix_nanos(), window.to_unix_nanos()))
            .collect::<Vec<_>>(),
        vec![((to_ms - WEEK_MS) * 1_000_000, to_ms * 1_000_000)]
    );
    assert_eq!(book.kept()[0].0.week, date(2026, 12, 14));
}

#[tokio::test]
async fn a_minute_another_replica_led_sends_nothing() {
    let book = Book::of(vec![reader(1, None)]);
    let (duty, source, mailbox) = (
        AlertLedger::default(),
        Source::default(),
        Mailbox::default(),
    );
    duty.hold_the_lock(true);

    let ticked = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T09:00:00Z"))
        .await;

    assert_eq!(ticked, Ok(Mailed::Skipped));
    assert!(mailbox.sent().is_empty());
}

#[tokio::test]
async fn a_refused_send_is_retried_after_the_alert_backoff() {
    let book = Book::of(vec![reader(1, None)]);
    let (duty, source, mailbox) = (
        AlertLedger::default(),
        Source::default(),
        Mailbox::failing(1),
    );
    let first = at("2026-12-14T09:00:30Z");

    let refused = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(first)
        .await;
    let early = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(UnixSeconds::new(first.get() + RETRY_AFTER_SECS[0] - 1))
        .await;
    let retried = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(UnixSeconds::new(first.get() + RETRY_AFTER_SECS[0] + 60))
        .await;

    assert_eq!(
        refused,
        Ok(Mailed::Worked {
            sent: 0,
            retried: 1,
            abandoned: 0
        })
    );
    assert_eq!(
        early,
        Ok(Mailed::Worked {
            sent: 0,
            retried: 0,
            abandoned: 0
        })
    );
    assert_eq!(
        retried,
        Ok(Mailed::Worked {
            sent: 1,
            retried: 0,
            abandoned: 0
        })
    );
    assert_eq!(book.kept()[0].1, 2);
    assert_eq!(mailbox.sent().len(), 1);
}

#[tokio::test]
async fn an_unreadable_week_is_retried_and_never_mailed_half_empty() {
    let book = Book::of(vec![reader(1, None)]);
    let duty = AlertLedger::default();
    let source = Source {
        broken: true,
        ..Source::default()
    };
    let mailbox = Mailbox::default();

    let ticked = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T09:00:00Z"))
        .await;

    assert_eq!(
        ticked,
        Ok(Mailed::Worked {
            sent: 0,
            retried: 1,
            abandoned: 0
        })
    );
    assert!(mailbox.sent().is_empty());
}

#[tokio::test]
async fn a_retry_still_pending_when_monday_ends_is_dropped() {
    let book = Book::of(vec![reader(1, None)]);
    let (duty, source, mailbox) = (
        AlertLedger::default(),
        Source::default(),
        Mailbox::failing(1),
    );

    Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T23:59:30Z"))
        .await
        .expect("a tick");
    let tuesday = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-15T00:01:00Z"))
        .await;

    assert_eq!(
        tuesday,
        Ok(Mailed::Worked {
            sent: 0,
            retried: 0,
            abandoned: 0
        })
    );
    assert!(mailbox.sent().is_empty());
}

#[tokio::test]
async fn a_tick_mails_at_most_one_batch_and_the_next_tick_the_rest() {
    let batch = u128::from(DRAIN_BATCH);
    let book = Book::of((0..=batch).map(|n| reader(n, None)).collect());
    let (duty, source, mailbox) = (
        AlertLedger::default(),
        Source::default(),
        Mailbox::default(),
    );

    let first = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T09:00:00Z"))
        .await;
    let second = Postman::new(&book, duty.clone(), &source, &mailbox)
        .tick(at("2026-12-14T09:01:00Z"))
        .await;

    let sent = |sent| {
        Ok(Mailed::Worked {
            sent,
            retried: 0,
            abandoned: 0,
        })
    };
    assert_eq!(first, sent(50));
    assert_eq!(second, sent(1));
    assert_eq!(mailbox.sent().len(), 51);
}
