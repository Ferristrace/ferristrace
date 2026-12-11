# 0042. A page reaches the phone through Web Push

Status: accepted
Date: 2026-12-11

## Context
An on-call page left only as an email (`page_outbox`, mailed by the escalation tick). Nothing reached the phone of the person on call (#440). FerrisTrace is already an installable PWA with a service worker, so the browser's push service can wake the phone without a native app.

## Decision
A browser that turns pages on registers a device: its push endpoint and keys, owned by the signed-in account (`push_devices`, at most ten per account, the oldest goes first). Each page notice is enqueued twice, once per channel: `email` and `push`. The escalation tick sends a push notice to every device of the recipient, encrypted per RFC 8291 and signed with a VAPID key from the server config (`[push]`). A device the push service no longer knows (404, 410) is dropped. The notification opens the incident, or the alert rule for a page raised by an alert.

The server only sends to the endpoints of known push services (Google, Mozilla, Microsoft, Apple), on port 443, with the scheme and host stored in lowercase. The endpoint comes from the browser, so a closed list keeps the server from calling an address a user chose, and one endpoint has one spelling.

When a session opens, the web app checks the browser's subscription: it registers it again for the account now signed in, or removes it when notifications are blocked or the server key changed. A browser left signed in to another account therefore stops showing that account's pages.

## Alternatives rejected
- Pushing as a side effect of the email notice: a mail relay that is down retries the notice, and each retry would push again.
- A native mobile app: a second product to build, sign and publish, for what the PWA already does.
- Reusing the private-address guard of webhooks for endpoints: it allows any public host, and push needs no host outside the four services.
- Writing RFC 8291 ourselves: `web-push-native` does it on the same RustCrypto crates we already use. Its VAPID feature pulls another JWT crate, so the VAPID token is signed with `jsonwebtoken`.

## Consequences
- Gains: a page reaches every registered phone within one tick, independently of the mail relay.
- Costs: one more outbox row per recipient and step; the escalation tick sends HTTP requests inside its transaction, as it already did for mail, up to ten per recipient with a 5 s timeout each.
- What becomes harder: changing the VAPID key invalidates every device; each user must turn pages on again. iOS delivers push only to the app installed on the home screen. A push service outside the list (a browser that uses another one) cannot register.
