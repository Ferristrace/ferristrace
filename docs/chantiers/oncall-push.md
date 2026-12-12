# On-call pages reach the phone (Web Push)

Issue: #440. Branch: `feat/oncall-push`. One PR.

## Goal

When a page is raised or escalated, every device the target person registered
receives a Web Push notification that opens the incident (or the alert rule).

## Context

- A page today only leaves as an email: `Paging::notify` enqueues a `Notice` in
  `page_outbox`, `Pager::tick` claims it and calls `AlertMailer::send_page`
  (`crates/domain/src/oncall/paging.rs`). Retries use `settlement_after`.
- The web app is already a PWA: `web/public/sw.js`, `web/public/manifest.webmanifest`,
  registered in `web/src/main.tsx` (production builds only).
- Mail links: `SmtpMailer::page_link` (`crates/infra/src/mail.rs:176`):
  incident → `/incidents/{id}`, alert → `/alerts?rule={rule}`.
- `escalate_once` (`crates/application/src/oncall.rs`) runs the whole tick in one
  transaction, network sends included. Push follows the same pattern (see Risks).

## Glossary

- **Device**: one browser push subscription, owned by one account. Rejected: "subscription"
  (already used by status pages).
- **Page channel** (`PageChannel`): how a page notice leaves: `Email` or `Push`. Not `Channel`, which names alert channels.

## Invariants

- The server only sends to a push service on the allowlist. [type: `PushEndpoint`]
- Device keys are well formed (P-256 point, 16-byte secret). [type: `PushKeys`]
- A device belongs to exactly one account; registering an endpoint again moves it. [test: postgres]
- An account keeps at most `MAX_DEVICES` (10); the oldest goes first. [test: postgres]
- Email delivery of pages is unchanged. [test: existing paging tests stay green]
- A failing mail relay does not stop push, and the reverse. [test: domain]
- The push payload stays under 3 KB. It carries the ack token since #460 (see `docs/specs/push-ack.md`). [test: infra]

## Out of scope

- An "Acknowledge" button inside the notification (done in #460, `docs/specs/push-ack.md`).
- Push for anything other than pages (alerts to channels, inbox items).
- VAPID key rotation and a device list UI.
- A native mobile app.

## Design

Domain (`crates/domain/src/push/`, new):
- `PushEndpoint`: `TryFrom<&str>`; https only, ≤ 2048 bytes, host in `PUSH_SERVICES`
  (exact host or subdomain match):
  `fcm.googleapis.com`, `push.services.mozilla.com`,
  `notify.windows.com`, `push.apple.com`.
- `PushKeys`: from base64url strings; `p256dh` 65 bytes starting with `0x04`, `auth` 16 bytes.
- `Device`, ports `Devices` (Postgres) and `Pusher` (infra).

Domain (`crates/domain/src/oncall/`):
- `PageChannel { Email, Push }`; `Notice.channel`.
- `Paging::notify` enqueues two notices per recipient: one `Email`, one `Push`.
- `Pager` gains `devices: V` and `pusher: Option<&'a P>`. For a `Push` notice:
  1. load `devices.of(notice.to)`; none → `Settlement::Sent`, nothing sent;
  2. `pusher.send_page(device, dispatch)` for each device;
  3. `PushRefused::Gone` → `devices.drop_gone(endpoint)`;
  4. at least one `Ok`, or no `Failed` → `Sent`; otherwise `settlement_after(attempts, now_ms, &last_error)`.
- `Paged::Worked` counters stay as they are (they count notices, both channels).

Postgres (`crates/postgres/`):
- Migration `push_devices`:
  ```sql
  CREATE TABLE push_devices (
      endpoint text PRIMARY KEY,
      account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
      p256dh bytea NOT NULL,
      auth bytea NOT NULL,
      created_ms bigint NOT NULL
  );
  CREATE INDEX push_devices_account ON push_devices (account_id, created_ms);
  ALTER TABLE page_outbox ADD COLUMN channel text NOT NULL DEFAULT 'email'
      CHECK (channel IN ('email', 'push'));
  -- replace UNIQUE (page_id, step, account_id) by UNIQUE (page_id, step, account_id, channel)
  ```
- `Devices` adapter; `page_outbox` enqueue/claim read and write `channel`.

Infra (`crates/infra/src/push.rs`, new):
- `WebPusher`: RFC 8291 encryption (`aes128gcm`) through `web-push-native`
  (`default-features = false`; same `p256` 0.14, `hkdf` 0.13, `sha2` 0.11 as our lock),
  VAPID JWT (RFC 8292, ES256) signed with our existing `jsonwebtoken`.
- Request: `POST endpoint`, headers `TTL: 900` (= `ESCALATE_AFTER_SECS`), `Urgency: high`,
  `Authorization: vapid t=<jwt>, k=<public key>`. reqwest without redirects, 5 s timeout.
- 201/202 → `Ok`; 404/410 → `Gone`; anything else → `Failed`.
- `Ferristrace.pusher: Option<S::Pusher>` (`with_pusher`). No `[push]` config → `None`:
  a push notice with devices settles as `Failed("push is not configured")`, without devices as `Sent`.

Payload (adapter → service worker), JSON:
```json
{ "title": "<headline, cut to 200 chars>", "body": "Paged | Escalated (step N). Tap to open.",
  "path": "/incidents/<id>" | "/alerts?rule=<id>", "tag": "page-<page id>" }
```

Config (`apps/server/src/config.rs`, same layering as `MailConfig`):
```toml
[push]
vapid_private_key = "<base64url, 32-byte P-256 scalar>"
subject = "mailto:oncall@example.com"
```
No `[push]` section → push off, `public_key` is `null`.
CLI: `ferristrace push-key` prints a fresh private key and its public key.

API (`crates/api/src/push_routes.rs`, new, mounted next to `me_router`):
- `GET /auth/me/push` → `200 {"public_key": "<base64url>" | null}`
- `PUT /auth/me/push/devices` body `{"endpoint", "keys": {"p256dh", "auth"}}` → `204`; `400` when refused.
- `DELETE /auth/me/push/devices` body `{"endpoint"}` → `204` (idempotent).

Web:
- `web/public/sw.js`: `push` → `showNotification(title, {body, tag, renotify: true,
  requireInteraction: true, data: {path}, icon: '/icon-192.png'})`;
  `notificationclick` → focus an open window and navigate to `path`, else `openWindow(path)`.
- `web/src/data/push.ts`: key query, `enable()` (permission → `pushManager.subscribe` → PUT),
  `disable()` (unsubscribe → DELETE).
- `web/src/pages/settings/Preferences.tsx`: card "Pages on this device" with the states
  unsupported, not configured on this server, blocked by the browser, off, on.
  On iOS outside an installed app: say to add FerrisTrace to the home screen first.
- Sign-out: DELETE this browser's device before the tokens are dropped.

ADR 0042: a page reaches the phone through Web Push, as a second outbox channel.

## Acceptance

| id | Scenario | Test |
|----|----------|------|
| 1 | Raising a page enqueues one `Email` and one `Push` notice for the target | domain |
| 2 | Escalation (next person or admins) enqueues both channels for each recipient | domain |
| 3 | A push notice with 2 devices sends 2 pushes and settles `Sent` | domain |
| 4 | A device answered `Gone` is removed; the notice still settles `Sent` | domain |
| 5 | Every device `Failed` → `Retry`, then `Abandoned` after the mail attempt count | domain |
| 6 | No device → `Sent`, no push sent | domain |
| 7 | Mail relay down: the push notice is still `Sent` | domain |
| 8 | Same endpoint registered by B after A → only B owns it | postgres |
| 9 | 11th device of an account → the oldest is removed | postgres |
| 10 | Claim returns the channel; old rows read as `Email` | postgres |
| 11 | `PUT` with http, a non-allowlisted host, or bad keys → 400, nothing stored | api |
| 12 | `GET /auth/me/push` without config → `public_key: null` | api |
| 13 | Adapter request decrypts with the device keys to the payload; TTL, Urgency, VAPID JWT (`aud` = endpoint origin) verify | infra |
| 14 | Payload carries the ack token (#460), title cut at 200 chars, under 3 KB | infra |
| 15 | Preferences card shows each state and enable/disable call the API | web |
| 16 | Notification click opens `/incidents/<id>` | manual, on a phone |

## Workstreams

WS0 is mine and runs first. WS1 to WS4 then run in parallel on Sonnet.

| # | Mission | Owner | Depends on | Status |
|---|---------|-------|------------|--------|
| 0 | Frozen contracts: `push` module types and ports, `PageChannel`, migration, deps, application use cases | orchestrator | none | done (`1aa153e`) |
| 1 | Domain: push channel in `Paging`/`Pager` + application wiring of device use cases | Sonnet | 0 | integrated |
| 2 | Postgres: `Devices` adapter, `page_outbox.channel` | Sonnet | 0 | integrated |
| 3 | Infra: `WebPusher`, payload, `push-key` CLI | Sonnet | 0 | integrated |
| 4 | API routes + web (sw.js, data hook, Preferences card, sign-out) | Sonnet | 0 | integrated |
| 5 | Integration: server wiring, config, ADR, review per lens, PR | orchestrator | 1-4 | done |

Owned files:
- WS1: `crates/domain/src/oncall/{paging,paging_tests,entities,desk}.rs`, `crates/domain/src/push/*_tests.rs`,
  `crates/domain/src/testing.rs`, `crates/application/src/{oncall,push,testing}.rs`
- WS2: `crates/postgres/src/{oncall,push}.rs`, `crates/postgres/tests/push.rs`, `crates/postgres/tests/oncall.rs`
- WS3: `crates/infra/src/push.rs`, `apps/server/src/cli.rs`
- WS4: `crates/api/src/push_routes.rs`, `crates/api/tests/push_routes.rs`, `web/public/sw.js`,
  `web/src/data/push.ts`, `web/src/pages/settings/Preferences.tsx`, `web/tests/push.test.ts`, sign-out file in `web/src/auth/`

Orchestrator-owned (sub-agents report the line they need): every `Cargo.toml`, `lib.rs`/`mod.rs`,
`crates/application/src/registry.rs`, `crates/api/src/lib.rs`, the migration, `apps/server/src/{main,adapters,config}.rs`.

Regenerated at integration: `Cargo.lock` (`cargo build`), `web/pnpm-lock.yaml` if touched (`pnpm -C web install`).

Each sub-agent builds with its own `CARGO_TARGET_DIR` (`target/ws<N>`).

## Risks

- Network sends happen inside the tick transaction, as mail already does. With 10 devices and a 5 s
  timeout, a tick can hold the transaction ~50 s in the worst case. Accepted for now, same debt as mail
  (audit 2026-11-27). Sends to one account run one after the other: the domain has no futures crate.
- iOS only delivers Web Push to a PWA installed on the home screen (iOS 16.4+).

## Verify (exit)

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
pnpm -C web lint && pnpm -C web test && pnpm -C web build
```

## Decision log

- Push is a second outbox row, not a side effect of the mail row: it reuses retries, and a mail
  relay that is down does not repeat pushes on every retry. Rejected: push once on attempt 0.
- `web-push-native` over hand-written RFC 8291: same RustCrypto versions as our lock, no OpenSSL.
  Its `vapid` feature pulls `jwt-simple`; we sign with `jsonwebtoken` instead.
- Allowlist of push services over the webhook private-address guard: the endpoint comes from the
  browser, so a closed list removes the SSRF surface.
- `sw.js` is copied as is by Vite, so a syntax error there passes the build: `web/tests/push.test.ts`
  compiles it.
