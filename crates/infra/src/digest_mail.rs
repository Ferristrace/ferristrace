use std::fmt::Write as _;

use ferristrace_domain::digest::{Section, SlowService, TopError, Usage};
use ferristrace_domain::{DeliveryError, Digest, DigestMailer, Email};
use lettre::message::{Mailbox, MultiPart};
use lettre::{AsyncTransport, Message};

use crate::mail::{MailError, SmtpMailer, escape_html};

const MESSAGE_CHARS: usize = 120;
const UNAVAILABLE: &str = "Not available on this server.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestLinks {
    pub issues: String,
    pub services: String,
    pub usage: String,
    pub preferences: String,
}

impl DigestLinks {
    pub fn under(base_url: &str) -> Self {
        Self {
            issues: format!("{base_url}/issues"),
            services: format!("{base_url}/services"),
            usage: format!("{base_url}/settings/usage"),
            preferences: format!("{base_url}/settings/preferences"),
        }
    }
}

pub fn digest_subject(digest: &Digest) -> String {
    format!(
        "[{}] Weekly digest, {} to {}",
        digest.org_name,
        utc_date(digest.from_ms),
        utc_date(digest.to_ms)
    )
}

pub fn digest_text(digest: &Digest, links: &DigestLinks) -> String {
    let mut text = format!(
        "Weekly digest for {}\n{} to {} (UTC)\n\nTop errors\n",
        digest.org_name,
        utc_date(digest.from_ms),
        utc_date(digest.to_ms)
    );
    match &digest.sections.errors {
        Section::Unavailable => {
            let _ = writeln!(text, "  {UNAVAILABLE}");
        }
        Section::Ready(errors) if errors.is_empty() => text.push_str("  No error this week.\n"),
        Section::Ready(errors) => {
            for (rank, error) in errors.iter().enumerate() {
                let _ = writeln!(
                    text,
                    "  {}. {} x {}: {} ({})",
                    rank + 1,
                    error.count,
                    error.exception_type,
                    shortened(&error.message),
                    error.service
                );
            }
        }
    }
    text.push_str("\nSlowest services (p95)\n");
    match &digest.sections.slowest {
        Section::Unavailable => {
            let _ = writeln!(text, "  {UNAVAILABLE}");
        }
        Section::Ready(services) if services.is_empty() => {
            text.push_str("  No request this week.\n");
        }
        Section::Ready(services) => {
            for (rank, service) in services.iter().enumerate() {
                let _ = writeln!(
                    text,
                    "  {}. {} {} ({} requests)",
                    rank + 1,
                    service.name,
                    duration(service.p95_nanos),
                    service.requests
                );
            }
        }
    }
    let _ = write!(
        text,
        "\nUsage this month\n  {}\n\n\
         Issues: {}\nServices: {}\nUsage: {}\n\n\
         You get this email because the weekly digest is on. Turn it off: {}\n",
        usage_line(digest.sections.usage),
        links.issues,
        links.services,
        links.usage,
        links.preferences
    );
    text
}

pub fn digest_html(digest: &Digest, links: &DigestLinks) -> String {
    let org = escape_html(&digest.org_name);
    let mut html = String::from(
        "<!doctype html><html lang=\"en\"><body style=\"margin:0;padding:24px;background:#f4f5f7;\
         font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;color:#1a1c21;\">\
         <div style=\"max-width:560px;margin:0 auto;background:#ffffff;border:1px solid #e2e4ea;\
         border-radius:6px;padding:24px;\">",
    );
    let _ = write!(
        html,
        "<div style=\"font-size:13px;font-weight:600;color:#4d525d;margin-bottom:4px;\">{org}</div>\
         <h1 style=\"margin:0 0 4px;font-size:18px;line-height:24px;\">Weekly digest</h1>\
         <p style=\"margin:0 0 8px;font-size:13px;color:#636875;\">{} to {} (UTC)</p>",
        utc_date(digest.from_ms),
        utc_date(digest.to_ms)
    );
    heading(&mut html, "Top errors", &links.issues);
    match &digest.sections.errors {
        Section::Unavailable => note(&mut html, UNAVAILABLE),
        Section::Ready(errors) if errors.is_empty() => note(&mut html, "No error this week."),
        Section::Ready(errors) => error_rows(&mut html, errors),
    }
    heading(&mut html, "Slowest services (p95)", &links.services);
    match &digest.sections.slowest {
        Section::Unavailable => note(&mut html, UNAVAILABLE),
        Section::Ready(services) if services.is_empty() => {
            note(&mut html, "No request this week.");
        }
        Section::Ready(services) => service_rows(&mut html, services),
    }
    heading(&mut html, "Usage this month", &links.usage);
    note(&mut html, &usage_line(digest.sections.usage));
    let _ = write!(
        html,
        "<hr style=\"border:none;border-top:1px solid #eceef2;margin:20px 0 12px;\"/>\
         <div style=\"font-size:12px;line-height:18px;color:#636875;\">\
         You get this email because the weekly digest is on. \
         <a href=\"{}\" style=\"color:#4d525d;\">Turn it off</a></div>\
         </div></body></html>",
        escape_html(&links.preferences)
    );
    html
}

fn heading(html: &mut String, title: &str, href: &str) {
    let _ = write!(
        html,
        "<h2 style=\"margin:20px 0 8px;font-size:14px;line-height:20px;\">{title} \
         <a href=\"{}\" style=\"color:#3556d4;font-size:12px;font-weight:600;\
         text-decoration:none;\">Open</a></h2>",
        escape_html(href)
    );
}

fn note(html: &mut String, text: &str) {
    let _ = write!(
        html,
        "<p style=\"margin:0;font-size:13px;line-height:20px;color:#4d525d;\">{}</p>",
        escape_html(text)
    );
}

fn error_rows(html: &mut String, errors: &[TopError]) {
    html.push_str("<table style=\"width:100%;border-collapse:collapse;font-size:13px;\">");
    for error in errors {
        let _ = write!(
            html,
            "<tr><td style=\"padding:6px 8px 6px 0;border-top:1px solid #eceef2;\
             vertical-align:top;font-variant-numeric:tabular-nums;\">{}</td>\
             <td style=\"padding:6px 0;border-top:1px solid #eceef2;\">\
             <strong>{}</strong>: {}<br/><span style=\"color:#636875;\">{}</span></td></tr>",
            error.count,
            escape_html(&error.exception_type),
            escape_html(&shortened(&error.message)),
            escape_html(&error.service)
        );
    }
    html.push_str("</table>");
}

fn service_rows(html: &mut String, services: &[SlowService]) {
    html.push_str("<table style=\"width:100%;border-collapse:collapse;font-size:13px;\">");
    for service in services {
        let _ = write!(
            html,
            "<tr><td style=\"padding:6px 0;border-top:1px solid #eceef2;\">{}</td>\
             <td style=\"padding:6px 0;border-top:1px solid #eceef2;text-align:right;\
             font-variant-numeric:tabular-nums;\">{}</td>\
             <td style=\"padding:6px 0 6px 12px;border-top:1px solid #eceef2;text-align:right;\
             color:#636875;font-variant-numeric:tabular-nums;\">{} requests</td></tr>",
            escape_html(&service.name),
            duration(service.p95_nanos),
            service.requests
        );
    }
    html.push_str("</table>");
}

pub fn usage_line(usage: Usage) -> String {
    let used = bytes(usage.used_bytes);
    match (usage.included_bytes, usage.percent()) {
        (Some(included), Some(percent)) => {
            format!(
                "{used} ingested, {percent:.1}% of the {} included",
                bytes(included)
            )
        }
        _ => format!("{used} ingested"),
    }
}

fn shortened(message: &str) -> String {
    let mut chars = message.chars();
    let kept: String = chars.by_ref().take(MESSAGE_CHARS).collect();
    if chars.next().is_some() {
        format!("{kept}…")
    } else {
        kept
    }
}

fn duration(nanos: u64) -> String {
    let millis = nanos as f64 / 1_000_000.0;
    if millis >= 1_000.0 {
        format!("{:.2} s", millis / 1_000.0)
    } else if millis >= 10.0 {
        format!("{millis:.0} ms")
    } else {
        format!("{millis:.1} ms")
    }
}

fn bytes(count: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = count as f64;
    let mut unit = 0;
    while value >= 1_000.0 && unit + 1 < UNITS.len() {
        value /= 1_000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{count} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn utc_date(at_ms: u64) -> String {
    i64::try_from(at_ms / 1_000)
        .ok()
        .and_then(|seconds| time::OffsetDateTime::from_unix_timestamp(seconds).ok())
        .map_or_else(
            || format!("{at_ms} ms"),
            |at| {
                format!(
                    "{:04}-{:02}-{:02}",
                    at.year(),
                    u8::from(at.month()),
                    at.day()
                )
            },
        )
}

impl SmtpMailer {
    fn compose_digest(&self, to: &Email, digest: &Digest) -> Result<Message, MailError> {
        let recipient: Mailbox = to.as_str().parse().map_err(|_| MailError::Settings)?;
        let links = DigestLinks::under(&self.base_url);
        Message::builder()
            .from(self.from.clone())
            .to(recipient)
            .subject(digest_subject(digest))
            .multipart(MultiPart::alternative_plain_html(
                digest_text(digest, &links),
                digest_html(digest, &links),
            ))
            .map_err(|_| MailError::Settings)
    }
}

impl DigestMailer for SmtpMailer {
    async fn send_digest(&self, to: &Email, digest: &Digest) -> Result<(), DeliveryError> {
        let message = self.compose_digest(to, digest).map_err(|error| {
            tracing::error!(%error, "a weekly digest could not be composed");
            DeliveryError::new("the weekly digest could not be composed")
        })?;
        self.transport.send(message).await.map_err(|error| {
            tracing::warn!(%error, "a weekly digest was not accepted by the relay");
            DeliveryError::new("the mail relay did not accept the message")
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ferristrace_domain::Digest;
    use ferristrace_domain::digest::{Section, Sections, SlowService, TopError, Usage};

    use super::{DigestLinks, digest_html, digest_subject, digest_text};

    const MONDAY_MS: u64 = 1_797_238_800_000;
    const WEEK_MS: u64 = 7 * 86_400 * 1_000;

    fn digest(errors: Section<Vec<TopError>>, slowest: Section<Vec<SlowService>>) -> Digest {
        Digest {
            org_name: "Acme <Labs>".into(),
            from_ms: MONDAY_MS - WEEK_MS,
            to_ms: MONDAY_MS,
            sections: Sections {
                errors,
                slowest,
                usage: Usage {
                    used_bytes: 12_300_000_000,
                    included_bytes: Some(50_000_000_000),
                },
            },
        }
    }

    fn links() -> DigestLinks {
        DigestLinks::under("https://app.example.com")
    }

    #[test]
    fn the_subject_names_the_organisation_and_the_week() {
        let subject = digest_subject(&digest(Section::Unavailable, Section::Unavailable));

        assert_eq!(
            subject,
            "[Acme <Labs>] Weekly digest, 2026-12-07 to 2026-12-14"
        );
    }

    #[test]
    fn the_text_lists_the_errors_the_slowest_services_and_the_usage() {
        let text = digest_text(
            &digest(
                Section::Ready(vec![TopError {
                    exception_type: "TypeError".into(),
                    message: "x is undefined".into(),
                    service: "checkout".into(),
                    count: 412,
                }]),
                Section::Ready(vec![SlowService {
                    name: "search".into(),
                    p95_nanos: 1_240_000_000,
                    requests: 12_345,
                }]),
            ),
            &links(),
        );

        assert!(
            text.contains("1. 412 x TypeError: x is undefined (checkout)"),
            "{text}"
        );
        assert!(text.contains("1. search 1.24 s (12345 requests)"), "{text}");
        assert!(
            text.contains("12.3 GB ingested, 24.6% of the 50.0 GB included"),
            "{text}"
        );
        assert!(
            text.contains("https://app.example.com/settings/preferences"),
            "{text}"
        );
    }

    #[test]
    fn an_empty_or_missing_section_says_so() {
        let text = digest_text(
            &digest(Section::Ready(Vec::new()), Section::Unavailable),
            &links(),
        );

        assert!(text.contains("No error this week."), "{text}");
        assert!(text.contains("Not available on this server."), "{text}");
    }

    #[test]
    fn the_html_escapes_what_the_telemetry_carries() {
        let html = digest_html(
            &digest(
                Section::Ready(vec![TopError {
                    exception_type: "Error".into(),
                    message: "<script>alert(1)</script>".into(),
                    service: "web".into(),
                    count: 1,
                }]),
                Section::Ready(Vec::new()),
            ),
            &links(),
        );

        assert!(!html.contains("<script>"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(html.contains("Acme &lt;Labs&gt;"), "{html}");
        assert!(html.contains("No request this week."), "{html}");
    }

    #[test]
    fn a_long_message_is_cut() {
        let text = digest_text(
            &digest(
                Section::Ready(vec![TopError {
                    exception_type: "Error".into(),
                    message: "a".repeat(300).into(),
                    service: "web".into(),
                    count: 1,
                }]),
                Section::Unavailable,
            ),
            &links(),
        );

        assert!(text.contains(&format!("{}…", "a".repeat(120))), "{text}");
        assert!(!text.contains(&"a".repeat(121)), "{text}");
    }
}
