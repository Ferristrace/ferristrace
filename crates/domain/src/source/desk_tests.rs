use std::sync::Mutex;

use uuid::Uuid;

use super::desk::SourceDesk;
use super::entities::SourceLink;
use super::errors::SourceError;
use super::ports::SourceLinks;
use super::value_objects::{Forge, LinkedService, Repository, RuntimeRoot, SourceRoot, TagPrefix};
use crate::access::key_ring_tests::{
    MINE, MemberOfMine, OneSession, THEIRS, a_project, an_org, token,
};
use crate::audit::{Action, Target};
use crate::catalogue::ProjectId;
use crate::organisation::{OrgRole, Whoami};
use crate::store::StoreError;
use crate::telemetry::TenantId;
use crate::testing::Notebook;

const SHOP: u128 = 7;
const GONE: u128 = 8;

#[derive(Default)]
struct Shelf(Mutex<Vec<SourceLink>>);

impl Shelf {
    fn holds(org: TenantId, project: ProjectId) -> bool {
        org == an_org(MINE) && project == a_project(SHOP)
    }
}

impl SourceLinks for Shelf {
    async fn of(
        &self,
        org: TenantId,
        project: ProjectId,
    ) -> Result<Option<Vec<SourceLink>>, StoreError> {
        Ok(Self::holds(org, project).then(|| self.0.lock().expect("the lock").clone()))
    }

    async fn put(
        &self,
        org: TenantId,
        project: ProjectId,
        link: &SourceLink,
    ) -> Result<bool, StoreError> {
        if !Self::holds(org, project) {
            return Ok(false);
        }
        let mut held = self.0.lock().expect("the lock");
        held.retain(|one| one.service != link.service);
        held.push(link.clone());
        Ok(true)
    }

    async fn remove(
        &self,
        org: TenantId,
        project: ProjectId,
        service: Option<&LinkedService>,
    ) -> Result<bool, StoreError> {
        let mut held = self.0.lock().expect("the lock");
        let before = held.len();
        held.retain(|one| one.service.as_ref() != service);
        Ok(Self::holds(org, project) && held.len() < before)
    }
}

fn desk<'a>(
    role: OrgRole,
    shelf: &'a Shelf,
    notebook: &Notebook,
) -> SourceDesk<OneSession, MemberOfMine, &'a Shelf, Notebook> {
    SourceDesk::new(
        Whoami::new(OneSession, MemberOfMine(role)),
        shelf,
        notebook.clone(),
    )
}

fn a_service(name: &str) -> LinkedService {
    LinkedService::try_from(name).expect("a name")
}

fn a_link(service: Option<&str>, url: &str) -> SourceLink {
    SourceLink {
        service: service.map(a_service),
        repository: Repository::at(Forge::Github, url).expect("a url"),
        tag_prefix: TagPrefix::try_from("v").expect("a prefix"),
        runtime_root: RuntimeRoot::try_from("/app").expect("a folder"),
        source_root: SourceRoot::try_from("").expect("a folder"),
    }
}

#[tokio::test]
async fn spec_source_7_an_administrator_links_and_unlinks_and_both_are_logged() {
    let (shelf, notebook) = (Shelf::default(), Notebook::default());
    let desk = desk(OrgRole::Admin, &shelf, &notebook);
    let (org, shop) = (an_org(MINE), a_project(SHOP));
    let default = a_link(None, "https://github.com/acme/shop");
    let checkout = a_link(Some("checkout"), "https://github.com/acme/checkout");

    desk.link(&token(), org, shop, &default)
        .await
        .expect("linked");
    let both = desk
        .link(&token(), org, shop, &checkout)
        .await
        .expect("linked");
    let left = desk
        .unlink(&token(), org, shop, Some(&a_service("checkout")))
        .await
        .expect("unlinked");

    assert_eq!(both, vec![default.clone(), checkout]);
    assert_eq!(left, vec![default]);
    let entries = notebook.entries();
    assert_eq!(
        entries.iter().map(|entry| entry.action).collect::<Vec<_>>(),
        vec![
            Action::ProjectRepositoryLinked,
            Action::ProjectRepositoryLinked,
            Action::ProjectRepositoryUnlinked,
        ]
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry.target == Target::project(shop))
    );
}

#[tokio::test]
async fn spec_source_6_a_member_reads_the_links_and_changes_nothing() {
    let shelf = Shelf(Mutex::new(vec![a_link(
        None,
        "https://github.com/acme/shop",
    )]));
    let notebook = Notebook::default();
    let desk = desk(OrgRole::Member, &shelf, &notebook);
    let (org, shop) = (an_org(MINE), a_project(SHOP));

    let read = desk.links(&token(), org, shop).await;
    let linked = desk
        .link(
            &token(),
            org,
            shop,
            &a_link(None, "https://github.com/acme/other"),
        )
        .await;
    let unlinked = desk.unlink(&token(), org, shop, None).await;

    assert_eq!(linked, Err(SourceError::NotYoursToChange));
    assert_eq!(unlinked, Err(SourceError::NotYoursToChange));
    assert_eq!(read, desk.links(&token(), org, shop).await);
    assert!(notebook.entries().is_empty());
}

#[tokio::test]
async fn spec_source_1_a_stranger_to_the_organisation_reads_and_changes_nothing() {
    let (shelf, notebook) = (Shelf::default(), Notebook::default());
    let desk = desk(OrgRole::Owner, &shelf, &notebook);
    let (org, shop) = (an_org(THEIRS), a_project(SHOP));
    let link = a_link(None, "https://github.com/acme/shop");

    assert_eq!(
        desk.links(&token(), org, shop).await,
        Err(SourceError::NotYours)
    );
    assert_eq!(
        desk.link(&token(), org, shop, &link).await,
        Err(SourceError::NotYours)
    );
    assert_eq!(
        desk.unlink(&token(), org, shop, None).await,
        Err(SourceError::NotYours)
    );
}

#[tokio::test]
async fn a_project_that_is_not_there_and_a_link_that_is_not_there_are_told_apart() {
    let (shelf, notebook) = (Shelf::default(), Notebook::default());
    let desk = desk(OrgRole::Owner, &shelf, &notebook);
    let org = an_org(MINE);
    let gone = ProjectId::new(Uuid::from_u128(GONE));
    let link = a_link(None, "https://github.com/acme/shop");

    assert_eq!(
        desk.links(&token(), org, gone).await,
        Err(SourceError::NoSuchProject)
    );
    assert_eq!(
        desk.link(&token(), org, gone, &link).await,
        Err(SourceError::NoSuchProject)
    );
    assert_eq!(
        desk.unlink(&token(), org, a_project(SHOP), None).await,
        Err(SourceError::NotLinked)
    );
    assert!(notebook.entries().is_empty());
}
