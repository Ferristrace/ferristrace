# Weekly digest

Goal
  An account that turned on "Weekly digest" gets one email per organisation it
  belongs to, on Monday morning in its own timezone, with the week's top
  errors, its slowest services and the organisation's usage this month.

Decisions
  D1  The switch stays; the server builds and sends the email (#452).
  D2  Recipients: an account with `weekly_digest` on and `email_enabled` on (the
      "Email" switch silences every email, the digest included). One email per
      organisation the account is a member of.
  D3  Due on the local Monday from 09:00 until the end of that day. Local means
      the account timezone, else the organisation timezone, else UTC. A name
      jiff does not know reads as UTC. A Monday the server missed is not caught
      up later in the week.
  D4  At most one digest per (account, organisation, local Monday). The claim
      lives in Postgres (`weekly_digests`). A failed send retries with the
      alert backoff (`settlement_after`) while the Monday lasts, then stops.
  D5  The window is the 7 days before the send.
  D6  Sections:
      - errors: the 5 exception groups seen most over the window;
      - slowest services: the 5 services with the highest p95 over the window,
        with their request count;
      - usage: bytes ingested this month, and the percent of the plan's
        included volume when the plan has one (as on Settings > Usage).
      The issue store sorts by last seen, so the errors read the 500 most
      recent groups of the week and rank them by count.
  D7  A store the server does not run (no span or issue store) leaves its
      section "not available"; the digest is still sent.
  D8  One job, every minute, under `Duty::Digest`; at most `DRAIN_BATCH` (50)
      digests per tick, the rest go on the next tick.
  D9  The email links to /issues, /services, /settings/usage and, to turn it
      off, /settings/preferences. The web shows the active organisation, so a
      member of several organisations may land on another one (accepted).

Invariants
  - A digest is never sent twice for one (account, org, local Monday).   [test: postgres]
  - An account with the digest or email switch off gets nothing.         [test: postgres]
  - Nothing is sent outside the local Monday 09:00..24:00.               [test: domain]
  - A failed send is retried, then abandoned; never retried after Monday.[test: domain]

Out of scope
  - A per-organisation choice, a different day or hour.
  - Section content beyond D6 (deploys, incidents, alerts fired).
  - French wording.

Frozen contracts (domain, crates/domain/src/digest)
  struct Reader { account: AccountId, email: Email, org: TenantId, org_name: Box<str>, timezone: Option<Box<str>> }
  struct Claim  { account, org, week: jiff::civil::Date, attempts: u32 }
  struct Sections { errors: Section<Vec<TopError>>, slowest: Section<Vec<SlowService>>, usage: Usage }
  struct Usage  { used_bytes, included_bytes: Option<u64> }  .percent()
  struct Digest { org_name, from_ms, to_ms, sections: Sections }
  enum Section<T> { Ready(T), Unavailable }
  enum Mailed { Skipped, Worked { sent, retried, abandoned } }
  trait DigestBook   { readers(); claim(&Claim, now_ms) -> Option<u32>;
                       settle(&Claim, attempts, &Settlement) }    (Postgres inbox repo)
  trait DigestSource { sections(org, window) -> Sections }    (application)
  trait DigestMailer { send_digest(&Email, &Digest) }          (infra SMTP)
  Postman::tick(now) — the job.

Verify (exit)
  cargo fmt --check
  cargo clippy --workspace --all-targets -j 2 -- -D warnings
  cargo test -p ferristrace-domain -j 2 digest
  cargo test -p ferristrace-infra -j 2 mail
  cargo test -p ferristrace-postgres -j 2 --test digest   (needs DATABASE_URL)
  cargo test --workspace -j 2
