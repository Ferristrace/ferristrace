use std::collections::BTreeMap;

use uuid::Uuid;

use super::errors::{BadChannel, BadRule};
use super::value_objects::{
    AlertSeverity, AlertStatus, ChannelId, ChannelKind, Comparison, Condition, Definition,
    DefinitionParts, Destination, EmailList, ExceptionSignal, Labels, MAX_RUNBOOK_BYTES,
    MetricSignal, NoDataPolicy, RuleName, Runbook, Signal, SilenceSignal, TraceMeasure,
    TraceSignal, WebhookSecret, WebhookUrl,
};
use crate::metrics::Aggregation;

fn traces(service: Option<&str>, operation: Option<&str>) -> Signal {
    Signal::Traces(TraceSignal {
        service: service.map(Into::into),
        operation: operation.map(Into::into),
        environment: None,
        measure: TraceMeasure::ErrorRate,
        placement: crate::placement::Placement::default(),
    })
}

fn parts(signal: Signal, window_secs: u64, pending_secs: u64) -> DefinitionParts {
    DefinitionParts {
        runbook: None,
        signal,
        condition: Condition::new(Comparison::Above, 5.0).expect("a threshold"),
        window_secs,
        pending_secs,
        severity: AlertSeverity::Critical,
        no_data: NoDataPolicy::Ok,
        channels: Vec::new(),
        page: None,
        mentions: crate::Mentions::default(),
    }
}

#[test]
fn a_window_lasts_a_minute_to_a_day() {
    for window in [60, 300, 86_400] {
        assert!(Definition::new(parts(traces(None, None), window, 0)).is_ok());
    }
    for window in [0, 59, 86_401] {
        assert_eq!(
            Definition::new(parts(traces(None, None), window, 0)).err(),
            Some(BadRule::Window {
                min: 60,
                max: 86_400
            })
        );
    }
}

#[test]
fn a_pending_duration_lasts_at_most_an_hour() {
    assert!(Definition::new(parts(traces(None, None), 300, 3_600)).is_ok());
    assert_eq!(
        Definition::new(parts(traces(None, None), 300, 3_601)).err(),
        Some(BadRule::Pending { max: 3_600 })
    );
}

#[test]
fn a_threshold_is_finite() {
    assert_eq!(
        Condition::new(Comparison::Above, f64::NAN).err(),
        Some(BadRule::Threshold)
    );
    assert_eq!(
        Condition::new(Comparison::Below, f64::INFINITY).err(),
        Some(BadRule::Threshold)
    );
}

#[test]
fn an_operation_is_named_within_its_service() {
    assert_eq!(
        Definition::new(parts(traces(None, Some("GET /")), 300, 0)).err(),
        Some(BadRule::OperationWithoutService)
    );
    assert!(Definition::new(parts(traces(Some("checkout"), Some("GET /")), 300, 0)).is_ok());
}

#[test]
fn a_metric_rule_names_its_metric_and_at_most_eight_keys() {
    let metric = |name: &str, keys: usize| {
        Signal::Metrics(MetricSignal {
            name: name.into(),
            aggregation: Aggregation::Avg,
            group_by: (0..keys).map(|key| format!("k{key}").into()).collect(),
            filter: BTreeMap::from([("k0".into(), "v".into())]),
        })
    };

    assert_eq!(
        Definition::new(parts(metric(" ", 1), 300, 0)).err(),
        Some(BadRule::MetricName)
    );
    assert!(Definition::new(parts(metric("cpu", 8), 300, 0)).is_ok());
    assert_eq!(
        Definition::new(parts(metric("cpu", 9), 300, 0)).err(),
        Some(BadRule::GroupBy { max: 8 })
    );
}

#[test]
fn a_silence_rule_names_the_service_it_watches() {
    let silence = |service: &str| {
        Signal::Silence(SilenceSignal {
            service: service.into(),
        })
    };

    assert_eq!(
        Definition::new(parts(silence(""), 600, 0)).err(),
        Some(BadRule::SilentService)
    );
    assert_eq!(
        Definition::new(parts(silence("  \t"), 600, 0)).err(),
        Some(BadRule::SilentService)
    );
    assert!(Definition::new(parts(silence("checkout"), 600, 0)).is_ok());
}

#[test]
fn a_silence_signal_is_told_by_its_kind_and_its_one_service_and_never_groups() {
    let signal = Signal::Silence(SilenceSignal {
        service: "checkout".into(),
    });

    assert_eq!(signal.kind(), "silence");
    assert_eq!(signal.services(), vec![Box::<str>::from("checkout")]);
    assert!(!signal.groups());
}

#[test]
fn an_exceptions_signal_is_told_by_its_kind_and_its_optional_service_and_never_groups() {
    let anywhere = Signal::Exceptions(ExceptionSignal { service: None });
    let named = Signal::Exceptions(ExceptionSignal {
        service: Some("checkout".into()),
    });

    assert_eq!(anywhere.kind(), "exceptions");
    assert_eq!(named.kind(), "exceptions");
    assert!(anywhere.services().is_empty());
    assert_eq!(named.services(), vec![Box::<str>::from("checkout")]);
    assert!(!anywhere.groups());
    assert!(!named.groups());
}

#[test]
fn an_exceptions_rule_is_valid_with_and_without_a_service() {
    for service in [None, Some("checkout".into())] {
        let signal = Signal::Exceptions(ExceptionSignal { service });

        assert!(Definition::new(parts(signal, 300, 0)).is_ok());
    }
}

#[test]
fn a_quota_signal_is_told_by_its_kind_and_names_no_service_and_never_groups() {
    let signal = Signal::Quota;

    assert_eq!(signal.kind(), "quota");
    assert!(signal.services().is_empty());
    assert!(!signal.groups());
}

#[test]
fn a_quota_rule_is_valid() {
    assert!(Definition::new(parts(Signal::Quota, 300, 0)).is_ok());
}

#[test]
fn a_channel_named_twice_is_kept_once() {
    let channel = ChannelId::new(Uuid::from_u128(4));
    let mut asked = parts(traces(None, None), 300, 0);
    asked.channels = vec![channel, channel];

    let definition = Definition::new(asked).expect("a definition");

    assert_eq!(definition.channels(), &[channel]);
}

#[test]
fn a_rule_name_is_trimmed_and_bounded() {
    assert_eq!(
        RuleName::try_from("  Checkout errors ")
            .expect("a name")
            .as_str(),
        "Checkout errors"
    );
    assert!(RuleName::try_from("   ").is_err());
    assert!(RuleName::try_from("x".repeat(129).as_str()).is_err());
}

#[test]
fn every_spelling_reads_back() {
    for status in AlertStatus::ALL {
        assert_eq!(AlertStatus::parse(status.as_str()), Some(*status));
    }
    for op in Comparison::ALL {
        assert_eq!(Comparison::parse(op.as_str()), Some(*op));
    }
    assert_eq!(AlertStatus::NoData.as_str(), "no_data");
    assert_eq!(Comparison::AtLeast.as_str(), ">=");
    assert_eq!(
        TraceMeasure::parse("error_rate"),
        Some(TraceMeasure::ErrorRate)
    );
    assert_eq!(AlertSeverity::parse("sev1"), None);
}

#[test]
fn a_label_key_tells_apart_sets_that_join_alike() {
    let one = Labels::new(BTreeMap::from([("a".into(), "b:c".into())]));
    let other = Labels::new(BTreeMap::from([
        ("a".into(), "b".into()),
        ("c".into(), String::new().into()),
    ]));

    assert_ne!(one.key(), other.key());
    assert_eq!(Labels::none().key(), "");
}

#[test]
fn an_email_channel_lists_its_addresses() {
    let list = EmailList::try_from("Ops@Example.com, oncall@example.com;ops@example.com")
        .expect("addresses");

    assert_eq!(list.target(), "ops@example.com, oncall@example.com");
    assert_eq!(
        EmailList::try_from(" , ").err(),
        Some(BadChannel::NoAddress)
    );
    assert_eq!(
        EmailList::try_from("not an address").err(),
        Some(BadChannel::Address)
    );
}

#[test]
fn a_webhook_is_an_http_url_with_a_host() {
    let url = WebhookUrl::try_from("https://hooks.example.com:8443/in?x=1").expect("a url");
    assert_eq!(url.host(), "hooks.example.com");
    assert!(url.is_https());
    assert_eq!(
        WebhookUrl::try_from("http://[::1]:80/x")
            .expect("a url")
            .host(),
        "::1"
    );
    for refused in [
        "ftp://example.com",
        "https://",
        "https://user:pass@example.com/",
        "https://exa mple.com",
        "example.com",
    ] {
        assert_eq!(
            WebhookUrl::try_from(refused).err(),
            Some(BadChannel::Url),
            "{refused}"
        );
    }
}

#[test]
fn a_backslash_in_the_host_is_refused() {
    let wrongly: Vec<&str> = [
        "http://169.254.169.254\\x.example.com/",
        "http://127.0.0.1\\@example.com/",
        "https://example.com\\.internal/",
    ]
    .into_iter()
    .filter(|url| WebhookUrl::try_from(*url).err() != Some(BadChannel::Url))
    .collect();

    assert!(wrongly.is_empty(), "accepted: {wrongly:?}");
}

#[test]
fn a_host_takes_only_letters_digits_hyphens_and_dots() {
    let wrongly: Vec<&str> = [
        "http://example%2ecom/",
        "http://exa%20mple.com/",
        "http://exämple.com/",
        "http://example.com_/",
        "http://[::1/",
        "http://[not:an:address]/",
        "http://example.com:80x/",
    ]
    .into_iter()
    .filter(|url| WebhookUrl::try_from(*url).err() != Some(BadChannel::Url))
    .collect();

    assert!(wrongly.is_empty(), "accepted: {wrongly:?}");
}

#[test]
fn an_ordinary_webhook_url_is_still_accepted() {
    for (url, host) in [
        ("https://hooks.slack.com/services/a/b", "hooks.slack.com"),
        ("http://example.com:8080/x", "example.com"),
        ("https://[2001:db8::1]/x", "2001:db8::1"),
    ] {
        assert_eq!(WebhookUrl::try_from(url).expect(url).host(), host);
    }
}

#[test]
fn a_destination_is_parsed_by_its_kind() {
    let hook =
        Destination::parse(ChannelKind::Webhook, "https://example.com/hook").expect("a hook");

    assert_eq!(hook.kind(), ChannelKind::Webhook);
    assert_eq!(hook.target(), "https://example.com/hook");
}

#[test]
fn a_secret_is_thirty_two_random_bytes_in_hex_and_never_printed() {
    let one = WebhookSecret::generate();
    let other = WebhookSecret::generate();

    assert_eq!(one.exposed().len(), 64);
    assert!(one.exposed().bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(one, other);
    assert_eq!(format!("{one:?}"), "WebhookSecret(redacted)");
}

#[test]
fn a_chat_channel_takes_only_the_incoming_webhook_url_its_service_gives() {
    for (kind, url) in [
        (
            ChannelKind::Slack,
            "https://hooks.slack.com/services/T000/B000/XXXX",
        ),
        (
            ChannelKind::Discord,
            "https://discord.com/api/webhooks/123/abc",
        ),
        (
            ChannelKind::Discord,
            "https://canary.discord.com/api/webhooks/123/abc",
        ),
    ] {
        let parsed = Destination::parse(kind, url).expect(url);
        assert_eq!(parsed.kind(), kind);
        assert_eq!(parsed.target(), url);
    }
    for (kind, url) in [
        (ChannelKind::Slack, "http://hooks.slack.com/services/T/B/X"),
        (
            ChannelKind::Slack,
            "https://hooks.slack.com.evil.test/services/T/B/X",
        ),
        (
            ChannelKind::Slack,
            "https://evil.test/hooks.slack.com/services/T/B/X",
        ),
        (ChannelKind::Slack, "https://hooks.slack.com/other/T/B/X"),
        (ChannelKind::Slack, "https://discord.com/api/webhooks/1/a"),
        (
            ChannelKind::Discord,
            "https://discord.com.evil.test/api/webhooks/1/a",
        ),
        (ChannelKind::Discord, "https://discord.com/channels/1/2"),
        (
            ChannelKind::Discord,
            "https://hooks.slack.com/services/T/B/X",
        ),
    ] {
        assert!(Destination::parse(kind, url).is_err(), "{url}");
    }
}

#[test]
fn a_key_expiry_signal_is_told_by_its_kind_and_names_no_service_and_never_groups() {
    let signal = Signal::KeyExpiry;

    assert_eq!(signal.kind(), "key_expiry");
    assert!(signal.services().is_empty());
    assert!(!signal.groups());
}

#[test]
fn a_key_expiry_rule_is_valid() {
    assert!(Definition::new(parts(Signal::KeyExpiry, 300, 0)).is_ok());
}

#[test]
fn a_runbook_is_trimmed_never_blank_and_at_most_four_thousand_bytes() {
    let refused = Err(BadRule::Runbook {
        max: MAX_RUNBOOK_BYTES,
    });

    assert_eq!(
        Runbook::try_from("  https://wiki.example.com/checkout  ")
            .map(|kept| kept.as_str().to_owned()),
        Ok("https://wiki.example.com/checkout".to_owned())
    );
    assert_eq!(Runbook::try_from(" \n ").map(|_| ()), refused);
    assert_eq!(
        Runbook::try_from("a".repeat(MAX_RUNBOOK_BYTES).as_str()).map(|_| ()),
        Ok(())
    );
    assert_eq!(
        Runbook::try_from("a".repeat(MAX_RUNBOOK_BYTES + 1).as_str()).map(|_| ()),
        refused
    );
}
