//! Bounded WinHTTP downloads shared by the desktop app and web setup.
//! Only pinned release downloads can follow a redirect, and only to GitHub's CDN.
use std::{
    ffi::c_void,
    io::Write,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::Networking::WinHttp::*;

pub(crate) const GITHUB_FEED: &str =
    "https://api.github.com/repos/knife8435/sidestep/releases/latest";
const RELEASES: &str = "https://github.com/knife8435/sidestep/releases";
pub(crate) const INSTALLED: &str = env!("SIDESTEP_VERSION");
pub(crate) const FILENAME: &str = "Sidestep-Portable-win-x64.exe";
pub(crate) const SETUP_FILENAME: &str = "Sidestep-Setup-win-x64.exe";
const LOCATION_LIMIT: usize = 8192;
pub(crate) const MANIFEST_LIMIT: usize = 64 * 1024;
pub(crate) const EXE_MIN: usize = 96;
pub(crate) const EXE_LIMIT: usize = 64 * 1024 * 1024;
pub(crate) const NO_RELEASE: &str = "No published release yet.";
pub(crate) const UNREACHABLE: &str = "Update service unavailable. Try again later.";
pub(crate) const SAVE_FAILED: &str = "Could not save EXE. Check the data folder.";
type Outcome<T> = Result<T, &'static str>;

/// A format check for this x64 build, independent of the required size
/// and SHA-256 verification. Never load or run a download to inspect it.
pub(crate) fn windows_x64_exe(bytes: &[u8]) -> bool {
    if bytes.len() < EXE_MIN || !bytes.starts_with(b"MZ") {
        return false;
    }
    let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    let Some(pe) = bytes.get(offset..) else {
        return false;
    };
    if offset < 64 || pe.len() < 26 || !pe.starts_with(b"PE\0\0\x64\x86") {
        return false;
    }
    let flags = u16::from_le_bytes([pe[22], pe[23]]);
    // IMAGE_FILE_EXECUTABLE_IMAGE, not IMAGE_FILE_DLL, and PE32+.
    flags & 0x2002 == 0x0002 && pe[24..26] == [0x0b, 0x02]
}

#[cfg(test)]
pub(crate) fn exe_fixture() -> Vec<u8> {
    // Same inert header as the loopback mock. No sections or program.
    let mut bytes = vec![0; EXE_MIN];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60] = 64;
    bytes[64..70].copy_from_slice(b"PE\0\0\x64\x86");
    bytes[86] = 2;
    bytes[88..90].copy_from_slice(&[0x0b, 0x02]);
    bytes
}

#[derive(Debug, Clone)]
pub(crate) struct Endpoint {
    pub(crate) secure: bool,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) path: String,
}

impl Endpoint {
    pub(crate) fn parse(url: &str) -> Option<Self> {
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

    pub(crate) fn github_feed(&self) -> bool {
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

    /// A direct GET. Redirects are always rejected for manifests, custom
    /// downloads and the second hop of a GitHub release transfer.
    pub(crate) fn get(&self, limit: usize, out: &mut impl Write) -> Outcome<()> {
        self.get_once(limit, out, false).map(|_| ())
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

pub(crate) fn version(s: &str) -> Option<[u16; 4]> {
    let mut parts = s.split('.');
    let mut number = [0; 4];
    for (i, octet) in number.iter_mut().enumerate() {
        let v = match parts.next() {
            Some(v) => v,
            None if i == 3 => break,
            None => return None,
        };
        if (v.len() > 1 && v.starts_with('0')) || !v.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *octet = v.parse().ok()?;
    }
    parts.next().is_none().then_some(number)
}

pub(crate) fn github_asset(number: &str, filename: &str) -> String {
    format!("{RELEASES}/download/v{number}/{filename}")
}

/// Download the pinned, version-specific portable asset, never "latest".
/// Callers must check the exact byte count and SHA-256 before using it.
pub(crate) fn fetch_release_exe(
    number: &str,
    size: usize,
    writer: &mut impl Write,
) -> Result<(), &'static str> {
    fetch_release_asset(number, FILENAME, size, writer)
}

pub(crate) fn fetch_release_asset(
    number: &str,
    filename: &str,
    size: usize,
    writer: &mut impl Write,
) -> Result<(), &'static str> {
    if !matches!(filename, FILENAME | SETUP_FILENAME)
        || version(number).is_none()
        || !(EXE_MIN..=EXE_LIMIT).contains(&size)
    {
        return Err("Invalid release version, asset or EXE size.");
    }
    let asset = Endpoint::parse(&github_asset(number, filename)).ok_or(UNREACHABLE)?;
    if let Some(cdn) = asset.get_once(size, writer, true)? {
        cdn.get(size, writer)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_or_truncated_exe_headers() {
        let sample = exe_fixture();
        assert!(windows_x64_exe(&sample));
        for end in 0..EXE_MIN {
            assert!(!windows_x64_exe(&sample[..end]));
        }
        for (offset, value) in [
            (0, 0),
            (60, 8),
            (63, 255),
            (64, 0),
            (68, 0x4c),
            (86, 0),
            (87, 0x20),
            (89, 1),
        ] {
            let mut changed = sample.clone();
            changed[offset] = value;
            assert!(!windows_x64_exe(&changed), "changed offset {offset}");
        }
    }

    #[test]
    fn github_redirect_policy() {
        let source = Endpoint::parse(GITHUB_FEED).unwrap();
        let asset = Endpoint::parse(&github_asset("1.0.0", FILENAME)).unwrap();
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
    fn pinned_release_url_and_input_limits() {
        assert_eq!(github_asset("1.0.0", FILENAME), "https://github.com/knife8435/sidestep/releases/download/v1.0.0/Sidestep-Portable-win-x64.exe");
        assert_eq!(github_asset("1.0.0", SETUP_FILENAME), "https://github.com/knife8435/sidestep/releases/download/v1.0.0/Sidestep-Setup-win-x64.exe");
        // Fail before opening any connection for a bad build-time pin.
        let mut bytes = Vec::new();
        for invalid in ["", "../Sidestep.exe", "Other.exe", "Sidestep.zip"] {
            assert!(fetch_release_asset("1.0.0", invalid, 100, &mut bytes).is_err());
        }
        for invalid in [
            "",
            "1.0",
            "v1.0.0",
            "01.0.0",
            "1.0.1-rc.1",
            "1.0.0/extra",
            "1.0.0?x",
            "1.0.1.",
            "1.0.1.01",
            "1.0.1.65536",
            "1.0.0.0.1",
            "65536.0.0",
        ] {
            assert!(fetch_release_exe(invalid, 100, &mut bytes).is_err());
        }
        assert_eq!(version("1.0.2"), Some([1, 0, 2, 0]));
        assert_eq!(version("1.0.2.1"), Some([1, 0, 2, 1]));
        assert!(version("1.0.2.1").unwrap() > version("1.0.2").unwrap());
        assert!(version("1.0.2.10").unwrap() > version("1.0.2.9").unwrap());
        assert!(version("1.0.3").unwrap() > version("1.0.2.10").unwrap());
        for invalid in [0, EXE_MIN - 1, EXE_LIMIT + 1, usize::MAX] {
            assert!(fetch_release_exe("1.0.0", invalid, &mut bytes).is_err());
        }
        assert!(bytes.is_empty());
    }
}
