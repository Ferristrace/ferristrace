use core::fmt;

use ferristrace_domain::{Device, PageDispatch, PushRefused, Pusher};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PushSetupError {
    #[error("push.vapid_private_key must be a base64url P-256 private scalar of 32 bytes")]
    Key,
    #[error("push.subject must be a mailto: or https: address")]
    Subject,
}

pub struct VapidKeys {
    pub private_key: String,
    pub public_key: String,
}

impl fmt::Debug for VapidKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VapidKeys")
            .field("public_key", &self.public_key)
            .finish_non_exhaustive()
    }
}

pub struct WebPusher {
    public_key: Box<str>,
}

impl fmt::Debug for WebPusher {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WebPusher")
            .field("public_key", &self.public_key)
            .finish_non_exhaustive()
    }
}

impl WebPusher {
    pub fn new(private_key: &str, subject: &str) -> Result<Self, PushSetupError> {
        let _ = (private_key, subject);
        todo!("WS3")
    }

    pub fn generate() -> VapidKeys {
        todo!("WS3")
    }
}

impl Pusher for WebPusher {
    fn public_key(&self) -> &str {
        &self.public_key
    }

    async fn send_page(&self, to: &Device, dispatch: &PageDispatch) -> Result<(), PushRefused> {
        let _ = (to, dispatch);
        todo!("WS3")
    }
}
