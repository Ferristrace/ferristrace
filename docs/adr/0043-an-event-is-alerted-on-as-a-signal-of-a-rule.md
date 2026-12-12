# 0043. An event is alerted on as a signal of a rule

Status: accepted
Date: 2026-12-11

## Context
Some events could not be alerted on (#441): a service that stops sending telemetry, an exception group seen for the first time, an API key close to its expiry, an organisation close to its ingest quota. Alert rules already route to channels and to the on-call, and keep a silence and a history.

## Decision
Each event is a new kind of `Signal`, observed by the evaluator every minute like the others: `silence`, then `exceptions`, `quota` and `key_expiry`. Each kind yields a number that the rule's condition compares, so every rule keeps one shape.

A silent service is measured as the items it sent over the window: spans, logs and metric points together. A service that sent nothing reads 0 rather than no data, so a rule fires on silence whatever its no-data policy.

## Alternatives rejected
- A separate notifier per event: a second path to channels, paging and silencing, with its own history.
- Watching silence through the no-data state of a trace rule: a service that only logs or only sends metrics would look silent, and the rule would need a policy of `firing` to mean anything.

## Consequences
- Gains: the four events reach Slack, Discord, mail, webhooks and the on-call through the rules people already know.
- Costs: one ClickHouse query per silence rule per minute, over four tables, each read on its primary key prefix.
- What becomes harder: a kind whose value is not a number over a window does not fit; each new kind adds an arm to the codec, the API body and the editor.
