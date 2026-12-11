use ferristrace_domain::{AccountId, Device, Devices, MAX_DEVICES, PushEndpoint, PushKeys};
use ferristrace_infra::FixedClock;
use ferristrace_postgres::{CONTROL_PLANE, Postgres};
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

#[macro_use]
mod backend;

const NOW: u64 = 1_793_613_600;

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
    let account = Uuid::new_v4();
    sqlx::query("INSERT INTO accounts (id, email) VALUES ($1, $2)")
        .bind(account)
        .bind(email)
        .execute(pool)
        .await
        .expect("inserting an account");
    AccountId::new(account)
}

fn endpoint(name: &str) -> PushEndpoint {
    PushEndpoint::try_from(format!("https://fcm.googleapis.com/fcm/send/{name}").as_str())
        .expect("an endpoint")
}

fn keys(seed: u8) -> PushKeys {
    let mut point = [seed; 65];
    point[0] = 0x04;
    PushKeys::new(&point, &[seed.wrapping_add(1); 16]).expect("keys")
}

fn device(account: AccountId, name: &str, seed: u8, created_ms: u64) -> Device {
    Device {
        account,
        endpoint: endpoint(name),
        keys: keys(seed),
        created_ms,
    }
}

async fn count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM push_devices")
        .fetch_one(pool)
        .await
        .expect("a count")
}

#[tokio::test]
async fn an_endpoint_registered_by_another_account_belongs_only_to_it() {
    let Some(pool) = control_plane("push_moved").await else {
        return;
    };
    let pg = backend_of(&pool);
    let ada = an_account(&pool, "ada@acme.example.com").await;
    let bob = an_account(&pool, "bob@acme.example.com").await;

    committed!(pg, |devices: Devices| devices
        .keep(&device(ada, "shared", 1, 1_000))
        .await
        .expect("kept"));
    committed!(pg, |devices: Devices| devices
        .keep(&device(bob, "shared", 2, 2_000))
        .await
        .expect("kept"));
    let (of_ada, of_bob) = committed!(pg, |devices: Devices| (
        devices.of(ada).await.expect("listed"),
        devices.of(bob).await.expect("listed")
    ));

    assert!(of_ada.is_empty());
    assert_eq!(of_bob, vec![device(bob, "shared", 2, 2_000)]);
    assert_eq!(count(&pool).await, 1);
}

#[tokio::test]
async fn the_eleventh_device_removes_the_oldest_of_its_account_only() {
    let Some(pool) = control_plane("push_trimmed").await else {
        return;
    };
    let pg = backend_of(&pool);
    let ada = an_account(&pool, "ada@acme.example.com").await;
    let bob = an_account(&pool, "bob@acme.example.com").await;

    committed!(pg, |devices: Devices| {
        devices
            .keep(&device(bob, "bobs", 9, 1))
            .await
            .expect("kept");
        for index in 0..=MAX_DEVICES {
            let at = 1_000 + u64::try_from(index).expect("small");
            devices
                .keep(&device(ada, &format!("ada-{index:02}"), 3, at))
                .await
                .expect("kept");
        }
    });
    let (of_ada, of_bob) = committed!(pg, |devices: Devices| (
        devices.of(ada).await.expect("listed"),
        devices.of(bob).await.expect("listed")
    ));

    assert_eq!(of_ada.len(), MAX_DEVICES);
    assert_eq!(of_ada[0].endpoint, endpoint("ada-01"));
    assert_eq!(of_ada[MAX_DEVICES - 1].endpoint, endpoint("ada-10"));
    assert_eq!(of_bob, vec![device(bob, "bobs", 9, 1)]);
}

#[tokio::test]
async fn a_device_kept_in_the_same_millisecond_as_ten_others_is_not_the_one_trimmed() {
    let Some(pool) = control_plane("push_tied").await else {
        return;
    };
    let pg = backend_of(&pool);
    let ada = an_account(&pool, "ada@acme.example.com").await;

    committed!(pg, |devices: Devices| {
        for index in 0..MAX_DEVICES {
            devices
                .keep(&device(ada, &format!("zz-{index:02}"), 3, 1_000))
                .await
                .expect("kept");
        }
        devices
            .keep(&device(ada, "aa-newest", 3, 1_000))
            .await
            .expect("kept");
    });
    let of_ada = committed!(pg, |devices: Devices| devices
        .of(ada)
        .await
        .expect("listed"));

    assert_eq!(of_ada.len(), MAX_DEVICES);
    assert!(
        of_ada
            .iter()
            .any(|kept| kept.endpoint == endpoint("aa-newest"))
    );
}

#[tokio::test]
async fn only_the_owner_forgets_a_device() {
    let Some(pool) = control_plane("push_forgotten").await else {
        return;
    };
    let pg = backend_of(&pool);
    let ada = an_account(&pool, "ada@acme.example.com").await;
    let bob = an_account(&pool, "bob@acme.example.com").await;
    committed!(pg, |devices: Devices| devices
        .keep(&device(ada, "phone", 1, 1_000))
        .await
        .expect("kept"));

    let stranger = committed!(pg, |devices: Devices| devices
        .forget(bob, &endpoint("phone"))
        .await
        .expect("forgotten"));
    let kept = count(&pool).await;
    let owner = committed!(pg, |devices: Devices| devices
        .forget(ada, &endpoint("phone"))
        .await
        .expect("forgotten"));
    let again = committed!(pg, |devices: Devices| devices
        .forget(ada, &endpoint("phone"))
        .await
        .expect("forgotten"));

    assert!(!stranger);
    assert_eq!(kept, 1);
    assert!(owner);
    assert!(!again);
    assert_eq!(count(&pool).await, 0);
}

#[tokio::test]
async fn a_gone_device_drops_whoever_owns_it_and_a_deleted_account_takes_its_devices() {
    let Some(pool) = control_plane("push_gone").await else {
        return;
    };
    let pg = backend_of(&pool);
    let ada = an_account(&pool, "ada@acme.example.com").await;
    let bob = an_account(&pool, "bob@acme.example.com").await;
    committed!(pg, |devices: Devices| {
        devices
            .keep(&device(ada, "phone", 1, 1_000))
            .await
            .expect("kept");
        devices
            .keep(&device(bob, "tablet", 2, 1_000))
            .await
            .expect("kept");
    });

    committed!(pg, |devices: Devices| devices
        .drop_gone(&endpoint("phone"))
        .await
        .expect("dropped"));
    let after_drop = committed!(pg, |devices: Devices| devices
        .of(ada)
        .await
        .expect("listed"));
    sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(bob.as_uuid())
        .execute(&pool)
        .await
        .expect("the account goes");

    assert!(after_drop.is_empty());
    assert_eq!(count(&pool).await, 0);
}

#[tokio::test]
async fn devices_read_back_in_creation_order_with_their_keys_intact() {
    let Some(pool) = control_plane("push_ordered").await else {
        return;
    };
    let pg = backend_of(&pool);
    let ada = an_account(&pool, "ada@acme.example.com").await;
    let kept = [
        device(ada, "late", 7, 3_000),
        device(ada, "early", 5, 1_000),
        device(ada, "middle", 6, 2_000),
    ];
    committed!(pg, |devices: Devices| {
        for each in &kept {
            devices.keep(each).await.expect("kept");
        }
    });

    let read = committed!(pg, |devices: Devices| devices
        .of(ada)
        .await
        .expect("listed"));

    assert_eq!(
        read,
        vec![kept[1].clone(), kept[2].clone(), kept[0].clone()]
    );
    assert_eq!(read[0].keys.p256dh()[1..], [5; 64]);
    assert_eq!(read[0].keys.auth(), &[6; 16]);
}
