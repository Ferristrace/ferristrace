use core::fmt;

use super::errors::BadDevice;

pub const MAX_DEVICES: usize = 10;
pub const MAX_ENDPOINT_BYTES: usize = 2_048;
pub const PUSH_SERVICES: [&str; 4] = [
    "fcm.googleapis.com",
    "push.services.mozilla.com",
    "notify.windows.com",
    "push.apple.com",
];
const SCHEME: &str = "https://";
const HTTPS_PORT: &str = "443";
const P256_POINT_BYTES: usize = 65;
const UNCOMPRESSED_POINT: u8 = 0x04;
const AUTH_SECRET_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PushEndpoint {
    url: Box<str>,
    origin_end: usize,
}

impl PushEndpoint {
    pub fn as_str(&self) -> &str {
        &self.url
    }

    pub fn origin(&self) -> &str {
        &self.url[..self.origin_end]
    }
}

impl TryFrom<&str> for PushEndpoint {
    type Error = BadDevice;

    fn try_from(given: &str) -> Result<Self, BadDevice> {
        let url = given.trim();
        if url.len() > MAX_ENDPOINT_BYTES || url.contains(char::is_whitespace) {
            return Err(BadDevice::Endpoint);
        }
        let scheme = url.get(..SCHEME.len()).ok_or(BadDevice::Endpoint)?;
        if !scheme.eq_ignore_ascii_case(SCHEME) {
            return Err(BadDevice::Endpoint);
        }
        let rest = &url[SCHEME.len()..];
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty() || authority.contains(['@', '[', '\\']) {
            return Err(BadDevice::Endpoint);
        }
        let host = match authority.split_once(':') {
            Some((host, HTTPS_PORT)) => host,
            Some(_) => return Err(BadDevice::Endpoint),
            None => authority,
        };
        let host = host.to_ascii_lowercase();
        if !served(&host) {
            return Err(BadDevice::Endpoint);
        }
        let origin_end = SCHEME.len() + host.len();
        Ok(Self {
            url: [SCHEME, &host, &rest[authority.len()..]].concat().into(),
            origin_end,
        })
    }
}

impl fmt::Display for PushEndpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.url)
    }
}

fn served(host: &str) -> bool {
    PUSH_SERVICES.iter().any(|service| {
        host == *service
            || host
                .strip_suffix(service)
                .is_some_and(|label| label.len() > 1 && label.ends_with('.'))
    })
}

#[derive(Clone, PartialEq, Eq)]
pub struct PushKeys {
    p256dh: [u8; P256_POINT_BYTES],
    auth: [u8; AUTH_SECRET_BYTES],
}

impl PushKeys {
    pub fn new(p256dh: &[u8], auth: &[u8]) -> Result<Self, BadDevice> {
        let p256dh: [u8; P256_POINT_BYTES] = p256dh.try_into().map_err(|_| BadDevice::Keys)?;
        let auth: [u8; AUTH_SECRET_BYTES] = auth.try_into().map_err(|_| BadDevice::Keys)?;
        if p256dh[0] != UNCOMPRESSED_POINT {
            return Err(BadDevice::Keys);
        }
        Ok(Self { p256dh, auth })
    }

    pub fn p256dh(&self) -> &[u8; P256_POINT_BYTES] {
        &self.p256dh
    }

    pub fn auth(&self) -> &[u8; AUTH_SECRET_BYTES] {
        &self.auth
    }
}

impl fmt::Debug for PushKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PushKeys { .. }")
    }
}
