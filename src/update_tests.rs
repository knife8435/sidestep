use super::*;
use serde_json::json;
use std::{
    env,
    net::TcpListener,
    ptr::null_mut,
    time::{Duration, Instant},
};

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
            {
                "name":"Sidestep-Setup-win-x64.exe",
                "browser_download_url":format!("https://github.com/knife8435/sidestep/releases/download/v{version}/Sidestep-Setup-win-x64.exe"),
                "state":"uploaded", "size":710000, "digest":format!("sha256:{}", "b".repeat(64))
            },
            {
                "name":"Sidestep-Portable-win-x64.exe",
                "browser_download_url":format!("https://github.com/knife8435/sidestep/releases/download/v{version}/Sidestep-Portable-win-x64.exe"),
                "state":"uploaded", "size":1250000, "digest":format!("sha256:{}", "f".repeat(64))
            }
        ]
    })
}

#[test]
#[cfg(not(feature = "standalone"))]
fn unmarked_build_never_upgrades_a_separate_installation() {
    let dir = Fixture::new();
    let mut app = Updater::new(GITHUB_FEED, &dir.0, null_mut(), 0);
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    app.available = Release::from_value(&source, &github_response(), true).unwrap();
    assert!(app.install_offer().is_none());
    assert_eq!(app.action(), Some("Download portable EXE"));
    app.confirm_with(
        &next_version(),
        |_, _| panic!("unexpected request"),
        |_, _| panic!("unexpected download"),
    );
    assert!(!app.busy());
}

#[test]
fn setup_requires_its_own_install_location_and_marker() {
    let dir = Fixture::new();
    let root = dir.0.join("Sidestep-Rust");
    let program = dir.0.join("Programs").join("Sidestep-Rust");
    fs::create_dir_all(&program).unwrap();
    let exe = program.join("Sidestep.exe");
    fs::write(&exe, b"original").unwrap();
    fs::write(program.join("copy.exe"), b"second").unwrap();
    assert!(Mode::detect(&exe, &root) != Mode::Setup);
    fs::write(program.join("Sidestep.installed"), b"Sidestep installed").unwrap();
    assert!(Mode::detect(&exe, &root) == Mode::Setup);
    assert!(Mode::detect(&program.join("copy.exe"), &root) == Mode::DownloadOnly);
    assert!(Mode::detect(&exe, &root.join("other")) == Mode::DownloadOnly);
}

#[test]
fn github_hotfix_uses_the_exact_four_part_tag_for_both_assets() {
    let mut data = github_response();
    let [major, minor, patch, revision] = version(INSTALLED).unwrap();
    let number = format!("{major}.{minor}.{patch}.{}", revision + 1);
    data["tag_name"] = json!(format!("v{number}"));
    for (index, name) in [SETUP_FILENAME, FILENAME].into_iter().enumerate() {
        data["assets"][index]["browser_download_url"] = json!(github_asset(&number, name));
        let offer = Release::from_github(&data, name).unwrap().unwrap();
        assert_eq!(offer.number, number);
        assert_eq!(offer.filename, name);
    }
}

#[test]
fn github_stable_release() {
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let parse = |body: &Value| Release::parse(&source, &serde_json::to_vec(body).unwrap(), true);
    let data = github_response();
    let release = parse(&data).unwrap().unwrap();
    assert_eq!(release.number, next_version());
    assert_eq!(release.asset.host, "github.com");
    assert!(release.github);
    assert_eq!(release.size, 1250000);
    assert_eq!(release.digest, "f".repeat(64));
    let custom = Endpoint::parse("https://example.com/releases/latest").unwrap();
    assert_eq!(
        Release::from_value(&custom, &data, true).unwrap_err(),
        INVALID
    );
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
    let wrong_repo = github_asset(&next_version(), FILENAME).replace("knife8435", "other");
    for (field, value) in [
        ("state", json!("starter")),
        ("name", json!("Sidestep-Portable-win-x64.zip")),
        ("name", json!("Sidestep-Setup-win-x64.exe")),
        ("browser_download_url", json!(wrong_repo)),
        (
            "browser_download_url",
            json!(github_asset(INSTALLED, FILENAME)),
        ),
        ("size", json!(0)),
        ("size", json!(EXE_LIMIT + 1)),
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
fn github_cached_offer_checks_name_digest_and_size() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    let folder = root.join("updates").join(next_version());
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(FILENAME);
    let mut payload = crate::download::exe_fixture();
    payload.resize(65537, 0);
    fs::write(&path, &payload).unwrap();
    let mut data = github_response();
    data["assets"][1]["digest"] = json!(format!("sha256:{:x}", Sha256::digest(&payload)));
    data["assets"][1]["size"] = json!(payload.len());
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let release = Release::from_value(&source, &data, true).unwrap().unwrap();
    Release::remember(root, "check-id", Some(&release)).unwrap();
    assert!(Release::restore(&source, root, "another", true).is_none());
    let mut restored = Release::restore(&source, root, "check-id", true).unwrap();
    assert_eq!(restored.verified_copy(root).unwrap().as_ref(), Some(&path));
    restored.size = payload.len() + 1;
    assert_eq!(restored.verified_copy(root).unwrap_err(), NO_MATCH);
    restored.size = payload.len();
    restored.digest = "0".repeat(64);
    assert_eq!(restored.verified_copy(root).unwrap_err(), NO_MATCH);
    payload[68] = 0x4c;
    fs::write(&path, &payload).unwrap();
    restored.digest = format!("{:x}", Sha256::digest(&payload));
    assert_eq!(restored.verified_copy(root).unwrap_err(), NO_MATCH);
    let cache = root.join("updates/offer.json");
    let altered = fs::read_to_string(&cache)
        .unwrap()
        .replace("knife8435", "other");
    fs::write(&cache, altered).unwrap();
    assert!(Release::restore(&source, root, "check-id", true).is_none());
    Release::remember(root, "check-id", None).unwrap();
    assert!(!cache.exists());
}

#[test]
fn custom_asset_query_stays_in_memory_only() {
    let fixture = Fixture::new();
    let source = Endpoint::parse("https://updates.example.com/feed").unwrap();
    let mut data = json!({
        "version": next_version(),
        "assets": {"rust": {
            "url": "https://updates.example.com/app.exe",
            "sha256": "a".repeat(64),
            "size": 1250000
        }}
    });
    let save = |value: &Value| {
        let release = Release::from_value(&source, value, true).unwrap().unwrap();
        Release::remember(&fixture.0, "check", Some(&release)).unwrap();
        release
    };
    save(&data);
    let path = fixture.0.join("updates/offer.json");
    assert!(path.is_file());
    data["assets"]["rust"]["url"] = json!("https://updates.example.com/app.exe?opaque=test");
    let live = save(&data);
    assert_eq!(live.asset.path, "/app.exe?opaque=test");
    assert!(!path.exists());
    data["check"] = json!("check");
    fs::write(&path, data.to_string()).unwrap();
    assert!(Release::restore(&source, &fixture.0, "check", true).is_none());
}

#[test]
fn setup_requires_both_matching_assets() {
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let parse = |data: &Value| Release::parse(&source, data.to_string().as_bytes(), false);
    let data = github_response();
    let setup = parse(&data).unwrap().unwrap();
    assert_eq!(setup.filename, SETUP_FILENAME);
    assert_eq!(setup.digest, "b".repeat(64));
    assert_eq!(setup.size, 710000);
    for (field, value) in [
        ("name", json!("Other.exe")),
        ("state", json!("starter")),
        (
            "browser_download_url",
            json!(github_asset(INSTALLED, SETUP_FILENAME)),
        ),
        (
            "browser_download_url",
            json!(github_asset(&next_version(), FILENAME)),
        ),
        ("digest", Value::Null),
        ("size", json!(EXE_LIMIT + 1)),
    ] {
        let mut bad = data.clone();
        bad["assets"][0][field] = value;
        assert_eq!(parse(&bad).unwrap_err(), INVALID);
    }
    for assets in [
        json!([data["assets"][0]]),
        json!([data["assets"][0], data["assets"][0], data["assets"][1]]),
    ] {
        let mut bad = data.clone();
        bad["assets"] = assets;
        assert_eq!(parse(&bad).unwrap_err(), INVALID);
    }
}

fn mock_github(root: &Path, portable: bool) -> (Updater, Value, Vec<u8>) {
    let mut body = github_response();
    let mut bytes = crate::download::exe_fixture();
    bytes.extend([u8::from(portable); 12]);
    let asset = &mut body["assets"][usize::from(portable)];
    asset["size"] = json!(bytes.len());
    asset["digest"] = json!(format!("sha256:{:x}", Sha256::digest(&bytes)));
    let source = Endpoint::parse(GITHUB_FEED).unwrap();
    let release = Release::parse(&source, body.to_string().as_bytes(), portable).unwrap();
    Release::remember(root, "offer", release.as_ref()).unwrap();
    let mut u = Updater::new(GITHUB_FEED, root, null_mut(), 0);
    u.mode = if portable {
        Mode::Portable
    } else {
        Mode::Setup
    };
    u.available = Release::restore(&source, root, "offer", portable);
    assert!(Release::restore(&source, root, "offer", !portable).is_none());
    assert_eq!(u.install_offer(), Some((next_version().as_str(), portable)));
    assert_eq!(u.action(), Some("Update and restart…"));
    (u, body, bytes)
}

impl Updater {
    pub fn simulated_offer(root: &Path) -> (Self, impl FnOnce(&mut Self, &str)) {
        let (updater, body, bytes) = mock_github(root, true);
        (updater, move |u, number| {
            u.confirm_with(
                number,
                move |_, data| {
                    *data = serde_json::to_vec(&body).unwrap();
                    Ok(())
                },
                move |_, file| {
                    file.write_all(&bytes).unwrap();
                    Ok(())
                },
            );
            wait_worker(u, "Update verified. Restarting…");
        })
    }
}

#[test]
fn confirmed_update_uses_correct_exe_and_locks_verified_bytes() {
    for portable in [true, false] {
        let dir = Fixture::new();
        let (mut u, body, bytes) = mock_github(&dir.0, portable);
        let content = bytes.clone();
        u.confirm_with(
            &next_version(),
            move |source, data| {
                assert!(source.github_feed());
                *data = serde_json::to_vec(&body).unwrap();
                Ok(())
            },
            move |release, file| {
                assert_eq!(release.filename, filename(portable));
                file.write_all(&content).unwrap();
                Ok(())
            },
        );
        assert!(u.busy() && u.install_offer().is_none());
        wait_worker(&mut u, "Update verified. Restarting…");
        let package = u.take_verified().unwrap();
        assert!(!u.busy() && u.take_verified().is_none());
        assert_eq!(package.portable, portable);
        assert_eq!(
            package.path,
            dir.0
                .join("updates")
                .join(next_version())
                .join(filename(portable))
        );
        let mut locked = package.open().unwrap();
        let mut actual = Vec::new();
        locked.read_to_end(&mut actual).unwrap();
        assert_eq!(actual, bytes);
        assert!(fs::write(&package.path, b"changed").is_err());
        package.verify_file(&mut locked).unwrap();
        assert_eq!(locked.stream_position().unwrap(), 0);
        drop(locked);
        let mut tampered = bytes;
        tampered[95] ^= 1;
        fs::write(&package.path, tampered).unwrap();
        assert_eq!(package.open().unwrap_err(), NO_MATCH);
    }
}

#[test]
fn confirmation_rejects_changed_release_offline_and_corrupt_downloads() {
    for portable in [true, false] {
        let dir = Fixture::new();
        let (mut u, body, mut bytes) = mock_github(&dir.0, portable);
        let old = dir.0.join("current.exe");
        fs::write(&old, b"original").unwrap();
        let no_body = |_: &Release, _: &mut File| panic!("unexpected EXE request");
        u.confirm_with(INSTALLED, |_, _| panic!("wrong confirmation"), no_body);
        assert!(!u.busy() && u.status() == CHANGED);
        u.confirm_with(&next_version(), |_, _| Err(UNREACHABLE), no_body);
        wait(&mut u, UNREACHABLE);
        let mut changed = body.clone();
        changed["assets"][usize::from(portable)]["digest"] =
            json!(format!("sha256:{}", "a".repeat(64)));
        u.confirm_with(
            &next_version(),
            move |_, data| {
                *data = serde_json::to_vec(&changed).unwrap();
                Ok(())
            },
            no_body,
        );
        wait(&mut u, CHANGED);
        assert!(!dir.0.join("updates").join(next_version()).exists());
        bytes[95] ^= 1;
        u.confirm_with(
            &next_version(),
            move |_, data| {
                *data = serde_json::to_vec(&body).unwrap();
                Ok(())
            },
            move |_, file| {
                file.write_all(&bytes).unwrap();
                Ok(())
            },
        );
        wait(&mut u, NO_MATCH);
        assert!(u.take_verified().is_none());
        assert_eq!(fs::read(&old).unwrap(), b"original");
        assert_eq!(
            fs::read_dir(dir.0.join("updates").join(next_version()))
                .unwrap()
                .count(),
            0
        );
    }
}

#[test]
fn version_order_is_numeric_and_malformed_refresh_cannot_start_download() {
    assert_eq!(version("1.1.0"), version("1.1.0.0"));
    for (old, new) in [
        ("1.9.99.65535", "1.10.0"),
        ("1.1.0.9", "1.1.0.10"),
        ("1.1.0.65535", "1.1.1"),
    ] {
        assert!(version(old).unwrap() < version(new).unwrap());
    }
    for bad in [
        "1..0",
        "1.1.0.",
        "+1.1.0",
        "1.1.0.65536",
        "1.01.2",
        "1.1.0\n",
    ] {
        assert_eq!(version(bad), None);
    }
    for portable in [true, false] {
        let dir = Fixture::new();
        let (mut updater, _, _) = mock_github(&dir.0, portable);
        for bytes in [
            b"{".to_vec(),
            b"null".to_vec(),
            vec![b' '; MANIFEST_LIMIT + 1],
        ] {
            updater.confirm_with(
                &next_version(),
                move |_, data| {
                    *data = bytes;
                    Ok(())
                },
                |_, _| panic!("invalid response reached the download step"),
            );
            wait(&mut updater, INVALID);
            assert!(updater.take_verified().is_none());
            assert!(!dir.0.join("updates").join(next_version()).exists());
        }
    }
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
            "url":"https://updates.example.com/app.exe", "sha256":"a".repeat(64), "size":1250000
        }}
    })
    .to_string();
    let parse = |text: &str| Release::parse(&source, text.as_bytes(), true);
    assert_eq!(parse(&manifest).unwrap().unwrap().number, newer);
    let root = Fixture::new();
    let mut updater = Updater::new(
        "https://updates.example.com/manifest.json",
        &root.0,
        null_mut(),
        0,
    );
    updater.available = parse(&manifest).unwrap();
    assert!(updater.install_offer().is_none());
    updater.confirm_with(
        &newer,
        |_, _| panic!("custom feed"),
        |_, _| panic!("custom feed"),
    );
    assert!(!updater.busy() && updater.take_verified().is_none());
    for v in ["0.9.0", INSTALLED] {
        assert!(parse(&manifest.replace(&newer, v)).unwrap().is_none());
    }
    for invalid in [
        "[]".to_string(),
        "{".to_string(),
        manifest.replace(&newer, "01.2.3"),
        manifest.replace(&newer, "65536.2.3"),
        manifest.replace(&newer, "1.2.3.4.5"),
        manifest.replace("rust", "csharp"),
        manifest.replace("sha256", "sha1"),
        manifest.replace("app.exe", "app.zip"),
        manifest.replace("size", "missing"),
        manifest.replace("1250000", "0"),
        manifest.replace("1250000", "100000000"),
        manifest.replace("updates.example", "download.example"),
        manifest.replace("https://updates.example.com", "http://127.0.0.1"),
        manifest.replace(&"a".repeat(64), &"X".repeat(64)),
    ] {
        assert_eq!(parse(&invalid).unwrap_err(), INVALID);
    }
}

fn wait(u: &mut Updater, status: &str) {
    wait_worker(u, status);
    assert!(!u.busy());
}

fn wait_worker(u: &mut Updater, status: &str) {
    let start = Instant::now();
    while !u.poll() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Timed out waiting for {status}"
        );
        thread::sleep(Duration::from_millis(5));
    }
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
    assert_eq!(u.action(), Some("Download portable EXE"));
    let mut u = Updater::new(&url, root, null_mut(), 0);
    assert!(u.startup(true, checked_at).is_none());
    wait(&mut u, &available);
    assert_eq!(u.action(), Some("Download portable EXE"));
    u.download_or_show();
    assert!(u.busy());
    wait(&mut u, "EXE verified. Install manually.");
    assert_eq!(u.action(), Some("Show downloaded EXE"));
    let mut u = Updater::new(&url, root, null_mut(), 0);
    assert!(u.startup(true, checked_at).is_none());
    wait(&mut u, "EXE verified. Install manually.");
    assert_eq!(u.action(), Some("Show downloaded EXE"));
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
    u.download_or_show();
    wait(&mut u, NO_MATCH);
    assert_eq!(u.action(), Some("Download portable EXE"));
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
    assert_eq!(u.action(), Some("Download portable EXE"));
    println!("Local mock release passed.");
}
