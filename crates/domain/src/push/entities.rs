use super::value_objects::{PushEndpoint, PushKeys};
use crate::identity::AccountId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub account: AccountId,
    pub endpoint: PushEndpoint,
    pub keys: PushKeys,
    pub created_ms: u64,
}
