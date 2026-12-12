# Alert runbook

Goal
  A rule says what to do when it fires. The person paged at night reads it in
  the notification and on the incident the alert opened.

Decisions
  D1  A rule carries an optional runbook: Markdown or a bare link, at most
      4000 bytes after trim. Blank means none. It lives in the rule definition
      (JSON), so no migration; a rule stored before reads as none.
  D2  Sent only when the alert moves to firing, pending or no data, never on
      resolution (like the mentions).
  D3  Email: a "What to do" block after the facts, as written.
  D4  Slack and Discord: one full-width "What to do" field, first after the
      title, cut to the field limit (900 characters).
      It is not one of the facts a channel design can hide.
  D5  Webhook: `runbook` (string or null) in every payload, resolution included;
      a machine decides for itself.
  D6  Page email for an alert: the runbook of the rule that paged.
  D7  Incident page: a "Runbook" card rendered as Markdown when the incident
      was opened from an alert whose rule has one (the rule as it is now).
  D8  Rule editor: an optional text area; the rule page renders it.

Invariants
  - At most 4000 bytes, never blank.                         [type: Runbook]
  - A patch can set, keep or clear the runbook.             [test: domain]
  - Nothing is sent on resolution except in the webhook.    [test: infra]
  - Markdown from the runbook is never rendered as raw HTML. [web: Markdown]

Out of scope
  - Push notifications (#459, not merged), the MCP tools.
  - Runbook templates or variables.

Frozen contracts
  domain alerts:  Runbook (TryFrom<&str>, as_str), MAX_RUNBOOK_BYTES = 4000,
                  BadRule::Runbook { max }
                  DefinitionParts.runbook: Option<Runbook>, Definition::runbook()
                  RulePatch.runbook: Option<Option<Runbook>>
                  Dispatch.runbook: Option<Box<str>>
  domain oncall:  PageDispatch.runbook: Option<Box<str>>
  domain incidents: AlertRef.runbook: Option<Box<str>>
  api:            rule body `runbook: string | null` (in and out);
                  incident `alert.runbook: string | null`

Verify (exit)
  cargo fmt --check
  cargo clippy --workspace --all-targets -j 2 -- -D warnings
  cargo test --workspace -j 2 --no-fail-fast   (Postgres required)
  cd web && npm run lint && npm test
