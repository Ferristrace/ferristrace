use super::errors::BadDevice;
use super::value_objects::{MAX_ENDPOINT_BYTES, PushEndpoint, PushKeys};

fn endpoint(given: &str) -> Result<PushEndpoint, BadDevice> {
    PushEndpoint::try_from(given)
}

#[test]
fn the_endpoints_of_the_known_push_services_are_accepted() {
    for given in [
        "https://fcm.googleapis.com/fcm/send/abc",
        "https://updates.push.services.mozilla.com/wpush/v2/x",
        "https://wns2-par02p.notify.windows.com/w/?token=x",
        "https://web.push.apple.com/QG",
        "HTTPS://FCM.GOOGLEAPIS.COM/fcm/send/abc",
        "https://fcm.googleapis.com:443/fcm/send/abc",
    ] {
        assert!(endpoint(given).is_ok(), "{given}");
    }
}

#[test]
fn an_endpoint_outside_the_allowlist_is_refused() {
    let long = format!(
        "https://fcm.googleapis.com/{}",
        "a".repeat(MAX_ENDPOINT_BYTES)
    );
    for given in [
        "http://fcm.googleapis.com/x",
        "https://fcm.googleapis.com.evil.com/x",
        "https://evilfcm.googleapis.com/x",
        "https://evil.com/fcm.googleapis.com",
        "https://evil.com/?h=fcm.googleapis.com",
        "https://user@fcm.googleapis.com/x",
        "https://fcm.googleapis.com@evil.com/x",
        "https://[::1]/x",
        "https://127.0.0.1/x",
        "https://fcm.googleapis.com:abc/x",
        "https://fcm.googleapis.com:/x",
        "https://fcm.googleapis.com:81/x",
        "https://fcm.googleapis.com:8443/x",
        "https://fcm.googleapis.com:0443/x",
        "https://fcm.googleapis.com/a b",
        "https://fcm.googleapis.com/\nx",
        "https:///x",
        "https://",
        "https://.fcm.googleapis.com/x",
        "ftp://fcm.googleapis.com/x",
        "fcm.googleapis.com/x",
        "",
        long.as_str(),
    ] {
        assert_eq!(endpoint(given), Err(BadDevice::Endpoint), "{given}");
    }
}

#[test]
fn the_origin_of_an_endpoint_is_its_lowercase_scheme_and_host() {
    let plain = endpoint("https://fcm.googleapis.com/fcm/send/abc").expect("accepted");
    let ported = endpoint("https://fcm.googleapis.com:443/fcm/send/abc?x=1").expect("accepted");
    let bare = endpoint("https://web.push.apple.com").expect("accepted");
    let shouted = endpoint("HTTPS://FCM.GoogleApis.COM/fcm/send/AbC").expect("accepted");

    assert_eq!(plain.origin(), "https://fcm.googleapis.com");
    assert_eq!(ported.origin(), "https://fcm.googleapis.com");
    assert_eq!(bare.origin(), "https://web.push.apple.com");
    assert_eq!(shouted.origin(), "https://fcm.googleapis.com");
    assert_eq!(plain.as_str(), "https://fcm.googleapis.com/fcm/send/abc");
    assert_eq!(
        ported.as_str(),
        "https://fcm.googleapis.com/fcm/send/abc?x=1"
    );
    assert_eq!(shouted.as_str(), "https://fcm.googleapis.com/fcm/send/AbC");
}

#[test]
fn one_endpoint_spelled_two_ways_is_one_endpoint() {
    assert_eq!(
        endpoint("HTTPS://FCM.GOOGLEAPIS.COM:443/fcm/send/abc"),
        endpoint("https://fcm.googleapis.com/fcm/send/abc"),
    );
}

fn point(first: u8, len: usize) -> Vec<u8> {
    let mut bytes = vec![7_u8; len];
    if let Some(head) = bytes.first_mut() {
        *head = first;
    }
    bytes
}

#[test]
fn keys_made_of_an_uncompressed_point_and_a_sixteen_byte_secret_are_accepted() {
    let keys = PushKeys::new(&point(0x04, 65), &[9_u8; 16]).expect("accepted");

    assert_eq!(keys.p256dh()[0], 0x04);
    assert_eq!(keys.auth(), &[9_u8; 16]);
}

#[test]
fn keys_of_the_wrong_shape_are_refused() {
    for (p256dh, auth) in [
        (point(0x04, 64), vec![9_u8; 16]),
        (point(0x04, 66), vec![9_u8; 16]),
        (point(0x04, 0), vec![9_u8; 16]),
        (point(0x02, 65), vec![9_u8; 16]),
        (point(0x03, 65), vec![9_u8; 16]),
        (point(0x04, 65), vec![9_u8; 15]),
        (point(0x04, 65), vec![9_u8; 17]),
        (point(0x04, 65), Vec::new()),
    ] {
        assert_eq!(
            PushKeys::new(&p256dh, &auth),
            Err(BadDevice::Keys),
            "{} / {}",
            p256dh.len(),
            auth.len()
        );
    }
}

#[test]
fn the_debug_output_of_keys_does_not_print_the_bytes() {
    let keys = PushKeys::new(&point(0x04, 65), &[9_u8; 16]).expect("accepted");

    let printed = format!("{keys:?}");

    assert!(!printed.contains('7'));
    assert!(!printed.contains('9'));
    assert!(!printed.contains("[4"));
}
