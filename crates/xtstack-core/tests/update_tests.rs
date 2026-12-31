mod support;

use serde_json::json;
use support::{Fake, json as json_reply, status};
use xtstack_core::ado_http::client::{HttpResponse, Method};
use xtstack_core::settings::release_check::{
    CURRENT_VERSION, Package, RELEASES_API, RELEASES_PAGE, check, check_with, checksum_for, download_asset, find_asset, is_newer,
    parse_release, sha256_hex,
};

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
    for (latest, current) in [
        ("0.1.0", "0.1.0"),
        ("0.0.9", "0.1.0"),
        ("v0.2.0-beta.1", "0.2.0"),
        ("v0.2.0-beta.1", "0.2.0-beta.2"),
        ("v1.0.0", "1.0.0"),
        ("not-a-version", "0.1.0"),
    ] {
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

#[test]
fn release_assets_are_read_only_from_this_projects_download_links() {
    let mut value = release("v0.2.0");
    value["assets"] = json!([
        {"name": "xtstack-0.2.0-macos-universal.zip", "browser_download_url": "https://github.com/PersieDaCoder/xtstack/releases/download/v0.2.0/xtstack-0.2.0-macos-universal.zip", "size": 100},
        {"name": "SHA256SUMS", "browser_download_url": "https://github.com/PersieDaCoder/xtstack/releases/download/v0.2.0/SHA256SUMS", "size": 50},
        {"name": "evil.zip", "browser_download_url": "https://example.com/evil.zip", "size": 1},
        {"name": "../escape", "browser_download_url": "https://github.com/PersieDaCoder/xtstack/releases/download/v0.2.0/escape", "size": 1}
    ]);
    let report = parse_release(value.to_string().as_bytes(), "0.1.0").unwrap();
    assert_eq!(report.latest.assets.len(), 2);
    assert_eq!(find_asset(&report.latest.assets, "SHA256SUMS").unwrap().size, 50);
    assert!(find_asset(&report.latest.assets, "evil.zip").is_none());
}

#[test]
fn package_names_match_the_published_assets() {
    assert_eq!(Package::MacApp.asset_name("0.2.0"), "xtstack-0.2.0-macos-universal.zip");
    assert_eq!(Package::WindowsInstaller.asset_name("0.2.0"), "xtstack-0.2.0-windows-x86_64-setup.exe");
    assert_eq!(Package::LinuxAppImage("x86_64").asset_name("0.2.0"), "xtstack-0.2.0-linux-x86_64.AppImage");
    assert_eq!(Package::LinuxAppImage("aarch64").asset_name("0.2.0"), "xtstack-0.2.0-linux-aarch64.AppImage");
}

#[test]
fn checksums_are_read_by_exact_file_name() {
    let sums = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  xtstack-0.2.0-macos-universal.zip\n\
                fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *xtstack-0.2.0-windows-x86_64-setup.exe\n\
                not-a-hash  xtstack-0.2.0-linux-x86_64.AppImage\n";
    assert_eq!(
        checksum_for(sums, "xtstack-0.2.0-macos-universal.zip").as_deref(),
        Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
    );
    assert_eq!(
        checksum_for(sums, "xtstack-0.2.0-windows-x86_64-setup.exe").as_deref(),
        Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
    );
    assert!(checksum_for(sums, "other.zip").is_none());
    assert!(checksum_for(sums, "xtstack-0.2.0-linux-x86_64.AppImage").is_none());
}

#[test]
fn sha256_matches_a_known_vector() {
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn an_update_download_must_come_from_this_project_with_a_valid_checksum() {
    let path = std::path::Path::new("/tmp/xtstack-never-written.zip");
    let err = download_asset("https://example.com/xtstack.zip", &"a".repeat(64), path, 1024).unwrap_err();
    assert!(err.contains("not from this project"), "{err}");
    let err = download_asset("https://github.com/PersieDaCoder/xtstack/releases/download/v0.2.0/x.zip", "abc", path, 1024).unwrap_err();
    assert!(err.contains("checksum is not valid"), "{err}");
    assert!(!path.exists());
}
