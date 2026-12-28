use proptest::prelude::*;

use super::errors::BadSourceLink;
use super::value_objects::{
    Forge, LinkedService, MAX_ROOT_BYTES, MAX_SERVICE_BYTES, MAX_TAG_PREFIX_BYTES, MAX_URL_BYTES,
    Repository, RuntimeRoot, SourceRoot, TagPrefix,
};

fn url_of(forge: Forge, typed: &str) -> Result<String, BadSourceLink> {
    Repository::at(forge, typed).map(|repository| repository.url().to_owned())
}

#[test]
fn a_repository_url_is_kept_in_one_spelling() {
    for typed in [
        "https://github.com/Acme/Shop",
        "  https://GitHub.com/Acme/Shop.git ",
        "HTTPS://github.com/Acme/Shop/",
    ] {
        assert_eq!(
            url_of(Forge::Github, typed).as_deref(),
            Ok("https://github.com/Acme/Shop"),
            "{typed}"
        );
    }
}

#[test]
fn a_self_hosted_forge_keeps_its_port_and_its_groups() {
    assert_eq!(
        url_of(
            Forge::Gitlab,
            "http://git.acme.internal:8080/shop/back/api.v2"
        )
        .as_deref(),
        Ok("http://git.acme.internal:8080/shop/back/api.v2")
    );
}

#[test]
fn spec_source_5_a_url_that_is_not_a_plain_web_address_is_refused() {
    for typed in [
        "",
        "github.com/acme/shop",
        "git@github.com:acme/shop.git",
        "ssh://git@github.com/acme/shop",
        "javascript://github.com/acme/shop",
        "https://user:secret@github.com/acme/shop",
        "https://token@github.com/acme/shop",
        "https:///acme/shop",
        "https://-github.com/acme/shop",
        "https://github..com/acme/shop",
        "https://github.com:0/acme/shop",
        "https://github.com:+80/acme/shop",
        "https://github.com:99999/acme/shop",
        "https://github.com:/acme/shop",
        "https://github.com/acme/shop?tab=code",
        "https://github.com/acme/shop#readme",
        "https://github.com/acme/sh op",
        "https://github.com/acme\\shop/x",
        "https://github.com/acme//shop",
        "https://github.com/acme/..",
        "https://github.com/acme/%2e%2e",
    ] {
        assert_eq!(
            url_of(Forge::Github, typed),
            Err(BadSourceLink::Url),
            "{typed}"
        );
    }
    let long = format!("https://github.com/acme/{}", "a".repeat(MAX_URL_BYTES));
    assert_eq!(url_of(Forge::Github, &long), Err(BadSourceLink::Url));
}

#[test]
fn spec_source_5_a_url_that_names_no_repository_says_what_is_missing() {
    for typed in [
        "https://github.com",
        "https://github.com/",
        "https://github.com/acme",
        "https://github.com/acme/shop/tree",
    ] {
        assert_eq!(
            url_of(Forge::Github, typed),
            Err(BadSourceLink::GithubPath),
            "{typed}"
        );
    }
    for typed in ["https://gitlab.com", "https://gitlab.com/acme"] {
        assert_eq!(
            url_of(Forge::Gitlab, typed),
            Err(BadSourceLink::GitlabPath),
            "{typed}"
        );
    }
}

#[test]
fn a_forge_reads_back_from_its_spelling() {
    for forge in [Forge::Github, Forge::Gitlab] {
        assert_eq!(Forge::try_from(forge.as_str()), Ok(forge));
    }
    assert_eq!(Forge::try_from("GitHub"), Err(BadSourceLink::Forge));
}

#[test]
fn a_tag_prefix_may_be_empty_or_hold_a_folder() {
    for (typed, kept) in [
        ("", ""),
        (" v ", "v"),
        ("api/v", "api/v"),
        ("shop-", "shop-"),
    ] {
        assert_eq!(
            TagPrefix::try_from(typed)
                .expect("an admitted prefix")
                .as_str(),
            kept
        );
    }
    let long = "v".repeat(MAX_TAG_PREFIX_BYTES + 1);
    for typed in ["v..", "v 1", "v?", "v#", "é", long.as_str()] {
        assert_eq!(
            TagPrefix::try_from(typed),
            Err(BadSourceLink::TagPrefix(MAX_TAG_PREFIX_BYTES)),
            "{typed}"
        );
    }
}

#[test]
fn a_source_root_never_leaves_the_repository() {
    for (typed, kept) in [
        ("", ""),
        ("/", ""),
        ("/services/api/", "services/api"),
        ("src/my app", "src/my app"),
    ] {
        assert_eq!(
            SourceRoot::try_from(typed)
                .expect("an admitted folder")
                .as_str(),
            kept
        );
    }
    let long = "a".repeat(MAX_ROOT_BYTES + 1);
    for typed in [
        "..",
        "../other",
        "src/../..",
        "./src",
        "src//api",
        "src\\api",
        "a\nb",
        long.as_str(),
    ] {
        assert_eq!(
            SourceRoot::try_from(typed),
            Err(BadSourceLink::SourceRoot(MAX_ROOT_BYTES)),
            "{typed}"
        );
    }
}

#[test]
fn a_runtime_root_is_kept_as_frames_spell_it() {
    for (typed, kept) in [("", ""), ("/app/ ", "/app/"), ("C:\\app\\", "C:\\app\\")] {
        assert_eq!(
            RuntimeRoot::try_from(typed)
                .expect("an admitted folder")
                .as_str(),
            kept
        );
    }
    let long = "a".repeat(MAX_ROOT_BYTES + 1);
    for typed in ["/app\n/x", long.as_str()] {
        assert_eq!(
            RuntimeRoot::try_from(typed),
            Err(BadSourceLink::RuntimeRoot(MAX_ROOT_BYTES))
        );
    }
}

#[test]
fn a_linked_service_is_named_on_one_line() {
    assert_eq!(
        LinkedService::try_from(" checkout/api ")
            .expect("an admitted name")
            .as_str(),
        "checkout/api"
    );
    let long = "a".repeat(MAX_SERVICE_BYTES + 1);
    for typed in ["", "  ", "a\tb", long.as_str()] {
        assert_eq!(
            LinkedService::try_from(typed),
            Err(BadSourceLink::Service(MAX_SERVICE_BYTES))
        );
    }
}

proptest! {
    #[test]
    fn a_kept_url_is_admitted_again_unchanged(
        host in "[a-zA-Z0-9]{1,12}(\\.[a-zA-Z0-9]{1,8}){0,2}",
        port in proptest::option::of(1_u16..),
        path in "[a-zA-Z0-9_-]{1,10}(/[a-zA-Z0-9_.-]{0,6}[a-zA-Z0-9_-]){1,3}",
    ) {
        let port = port.map(|port| format!(":{port}")).unwrap_or_default();
        let kept = Repository::at(Forge::Gitlab, &format!("https://{host}{port}/{path}"))
            .expect("an admitted url");

        prop_assert_eq!(Repository::at(Forge::Gitlab, kept.url()), Ok(kept.clone()));
    }

    #[test]
    fn whatever_is_typed_a_kept_url_holds_no_credentials_query_or_fragment(typed in "\\PC{0,60}") {
        for forge in [Forge::Github, Forge::Gitlab] {
            if let Ok(kept) = Repository::at(forge, &format!("https://{typed}")) {
                prop_assert!(!kept.url().contains(['@', '?', '#', '\\', ' ']));
            }
        }
    }
}
