use crate::alerts::DeliveryError;
use crate::organisation::WhoamiError;
use crate::store::StoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BadDevice {
    #[error("a push endpoint must be an https address of a known push service")]
    Endpoint,
    #[error("push keys must be an uncompressed P-256 point and a 16-byte secret")]
    Keys,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PushRefused {
    #[error("the push service no longer knows this device")]
    Gone,
    #[error(transparent)]
    Failed(#[from] DeliveryError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PushError {
    #[error("no live session carries this token")]
    NoSession,
    #[error("a store could not be reached")]
    StoreUnreachable,
}

impl From<WhoamiError> for PushError {
    fn from(error: WhoamiError) -> Self {
        match error {
            WhoamiError::NoSession => Self::NoSession,
            WhoamiError::StoreUnreachable => Self::StoreUnreachable,
        }
    }
}

impl From<StoreError> for PushError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unreachable => Self::StoreUnreachable,
        }
    }
}
