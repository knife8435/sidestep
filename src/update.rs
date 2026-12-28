//! Check the public GitHub release or an explicitly configured custom feed.
//! Network and file I/O happen on a worker. Only a completed result is posted back.
pub(crate) use crate::download::GITHUB_FEED;
use crate::download::{
    fetch_release_asset, fetch_release_exe, github_asset, version, windows_x64_exe, Endpoint,
    EXE_LIMIT, EXE_MIN, FILENAME, INSTALLED, MANIFEST_LIMIT, NO_RELEASE, SAVE_FAILED,
    SETUP_FILENAME, UNREACHABLE,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sidestep_core::i18n::{self, tr};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Storage::FileSystem::{MoveFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ},
    System::SystemInformation::GetWindowsDirectoryW,
    UI::WindowsAndMessaging::PostMessageW,
};

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;

const INVALID: &str = "Invalid release manifest.";
const INVALID_URL: &str = "Check UpdateUrl in preferences.json.";
const NO_URL: &str = "Set UpdateUrl in preferences.json.";
const NO_MATCH: &str = "EXE verification failed. Nothing installed.";
const CHANGED: &str = "Release changed. Check for updates again.";
type Outcome<T> = Result<T, &'static str>;

impl Endpoint {
    fn same_origin(&self, other: &Self) -> bool {
        self.secure == other.secure && self.host == other.host && self.port == other.port
    }
}

#[cfg(test)]
pub(super) fn next_version() -> String {
    let [major, minor, patch, _] = version(INSTALLED).unwrap();
    format!("{major}.{minor}.{}", patch + 1)
}

fn digest_valid(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn filename(portable: bool) -> &'static str {
    if portable {
        FILENAME
    } else {
        SETUP_FILENAME
    }
}

/// Metadata from a fresh GitHub response, never a cached or custom offer.
#[derive(Debug)]
pub struct Verified {
    pub path: PathBuf,
    pub version: String,
    pub portable: bool,
    pub size: usize,
    pub sha256: String,
}

impl Verified {
    /// Keep this lock until the installer is launched or the bytes have been
    /// copied to the target volume. Recheck after any handoff to a helper.
    pub fn open(&self) -> Outcome<File> {
        let dir = self.path.parent().ok_or(NO_MATCH)?;
        if self.path.file_name() != Some(filename(self.portable).as_ref())
            || dir.file_name() != Some(self.version.as_ref())
            || Release::linked(&self.path)
            || Release::linked(dir)
            || Release::linked(dir.parent().ok_or(NO_MATCH)?)
        {
            return Err(NO_MATCH);
        }
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&self.path)
            .map_err(|_| NO_MATCH)?;
        self.verify_file(&mut file)?;
        Ok(file)
    }

    pub fn verify_file(&self, file: &mut File) -> Outcome<()> {
        if version(&self.version).ok_or(NO_MATCH)? <= version(INSTALLED).ok_or(NO_MATCH)? {
            return Err(NO_MATCH);
        }
        file.rewind().map_err(|_| NO_MATCH)?;
        Release::verify(file, self.size, &self.sha256)?;
        file.rewind().map_err(|_| NO_MATCH)
    }
}

#[derive(Debug, Clone)]
struct Release {
    number: String,
    asset: Endpoint,
    digest: String,
    size: usize,
    github: bool,
    filename: &'static str,
}

impl Release {
    fn size(entry: &Value) -> Outcome<usize> {
        entry["size"]
            .as_u64()
            .filter(|&n| (EXE_MIN as u64..=EXE_LIMIT as u64).contains(&n))
            .map(|n| n as usize)
            .ok_or(INVALID)
    }

    fn parse(origin: &Endpoint, json: &[u8], portable: bool) -> Outcome<Option<Self>> {
        if json.len() > MANIFEST_LIMIT {
            return Err(INVALID);
        }
        let root: Value = serde_json::from_slice(json).map_err(|_| INVALID)?;
        let next = Self::from_value(origin, &root, portable)?;
        // Online Setup needs both assets on its release. Recheck the pair
        // on live lookups even when the user approved a cached offer.
        if !portable && origin.github_feed() && next.is_some() {
            Self::from_github(&root, FILENAME)?;
        }
        Ok(next)
    }

    fn from_value(origin: &Endpoint, root: &Value, portable: bool) -> Outcome<Option<Self>> {
        if origin.github_feed() {
            return Self::from_github(root, filename(portable));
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
        let path = asset.path.split('?').next().unwrap_or_default();
        if !asset.same_origin(origin)
            || !path.to_ascii_lowercase().ends_with(".exe")
            || !digest_valid(digest)
        {
            return Err(INVALID);
        }
        Ok(Some(Self {
            number: number.into(),
            asset,
            digest: digest.into(),
            size: Self::size(entry)?,
            github: false,
            filename: FILENAME,
        }))
    }

    fn from_github(root: &Value, filename: &'static str) -> Outcome<Option<Self>> {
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
        // The stable release must provide exactly one matching EXE.
        // Reconstruct its URL from a validated version. A server-specified
        // URL never controls where GitHub downloads begin.
        let mut matching = root["assets"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .filter(|entry| entry["name"] == filename);
        let entry = matching.next().ok_or(INVALID)?;
        let url = github_asset(number, filename);
        if matching.next().is_some()
            || entry["state"] != "uploaded"
            || entry["browser_download_url"].as_str() != Some(url.as_str())
        {
            return Err(INVALID);
        }
        let digest = entry["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| digest_valid(s))
            .ok_or(INVALID)?;
        Ok(Some(Self {
            number: number.into(),
            asset: Endpoint::parse(&url).ok_or(INVALID)?,
            digest: digest.into(),
            size: Self::size(entry)?,
            github: true,
            filename,
        }))
    }

    fn check(origin: &Endpoint, root: &Path, check: &str, portable: bool) -> Outcome<Option<Self>> {
        let mut data = Vec::new();
        let response = origin.get(MANIFEST_LIMIT, &mut data);
        if response == Err(NO_RELEASE) {
            let _ = Self::remember(root, check, None);
        }
        response?;
        let release = Self::parse(origin, &data, portable)?;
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
        // A custom download URL can contain a short-lived signature. Keep
        // that offer in memory only and retire any previous cached offer.
        let next = next.filter(|release| !release.asset.path.contains('?'));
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
        let cached = if release.github {
            serde_json::json!({
                "check": check,
                "tag_name": format!("v{}",release.number),
                "draft": false, "prerelease": false,
                "assets": [{
                    "name": release.filename, "state":"uploaded", "size":release.size,
                    "browser_download_url":github_asset(&release.number, release.filename),
                    "digest":format!("sha256:{}",release.digest)
                }]
            })
        } else {
            let asset = &release.asset;
            let scheme = if asset.secure { "https" } else { "http" };
            let url = format!("{scheme}://{}:{}{}", asset.host, asset.port, asset.path);
            serde_json::json!({
                "check": check, "version": release.number,
                "assets": {"rust": {"url":url, "sha256":release.digest, "size":release.size}}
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
    fn restore(origin: &Endpoint, root: &Path, check: &str, portable: bool) -> Option<Release> {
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
        Self::from_value(origin, &saved, portable)
            .ok()
            .flatten()
            .filter(|release| !release.asset.path.contains('?'))
    }

    fn verify(file: &mut File, size: usize, digest: &str) -> Outcome<()> {
        if !(EXE_MIN..=EXE_LIMIT).contains(&size)
            || file.metadata().map_err(|_| SAVE_FAILED)?.len() != size as u64
        {
            return Err(NO_MATCH);
        }
        // Sidestep's MSVC header fits in the first chunk. Stream the digest
        // so checking a cached update doesn't allocate another copy of it.
        let mut buffer = [0u8; 32768];
        let first = size.min(buffer.len());
        file.read_exact(&mut buffer[..first])
            .map_err(|_| NO_MATCH)?;
        if !windows_x64_exe(&buffer[..first]) {
            return Err(NO_MATCH);
        }
        let mut hash = Sha256::new();
        hash.update(&buffer[..first]);
        let rest = (size - first) as u64;
        let count = std::io::copy(&mut file.take(rest + 1), &mut hash).map_err(|_| SAVE_FAILED)?;
        if count != rest || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(digest) {
            return Err(NO_MATCH);
        }
        Ok(())
    }

    fn verified_copy(&self, root: &Path) -> Outcome<Option<PathBuf>> {
        let dir = root.join("updates");
        let version = dir.join(&self.number);
        let target = version.join(self.filename);
        if !target.exists() {
            return Ok(None);
        }
        if Self::linked(&dir) || Self::linked(&version) || Self::linked(&target) {
            return Err(SAVE_FAILED);
        }
        Self::verify(
            &mut File::open(&target).map_err(|_| SAVE_FAILED)?,
            self.size,
            &self.digest,
        )?;
        Ok(Some(target))
    }

    fn fetch(&self, file: &mut File) -> Outcome<()> {
        if !self.github {
            self.asset.get(self.size, file)
        } else if self.filename == FILENAME {
            fetch_release_exe(&self.number, self.size, file)
        } else {
            fetch_release_asset(&self.number, self.filename, self.size, file)
        }
    }

    // A cached offer is useful for the tray, but is never an authority for
    // installing code. Require the *same* release, filename, length and hash
    // from the official feed after the user has confirmed the version.
    fn prepare(
        &self,
        root: &Path,
        manifest: &[u8],
        fetch: impl FnOnce(&Self, &mut File) -> Outcome<()>,
    ) -> Outcome<Verified> {
        let portable = self.filename == FILENAME;
        let source = Endpoint::parse(GITHUB_FEED).ok_or(INVALID)?;
        let latest = Self::parse(&source, manifest, portable)?.ok_or(CHANGED)?;
        if !self.github
            || latest.number != self.number
            || latest.filename != self.filename
            || latest.size != self.size
            || !latest.digest.eq_ignore_ascii_case(&self.digest)
        {
            return Err(CHANGED);
        }
        let path = latest.download(root, fetch)?;
        Ok(Verified {
            path,
            version: latest.number,
            portable,
            size: latest.size,
            sha256: latest.digest,
        })
    }

    fn download(
        &self,
        root: &Path,
        fetch: impl FnOnce(&Self, &mut File) -> Outcome<()>,
    ) -> Outcome<PathBuf> {
        let mut dir = root.to_owned();
        for segment in ["updates", &self.number] {
            dir.push(segment);
            fs::create_dir_all(&dir).map_err(|_| SAVE_FAILED)?;
            let meta = dir.symlink_metadata().map_err(|_| SAVE_FAILED)?;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(SAVE_FAILED);
            }
        }
        let target = dir.join(self.filename);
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
            fetch(self, &mut file)?;
            file.rewind().map_err(|_| SAVE_FAILED)?;
            Self::verify(&mut file, self.size, &self.digest)?;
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
    Install(Verified),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Portable,
    Setup,
    DownloadOnly,
}

impl Mode {
    fn detect(exe: &Path, root: &Path) -> Self {
        let Some(dir) = exe.parent() else {
            return Self::DownloadOnly;
        };
        if crate::config::portable(dir) {
            return Self::Portable;
        }
        // Source builds also use AppData. Only the installed EXE can
        // request an MSI upgrade of this user's copy.
        let marker = dir.join("Sidestep.installed");
        if marker.is_file()
            && root.parent().is_some_and(|local| {
                let target = local.join("Programs/Sidestep-Rust/Sidestep.exe");
                matches!((target.canonicalize(), exe.canonicalize()), (Ok(a), Ok(b)) if a == b)
            })
        {
            Self::Setup
        } else {
            Self::DownloadOnly
        }
    }

    fn installs(self, release: &Release) -> bool {
        release.github && self != Self::DownloadOnly
    }
}

enum Status {
    Text(String),
    Version(&'static str, String),
}

impl From<&str> for Status {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

pub struct Updater {
    url: String,
    root: PathBuf,
    hwnd: HWND,
    wake_msg: u32,
    pending: Option<Receiver<Outcome<Completed>>>,
    automatic: bool,
    status: Status,
    available: Option<Release>,
    downloaded: Option<PathBuf>,
    mode: Mode,
    verified: Option<Verified>,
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
            status: "".into(),
            available: None,
            downloaded: None,
            mode: std::env::current_exe()
                .map(|exe| Mode::detect(&exe, data_root))
                .unwrap_or(Mode::DownloadOnly),
            verified: None,
        }
    }

    #[cfg(test)]
    pub fn title(&self) -> String {
        self.available
            .as_ref()
            .map_or_else(|| "Updates".into(), |r| format!("Update to {}", r.number))
    }

    pub fn status(&self) -> String {
        match &self.status {
            Status::Text(key) => tr(key).into(),
            Status::Version(key, version) => i18n::format(key, &[("version", version)]),
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.verified.is_some()
    }

    pub fn action(&self) -> Option<&'static str> {
        self.available.as_ref().map(|release| {
            if self.mode.installs(release) {
                "Update and restart…"
            } else if self.downloaded.is_some() {
                "Show downloaded EXE"
            } else {
                "Download portable EXE"
            }
        })
    }

    pub fn install_offer(&self) -> Option<(&str, bool)> {
        let offer = self.available.as_ref()?;
        (self.mode.installs(offer) && !self.busy())
            .then_some((&offer.number, self.mode == Mode::Portable))
    }

    pub fn confirm_install(&mut self, version: &str) {
        self.confirm_with(
            version,
            |source, data| source.get(MANIFEST_LIMIT, data),
            Release::fetch,
        );
    }

    fn confirm_with(
        &mut self,
        version: &str,
        refresh: impl FnOnce(&Endpoint, &mut Vec<u8>) -> Outcome<()> + Send + 'static,
        fetch: impl FnOnce(&Release, &mut File) -> Outcome<()> + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        let Some(release) = self.available.clone().filter(|r| self.mode.installs(r)) else {
            return;
        };
        if release.number != version || release.filename != filename(self.mode == Mode::Portable) {
            self.status = CHANGED.into();
            return;
        }
        let root = self.root.clone();
        self.status = "Downloading and verifying…".into();
        self.start(move || {
            let mut manifest = Vec::new();
            refresh(&Endpoint::parse(GITHUB_FEED).ok_or(INVALID)?, &mut manifest)?;
            release
                .prepare(&root, &manifest, fetch)
                .map(Completed::Install)
        });
    }

    pub fn take_verified(&mut self) -> Option<Verified> {
        self.verified.take()
    }

    pub fn install_failed(&mut self, message: &str) {
        self.status = message.into();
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
                Status::Version("Installed {version}", INSTALLED.into())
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
        let mode = self.mode;
        let portable = mode != Mode::Setup;
        self.automatic = last.is_some();
        self.status = if restore.is_some() {
            "Checked within 24 hours."
        } else {
            "Checking for updates…"
        }
        .into();
        self.start(move || {
            let next = if restore.is_some() {
                Release::restore(&source, &root, &check, portable)
            } else {
                Release::check(&source, &root, &check, portable)?
            };
            let copy = next
                .as_ref()
                .filter(|r| !mode.installs(r))
                .and_then(|r| r.verified_copy(&root).ok().flatten());
            Ok(Completed::Check(next, copy, restore.is_some()))
        });
        (self.busy() && restore.is_none()).then_some(now)
    }

    pub fn download_or_show(&mut self) {
        if self.busy() {
            return;
        }
        let Some(release) = self.available.clone().filter(|r| !self.mode.installs(r)) else {
            return;
        };
        let root = self.root.clone();
        if self.downloaded.take().is_some() {
            // A cached executable may have changed while the app was open.
            // Recheck before selecting it in Explorer. Never launch the file.
            self.status = "Verifying download…".into();
            self.start(move || {
                let path = release
                    .verified_copy(&root)?
                    .ok_or("EXE moved or removed. Download again.")?;
                reveal(&path)?;
                Ok(Completed::Download(path))
            });
        } else {
            self.status = "Downloading and verifying…".into();
            self.start(move || {
                release
                    .download(&root, Release::fetch)
                    .map(Completed::Download)
            });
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
                    "EXE verified. Install manually.".into()
                } else {
                    Status::Version("Version {version} available.", release.number.clone())
                };
                self.available = Some(release);
                self.downloaded = copy;
                text
            }
            Ok(Completed::Check(None, _, true)) => "Checked within 24 hours.".into(),
            Ok(Completed::Check(None, _, false)) => {
                Status::Version("Up to date · {version}", INSTALLED.into())
            }
            Ok(Completed::Download(path)) => {
                self.downloaded = Some(path);
                "EXE verified. Install manually.".into()
            }
            Ok(Completed::Install(package)) => {
                self.verified = Some(package);
                "Update verified. Restarting…".into()
            }
            Err(message) => message.into(),
        };
        true
    }
}
