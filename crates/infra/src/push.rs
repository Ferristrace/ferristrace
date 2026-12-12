use core::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ferristrace_domain::{
    DeliveryError, Device, ESCALATE_AFTER_SECS, PageDispatch, PageSource, PushRefused, Pusher,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use p256::SecretKey;
use p256::elliptic_curve::Generate;
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::pkcs8::EncodePrivateKey;
use serde::Serialize;

const PUSH_TIMEOUT: Duration = Duration::from_secs(5);
const VAPID_LIFETIME_SECS: u64 = 12 * 60 * 60;
const HEADLINE_CHARS: usize = 200;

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

#[derive(Serialize)]
struct Claims<'a> {
    aud: &'a str,
    exp: u64,
    sub: &'a str,
}

#[derive(Debug)]
struct PushRequest {
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

fn payload(dispatch: &PageDispatch) -> Vec<u8> {
    let body = if dispatch.step == 0 {
        "Paged. Tap to open.".to_owned()
    } else {
        format!("Escalated (step {}). Tap to open.", dispatch.step)
    };
    let path = match dispatch.source {
        PageSource::Incident(incident) => format!("/incidents/{incident}"),
        PageSource::Alert { rule, .. } => format!("/alerts?rule={rule}"),
    };
    let title: String = dispatch.headline.chars().take(HEADLINE_CHARS).collect();
    serde_json::json!({
        "title": title,
        "body": body,
        "path": path,
        "tag": format!("page-{}", dispatch.page),
        "ack": dispatch.ack.as_deref(),
    })
    .to_string()
    .into_bytes()
}

fn outcome(status: u16) -> Result<(), PushRefused> {
    match status {
        200..=299 => Ok(()),
        404 | 410 => Err(PushRefused::Gone),
        other => Err(failed(&format!("the push service answered {other}"))),
    }
}

fn failed(reason: &str) -> PushRefused {
    PushRefused::Failed(DeliveryError::new(reason))
}

fn encoded_public(secret: &SecretKey) -> String {
    URL_SAFE_NO_PAD.encode(secret.public_key().to_sec1_point(false).as_bytes())
}

pub struct WebPusher {
    secret: SecretKey,
    subject: Box<str>,
    public_key: Box<str>,
    client: reqwest::Client,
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
        if !(subject.starts_with("mailto:") || subject.starts_with("https://")) {
            return Err(PushSetupError::Subject);
        }
        let scalar = URL_SAFE_NO_PAD
            .decode(private_key.trim().trim_end_matches('='))
            .map_err(|_| PushSetupError::Key)?;
        if scalar.len() != 32 {
            return Err(PushSetupError::Key);
        }
        let secret = SecretKey::from_slice(&scalar).map_err(|_| PushSetupError::Key)?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(PUSH_TIMEOUT)
            .build()
            .map_err(|_| PushSetupError::Key)?;
        Ok(Self {
            public_key: encoded_public(&secret).into(),
            secret,
            subject: subject.into(),
            client,
        })
    }

    pub fn generate() -> VapidKeys {
        let secret = SecretKey::generate();
        VapidKeys {
            private_key: URL_SAFE_NO_PAD.encode(secret.to_bytes()),
            public_key: encoded_public(&secret),
        }
    }

    fn vapid(&self, audience: &str, now_secs: u64) -> Result<String, PushRefused> {
        let der = self
            .secret
            .to_pkcs8_der()
            .map_err(|_| failed("the VAPID key could not be encoded"))?;
        let token = jsonwebtoken::encode(
            &Header::new(Algorithm::ES256),
            &Claims {
                aud: audience,
                exp: now_secs + VAPID_LIFETIME_SECS,
                sub: &self.subject,
            },
            &EncodingKey::from_ec_der(der.as_bytes()),
        )
        .map_err(|_| failed("the VAPID token could not be signed"))?;
        Ok(format!("vapid t={token}, k={}", self.public_key))
    }

    fn request(
        &self,
        device: &Device,
        dispatch: &PageDispatch,
        now_secs: u64,
    ) -> Result<PushRequest, PushRefused> {
        let device_key = p256::PublicKey::from_sec1_bytes(device.keys.p256dh())
            .map_err(|_| PushRefused::Gone)?;
        let body = web_push_native::encrypt(payload(dispatch), &device_key, device.keys.auth())
            .map_err(|_| failed("the page could not be encrypted"))?;
        let authorization = self.vapid(device.endpoint.origin(), now_secs)?;
        Ok(PushRequest {
            headers: vec![
                ("authorization", authorization),
                ("ttl", ESCALATE_AFTER_SECS.to_string()),
                ("urgency", "high".to_owned()),
                ("content-encoding", "aes128gcm".to_owned()),
                ("content-type", "application/octet-stream".to_owned()),
            ],
            body,
        })
    }
}

impl Pusher for WebPusher {
    fn public_key(&self) -> &str {
        &self.public_key
    }

    async fn send_page(&self, to: &Device, dispatch: &PageDispatch) -> Result<(), PushRefused> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let request = self.request(to, dispatch, now)?;
        let mut call = self.client.post(to.endpoint.as_str());
        for (name, value) in request.headers {
            call = call.header(name, value);
        }
        match call.body(request.body).send().await {
            Ok(answer) => outcome(answer.status().as_u16()),
            Err(error) => {
                tracing::warn!(
                    origin = to.endpoint.origin(),
                    timeout = error.is_timeout(),
                    "the push service could not be reached"
                );
                Err(failed("the push service could not be reached"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use ferristrace_domain::{
        AccountId, Device, EventId, IncidentId, PageDispatch, PageId, PageSource, PushEndpoint,
        PushKeys, PushRefused, Pusher, RuleId, TenantId,
    };
    use jsonwebtoken::{Algorithm, DecodingKey, Validation};
    use p256::SecretKey;
    use p256::elliptic_curve::Generate;
    use p256::elliptic_curve::sec1::ToSec1Point;
    use serde_json::Value;
    use uuid::Uuid;

    use super::{PushSetupError, WebPusher, outcome, payload};

    const SUBJECT: &str = "mailto:ops@example.com";
    const ENDPOINT: &str = "https://fcm.googleapis.com/fcm/send/secret-token";

    fn pusher() -> WebPusher {
        let keys = WebPusher::generate();
        WebPusher::new(&keys.private_key, SUBJECT).expect("generated keys are valid")
    }

    fn device() -> (Device, SecretKey, [u8; 16]) {
        let secret = SecretKey::generate();
        let auth: [u8; 16] = rand::random();
        let point = secret.public_key().to_sec1_point(false);
        let device = Device {
            account: AccountId::new(Uuid::from_u128(3)),
            endpoint: PushEndpoint::try_from(ENDPOINT).expect("a known push service"),
            keys: PushKeys::new(point.as_bytes(), &auth).expect("a valid point"),
            created_ms: 0,
        };
        (device, secret, auth)
    }

    fn incident(headline: &str, step: u32, ack: Option<&str>) -> PageDispatch {
        PageDispatch {
            page: PageId::new(Uuid::from_u128(5)),
            org: TenantId::new(Uuid::from_u128(1)),
            source: PageSource::Incident(IncidentId::new(Uuid::from_u128(9))),
            headline: headline.into(),
            step,
            at_ms: 1,
            ack: ack.map(Into::into),
            runbook: None,
        }
    }

    fn json(dispatch: &PageDispatch) -> Value {
        serde_json::from_slice(&payload(dispatch)).expect("the payload is JSON")
    }

    fn header<'a>(headers: &'a [(&'static str, String)], name: &str) -> &'a str {
        headers
            .iter()
            .find(|(candidate, _)| *candidate == name)
            .map(|(_, value)| value.as_str())
            .expect("the header is set")
    }

    #[test]
    fn the_body_decrypts_to_the_payload_and_the_headers_and_token_hold() {
        let pusher = pusher();
        let (device, secret, auth) = device();
        let dispatch = incident("Checkout down", 0, Some("v1.abc.def"));
        let now = 1_700_000_000;

        let request = pusher.request(&device, &dispatch, now).expect("builds");

        let plain = web_push_native::decrypt(request.body.clone(), &secret, &auth)
            .expect("the device decrypts it");
        assert_eq!(plain, payload(&dispatch));
        assert_eq!(header(&request.headers, "ttl"), "900");
        assert_eq!(header(&request.headers, "urgency"), "high");
        assert_eq!(header(&request.headers, "content-encoding"), "aes128gcm");

        let authorization = header(&request.headers, "authorization");
        let (token, key) = authorization
            .strip_prefix("vapid t=")
            .and_then(|rest| rest.split_once(", k="))
            .expect("the vapid scheme");
        assert_eq!(key, pusher.public_key());

        let public = URL_SAFE_NO_PAD.decode(key).expect("base64url");
        let mut validation = Validation::new(Algorithm::ES256);
        validation.set_audience(&["https://fcm.googleapis.com"]);
        validation.set_required_spec_claims(&["aud", "exp", "sub"]);
        validation.validate_exp = false;
        let claims =
            jsonwebtoken::decode::<Value>(token, &DecodingKey::from_ec_der(&public), &validation)
                .expect("the token verifies")
                .claims;
        assert_eq!(claims["aud"], device.endpoint.origin());
        assert_eq!(claims["sub"], SUBJECT);
        assert_eq!(claims["exp"], now + 12 * 3600);
    }

    #[test]
    fn a_point_off_the_curve_is_gone() {
        let (mut device, _, auth) = device();
        device.keys = PushKeys::new(&[4; 65], &auth).expect("shape only");
        let refused = pusher().request(&device, &incident("x", 0, None), 0);
        assert_eq!(refused.unwrap_err(), PushRefused::Gone);
    }

    #[test]
    fn the_payload_carries_the_ack_token_when_there_is_one() {
        assert_eq!(
            json(&incident("Down", 0, Some("v1.abc.def")))["ack"],
            "v1.abc.def"
        );
        assert_eq!(json(&incident("Down", 0, None))["ack"], Value::Null);
    }

    #[test]
    fn a_long_headline_is_cut_to_200_characters_and_stays_small() {
        let headline = "é".repeat(500);
        let dispatch = incident(&headline, 0, Some(&"a".repeat(256)));
        assert!(payload(&dispatch).len() < 3 * 1024);
        let title = json(&dispatch)["title"]
            .as_str()
            .expect("a string")
            .to_owned();
        assert_eq!(title.chars().count(), 200);
        assert!(title.chars().all(|letter| letter == 'é'));
    }

    #[test]
    fn the_path_follows_the_source_and_the_body_the_step() {
        let first = json(&incident("Down", 0, None));
        assert_eq!(first["body"], "Paged. Tap to open.");
        assert_eq!(first["path"], format!("/incidents/{}", Uuid::from_u128(9)));
        assert_eq!(first["tag"], format!("page-{}", Uuid::from_u128(5)));
        assert_eq!(first["title"], "Down");

        let mut alert = incident("Errors", 2, None);
        alert.source = PageSource::Alert {
            rule: RuleId::new(Uuid::from_u128(7)),
            event: EventId::new(Uuid::from_u128(8)),
        };
        let second = json(&alert);
        assert_eq!(second["body"], "Escalated (step 2). Tap to open.");
        assert_eq!(
            second["path"],
            format!("/alerts?rule={}", Uuid::from_u128(7))
        );
    }

    #[test]
    fn the_status_decides_between_delivered_gone_and_failed() {
        assert_eq!(outcome(201), Ok(()));
        assert_eq!(outcome(404), Err(PushRefused::Gone));
        assert_eq!(outcome(410), Err(PushRefused::Gone));
        for status in [400, 403, 413, 429, 500] {
            assert!(
                matches!(outcome(status), Err(PushRefused::Failed(_))),
                "{status}"
            );
        }
    }

    #[test]
    fn a_bad_key_or_subject_is_refused() {
        let good = WebPusher::generate().private_key;
        assert_eq!(
            WebPusher::new("!!", SUBJECT).unwrap_err(),
            PushSetupError::Key
        );
        assert_eq!(
            WebPusher::new(&URL_SAFE_NO_PAD.encode([1u8; 31]), SUBJECT).unwrap_err(),
            PushSetupError::Key
        );
        assert_eq!(
            WebPusher::new(&URL_SAFE_NO_PAD.encode([0u8; 32]), SUBJECT).unwrap_err(),
            PushSetupError::Key
        );
        assert_eq!(
            WebPusher::new(&good, "ops@example.com").unwrap_err(),
            PushSetupError::Subject
        );
        assert!(WebPusher::new(&good, "https://example.com/contact").is_ok());
    }

    #[test]
    fn generated_keys_round_trip_through_new_padded_or_not() {
        let keys = WebPusher::generate();
        let pusher = WebPusher::new(&keys.private_key, SUBJECT).expect("valid");
        assert_eq!(pusher.public_key(), keys.public_key);
        assert_eq!(
            URL_SAFE_NO_PAD
                .decode(&keys.public_key)
                .expect("base64url")
                .len(),
            65
        );
        let padded = format!("{}=", keys.private_key);
        assert_eq!(
            WebPusher::new(&padded, SUBJECT)
                .expect("padded")
                .public_key(),
            keys.public_key
        );
    }

    #[test]
    fn debug_hides_the_private_key() {
        let keys = WebPusher::generate();
        let shown = format!(
            "{:?} {:?}",
            WebPusher::new(&keys.private_key, SUBJECT),
            keys
        );
        assert!(!shown.contains(&keys.private_key));
    }
}
