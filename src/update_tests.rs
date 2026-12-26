use super::*;
use serde_json::json;
use std::{env, net::TcpListener, time::Duration};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(crate::test_directory("update"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn github_response() -> Value {
    let version = next_version();
    json!({
        "tag_name":format!("v{version}"), "draft":false, "prerelease":false,
        "assets":[
            {"name":"SHA256SUMS.txt"},
            {
                "name":"Sidestep-Portable-win-x64.zip",
                "browser_download_url":format!("https://github.com/knife8435/sidestep/releases/download/v{version}/Sidestep-Portable-win-x64.zip"),
                "state":"uploaded", "size":1250000, "digest":format!("sha256:{}", "f".repeat(64))
            }
        ]
    })
}

#[test]
fn github_stable_release() {
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let parse = |body: &Value| Release::parse(&source, &serde_json::to_vec(body).unwrap());
    let data = github_response();
    let release = parse(&data).unwrap().unwrap();
    assert_eq!(release.number, next_version());
    assert_eq!(release.asset.host, "github.com");
    assert_eq!(release.github_size, Some(1250000));
    assert_eq!(release.digest, "f".repeat(64));
    let custom = Endpoint::parse("https://example.com/releases/latest").unwrap();
    assert_eq!(Release::from_value(&custom, &data).unwrap_err(), INVALID);
    assert_eq!(
        parse(&json!({"version":next_version()})).unwrap_err(),
        INVALID
    );
    for (field, value) in [
        ("draft", json!(true)),
        ("prerelease", json!(true)),
        ("tag_name", json!(format!("v{INSTALLED}"))),
        ("tag_name", json!("v0.9.0")),
    ] {
        let mut ignored = data.clone();
        ignored[field] = value;
        assert!(parse(&ignored).unwrap().is_none());
    }
    for (field, value) in [
        ("draft", Value::Null),
        ("prerelease", json!("false")),
        ("tag_name", json!(next_version())),
        ("tag_name", json!("v2.0.0-beta")),
        ("tag_name", json!("v01.0.1")),
        ("assets", json!([])),
        ("assets", json!([data["assets"][1], data["assets"][1]])),
    ] {
        let mut invalid = data.clone();
        invalid[field] = value;
        assert_eq!(parse(&invalid).unwrap_err(), INVALID);
    }
    let wrong_repo = github_zip(&next_version()).replace("knife8435", "other");
    for (field, value) in [
        ("state", json!("starter")),
        ("name", json!("another.zip")),
        ("browser_download_url", json!(wrong_repo)),
        ("browser_download_url", json!(github_zip(INSTALLED))),
        ("size", json!(0)),
        ("size", json!(ZIP_LIMIT + 1)),
        ("size", json!(-5)),
        ("digest", Value::Null),
        ("digest", json!("sha256:0123")),
        ("digest", json!(format!("sha256:{}", "x".repeat(64)))),
        ("digest", json!(format!("sha1:{}", "f".repeat(64)))),
    ] {
        let mut invalid = data.clone();
        invalid["assets"][1][field] = value;
        assert_eq!(parse(&invalid).unwrap_err(), INVALID);
    }
}

#[test]
fn github_redirect_policy() {
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let asset = Release::from_github(&github_response())
        .unwrap()
        .unwrap()
        .asset;
    let signed = "https://release-assets.githubusercontent.com/github-production-release-asset/123/abc?a=%2B&b=2";
    let location = || Some(signed.to_string());
    assert_eq!(
        source.response(Some(404), false, location).unwrap_err(),
        NO_RELEASE
    );
    assert_eq!(
        asset.response(Some(404), true, location).unwrap_err(),
        UNREACHABLE
    );
    // Neither a feed nor a direct custom download accepts a redirect.
    assert!(source.response(Some(302), false, location).is_err());
    assert!(asset.response(Some(302), false, location).is_err());
    assert!(asset.response(Some(302), true, || None).is_err());
    let cdn = asset.response(Some(302), true, location).unwrap().unwrap();
    assert!(cdn.path.ends_with("?a=%2B&b=2"));
    assert!(cdn.response(Some(302), false, location).is_err());
    assert!(cdn.response(Some(200), false, location).unwrap().is_none());
    for invalid in [
        signed.replace("https:", "http:"),
        signed.replace(".com/", ".com.example.com/"),
        signed.replace(".com/", ".com:8443/"),
        signed.replace("github-production-release-asset", "other"),
        format!("{signed}#fragment"),
        format!("{signed}{}", "a".repeat(LOCATION_LIMIT)),
    ] {
        assert!(asset.response(Some(302), true, || Some(invalid)).is_err());
    }
}

#[test]
fn github_cached_offer_checks_name_digest_and_size() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    let folder = root.join("updates").join(next_version());
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(FILENAME);
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    zip.start_file("README.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"Fixture").unwrap();
    drop(zip.finish().unwrap());
    let payload = fs::read(&path).unwrap();
    let mut data = github_response();
    data["assets"][1]["digest"] = json!(format!("sha256:{:x}", Sha256::digest(&payload)));
    data["assets"][1]["size"] = json!(payload.len());
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let release = Release::from_value(&source, &data).unwrap().unwrap();
    Release::remember(root, "check-id", Some(&release)).unwrap();
    assert!(Release::restore(&source, root, "another").is_none());
    let mut restored = Release::restore(&source, root, "check-id").unwrap();
    assert_eq!(restored.verified_copy(root).unwrap().as_ref(), Some(&path));
    restored.github_size = Some(payload.len() + 1);
    assert_eq!(restored.verified_copy(root).unwrap_err(), NO_MATCH);
    restored.github_size = Some(payload.len());
    restored.digest = "0".repeat(64);
    assert_eq!(restored.verified_copy(root).unwrap_err(), NO_MATCH);
    let cache = root.join("updates/offer.json");
    let altered = fs::read_to_string(&cache)
        .unwrap()
        .replace("knife8435", "other");
    fs::write(&cache, altered).unwrap();
    assert!(Release::restore(&source, root, "check-id").is_none());
    Release::remember(root, "check-id", None).unwrap();
    assert!(!cache.exists());
}

#[test]
fn endpoints_and_versions() {
    for url in [
        "http://example.com/feed",
        "http://127.0.0.2/feed",
        "http://localhost/feed",
        "http://127.1/feed",
        "http://127.0.0.1:0/x",
        "https://a:b@example.com/",
        "file:///x",
        "https://example.com/#x",
        "https://example.com/x\\y",
        "https://example.com/\r\n",
    ] {
        assert!(Endpoint::parse(url).is_none(), "{url}");
    }
    let source = Endpoint::parse("https://updates.example.com/manifest.json").unwrap();
    let newer = next_version();
    let manifest = serde_json::json!({
        "version":newer, "assets":{"rust":{
            "url":"https://updates.example.com/app.zip", "sha256":"a".repeat(64)
        }}
    })
    .to_string();
    let parse = |text: &str| Release::parse(&source, text.as_bytes());
    assert_eq!(parse(&manifest).unwrap().unwrap().number, newer);
    for v in ["0.9.0", INSTALLED] {
        assert!(parse(&manifest.replace(&newer, v)).unwrap().is_none());
    }
    for invalid in [
        "[]".to_string(),
        "{".to_string(),
        manifest.replace(&newer, "01.2.3"),
        manifest.replace(&newer, "65536.2.3"),
        manifest.replace(&newer, "1.2.3.4"),
        manifest.replace("rust", "csharp"),
        manifest.replace("sha256", "sha1"),
        manifest.replace("updates.example", "download.example"),
        manifest.replace("https://updates.example.com", "http://127.0.0.1"),
        manifest.replace(&"a".repeat(64), &"X".repeat(64)),
    ] {
        assert_eq!(parse(&invalid).unwrap_err(), INVALID);
    }
}

fn wait(u: &mut Updater, status: &str) {
    let start = Instant::now();
    while !u.poll() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Timed out waiting for {status}"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!u.busy());
    assert_eq!(u.status(), status);
}

#[test]
fn offline_and_throttled() {
    assert!(!due(86400, 1) && due(86401, 1) && due(1, 2) && due(1, 0));
    let mut local = Updater::new("", &env::temp_dir(), null_mut(), 0);
    assert!(local.startup(true, 0).is_none() && local.check().is_none());
    assert_eq!(local.status(), NO_URL);
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/manifest.json", socket.local_addr().unwrap());
    drop(socket);
    let dir = env::temp_dir().join(format!("Sidestep-no-endpoint-{}", std::process::id()));
    let mut u = Updater::new(&url, &dir, null_mut(), 0);
    assert!(u.startup(false, 0).is_none() && !u.busy());
    let checked = u.check().unwrap();
    assert!(u.busy() && u.check().is_none());
    wait(&mut u, UNREACHABLE);
    assert!(u.startup(true, checked).is_none());
    wait(&mut u, "Checked within 24 hours.");
}

#[test]
fn mock_release() {
    // The checked-in runner starts the loopback server for this test.
    let Ok(url) = env::var("SIDESTEP_TEST_UPDATE_URL") else {
        return;
    };
    let feed = Endpoint::parse(&url).unwrap();
    assert!(!feed.secure && feed.host == "127.0.0.1" && feed.path == "/manifest.json");
    let origin = url.strip_suffix("/manifest.json").unwrap();
    let dir = Fixture::new();
    let root = &dir.0;
    let newer = next_version();
    let available = format!("Version {newer} available.");
    let mut u = Updater::new(&url, root, null_mut(), 0);
    let checked_at = u.startup(true, 0).unwrap();
    assert!(u.busy());
    wait(&mut u, &available);
    assert_eq!(u.title(), format!("Update to {newer}"));
    assert_eq!(u.action(), Some("Download portable ZIP"));
    let mut u = Updater::new(&url, root, null_mut(), 0);
    assert!(u.startup(true, checked_at).is_none());
    wait(&mut u, &available);
    assert_eq!(u.action(), Some("Download portable ZIP"));
    u.download_or_show();
    assert!(u.busy());
    wait(&mut u, "ZIP verified. Install manually.");
    assert_eq!(u.action(), Some("Show downloaded ZIP"));
    let mut u = Updater::new(&url, root, null_mut(), 0);
    assert!(u.startup(true, checked_at).is_none());
    wait(&mut u, "ZIP verified. Install manually.");
    assert_eq!(u.action(), Some("Show downloaded ZIP"));
    for (source, previous) in [
        (format!("{origin}/other.json"), checked_at),
        (url.clone(), checked_at - 5),
    ] {
        let mut restart = Updater::new(&source, root, null_mut(), 0);
        assert!(restart.startup(true, previous).is_none());
        wait(&mut restart, "Checked within 24 hours.");
        assert!(restart.action().is_none());
    }
    let path = root.join("updates").join(&newer).join(FILENAME);
    assert!(path.is_file());
    fs::write(&path, "tampered").unwrap();
    assert!(u.check().is_some());
    wait(&mut u, &available);
    u.download_or_show();
    wait(&mut u, NO_MATCH);
    assert_eq!(fs::read_to_string(&path).unwrap(), "tampered");
    fs::write(root.join("updates/offer.json"), "{").unwrap();
    assert!(u.startup(true, checked_at).is_none());
    wait(&mut u, "Checked within 24 hours.");
    assert!(u.action().is_none());
    let bad = root.join("bad");
    let mut u = Updater::new(&format!("{origin}/bad-hash.json"), &bad, null_mut(), 0);
    assert!(u.startup(false, 0).is_none() && u.check().is_some());
    wait(&mut u, &available);
    u.download_or_show();
    wait(&mut u, NO_MATCH);
    assert_eq!(
        fs::read_dir(bad.join("updates").join(&newer))
            .unwrap()
            .count(),
        0
    );
    let current = format!("Up to date · {INSTALLED}");
    for (route, status) in [
        ("current", current.as_str()),
        ("invalid", INVALID),
        ("redirect", UNREACHABLE),
        ("too-large", UNREACHABLE),
        ("offline", UNREACHABLE),
    ] {
        let mut u = Updater::new(&format!("{origin}/{route}.json"), root, null_mut(), 0);
        assert!(u.startup(true, 0).is_some());
        wait(&mut u, status);
        assert_eq!(u.action(), None);
    }
    let mut u = Updater::new(&format!("{origin}/slow.json"), root, null_mut(), 0);
    assert!(u.startup(true, 0).is_some() && u.busy());
    u.set_enabled(false);
    assert!(!u.busy());
    assert!(u.check().is_some());
    wait(&mut u, &available);
    assert_eq!(u.action(), Some("Download portable ZIP"));
    println!("Local mock release passed.");
}
