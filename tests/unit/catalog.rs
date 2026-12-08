use super::*;

fn release(digest: Option<&str>, url: &str) -> Release {
    Release {
        tag_name: "GE-Proton11-17".into(),
        draft: false,
        prerelease: false,
        assets: vec![Asset {
            name: "GE-Proton11-17-x86_64.tar.gz".into(),
            browser_download_url: url.into(),
            digest: digest.map(str::to_string),
            size: 123,
        }],
    }
}

#[test]
fn selects_exact_release_asset_with_sha256() {
    let url = "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/GE-Proton11-17/GE-Proton11-17-x86_64.tar.gz";
    let hash = format!("sha256:{}", "a".repeat(64));
    let source = select(
        Family::GeProton,
        release(Some(&hash), url),
        "GE-Proton11-17",
        "GE-Proton11-17-x86_64.tar.gz",
        "GE-Proton11-17-x86_64/proton".into(),
        Some("/steam".into()),
    )
    .unwrap();
    assert_eq!(source.sha256.as_deref(), Some("a".repeat(64).as_str()));
    assert_eq!(source.url.as_deref(), Some(url));
}

#[test]
fn rejects_missing_digest_or_unexpected_url() {
    let url = "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/v/a.tar.gz";
    let select_asset = |release| {
        select(
            Family::GeProton,
            release,
            "GE-Proton11-17",
            "GE-Proton11-17-x86_64.tar.gz",
            "proton".into(),
            Some("/steam".into()),
        )
    };
    assert!(select_asset(release(None, url)).is_err());
    assert!(select_asset(release(
        Some(&format!("sha256:{}", "a".repeat(64))),
        "https://example.org/a.tar.gz"
    ))
    .is_err());
    assert!(select_asset(release(Some("sha256:bad"), url)).is_err());
}

#[test]
fn release_tag_is_encoded_as_one_url_component() {
    let result = url(Family::GeProton, Some("tag/with/slash"), 1).unwrap();
    assert!(result.as_str().ends_with("/tags/tag%2Fwith%2Fslash"));
    assert!(url(Family::GeProton, None, 0).is_err());
}

#[test]
fn github_token_is_sent_only_to_the_github_api() {
    let client = reqwest::blocking::Client::new();
    let authenticated_request = api_request(
        &client,
        reqwest::Url::parse("https://api.github.com/repos/Penguin-DB/prefixnest/releases").unwrap(),
        Some("test-token"),
    )
    .build()
    .unwrap();
    assert_eq!(
        authenticated_request.headers()[reqwest::header::AUTHORIZATION],
        "Bearer test-token"
    );

    let external_request = api_request(
        &client,
        reqwest::Url::parse("https://example.org/releases").unwrap(),
        Some("test-token"),
    )
    .build()
    .unwrap();
    assert!(!external_request
        .headers()
        .contains_key(reqwest::header::AUTHORIZATION));
}
