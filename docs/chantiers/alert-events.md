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

## Decisions

- Each event is a `Signal` kind rather than a separate notifier, so routing, paging, silencing and history come for free (ADR 0043).
- PR 2: one notification per window lists every new group; a label per group would add a state row per exception group forever.
- PR 3: the quota is the organisation's, as enforced at ingest; a rule of this kind has no project.
- PR 4: keys get an optional expiry; existing keys keep none. An expired key is refused at ingest and at `/api`.
