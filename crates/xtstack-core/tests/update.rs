mod support;

use serde_json::json;
use support::{Fake, json as json_reply, status};
use xtstack_core::client::{HttpResponse, Method};
use xtstack_core::update::{CURRENT_VERSION, RELEASES_API, RELEASES_PAGE, check, check_with, is_newer};

const NEEDLE: &str = "api.github.com/repos/PersieDaCoder/xtstack/releases/latest";

fn release(tag: &str) -> serde_json::Value {
    json!({
        "tag_name": tag,
        "name": format!("XTStack {}", tag.trim_start_matches('v')),
        "html_url": format!("https://github.com/PersieDaCoder/xtstack/releases/tag/{tag}"),
        "body": "Notes"
    })
}

#[test]
fn checks_the_remote_latest_release_without_a_token() {
    let fake = Fake::default().on(Method::Get, NEEDLE, json_reply(release("v0.2.0")));
    let report = check(&fake).unwrap();
    assert_eq!(report.current, CURRENT_VERSION);
    assert_eq!(report.latest.tag, "v0.2.0");
    assert_eq!(report.latest.version, "0.2.0");
    assert_eq!(report.latest.name, "XTStack 0.2.0");
    assert_eq!(report.latest.url, "https://github.com/PersieDaCoder/xtstack/releases/tag/v0.2.0");
    assert!(report.newer);
    let seen = fake.seen.lock().unwrap();
    assert_eq!(seen[0].url, RELEASES_API);
    assert!(seen[0].headers.iter().all(|(name, _)| !name.eq_ignore_ascii_case("Authorization")));
    let header = |name: &str| seen[0].headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    assert_eq!(header("Accept"), Some("application/vnd.github+json"));
    assert_eq!(header("User-Agent"), Some(format!("xtstack/{CURRENT_VERSION}").as_str()));
}

#[test]
fn compares_versions_in_the_release_tag() {
    for (latest, current) in [
        ("0.2.0", "0.1.0"),
        ("v0.2.0", "v0.1.9"),
        ("v1.0.0", "0.99.99"),
        ("v0.2.0", "0.2.0-beta.1"),
        ("v0.2.0-beta.2", "0.2.0-beta.1"),
        ("v0.2.0-beta.1", "0.1.9"),
        ("v0.2", "0.1.0"),
    ] {
        assert!(is_newer(latest, current), "{latest} should be newer than {current}");
    }
    for (latest, current) in [("0.1.0", "0.1.0"), ("0.0.9", "0.1.0"), ("v0.2.0-beta.1", "0.2.0"), ("v0.2.0-beta.1", "0.2.0-beta.2"), ("v1.0.0", "1.0.0"), ("not-a-version", "0.1.0")] {
        assert!(!is_newer(latest, current), "{latest} should not be newer than {current}");
    }
}

#[test]
fn current_and_older_releases_are_not_newer() {
    for tag in ["v0.1.0", "v0.0.9"] {
        let fake = Fake::default().on(Method::Get, NEEDLE, json_reply(release(tag)));
        let report = check(&fake).unwrap();
        assert!(!report.newer, "{tag}");
    }
}

#[test]
fn a_missing_or_broken_release_is_an_error() {
    let fake = Fake::default().on(Method::Get, NEEDLE, status(404));
    assert!(check(&fake).unwrap_err().contains("no release"));
    let fake = Fake::default().on(Method::Get, NEEDLE, status(403));
    assert!(check(&fake).unwrap_err().contains("HTTP 403"));
    let fake = Fake::default().on(Method::Get, NEEDLE, status(500));
    assert!(check(&fake).unwrap_err().contains("HTTP 500"));
    let fake = Fake::default().on(Method::Get, NEEDLE, support::bytes(b"not json"));
    assert!(check(&fake).unwrap_err().contains("could not be read"));
    let fake = Fake::default().on(Method::Get, NEEDLE, json_reply(json!({"name": "No tag"})));
    assert!(check(&fake).unwrap_err().contains("no tag"));
    let fake = Fake::default().on(Method::Get, NEEDLE, json_reply(release("nightly")));
    assert!(check(&fake).unwrap_err().contains("nightly"));
    let fake = Fake::default().on(Method::Get, NEEDLE, HttpResponse { too_large: true, ..json_reply(release("v0.2.0")) });
    assert!(check(&fake).unwrap_err().contains("too large"));
}

#[test]
fn a_release_link_outside_the_project_falls_back_to_the_releases_page() {
    let mut value = release("v0.2.0");
    value["html_url"] = json!("https://example.com/download");
    let report = check_with(&Fake::default().on(Method::Get, NEEDLE, json_reply(value)), "0.1.0").unwrap();
    assert_eq!(report.latest.url, RELEASES_PAGE);
}

#[test]
fn missing_name_uses_the_tag_and_build_metadata_is_ignored() {
    let value = json!({"tag_name": "v0.2.0+build.7"});
    let report = check_with(&Fake::default().on(Method::Get, NEEDLE, json_reply(value)), "0.1.0").unwrap();
    assert_eq!((report.latest.version.as_str(), report.latest.name.as_str(), report.newer), ("0.2.0", "v0.2.0+build.7", true));
    assert_eq!(report.latest.url, RELEASES_PAGE);
}
