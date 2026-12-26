//! Check the public GitHub release or an explicitly configured custom feed.
//! Network and file I/O happen on a worker. Only a completed result is posted back.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_void, OsString},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Networking::WinHttp::*,
    Storage::FileSystem::{MoveFileW, FILE_ATTRIBUTE_REPARSE_POINT},
    System::SystemInformation::GetWindowsDirectoryW,
    UI::WindowsAndMessaging::PostMessageW,
};

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;

pub const GITHUB_FEED: &str = "https://api.github.com/repos/knife8435/sidestep/releases/latest";
const RELEASES: &str = "https://github.com/knife8435/sidestep/releases";
const INSTALLED: &str = env!("CARGO_PKG_VERSION");
const FILENAME: &str = "Sidestep-Portable-win-x64.zip";
const LOCATION_LIMIT: usize = 8192;
const MANIFEST_LIMIT: usize = 64 * 1024;
const ZIP_LIMIT: usize = 64 * 1024 * 1024;
const INVALID: &str = "Invalid release manifest.";
const NO_RELEASE: &str = "No published release yet.";
const UNREACHABLE: &str = "Update service unavailable. Try again later.";
const INVALID_URL: &str = "Check UpdateUrl in preferences.json.";
const NO_URL: &str = "Set UpdateUrl in preferences.json.";
const NO_MATCH: &str = "ZIP verification failed. Nothing installed.";
const SAVE_FAILED: &str = "Could not save ZIP. Check the data folder.";
type Outcome<T> = Result<T, &'static str>;

#[derive(Debug, Clone)]
struct Endpoint {
    secure: bool,
    host: String,
    port: u16,
    path: String,
}

impl Endpoint {
    fn parse(url: &str) -> Option<Self> {
        Self::parse_limited(url, 2048)
    }

    fn parse_limited(url: &str, limit: usize) -> Option<Self> {
        if url.len() > limit
            || !url
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b'#' && b != b'\\')
        {
            return None;
        }
        let (scheme, rest) = url.split_once("://")?;
        let (authority, resource) = rest.split_once('/')?;
        let secure = match scheme {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let (host, port) = match authority.split_once(':') {
            Some((host, p)) if p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()) => {
                (host, p.parse::<u16>().ok()?)
            }
            Some(_) => return None,
            None => (authority, if secure { 443 } else { 80 }),
        };
        if host.is_empty()
            || port == 0
            || (!secure && host != "127.0.0.1")
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return None;
        }
        Some(Self {
            secure,
            host: host.to_ascii_lowercase(),
            port,
            path: format!("/{resource}"),
        })
    }

    fn same_origin(&self, other: &Self) -> bool {
        self.secure == other.secure && self.host == other.host && self.port == other.port
    }

    fn github_feed(&self) -> bool {
        self.secure
            && self.port == 443
            && format!("https://{}{}", self.host, self.path) == GITHUB_FEED
    }

    // GitHub's versioned browser URL returns a temporary, signed CDN URL.
    // Keep its query verbatim. Never persist or display that temporary URL.
    fn github_location(location: &str) -> Option<Self> {
        let target = Self::parse_limited(location, LOCATION_LIMIT)?;
        (target.secure
            && target.host == "release-assets.githubusercontent.com"
            && target.port == 443
            && target.path.starts_with("/github-production-release-asset/"))
        .then_some(target)
    }

    fn response(
        &self,
        status: Option<usize>,
        allow_cdn: bool,
        location: impl FnOnce() -> Option<String>,
    ) -> Outcome<Option<Self>> {
        match status {
            Some(200) => Ok(None),
            Some(404) if self.github_feed() => Err(NO_RELEASE),
            Some(302 | 307) if allow_cdn => {
                let url = location().ok_or(UNREACHABLE)?;
                Self::github_location(&url).map(Some).ok_or(UNREACHABLE)
            }
            _ => Err(UNREACHABLE),
        }
    }

    // WinHTTP automatic redirects stay disabled. Only the canonical GitHub
    // download may request one additional GET, on the specific host above.
    fn get(&self, limit: usize, out: &mut impl Write, github_download: bool) -> Outcome<()> {
        if let Some(cdn) = self.get_once(limit, out, github_download)? {
            let _ = cdn.get_once(limit, out, false)?;
        }
        Ok(())
    }

    fn get_once(
        &self,
        limit: usize,
        out: &mut impl Write,
        allow_cdn: bool,
    ) -> Outcome<Option<Self>> {
        fn success(result: i32) -> Outcome<()> {
            if result == 0 {
                Err(UNREACHABLE)
            } else {
                Ok(())
            }
        }
        let started = Instant::now();
        let deadline = if limit == MANIFEST_LIMIT { 10 } else { 120 };
        let agent = wide(&format!("Sidestep/{INSTALLED}"));
        let host = wide(&self.host);
        let path = wide(&self.path);
        // Synchronous WinHTTP handles never leave this worker. Nothing here
        // relaxes certificate checks or forwards use of Windows credentials.
        unsafe {
            let session = Internet::new(WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                null(),
                null(),
                0,
            ))?;
            success(WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 5000))?;
            let server = Internet::new(WinHttpConnect(session.0, host.as_ptr(), self.port, 0))?;
            let flags = WINHTTP_FLAG_BYPASS_PROXY_CACHE
                | WINHTTP_FLAG_ESCAPE_DISABLE
                | if self.secure { WINHTTP_FLAG_SECURE } else { 0 };
            let req = Internet::new(WinHttpOpenRequest(
                server.0,
                null(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                flags,
            ))?;
            let disable = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_AUTHENTICATION
                | WINHTTP_DISABLE_COOKIES;
            success(WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disable as *const u32).cast(),
                4,
            ))?;
            success(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0))?;
            success(WinHttpReceiveResponse(req.0, null_mut()))?;
            if let Some(target) =
                self.response(req.header(WINHTTP_QUERY_STATUS_CODE), allow_cdn, || {
                    req.location()
                })?
            {
                return Ok(Some(target));
            }
            let length = req.header(WINHTTP_QUERY_CONTENT_LENGTH);
            if length.is_some_and(|n| n > limit) {
                return Err(UNREACHABLE);
            }
            let mut total = 0;
            let mut buffer = [0u8; 32768];
            loop {
                let mut count = 0u32;
                success(WinHttpReadData(
                    req.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut count,
                ))?;
                if count == 0 {
                    break;
                }
                total += count as usize;
                if total > limit || started.elapsed().as_secs() >= deadline {
                    return Err(UNREACHABLE);
                }
                out.write_all(&buffer[..count as usize])
                    .map_err(|_| SAVE_FAILED)?;
            }
            if length.is_some_and(|n| n != total) {
                return Err(UNREACHABLE);
            }
        }
        Ok(None)
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

struct Internet(*mut c_void);

impl Internet {
    fn new(ptr: *mut c_void) -> Outcome<Self> {
        if ptr.is_null() {
            Err(UNREACHABLE)
        } else {
            Ok(Self(ptr))
        }
    }
    fn header(&self, kind: u32) -> Option<usize> {
        let mut value = 0u32;
        let mut size = 4;
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.0,
                kind | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut value as *mut u32).cast(),
                &mut size,
                null_mut(),
            )
        };
        (ok != 0).then_some(value as usize)
    }

    fn location(&self) -> Option<String> {
        // WinHttpQueryHeaders takes the capacity in bytes, including room for
        // the UTF-16 terminator. Oversized or missing headers fail closed.
        let mut buffer = [0u16; LOCATION_LIMIT + 1];
        let mut bytes = std::mem::size_of_val(&buffer) as u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            )
        };
        if ok == 0 || bytes as usize > LOCATION_LIMIT * 2 || !bytes.is_multiple_of(2) {
            return None;
        }
        String::from_utf16(&buffer[..bytes as usize / 2]).ok()
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn version(s: &str) -> Option<[u16; 3]> {
    let mut parts = s.split('.');
    let mut number = [0; 3];
    for octet in &mut number {
        let v = parts.next()?;
        if (v.len() > 1 && v.starts_with('0')) || !v.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *octet = v.parse().ok()?;
    }
    parts.next().is_none().then_some(number)
}

#[cfg(test)]
pub(super) fn next_version() -> String {
    let [major, minor, patch] = version(INSTALLED).unwrap();
    format!("{major}.{minor}.{}", patch + 1)
}

fn digest_valid(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn github_zip(number: &str) -> String {
    format!("{RELEASES}/download/v{number}/{FILENAME}")
}

#[derive(Debug, Clone)]
struct Release {
    number: String,
    asset: Endpoint,
    digest: String,
    github_size: Option<usize>,
}

impl Release {
    fn parse(origin: &Endpoint, json: &[u8]) -> Outcome<Option<Self>> {
        if json.len() > MANIFEST_LIMIT {
            return Err(INVALID);
        }
        let root: Value = serde_json::from_slice(json).map_err(|_| INVALID)?;
        Self::from_value(origin, &root)
    }

    fn from_value(origin: &Endpoint, root: &Value) -> Outcome<Option<Self>> {
        if origin.github_feed() {
            return Self::from_github(root);
        }
        let number = root["version"].as_str().ok_or(INVALID)?;
        if version(number).ok_or(INVALID)? <= version(INSTALLED).ok_or(INVALID)? {
            return Ok(None);
        }
        let entry = &root["assets"]["rust"];
        let asset = entry["url"]
            .as_str()
            .and_then(Endpoint::parse)
            .ok_or(INVALID)?;
        let digest = entry["sha256"].as_str().ok_or(INVALID)?;
        if !asset.same_origin(origin) || !digest_valid(digest) {
            return Err(INVALID);
        }
        Ok(Some(Self {
            number: number.into(),
            asset,
            digest: digest.into(),
            github_size: None,
        }))
    }

    fn from_github(root: &Value) -> Outcome<Option<Self>> {
        let draft = root["draft"].as_bool().ok_or(INVALID)?;
        let prerelease = root["prerelease"].as_bool().ok_or(INVALID)?;
        if draft || prerelease {
            return Ok(None);
        }
        let number = root["tag_name"]
            .as_str()
            .and_then(|tag| tag.strip_prefix('v'))
            .ok_or(INVALID)?;
        if version(number).ok_or(INVALID)? <= version(INSTALLED).ok_or(INVALID)? {
            return Ok(None);
        }
        // The stable release must provide exactly one uploaded Windows ZIP.
        // Reconstruct its URL from a validated version. A server-specified
        // URL never controls where GitHub downloads begin.
        let mut matching = root["assets"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .filter(|entry| entry["name"] == FILENAME);
        let entry = matching.next().ok_or(INVALID)?;
        let url = github_zip(number);
        if matching.next().is_some()
            || entry["state"] != "uploaded"
            || entry["browser_download_url"].as_str() != Some(url.as_str())
        {
            return Err(INVALID);
        }
        let size = entry["size"]
            .as_u64()
            .filter(|&n| (22..=ZIP_LIMIT as u64).contains(&n))
            .ok_or(INVALID)?;
        let digest = entry["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| digest_valid(s))
            .ok_or(INVALID)?;
        Ok(Some(Self {
            number: number.into(),
            asset: Endpoint::parse(&url).ok_or(INVALID)?,
            digest: digest.into(),
            github_size: Some(size as usize),
        }))
    }

    fn check(origin: &Endpoint, root: &Path, check: &str) -> Outcome<Option<Self>> {
        let mut data = Vec::new();
        let response = origin.get(MANIFEST_LIMIT, &mut data, false);
        if response == Err(NO_RELEASE) {
            let _ = Self::remember(root, check, None);
        }
        response?;
        let release = Self::parse(origin, &data)?;
        // A failed cache write must not suppress a valid live offer.
        let _ = Self::remember(root, check, release.as_ref());
        Ok(release)
    }

    fn linked(path: &Path) -> bool {
        path.symlink_metadata().map_or(true, |meta| {
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        })
    }

    fn remember(root: &Path, check: &str, next: Option<&Release>) -> std::io::Result<()> {
        let dir = root.join("updates");
        let path = dir.join("offer.json");
        if next.is_none() && !path.exists() {
            return Ok(());
        }
        fs::create_dir_all(&dir)?;
        if Self::linked(&dir) || path.exists() && Self::linked(&path) {
            return Ok(());
        }
        let Some(release) = next else {
            return fs::remove_file(path);
        };
        // Keep the cache small and revalidate through the same parser as a
        // live response. No post body, author details or signed URL is saved.
        let cached = if let Some(size) = release.github_size {
            serde_json::json!({
                "check": check,
                "tag_name": format!("v{}",release.number),
                "draft": false, "prerelease": false,
                "assets": [{
                    "name": FILENAME, "state":"uploaded", "size":size,
                    "browser_download_url":github_zip(&release.number),
                    "digest":format!("sha256:{}",release.digest)
                }]
            })
        } else {
            let asset = &release.asset;
            let scheme = if asset.secure { "https" } else { "http" };
            let url = format!("{scheme}://{}:{}{}", asset.host, asset.port, asset.path);
            serde_json::json!({
                "check": check, "version": release.number,
                "assets": {"rust": {"url":url, "sha256":release.digest}}
            })
        };
        let data = serde_json::to_vec(&cached)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let tmp = dir.join(format!("{}-{}.tmp", std::process::id(), now.as_nanos()));
        let mut file = File::create_new(&tmp)?;
        let result = file.write_all(&data);
        drop(file);
        let result = result.and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    // Recheck the manifest fields and its binding to the configured feed on
    // a throttled restart. No request is made and stale files are ignored.
    fn restore(origin: &Endpoint, root: &Path, check: &str) -> Option<Release> {
        let dir = root.join("updates");
        let path = dir.join("offer.json");
        if Self::linked(&dir) || Self::linked(&path) {
            return None;
        }
        let mut data = Vec::new();
        File::open(path)
            .ok()?
            .take((MANIFEST_LIMIT + 1) as u64)
            .read_to_end(&mut data)
            .ok()?;
        if data.len() > MANIFEST_LIMIT {
            return None;
        }
        let saved: Value = serde_json::from_slice(&data).ok()?;
        if saved["check"].as_str() != Some(check) {
            return None;
        }
        Self::from_value(origin, &saved).ok().flatten()
    }

    fn verify(&self, file: &mut File) -> Outcome<()> {
        let len = file.metadata().map_err(|_| SAVE_FAILED)?.len();
        let mut buffer = [0u8; 32768];
        if !(22..=ZIP_LIMIT as u64).contains(&len)
            || self.github_size.is_some_and(|size| len != size as u64)
            || file.read_exact(&mut buffer[..4]).is_err()
            || &buffer[..4] != b"PK\x03\x04"
        {
            return Err(NO_MATCH);
        }
        file.rewind().map_err(|_| SAVE_FAILED)?;
        let mut hash = Sha256::new();
        let mut reader = file.take(ZIP_LIMIT as u64 + 1);
        loop {
            let n = reader.read(&mut buffer).map_err(|_| SAVE_FAILED)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&self.digest) {
            return Err(NO_MATCH);
        }
        Ok(())
    }

    fn verified_copy(&self, root: &Path) -> Outcome<Option<PathBuf>> {
        let dir = root.join("updates");
        let version = dir.join(&self.number);
        let target = version.join(FILENAME);
        if !target.exists() {
            return Ok(None);
        }
        if Self::linked(&dir) || Self::linked(&version) || Self::linked(&target) {
            return Err(SAVE_FAILED);
        }
        self.verify(&mut File::open(&target).map_err(|_| SAVE_FAILED)?)?;
        Ok(Some(target))
    }

    fn download(&self, root: &Path) -> Outcome<PathBuf> {
        let mut dir = root.to_owned();
        for segment in ["updates", &self.number] {
            dir.push(segment);
            fs::create_dir_all(&dir).map_err(|_| SAVE_FAILED)?;
            let meta = dir.symlink_metadata().map_err(|_| SAVE_FAILED)?;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(SAVE_FAILED);
            }
        }
        let target = dir.join(FILENAME);
        if let Some(copy) = self.verified_copy(root)? {
            return Ok(copy);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let staging = dir.join(format!("{}-{}.part", std::process::id(), now.as_nanos()));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&staging)
            .map_err(|_| SAVE_FAILED)?;
        let result = (|| {
            self.asset.get(
                self.github_size.unwrap_or(ZIP_LIMIT),
                &mut file,
                self.github_size.is_some(),
            )?;
            file.rewind().map_err(|_| SAVE_FAILED)?;
            self.verify(&mut file)?;
            file.sync_all().map_err(|_| SAVE_FAILED)?;
            drop(file);
            // MoveFileW never overwrites an existing destination.
            let src: Vec<_> = staging.as_os_str().encode_wide().chain(Some(0)).collect();
            let dst: Vec<_> = target.as_os_str().encode_wide().chain(Some(0)).collect();
            if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
                return Err(SAVE_FAILED);
            }
            Ok(target)
        })();
        if result.is_err() {
            let _ = fs::remove_file(staging);
        }
        result
    }
}

fn reveal(path: &Path) -> Outcome<()> {
    let failure = "Open the updates folder manually.";
    let mut system = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if n == 0 || n >= system.len() {
        return Err(failure);
    }
    let exe = PathBuf::from(OsString::from_wide(&system[..n])).join("explorer.exe");
    let mut arg = OsString::from("/select,\"");
    arg.push(path);
    arg.push("\"");
    Command::new(exe)
        .raw_arg(arg)
        .spawn()
        .map_err(|_| failure)?;
    Ok(())
}

enum Completed {
    Check(Option<Release>, Option<PathBuf>, bool),
    Download(PathBuf),
}

pub struct Updater {
    url: String,
    root: PathBuf,
    hwnd: HWND,
    wake_msg: u32,
    pending: Option<Receiver<Outcome<Completed>>>,
    automatic: bool,
    status: String,
    available: Option<Release>,
    downloaded: Option<PathBuf>,
}

fn due(now: i64, last: i64) -> bool {
    last <= 0 || last > now || now - last >= 86400
}

impl Updater {
    pub fn new(url: &str, data_root: &Path, hwnd: HWND, wake_msg: u32) -> Self {
        Self {
            url: url.into(),
            root: data_root.into(),
            hwnd,
            wake_msg,
            pending: None,
            automatic: false,
            status: String::new(),
            available: None,
            downloaded: None,
        }
    }

    pub fn title(&self) -> String {
        self.available
            .as_ref()
            .map_or_else(|| "Updates".into(), |r| format!("Update to {}", r.number))
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn action(&self) -> Option<&'static str> {
        self.available.as_ref().map(|_| {
            if self.downloaded.is_some() {
                "Show downloaded ZIP"
            } else {
                "Download portable ZIP"
            }
        })
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        // A pending automatic request can finish on its worker, but disabling
        // startup checks discards that result without affecting manual checks.
        if !enabled && self.automatic {
            self.pending = None;
            self.automatic = false;
            self.status = "Startup checks disabled.".into();
        } else if !self.busy() && self.available.is_none() {
            self.status = if self.url.is_empty() {
                NO_URL.into()
            } else if !enabled {
                "Startup checks disabled.".into()
            } else {
                format!("Installed {INSTALLED}")
            };
        }
    }

    pub fn startup(&mut self, enabled: bool, last_unix: i64) -> Option<i64> {
        self.set_enabled(enabled);
        if enabled {
            self.begin_check(Some(last_unix))
        } else {
            None
        }
    }

    pub fn check(&mut self) -> Option<i64> {
        self.begin_check(None)
    }

    fn begin_check(&mut self, last: Option<i64>) -> Option<i64> {
        if self.busy() {
            return None;
        }
        self.available = None;
        self.downloaded = None;
        let Some(source) = Endpoint::parse(&self.url) else {
            self.status = if self.url.is_empty() {
                NO_URL
            } else {
                INVALID_URL
            }
            .into();
            return None;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let restore = last.filter(|t| !due(now, *t));
        let timestamp = restore.unwrap_or(now);
        let check = format!("{}-{:x}", timestamp, Sha256::digest(self.url.as_bytes()));
        let root = self.root.clone();
        self.automatic = last.is_some();
        self.status = if restore.is_some() {
            "Checked within 24 hours."
        } else {
            "Checking for updates…"
        }
        .into();
        self.start(move || {
            let next = if restore.is_some() {
                Release::restore(&source, &root, &check)
            } else {
                Release::check(&source, &root, &check)?
            };
            let copy = next
                .as_ref()
                .and_then(|r| r.verified_copy(&root).ok().flatten());
            Ok(Completed::Check(next, copy, restore.is_some()))
        });
        (self.busy() && restore.is_none()).then_some(now)
    }

    pub fn download_or_show(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(path) = &self.downloaded {
            if !path.is_file() {
                self.downloaded = None;
                self.status = "ZIP moved or removed. Download again.".into();
            } else if let Err(msg) = reveal(path) {
                self.status = msg.into();
            }
        } else if let Some(release) = self.available.clone() {
            let root = self.root.clone();
            self.status = "Downloading and verifying…".into();
            self.start(move || release.download(&root).map(Completed::Download));
        }
    }

    fn start(&mut self, work: impl FnOnce() -> Outcome<Completed> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let (hwnd, msg) = (self.hwnd as usize, self.wake_msg);
        let worker = thread::Builder::new()
            .name("Sidestep update".into())
            .spawn(move || {
                if tx.send(work()).is_ok() && hwnd != 0 {
                    unsafe {
                        PostMessageW(hwnd as HWND, msg, 0, 0);
                    }
                }
            });
        if worker.is_ok() {
            self.pending = Some(rx);
        } else {
            self.automatic = false;
            self.status = UNREACHABLE.into();
        }
    }

    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(UNREACHABLE),
            Ok(result) => result,
        };
        self.pending = None;
        self.automatic = false;
        self.status = match result {
            Ok(Completed::Check(Some(release), copy, _)) => {
                let text = if copy.is_some() {
                    "ZIP verified. Install manually.".into()
                } else {
                    format!("Version {} available.", release.number)
                };
                self.available = Some(release);
                self.downloaded = copy;
                text
            }
            Ok(Completed::Check(None, _, true)) => "Checked within 24 hours.".into(),
            Ok(Completed::Check(None, _, false)) => format!("Up to date · {INSTALLED}"),
            Ok(Completed::Download(path)) => {
                self.downloaded = Some(path);
                "ZIP verified. Install manually.".into()
            }
            Err(message) => message.into(),
        };
        true
    }
}
