use ferristrace_domain::{
    AccountId, ApiKeys, ApiSecret, IngestKey, KeyExpiries, KeyExpiry, KeyName, KeyScope, KeyScopes,
    ProjectId, ProjectName, Projects, ReadGrant, TenantDirectory, TenantId, UnixSeconds,
    UnknownKey,
};
use ferristrace_infra::FixedClock;
use ferristrace_postgres::{CONTROL_PLANE, Postgres, PostgresDirectory};
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, PgPool, Row};
use uuid::Uuid;

#[macro_use]
mod backend;

const NOW: u64 = 1_700_000_000;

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

async fn an_org(pool: &PgPool, owner: &str) -> (TenantId, AccountId) {
    let account = Uuid::new_v4();
    sqlx::query("INSERT INTO accounts (id, email) VALUES ($1, $2)")
        .bind(account)
        .bind(owner)
        .execute(pool)
        .await
        .expect("inserting an account");
    let org = backend::memberships(&backend_of(pool))
        .found("Acme", owner)
        .await
        .expect("the organisation is founded");
    (org, AccountId::new(account))
}

async fn a_project(pool: &PgPool, org: TenantId, name: &str) -> ProjectId {
    let pg = backend_of(pool);
    let projects = backend::projects(&pg);
    projects
        .create(org, &ProjectName::try_from(name).expect("a slug"))
        .await
        .expect("the create");
    projects
        .of(org)
        .await
        .expect("the projects")
        .into_iter()
        .find(|project| &*project.name == name)
        .expect("the project is there")
        .id
}

fn a_name(spelling: &str) -> KeyName {
    KeyName::try_from(spelling).expect("a name")
}

fn scopes(of: &[KeyScope]) -> KeyScopes {
    KeyScopes::new(of).expect("scopes")
}

fn as_ingest(secret: &ApiSecret) -> IngestKey {
    IngestKey::from_plaintext(secret.exposed())
}

#[tokio::test]
async fn an_issued_key_is_listed_with_its_name_scopes_and_creator_but_no_secret() {
    let Some(pool) = control_plane("api_keys_issue").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let storefront = a_project(&pool, org, "storefront").await;
    let keys = backend::api_keys(&pg);

    let issued = keys
        .issue(
            org,
            Some(storefront),
            &a_name("edge collector"),
            &scopes(&[KeyScope::Read, KeyScope::Ingest]),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let listed = keys.list(org).await.expect("the list");

    let (prefix, secret) = issued.secret.split().expect("a well formed secret");
    assert_eq!(prefix, &*issued.key.prefix);
    assert!(prefix.starts_with("ft_live_") && prefix.len() == "ft_live_".len() + 12);
    assert_eq!(secret.len(), 64);
    assert_eq!(listed, vec![issued.key.clone()]);
    assert_eq!(&*listed[0].name, "edge collector");
    assert_eq!(listed[0].project, Some(storefront));
    assert_eq!(
        listed[0].scopes.as_slice(),
        &[KeyScope::Ingest, KeyScope::Read]
    );
    assert_eq!(listed[0].created_by, Some(owner));
    assert_eq!(listed[0].last_used_at_unix_nanos, None);
    assert!(listed[0].created_at_unix_nanos > 1_600_000_000_000_000_000);
    let stored: Vec<u8> = sqlx::query("SELECT secret_digest FROM api_keys WHERE prefix = $1")
        .bind(prefix)
        .fetch_one(&pool)
        .await
        .expect("the row")
        .get("secret_digest");
    assert_ne!(stored, secret.as_bytes(), "only a digest is kept");
}

#[tokio::test]
async fn a_read_key_grants_its_organisation_and_project_and_notes_its_use() {
    let Some(pool) = control_plane("api_keys_grant").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let storefront = a_project(&pool, org, "storefront").await;
    let keys = backend::api_keys(&pg);
    let issued = keys
        .issue(
            org,
            Some(storefront),
            &a_name("dashboards"),
            &scopes(&[KeyScope::Read]),
            owner,
            None,
        )
        .await
        .expect("the issue");

    let grant = keys.grant_for(&issued.secret).await.expect("a lookup");

    assert_eq!(
        grant,
        Some(ReadGrant {
            org,
            project: Some(storefront),
        })
    );
    let listed = keys.list(org).await.expect("the list");
    assert_eq!(listed[0].last_used_at_unix_nanos, Some(NOW * 1_000_000_000));
}

#[tokio::test]
async fn an_ingest_key_a_wrong_secret_and_a_malformed_one_grant_nothing() {
    let Some(pool) = control_plane("api_keys_refuse").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let keys = backend::api_keys(&pg);
    let ingest = keys
        .issue(
            org,
            None,
            &a_name("collector"),
            &KeyScopes::ingest(),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let read = keys
        .issue(
            org,
            None,
            &a_name("dashboards"),
            &scopes(&[KeyScope::Read]),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let (prefix, _) = read.secret.split().expect("a secret");
    let wrong = ApiSecret::from_plaintext(&format!("{prefix}.{}", "0".repeat(64)));

    assert_eq!(keys.grant_for(&ingest.secret).await, Ok(None));
    assert_eq!(keys.grant_for(&wrong).await, Ok(None));
    assert_eq!(
        keys.grant_for(&ApiSecret::from_plaintext("not-a-key"))
            .await,
        Ok(None)
    );
}

#[tokio::test]
async fn a_read_only_key_does_not_resolve_through_the_ingest_directory() {
    let Some(pool) = control_plane("api_keys_directory").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let keys = backend::api_keys(&pg);
    let read = keys
        .issue(
            org,
            None,
            &a_name("dashboards"),
            &scopes(&[KeyScope::Read]),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let both = keys
        .issue(
            org,
            None,
            &a_name("everything"),
            &scopes(&[KeyScope::Ingest, KeyScope::Read]),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let directory = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW));

    let refused = directory.resolve(&as_ingest(&read.secret)).await;
    let resolved = directory.resolve(&as_ingest(&both.secret)).await;

    assert_eq!(refused, Err(UnknownKey));
    assert_eq!(resolved.map(|scope| scope.tenant), Ok(org));
}

#[tokio::test]
async fn a_key_issued_from_the_command_line_ingests_and_reads_nothing() {
    let Some(pool) = control_plane("api_keys_cli").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, _) = an_org(&pool, "owner@example.com").await;
    let directory = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW));

    let issued = directory.issue(org, None).await.expect("the issue");
    let listed = backend::api_keys(&pg).list(org).await.expect("the list");

    assert_eq!(
        directory.resolve(&issued).await.map(|scope| scope.tenant),
        Ok(org)
    );
    assert_eq!(
        backend::api_keys(&pg)
            .grant_for(&ApiSecret::from_plaintext(issued.exposed()))
            .await,
        Ok(None)
    );
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].scopes, KeyScopes::ingest());
    assert_eq!(listed[0].created_by, None);
}

#[tokio::test]
async fn a_revoked_key_neither_grants_nor_ingests_nor_is_listed() {
    let Some(pool) = control_plane("api_keys_revoke").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let keys = backend::api_keys(&pg);
    let issued = keys
        .issue(
            org,
            None,
            &a_name("everything"),
            &scopes(&[KeyScope::Ingest, KeyScope::Read]),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let directory = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW));
    assert!(directory.resolve(&as_ingest(&issued.secret)).await.is_ok());

    let revoked = keys.revoke(org, issued.key.id).await.expect("the revoke");
    let again = keys
        .revoke(org, issued.key.id)
        .await
        .expect("a second revoke");

    assert!(revoked);
    assert!(!again, "a revoked key is not revoked twice");
    assert_eq!(keys.grant_for(&issued.secret).await, Ok(None));
    assert_eq!(
        directory.resolve(&as_ingest(&issued.secret)).await,
        Err(UnknownKey)
    );
    assert_eq!(keys.list(org).await, Ok(Vec::new()));
}

#[tokio::test]
async fn one_organisation_neither_lists_nor_revokes_the_keys_of_another() {
    let Some(pool) = control_plane("api_keys_tenancy").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (mine, owner) = an_org(&pool, "mine@example.com").await;
    let (theirs, _) = an_org(&pool, "theirs@example.com").await;
    let keys = backend::api_keys(&pg);
    let issued = keys
        .issue(
            mine,
            None,
            &a_name("collector"),
            &KeyScopes::ingest(),
            owner,
            None,
        )
        .await
        .expect("the issue");

    assert_eq!(keys.list(theirs).await, Ok(Vec::new()));
    assert_eq!(keys.revoke(theirs, issued.key.id).await, Ok(false));
    assert_eq!(keys.list(mine).await.map(|listed| listed.len()), Ok(1));
}

fn expiring_in(seconds: u64) -> KeyExpiry {
    KeyExpiry::after((NOW + seconds) * 1_000, UnixSeconds::new(NOW)).expect("a later instant")
}

fn nanos_in(seconds: u64) -> u64 {
    (NOW + seconds) * 1_000_000_000
}

async fn soonest(
    pg: &Postgres<FixedClock>,
    org: TenantId,
    project: Option<ProjectId>,
) -> Option<u64> {
    committed!(*pg, |keys: ApiKeys| keys.soonest_expiry(org, project).await)
        .expect("the soonest expiry")
}

#[tokio::test]
async fn a_key_issued_with_an_expiry_lists_it_and_one_without_lists_none() {
    let Some(pool) = control_plane("api_keys_expiry_listed").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let keys = backend::api_keys(&pg);

    let timed = keys
        .issue(
            org,
            None,
            &a_name("timed"),
            &KeyScopes::ingest(),
            owner,
            Some(expiring_in(3_600)),
        )
        .await
        .expect("the issue");
    let open = keys
        .issue(
            org,
            None,
            &a_name("open"),
            &KeyScopes::ingest(),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let listed = keys.list(org).await.expect("the list");

    assert_eq!(timed.key.expires_at_unix_nanos, Some(nanos_in(3_600)));
    assert_eq!(open.key.expires_at_unix_nanos, None);
    let find = |id| listed.iter().find(|key| key.id == id).expect("listed");
    assert_eq!(
        find(timed.key.id).expires_at_unix_nanos,
        Some(nanos_in(3_600))
    );
    assert_eq!(find(open.key.id).expires_at_unix_nanos, None);
}

#[tokio::test]
async fn an_expired_key_neither_grants_nor_ingests_while_one_not_yet_expired_does() {
    let Some(pool) = control_plane("api_keys_expiry_refused").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let issued = backend::api_keys(&pg)
        .issue(
            org,
            None,
            &a_name("everything"),
            &scopes(&[KeyScope::Ingest, KeyScope::Read]),
            owner,
            Some(expiring_in(1_000)),
        )
        .await
        .expect("the issue");
    let before = Postgres::new(pool.clone(), FixedClock::at(NOW + 999));
    let after = Postgres::new(pool.clone(), FixedClock::at(NOW + 1_001));

    let live = backend::api_keys(&before).grant_for(&issued.secret).await;
    let lapsed = backend::api_keys(&after).grant_for(&issued.secret).await;
    let ingested = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW + 999))
        .resolve(&as_ingest(&issued.secret))
        .await;
    let at_the_instant = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW + 1_000))
        .resolve(&as_ingest(&issued.secret))
        .await;
    let refused = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW + 1_001))
        .resolve(&as_ingest(&issued.secret))
        .await;

    assert_eq!(live, Ok(Some(ReadGrant { org, project: None })));
    assert_eq!(lapsed, Ok(None));
    assert_eq!(ingested.map(|scope| scope.tenant), Ok(org));
    assert_eq!(at_the_instant, Err(UnknownKey));
    assert_eq!(refused, Err(UnknownKey));
}

#[tokio::test]
async fn a_key_without_an_expiry_is_accepted_at_any_time() {
    let Some(pool) = control_plane("api_keys_expiry_none").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let issued = backend::api_keys(&pg)
        .issue(
            org,
            None,
            &a_name("everything"),
            &scopes(&[KeyScope::Ingest, KeyScope::Read]),
            owner,
            None,
        )
        .await
        .expect("the issue");
    let far = Postgres::new(pool.clone(), FixedClock::at(NOW * 2));
    let directory = PostgresDirectory::new(pool.clone(), FixedClock::at(NOW * 2));

    let granted = backend::api_keys(&far).grant_for(&issued.secret).await;

    assert!(matches!(granted, Ok(Some(_))));
    assert!(directory.resolve(&as_ingest(&issued.secret)).await.is_ok());
}

#[tokio::test]
async fn the_soonest_expiry_is_the_smallest_among_the_live_keys_of_the_organisation() {
    let Some(pool) = control_plane("api_keys_soonest").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let (theirs, their_owner) = an_org(&pool, "theirs@example.com").await;
    let keys = backend::api_keys(&pg);
    assert_eq!(soonest(&pg, org, None).await, None);
    for (target, by, name, seconds) in [
        (org, owner, "later", Some(9_000)),
        (org, owner, "sooner", Some(5_000)),
        (org, owner, "never", None),
        (theirs, their_owner, "foreign", Some(100)),
    ] {
        keys.issue(
            target,
            None,
            &a_name(name),
            &KeyScopes::ingest(),
            by,
            seconds.map(expiring_in),
        )
        .await
        .expect("the issue");
    }
    let revoked = keys
        .issue(
            org,
            None,
            &a_name("revoked"),
            &KeyScopes::ingest(),
            owner,
            Some(expiring_in(10)),
        )
        .await
        .expect("the issue");

    assert_eq!(soonest(&pg, org, None).await, Some(nanos_in(10)));

    keys.revoke(org, revoked.key.id).await.expect("the revoke");

    assert_eq!(soonest(&pg, org, None).await, Some(nanos_in(5_000)));
    assert_eq!(soonest(&pg, theirs, None).await, Some(nanos_in(100)));
}

#[tokio::test]
async fn an_expired_key_not_yet_revoked_still_counts_as_the_soonest() {
    let Some(pool) = control_plane("api_keys_soonest_expired").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    backend::api_keys(&pg)
        .issue(
            org,
            None,
            &a_name("lapsing"),
            &KeyScopes::ingest(),
            owner,
            Some(expiring_in(60)),
        )
        .await
        .expect("the issue");
    let later = Postgres::new(pool.clone(), FixedClock::at(NOW + 120));

    assert_eq!(soonest(&later, org, None).await, Some(nanos_in(60)));
}

#[tokio::test]
async fn the_soonest_expiry_of_a_project_ignores_other_projects_but_counts_wide_keys() {
    let Some(pool) = control_plane("api_keys_soonest_project").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let storefront = a_project(&pool, org, "storefront").await;
    let billing = a_project(&pool, org, "billing").await;
    let keys = backend::api_keys(&pg);
    let mut wide = None;
    for (project, name, seconds) in [
        (Some(storefront), "storefront", 5_000),
        (Some(billing), "billing", 100),
        (None, "wide", 7_000),
    ] {
        let issued = keys
            .issue(
                org,
                project,
                &a_name(name),
                &KeyScopes::ingest(),
                owner,
                Some(expiring_in(seconds)),
            )
            .await
            .expect("the issue");
        if project.is_none() {
            wide = Some(issued.key.id);
        }
    }

    assert_eq!(soonest(&pg, org, None).await, Some(nanos_in(100)));
    assert_eq!(
        soonest(&pg, org, Some(storefront)).await,
        Some(nanos_in(5_000))
    );
    assert_eq!(soonest(&pg, org, Some(billing)).await, Some(nanos_in(100)));

    keys.revoke(org, wide.expect("the wide key"))
        .await
        .expect("the revoke");
    let storefront_only = soonest(&pg, org, Some(storefront)).await;

    assert_eq!(storefront_only, Some(nanos_in(5_000)));
}

#[tokio::test]
async fn the_wide_keys_alone_set_the_soonest_expiry_of_a_project_without_keys() {
    let Some(pool) = control_plane("api_keys_soonest_wide").await else {
        return;
    };
    let pg = backend_of(&pool);
    let (org, owner) = an_org(&pool, "owner@example.com").await;
    let storefront = a_project(&pool, org, "storefront").await;
    backend::api_keys(&pg)
        .issue(
            org,
            None,
            &a_name("wide"),
            &KeyScopes::ingest(),
            owner,
            Some(expiring_in(7_000)),
        )
        .await
        .expect("the issue");

    assert_eq!(
        soonest(&pg, org, Some(storefront)).await,
        Some(nanos_in(7_000))
    );
}
