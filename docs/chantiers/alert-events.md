# Alerts on events (#441)

Four events become alert rules, each a new `Signal` kind next to traces, logs, metrics and llm. A rule of any kind keeps its condition, window, pending time, severity, channels, page, silence and history. One pull request per kind, in this order.

| PR | Kind | Value observed | Editor default |
|---|---|---|---|
| 1 | `silence` | items (spans, logs, metric points) the service sent over the window | `< 1` over 10 min |
| 2 | `exceptions` | exception groups first seen ever inside the window | `> 0` over 5 min |
| 3 | `quota` | percent of the organisation's monthly allowance used | `>= 80` |
| 4 | `key_expiry` | days left before the soonest expiry among the live keys | `<= 7` |

## PR 1: a silent service

Contracts (frozen):
- `SilenceSignal { service: Box<str> }`, `Signal::Silence`, kind `"silence"`. A blank service is `BadRule::SilentService`.
- Port `ServicePulse::heard(org, project, service, window) -> Result<u64, StoreError>` in `domain::alerts::ports`. The span store implements it (`Stack::SpanStore: ServicePulse`).
- The probe observes one unlabelled value, `Some(heard as f64)`: a silent service reads 0, never no data, so the no-data policy does not decide it.
- Stored and sent as `{"kind":"silence","service":"checkout"}`.
- A deploy of the service joins an incident opened from the rule, as for a trace rule naming it.

`heard` counts, for the tenant and the service (and the project when the rule has one), over `[window.start, window.end)`:
the rows of `spans`, `logs`, `metric_points` and `metric_histograms`. Each count reads the table's primary key prefix (`tenant_id, service_name, time`) where it has one.

Web: a fifth signal, "Silence", with a required service picked from the known services. Picking it sets the condition to `<` `1` and the window to 10 min; the unit reads "items". The summary reads `checkout sent < 1 items over 10 min`.

Acceptance:
1. A rule on a service that sent nothing over the window fires; one that sent a span, a log or a metric point does not.
2. Another tenant's or another project's items do not count.
3. A silence rule without a service is refused with 422, like any other malformed rule.
4. A stored silence rule reads back unchanged.
5. The editor creates and edits a silence rule; the detail shows its summary.

## Workstreams, PR 1

| WS | Owner | Files | State |
|---|---|---|---|
| WS0 contracts | Opus | domain alerts, application stack and probe arm, postgres codec arm, api body arm, `Inert` | done |
| WS1 ClickHouse `heard` | Sonnet | `crates/clickhouse/src/clickhouse/` (new `pulse.rs`), `crates/clickhouse/tests/alert_probe.rs` | done |
| WS2 tests and fakes | Sonnet | domain `value_objects_tests.rs`, postgres codec tests, `crates/api/tests/*.rs` fakes, `crates/api/tests/alert_routes.rs` | done |
| WS3 web | Sonnet | `web/src/pages/alerts/`, `web/src/data/alerts.ts`, `web/tests/` | done |

## PR 2: a new exception group

Contracts (frozen):
- `ExceptionSignal { service: Option<Box<str>> }`, `Signal::Exceptions`, kind `"exceptions"`. No service watches every service.
- Port `NewIssues::first_seen(tenant, project, service, window) -> Result<Vec<Counted>, StoreError>` in `domain::issue::ports`: the exception groups whose first sighting ever falls in `[window.start, window.end)`. The issue store implements it (`Stack::IssueStore: NewIssues`).
- The probe observes one unlabelled value, the number of such groups. The culprits of a firing rule are up to five of them, labelled `<service> <exception type>` with the message as value.
- Stored and sent as `{"kind":"exceptions","service":null}` or with a service name.

`first_seen` must not scan the history of `span_events` every minute. A ClickHouse migration adds `exception_groups`, one row per `(tenant_id, project_id, fingerprint)`, an `AggregatingMergeTree` keeping `min(time)` as `first_seen` and the last service, type and message, fed by a materialized view on `span_events` where `name = 'exception'`, and filled once from the `span_events` already stored. The query reads `exception_groups`, groups by `(project_id, fingerprint)` and keeps the groups whose `min(first_seen)` lies in the window. A group keeps its first sighting after its events expire, so an old exception coming back is not new.

Web: a sixth signal, "New exception", with an optional service ("Any service"). Picking it sets `>` `0` over 5 min; the unit reads "groups". The summary reads `new exception groups > 0 over 5 min`; the scope names the service, or any service.

Acceptance:
1. A group seen for the first time in the window counts; one first seen before the window does not, even if it occurs again inside it.
2. Another tenant's, project's or service's groups do not count.
3. Groups stored before the migration are not new.
4. A stored exceptions rule reads back unchanged; the API accepts it with and without a service.
5. A firing rule's culprits name the new groups.

## Workstreams, PR 2

One agent compiles at a time.

| WS | Owner | Files | State |
|---|---|---|---|
| WS0 contracts | Opus | domain alerts and issue ports, application stack and probe arms, postgres codec arm, api body arm, `Inert` | done |
| WS1 ClickHouse and tests | Sonnet | `crates/clickhouse/` (migration, `first_seen`), test fakes, domain, codec, api and application tests | done |
| WS2 web | Sonnet | `web/src/pages/alerts/`, `web/src/data/alerts.ts`, `web/tests/` | done |

## PR 3: an organisation close to its quota

Contracts (frozen):
- `Signal::Quota`, a unit variant, kind `"quota"`. It names no service and never groups.
- `Allowances::of(tenant) -> Option<Allowance>` is public. `Allowance::percent_used(used) -> Option<f64>`: `None` when unlimited, `100.0` for an allowance of 0, else `used * 100 / limit`.
- `SignalReaders` takes a seventh type parameter `U: UsageReader`, defaulting to `Unmetered` (which reads 0 used). `SignalReaders::new` leaves the quota out; `.with_quota(Option<&Allowances>, &U)` adds it. Without it a quota rule is `ProbeError::Unavailable`.
- The probe reads the organisation's allowance and its usage this billing month (`UsageReader::used`). No allowance or an unlimited one reads no data. The rule's project and window do not change the value.
- `Ferristrace::with_allowances(Option<Allowances>)`. The server builds one `Allowances` handle, refreshed every twenty seconds, and gives it to both the ingest quota (`StaticQuota::sharing`) and the app.
- Stored and sent as `{"kind":"quota"}`.

Web: a seventh signal, "Quota", with no scope. Picking it sets `>=` `80`, clears the project and hides the project and window fields, in the editor and in the detail; the unit reads "%". The summary reads `monthly quota used >= 80 %`; the scope reads "organisation"; the link opens the usage page.

Acceptance:
1. An organisation that used 80 of its 100 bytes reads 80; a rule `>= 80` fires and one `>= 90` does not.
2. An unlimited organisation, or one without an allowance, reads no data.
3. Another organisation's usage does not count.
4. A stored quota rule reads back unchanged; the API accepts `{"kind":"quota"}`.
5. An allowance refreshed for ingest is the one the alerts read.
6. The editor creates and edits a quota rule; the detail shows its summary.

## Workstreams, PR 3

One agent compiles at a time.

| WS | Owner | Files | State |
|---|---|---|---|
| WS0 contracts | Opus | domain signal and quota, application probe and app, postgres codec arm, api body arm, server wiring | done |
| WS1 Rust tests | Sonnet | domain `value_objects_tests.rs` and `quota_tests.rs`, postgres codec tests, `crates/api/tests/alert_routes.rs`, new `crates/application/src/alerts_quota_tests.rs` | done |
| WS2 web | Sonnet | `web/src/pages/alerts/`, `web/src/data/alerts.ts`, `web/tests/` | done |

## PR 4: a key close to its expiry

Contracts (frozen):
- `api_keys.expires_at bigint` (unix nanos), nullable. Existing keys keep none.
- `ApiKey::expires_at_unix_nanos: Option<u64>`. `KeyExpiry::after(at_unix_ms, now) -> Result<KeyExpiry, KeyError>` refuses an instant not after now with `KeyError::ExpiryPassed`.
- `ApiKeys::issue(org, project, name, scopes, by, expiry: Option<KeyExpiry>)`; `KeyRing::issue` and `Ferristrace::issue_key(.., expires_at_ms: Option<u64>)` carry it. The audit entry notes `expires_at_unix_nanos`.
- `POST /api/orgs/{org}/keys` takes an optional `expires_at_ms`; a past one is 422. The listed keys carry `expires_at_ms` or null.
- An expired key is refused at ingest (`PostgresDirectory::resolve`) and at `/api` (`ApiKeys::grant_for`), exactly like a revoked one.
- Port `KeyExpiries::soonest_expiry(org, project) -> Result<Option<u64>, StoreError>` in `domain::access::ports`: the smallest `expires_at` among the organisation's keys not revoked, expired ones included; with a project, only that project's keys and the keys of no project. `AlertRepos` requires it of the api keys repo.
- `Signal::KeyExpiry`, a unit variant, kind `"key_expiry"`. The probe reads `(soonest - window end) / one day` as a fraction of days; no key with an expiry reads no data. An expired key not yet revoked reads negative, so the rule keeps firing until the key is revoked.
- `SignalReaders` takes an eighth type parameter `K: KeyExpiries`, defaulting to `NoKeys`; `.with_keys(&K)` adds it. The evaluator and the preview pass the transaction's api keys.
- Stored and sent as `{"kind":"key_expiry"}`.
- The CLI and the provisioning keys keep no expiry.

Web:
- The key issuance form offers an optional expiry date; the key list shows it, and marks an expired key.
- An eighth signal, "Key expiry", scoped to the rule's project like the others. Picking it sets `<=` `7` and hides the window, in the editor and in the detail; the unit reads "days". The summary reads `days to the soonest key expiry <= 7 days`; the scope reads "keys of the project" or "every key". The link opens the API keys settings.

Acceptance:
1. A key issued with an expiry lists it; one issued with a past expiry is refused with 422; one issued without lists none.
2. An expired key is refused at ingest and at `/api`; a key not yet expired is accepted.
3. `soonest_expiry` returns the smallest expiry among the live keys of the organisation; revoked keys and other organisations' keys do not count; with a project, another project's keys do not count.
4. A key expiring in 5 days reads 5 (to the window end); a rule `<= 7` fires, `<= 3` does not; no key with an expiry reads no data.
5. A stored key expiry rule reads back unchanged; the API accepts `{"kind":"key_expiry"}`.
6. The editor creates and edits a key expiry rule; the key form issues a key with an expiry.

## Workstreams, PR 4

One agent compiles at a time.

| WS | Owner | Files | State |
|---|---|---|---|
| WS0 contracts | Opus | domain access and alerts, application probe, issue use case and registry, api key and alert bodies, codec arm | done |
| WS1 Postgres and compile | Sonnet | `crates/postgres/` (migration, `api_keys.rs`, `keys.rs`), every `ApiKeys` fake and `ApiKey` literal | done |
| WS2 Rust tests | Sonnet | domain, postgres, application and api tests for the acceptance lines | done |
| WS3 web | Sonnet | `web/src/` key settings and alerts, `web/tests/` | done |

## Decisions

- Each event is a `Signal` kind rather than a separate notifier, so routing, paging, silencing and history come for free (ADR 0043).
- PR 2: one notification per window lists every new group; a label per group would add a state row per exception group forever.
- PR 3: the quota is the organisation's, as enforced at ingest; a rule of this kind has no project.
- PR 4: keys get an optional expiry; existing keys keep none. An expired key is refused at ingest and at `/api`.
