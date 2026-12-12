use ferristrace_domain::digest::{Claim, Reader};
use ferristrace_domain::{AccountId, DigestBook, Settlement, TenantId};
use ferristrace_infra::FixedClock;
use ferristrace_postgres::{CONTROL_PLANE, Postgres};
use jiff::civil::date;
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

#[macro_use]
mod backend;

const NOW: u64 = 1_700_000_000;
const NOW_MS: u64 = NOW * 1_000;

async fn control_plane(schema: &str) -> Option<PgPool> {
    let url = backend::url()?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connecting to postgres");
    sqlx::query(AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(&pool)
    .await
    .expect("dropping a leftover schema");
    sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&pool)
        .await
        .expect("creating the test schema");
    pool.close().await;

    let owned = schema.to_owned();
    let scoped = PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |connection, _| {
            let schema = owned.clone();
            Box::pin(async move {
                sqlx::query(AssertSqlSafe(format!("SET search_path TO {schema}")))
                    .execute(connection)
                    .await
                    .map(|_| ())
            })
        })
        .connect(&url)
        .await
        .expect("connecting to the test schema");
    CONTROL_PLANE
        .run(&scoped)
        .await
        .expect("the migrations apply");
    Some(scoped)
}

fn backend_of(pool: &PgPool) -> Postgres<FixedClock> {
    Postgres::new(pool.clone(), FixedClock::at(NOW))
}

async fn an_account(pool: &PgPool, email: &str) -> AccountId {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO accounts (id, email) VALUES ($1, $2)")
        .bind(id)
        .bind(email)
        .execute(pool)
        .await
        .expect("an account");
    AccountId::new(id)
}

async fn an_org(pool: &PgPool, name: &str, owner_email: &str) -> (TenantId, AccountId) {
    let owner = an_account(pool, owner_email).await;
    let org = backend::memberships(&backend_of(pool))
        .found(name, owner_email)
        .await
        .expect("the organisation is founded");
    (org, owner)
}

async fn joins(pool: &PgPool, org: TenantId, account: AccountId) {
    sqlx::query("INSERT INTO org_members (org_id, account_id, role) VALUES ($1, $2, 'member')")
        .bind(org.as_uuid())
        .bind(account.as_uuid())
        .execute(pool)
        .await
        .expect("a member");
}

async fn wants(pool: &PgPool, account: AccountId, digest: Option<bool>, email: Option<bool>) {
    sqlx::query(
        "UPDATE accounts SET notify_weekly_digest = $2, notify_email_enabled = $3 WHERE id = $1",
    )
    .bind(account.as_uuid())
    .bind(digest)
    .bind(email)
    .execute(pool)
    .await
    .expect("the preferences are kept");
}

async fn lives_in(pool: &PgPool, account: AccountId, timezone: &str) {
    sqlx::query("UPDATE accounts SET timezone = $2 WHERE id = $1")
        .bind(account.as_uuid())
        .bind(timezone)
        .execute(pool)
        .await
        .expect("the timezone is kept");
}

#[tokio::test]
async fn the_readers_are_the_members_with_the_digest_and_email_on() {
    let Some(pool) = control_plane("digest_readers").await else {
        return;
    };
    let (org, owner) = an_org(&pool, "Acme", "owner@acme.test").await;
    sqlx::query("UPDATE orgs SET timezone = 'America/New_York' WHERE id = $1")
        .bind(org.as_uuid())
        .execute(&pool)
        .await
        .expect("the organisation timezone");
    let muted = an_account(&pool, "muted@acme.test").await;
    let silent = an_account(&pool, "silent@acme.test").await;
    let local = an_account(&pool, "local@acme.test").await;
    for member in [muted, silent, local] {
        joins(&pool, org, member).await;
    }
    wants(&pool, owner, Some(true), None).await;
    lives_in(&pool, owner, "Europe/Paris").await;
    wants(&pool, muted, Some(true), Some(false)).await;
    wants(&pool, silent, None, Some(true)).await;
    wants(&pool, local, Some(true), Some(true)).await;
    let pg = backend_of(&pool);

    let mut readers =
        committed!(pg, |inbox: Inbox| inbox.readers().await).expect("the readers are listed");
    readers.sort_by(|left, right| left.email.as_str().cmp(right.email.as_str()));

    let shown: Vec<_> = readers
        .iter()
        .map(
            |Reader {
                 email,
                 org_name,
                 timezone,
                 org: of,
                 ..
             }| { (email.as_str(), &**org_name, timezone.as_deref(), *of == org) },
        )
        .collect();
    assert_eq!(
        shown,
        vec![
            ("local@acme.test", "Acme", Some("America/New_York"), true),
            ("owner@acme.test", "Acme", Some("Europe/Paris"), true),
        ]
    );
}

#[tokio::test]
async fn a_digest_is_claimed_once_a_week_and_again_only_for_a_due_retry() {
    let Some(pool) = control_plane("digest_claims").await else {
        return;
    };
    let (org, owner) = an_org(&pool, "Acme", "owner@acme.test").await;
    let pg = backend_of(&pool);
    let monday = Claim {
        account: owner,
        org,
        week: date(2026, 12, 14),
    };
    let next_monday = Claim {
        week: date(2026, 12, 21),
        ..monday
    };
    let retry = Settlement::Retry {
        next_at_ms: NOW_MS + 60_000,
        error: "the relay refused".into(),
    };

    let claimed = committed!(pg, |inbox: Inbox| {
        let first = inbox.claim(&monday, NOW_MS).await;
        inbox.settle(&monday, 1, &retry).await.expect("settled");
        first
    });
    let early = committed!(pg, |inbox: Inbox| inbox
        .claim(&monday, NOW_MS + 59_000)
        .await);
    let due = committed!(pg, |inbox: Inbox| {
        let due = inbox.claim(&monday, NOW_MS + 60_000).await;
        inbox
            .settle(&monday, 2, &Settlement::Sent)
            .await
            .expect("settled");
        due
    });
    let after_sent = committed!(pg, |inbox: Inbox| inbox
        .claim(&monday, NOW_MS + 3_600_000)
        .await);
    let next_week = committed!(pg, |inbox: Inbox| inbox
        .claim(&next_monday, NOW_MS + 3_600_000)
        .await);

    assert_eq!(claimed, Ok(Some(0)));
    assert_eq!(early, Ok(None));
    assert_eq!(due, Ok(Some(1)));
    assert_eq!(after_sent, Ok(None));
    assert_eq!(next_week, Ok(Some(0)));
    let kept: (i32, Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT attempts, retry_at_ms, last_error FROM weekly_digests WHERE week = '2026-12-14'",
    )
    .fetch_one(&pool)
    .await
    .expect("the claim is kept");
    assert_eq!(kept, (2, None, None));
}

#[tokio::test]
async fn an_abandoned_digest_keeps_its_error_and_is_never_claimed_again() {
    let Some(pool) = control_plane("digest_abandoned").await else {
        return;
    };
    let (org, owner) = an_org(&pool, "Acme", "owner@acme.test").await;
    let pg = backend_of(&pool);
    let monday = Claim {
        account: owner,
        org,
        week: date(2026, 12, 14),
    };

    committed!(pg, |inbox: Inbox| {
        inbox.claim(&monday, NOW_MS).await.expect("claimed");
        inbox
            .settle(
                &monday,
                5,
                &Settlement::Abandoned {
                    error: "no mail relay is configured".into(),
                },
            )
            .await
            .expect("settled");
    });
    let again = committed!(pg, |inbox: Inbox| inbox
        .claim(&monday, NOW_MS + 86_400_000)
        .await);

    assert_eq!(again, Ok(None));
    let error: Option<String> =
        sqlx::query_scalar("SELECT last_error FROM weekly_digests WHERE week = '2026-12-14'")
            .fetch_one(&pool)
            .await
            .expect("the claim is kept");
    assert_eq!(error.as_deref(), Some("no mail relay is configured"));
}
