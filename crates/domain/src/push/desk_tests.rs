use uuid::Uuid;

use super::desk::DeviceDesk;
use super::errors::PushError;
use super::ports::Devices;
use super::value_objects::{MAX_DEVICES, PushEndpoint, PushKeys};
use crate::clock::UnixSeconds;
use crate::identity::{AccountId, Email, Session, SessionError, SessionStore};
use crate::organisation::{Membership, Memberships, Whoami, WhoamiError};
use crate::secret::SessionToken;
use crate::testing::OncallLedger;

const TOKEN: &str = "ft_ss_live";
const ACCOUNT: u128 = 9;
const NOW_MS: u64 = 5_000;

fn account(seed: u128) -> AccountId {
    AccountId::new(Uuid::from_u128(seed))
}

fn endpoint(name: &str) -> PushEndpoint {
    PushEndpoint::try_from(format!("https://fcm.googleapis.com/fcm/send/{name}").as_str())
        .expect("an endpoint")
}

fn keys() -> PushKeys {
    PushKeys::new(&[&[4_u8], &[7_u8; 64][..]].concat(), &[9_u8; 16]).expect("keys")
}

fn token(subject: &str) -> SessionToken {
    SessionToken::for_subject(subject)
}

struct OneSession;

impl SessionStore for OneSession {
    async fn resolve(&self, asked: &SessionToken) -> Result<Session, SessionError> {
        if asked.identity().subject.as_str() != TOKEN {
            return Err(SessionError::Unknown);
        }
        Ok(Session {
            account: account(ACCOUNT),
            email: Email::try_from("person@example.com").expect("an address"),
            name: None,
            photo: None,
            org: None,
            expires_at: UnixSeconds::new(0),
        })
    }
}

struct Nowhere;

impl Memberships for Nowhere {
    async fn of(&self, _account: AccountId) -> Result<Vec<Membership>, WhoamiError> {
        Ok(Vec::new())
    }
}

fn desk(ledger: OncallLedger) -> DeviceDesk<OneSession, Nowhere, OncallLedger> {
    DeviceDesk::new(Whoami::new(OneSession, Nowhere), ledger)
}

#[tokio::test]
async fn keeping_a_device_stores_it_for_the_session_account_stamped_now() {
    let ledger = OncallLedger::default();

    desk(ledger.clone())
        .keep(&token(TOKEN), endpoint("phone"), keys(), NOW_MS)
        .await
        .expect("kept");

    let devices = ledger.of(account(ACCOUNT)).await.expect("devices");
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].account, account(ACCOUNT));
    assert_eq!(devices[0].endpoint, endpoint("phone"));
    assert_eq!(devices[0].created_ms, NOW_MS);
}

#[tokio::test]
async fn forgetting_a_device_removes_it() {
    let ledger = OncallLedger::default();
    let desk = desk(ledger.clone());
    desk.keep(&token(TOKEN), endpoint("phone"), keys(), NOW_MS)
        .await
        .expect("kept");

    desk.forget(&token(TOKEN), &endpoint("phone"))
        .await
        .expect("forgotten");

    assert!(
        ledger
            .of(account(ACCOUNT))
            .await
            .expect("devices")
            .is_empty()
    );
}

#[tokio::test]
async fn forgetting_an_unknown_device_is_not_an_error() {
    let desk = desk(OncallLedger::default());

    let forgotten = desk.forget(&token(TOKEN), &endpoint("never")).await;

    assert_eq!(forgotten, Ok(()));
}

#[tokio::test]
async fn an_unknown_session_can_neither_keep_nor_forget() {
    let ledger = OncallLedger::default();
    let desk = desk(ledger.clone());

    let kept = desk
        .keep(&token("ft_ss_dead"), endpoint("phone"), keys(), NOW_MS)
        .await;
    let forgotten = desk.forget(&token("ft_ss_dead"), &endpoint("phone")).await;

    assert_eq!(kept, Err(PushError::NoSession));
    assert_eq!(forgotten, Err(PushError::NoSession));
    assert!(
        ledger
            .of(account(ACCOUNT))
            .await
            .expect("devices")
            .is_empty()
    );
}

#[tokio::test]
async fn the_eleventh_device_of_an_account_drops_the_oldest() {
    let ledger = OncallLedger::default();
    let desk = desk(ledger.clone());

    for index in 0..=MAX_DEVICES {
        desk.keep(
            &token(TOKEN),
            endpoint(&index.to_string()),
            keys(),
            NOW_MS + index as u64,
        )
        .await
        .expect("kept");
    }

    let devices = ledger.of(account(ACCOUNT)).await.expect("devices");
    assert_eq!(devices.len(), MAX_DEVICES);
    assert!(
        devices
            .iter()
            .all(|device| device.endpoint != endpoint("0"))
    );
}
