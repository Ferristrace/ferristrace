use ferristrace_domain::{
    Created, Forge, LinkedService, ProjectId, ProjectName, Projects, Repository, RuntimeRoot,
    SourceLink, SourceLinks, SourceRoot, TagPrefix, TenantId,
};
use ferristrace_infra::FixedClock;
use ferristrace_postgres::{CONTROL_PLANE, Postgres};
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

#[macro_use]
mod backend;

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

fn over(pool: &PgPool) -> Postgres<FixedClock> {
    Postgres::new(pool.clone(), FixedClock::at(1_700_000_000))
}

async fn a_project(pool: &PgPool, owner: &str) -> (TenantId, ProjectId) {
    sqlx::query("INSERT INTO accounts (id, email) VALUES ($1, $2)")
        .bind(Uuid::new_v4())
        .bind(owner)
        .execute(pool)
        .await
        .expect("inserting an account");
    let pg = over(pool);
    let org = backend::memberships(&pg)
        .found("Acme", owner)
        .await
        .expect("the organisation is founded");
    let projects = backend::projects(&pg);
    let name = ProjectName::try_from("shop").expect("a name");
    let made = projects.create(org, &name).await.expect("created");
    assert_eq!(made, Created::Done);
    let project = projects
        .of(org)
        .await
        .expect("read")
        .into_iter()
        .find(|project| &*project.name == "shop")
        .expect("the project")
        .id;
    (org, project)
}

fn a_service(name: &str) -> LinkedService {
    LinkedService::try_from(name).expect("a name")
}

fn a_link(service: Option<&str>, forge: Forge, url: &str) -> SourceLink {
    SourceLink {
        service: service.map(a_service),
        repository: Repository::at(forge, url).expect("a url"),
        tag_prefix: TagPrefix::try_from("v").expect("a prefix"),
        runtime_root: RuntimeRoot::try_from("/app").expect("a folder"),
        source_root: SourceRoot::try_from("services/api").expect("a folder"),
    }
}

#[tokio::test]
async fn spec_source_2_a_project_holds_a_default_link_and_one_per_service_the_default_first() {
    let Some(pool) = control_plane("source_links_kept").await else {
        return;
    };
    let (org, shop) = a_project(&pool, "owner@example.com").await;
    let pg = over(&pool);
    let links = backend::source_links(&pg);
    let api = a_link(
        Some("api"),
        Forge::Gitlab,
        "https://git.acme.internal/a/b/c",
    );
    let default = a_link(None, Forge::Github, "https://github.com/acme/shop");
    let web = a_link(Some("web"), Forge::Github, "https://github.com/acme/web");

    assert_eq!(links.of(org, shop).await, Ok(Some(Vec::new())));
    for link in [&web, &default, &api] {
        assert_eq!(links.put(org, shop, link).await, Ok(true));
    }

    assert_eq!(links.of(org, shop).await, Ok(Some(vec![default, api, web])));
}

#[tokio::test]
async fn spec_source_3_setting_a_link_again_replaces_it_with_or_without_a_service() {
    let Some(pool) = control_plane("source_links_replaced").await else {
        return;
    };
    let (org, shop) = a_project(&pool, "owner@example.com").await;
    let pg = over(&pool);
    let links = backend::source_links(&pg);

    for service in [None, Some("api")] {
        for url in ["https://github.com/acme/old", "https://github.com/acme/new"] {
            links
                .put(org, shop, &a_link(service, Forge::Github, url))
                .await
                .expect("linked");
        }
    }

    assert_eq!(
        links.of(org, shop).await,
        Ok(Some(vec![
            a_link(None, Forge::Github, "https://github.com/acme/new"),
            a_link(Some("api"), Forge::Github, "https://github.com/acme/new"),
        ]))
    );
}

#[tokio::test]
async fn spec_source_4_removing_the_link_of_a_service_leaves_the_default_one() {
    let Some(pool) = control_plane("source_links_removed").await else {
        return;
    };
    let (org, shop) = a_project(&pool, "owner@example.com").await;
    let pg = over(&pool);
    let links = backend::source_links(&pg);
    let default = a_link(None, Forge::Github, "https://github.com/acme/shop");
    let api = a_link(Some("api"), Forge::Github, "https://github.com/acme/api");
    for link in [&default, &api] {
        links.put(org, shop, link).await.expect("linked");
    }

    assert_eq!(
        links.remove(org, shop, Some(&a_service("api"))).await,
        Ok(true)
    );
    assert_eq!(
        links.remove(org, shop, Some(&a_service("api"))).await,
        Ok(false)
    );
    assert_eq!(links.of(org, shop).await, Ok(Some(vec![default])));
    assert_eq!(links.remove(org, shop, None).await, Ok(true));
    assert_eq!(links.of(org, shop).await, Ok(Some(Vec::new())));
}

#[tokio::test]
async fn another_organisation_neither_reads_nor_changes_the_links() {
    let Some(pool) = control_plane("source_links_isolated").await else {
        return;
    };
    let (org, shop) = a_project(&pool, "owner@example.com").await;
    let (stranger, _) = a_project(&pool, "stranger@example.com").await;
    let pg = over(&pool);
    let links = backend::source_links(&pg);
    let ours = a_link(None, Forge::Github, "https://github.com/acme/shop");
    links.put(org, shop, &ours).await.expect("linked");

    let theirs = a_link(None, Forge::Github, "https://github.com/evil/shop");
    assert_eq!(links.of(stranger, shop).await, Ok(None));
    assert_eq!(links.put(stranger, shop, &theirs).await, Ok(false));
    assert_eq!(links.remove(stranger, shop, None).await, Ok(false));
    assert_eq!(links.of(org, shop).await, Ok(Some(vec![ours])));
}

#[tokio::test]
async fn the_links_leave_with_their_project() {
    let Some(pool) = control_plane("source_links_cascade").await else {
        return;
    };
    let (org, shop) = a_project(&pool, "owner@example.com").await;
    let pg = over(&pool);
    backend::source_links(&pg)
        .put(
            org,
            shop,
            &a_link(None, Forge::Github, "https://github.com/acme/shop"),
        )
        .await
        .expect("linked");

    backend::projects(&pg)
        .forget(org, shop)
        .await
        .expect("forgotten");

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM project_source_links")
        .fetch_one(&pool)
        .await
        .expect("counted");
    assert_eq!(left, 0);
}
