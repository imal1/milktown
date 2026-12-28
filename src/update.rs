//! Online release checker, SHA-256 verifier, and atomic macOS bundle updater.
use serde_json::Value;
use std::{
    env, fmt,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_RELEASE_API: &str = "https://api.github.com/repos/imal1/milktown/releases/latest";
pub const ASSET_NAME: &str = "Milktown-arm64.zip";
pub const CHECKSUMS_NAME: &str = "SHA256SUMS.txt";
pub const BUNDLE_ID: &str = "io.milktown.editor";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches(['v', 'V']);
        let s = s.split('+').next().unwrap_or(s);
        if s.contains('-') {
            return None;
        }
        let mut parts = s.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    match (Version::parse(remote), Version::parse(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn release_api_url() -> String {
    env::var("MILKTOWN_UPDATE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_API.to_owned())
}

pub fn user_agent() -> String {
    format!("Milktown/{CURRENT_VERSION}")
}

pub fn https_only(url: &str) -> bool {
    if env::var("MILKTOWN_UPDATE_URL")
        .ok()
        .is_none_or(|s| s.trim().is_empty())
    {
        return true;
    }
    !is_loopback_http(url)
}

fn is_loopback_http(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    authority == "127.0.0.1"
        || authority.starts_with("127.0.0.1:")
        || authority == "localhost"
        || authority.starts_with("localhost:")
        || authority == "[::1]"
        || authority.starts_with("[::1]:")
}

pub fn url_allowed(url: &str, require_https: bool) -> bool {
    let lower = url.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://") {
        let authority = rest.split('/').next().unwrap_or("");
        return !authority.is_empty() && !authority.contains('@');
    }
    !require_https && is_loopback_http(url)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: Version,
    pub title: String,
    pub summary: String,
    pub html_url: String,
    pub asset_url: String,
    pub asset_sha256: Option<String>,
    pub checksums_url: Option<String>,
    pub asset_size: u64,
}

fn valid_hex64(s: &str) -> Option<String> {
    let trimmed = s.trim();
    (trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| trimmed.to_ascii_lowercase())
}

fn summarize_notes(body: &str) -> String {
    let mut kept = Vec::new();
    for raw in body.lines() {
        let line = raw
            .trim()
            .trim_start_matches('#')
            .trim_start_matches(['-', '*', '•'])
            .trim();
        if line.is_empty()
            || line.starts_with("**[")
            || line.starts_with("![")
            || line.starts_with("---")
        {
            continue;
        }
        let clean: String = line.chars().filter(|&c| c != '*' && c != '`').collect();
        let clean = clean.trim();
        if !clean.is_empty() {
            kept.push(clean.to_owned());
            if kept.len() == 2 {
                break;
            }
        }
    }
    kept.join("\n")
}

pub fn parse_release(json_text: &str, require_https: bool) -> Result<ReleaseInfo, String> {
    let data: Value =
        serde_json::from_str(json_text).map_err(|e| format!("Invalid release JSON: {e}"))?;
    if data["draft"].as_bool() == Some(true) || data["prerelease"].as_bool() == Some(true) {
        return Err("Latest release is draft or prerelease".into());
    }
    let tag = data["tag_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Missing tag_name in release".to_owned())?
        .trim()
        .to_owned();
    let version =
        Version::parse(&tag).ok_or_else(|| format!("Unsupported release version: {tag}"))?;
    let title = data["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&tag)
        .trim()
        .to_owned();
    let html_url = data["html_url"]
        .as_str()
        .filter(|u| url_allowed(u, require_https))
        .unwrap_or("https://github.com/imal1/milktown/releases/latest")
        .to_owned();
    let summary = summarize_notes(data["body"].as_str().unwrap_or(""));
    let assets = data["assets"]
        .as_array()
        .ok_or_else(|| "Release has no assets".to_owned())?;
    let mut asset_url = None;
    let mut asset_sha256 = None;
    let mut asset_size = 0;
    let mut checksums_url = None;
    for asset in assets {
        let Some(name) = asset["name"].as_str() else {
            continue;
        };
        let Some(url) = asset["browser_download_url"].as_str() else {
            continue;
        };
        if !url_allowed(url, require_https) {
            continue;
        }
        if name == ASSET_NAME {
            asset_url = Some(url.to_owned());
            asset_size = asset["size"].as_u64().unwrap_or(0);
            if let Some(digest) = asset["digest"].as_str() {
                asset_sha256 = digest
                    .strip_prefix("sha256:")
                    .or(Some(digest))
                    .and_then(valid_hex64);
            }
        } else if name == CHECKSUMS_NAME {
            checksums_url = Some(url.to_owned());
        }
    }
    let asset_url = asset_url.ok_or_else(|| format!("Release missing {ASSET_NAME}"))?;
    Ok(ReleaseInfo {
        tag,
        version,
        title,
        summary,
        html_url,
        asset_url,
        asset_sha256,
        checksums_url,
        asset_size,
    })
}

pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next().and_then(valid_hex64) else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let clean = name.trim_start_matches('*');
        if clean == filename || clean.ends_with(&format!("/{filename}")) {
            return Some(hash);
        }
    }
    None
}

// Pure-Rust FIPS 180-4 SHA-256 for verifying downloaded archives without extra crates.
struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    len: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            block: [0; 64],
            len: 0,
            total: 0,
        }
    }
    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for (i, &chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    fn update(&mut self, mut input: &[u8]) {
        self.total = self.total.wrapping_add(input.len() as u64);
        if self.len > 0 {
            let take = (64 - self.len).min(input.len());
            self.block[self.len..self.len + take].copy_from_slice(&input[..take]);
            self.len += take;
            input = &input[take..];
            if self.len == 64 {
                Self::compress(&mut self.state, &self.block);
                self.len = 0;
            }
        }
        while input.len() >= 64 {
            let mut chunk = [0u8; 64];
            chunk.copy_from_slice(&input[..64]);
            Self::compress(&mut self.state, &chunk);
            input = &input[64..];
        }
        if !input.is_empty() {
            self.block[..input.len()].copy_from_slice(input);
            self.len = input.len();
        }
    }
    fn finish(mut self) -> String {
        let bits = self.total.wrapping_mul(8);
        self.block[self.len] = 0x80;
        self.len += 1;
        if self.len > 56 {
            self.block[self.len..64].fill(0);
            Self::compress(&mut self.state, &self.block);
            self.len = 0;
        }
        self.block[self.len..56].fill(0);
        self.block[56..64].copy_from_slice(&bits.to_be_bytes());
        Self::compress(&mut self.state, &self.block);
        let mut out = String::with_capacity(64);
        for word in self.state {
            use fmt::Write;
            let _ = write!(out, "{word:08x}");
        }
        out
    }
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finish()
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish())
}

#[derive(Clone, Debug)]
pub struct PreparedUpdate {
    pub version: String,
    pub stage_dir: PathBuf,
    pub staged_app: PathBuf,
    pub target_app: PathBuf,
}

impl PreparedUpdate {
    pub fn cleanup(&self) {
        let _ = fs::remove_dir_all(&self.stage_dir);
    }
}

pub fn create_stage_dir() -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = env::temp_dir().join(format!("milktown-update-{pid}-{seq}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn current_app_bundle() -> Option<PathBuf> {
    if env::var("MILKTOWN_UPDATE_URL")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
        && let Ok(target) = env::var("MILKTOWN_UPDATE_TARGET")
        && !target.trim().is_empty()
    {
        return Some(PathBuf::from(target));
    }
    let exe = env::current_exe().ok()?;
    let macos = exe.parent()?;
    if macos.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let bundle = contents.parent()?;
    (bundle.extension().and_then(|e| e.to_str()) == Some("app")).then(|| bundle.to_path_buf())
}

pub fn target_writable(target_app: &Path) -> bool {
    let Some(parent) = target_app.parent() else {
        return false;
    };
    let probe = parent.join(format!(".milktown-write-probe-{}", std::process::id()));
    match File::create_new(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn check_no_symlinks(dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Failed reading update bundle: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed reading update entry: {e}"))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("Failed inspecting update entry: {e}"))?;
        if meta.file_type().is_symlink() {
            return Err("Update bundle contains an unexpected symbolic link".into());
        }
        if meta.is_dir() {
            check_no_symlinks(&path)?;
        }
    }
    Ok(())
}

fn verify_bundle_plist(plist: &Path) -> Result<(), String> {
    let output = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(plist)
        .output()
        .map_err(|e| format!("Could not read update Info.plist: {e}"))?;
    if !output.status.success() {
        return Err("Invalid Info.plist in update bundle".into());
    }
    let info: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Malformed Info.plist JSON: {e}"))?;
    if info["CFBundleIdentifier"].as_str() != Some(BUNDLE_ID)
        || info["CFBundleExecutable"].as_str() != Some("milktown")
    {
        return Err("Update bundle identity mismatch".into());
    }
    Ok(())
}

pub fn prepare_install(
    stage_dir: PathBuf,
    zip_path: &Path,
    expected_sha256: &str,
    version: &str,
    target_app: PathBuf,
) -> Result<PreparedUpdate, String> {
    let expected = valid_hex64(expected_sha256)
        .ok_or_else(|| "Missing SHA-256 checksum for update".to_owned())?;
    let actual =
        sha256_file(zip_path).map_err(|e| format!("Failed hashing downloaded update: {e}"))?;
    if actual != expected {
        return Err("Downloaded archive failed SHA-256 verification".into());
    }
    let unpack = stage_dir.join("unpacked");
    fs::create_dir_all(&unpack).map_err(|e| format!("Could not create unpack directory: {e}"))?;
    let status = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(zip_path)
        .arg(&unpack)
        .status()
        .map_err(|e| format!("Failed to unpack update archive: {e}"))?;
    if !status.success() {
        return Err("Update archive extraction failed".into());
    }
    let staged_app = unpack.join("Milktown.app");
    let meta = fs::symlink_metadata(&staged_app)
        .map_err(|_| "Update archive does not contain Milktown.app".to_owned())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("Invalid Milktown.app entry in update archive".into());
    }
    check_no_symlinks(&staged_app)?;
    verify_bundle_plist(&staged_app.join("Contents/Info.plist"))?;
    let exe = staged_app.join("Contents/MacOS/milktown");
    let exe_meta =
        fs::symlink_metadata(&exe).map_err(|_| "Update bundle missing executable".to_owned())?;
    if !exe_meta.is_file() || exe_meta.permissions().mode() & 0o111 == 0 {
        return Err("Update bundle executable is not runnable".into());
    }
    let verify = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&staged_app)
        .output()
        .map_err(|e| format!("Failed verifying update signature: {e}"))?;
    if !verify.status.success() {
        return Err("Update bundle failed code signature verification".into());
    }
    if !target_writable(&target_app) {
        return Err(format!(
            "No write permission to replace {}",
            target_app.display()
        ));
    }
    Ok(PreparedUpdate {
        version: version.to_owned(),
        stage_dir,
        staged_app,
        target_app,
    })
}

const SWAP_SCRIPT: &str = r#"
pid="$1"
staged="$2"
target="$3"
stage="$4"
relaunch="$5"
i=0
while [ "$i" -lt 100 ] && kill -0 "$pid" 2>/dev/null; do
  sleep 0.1
  i=$((i + 1))
done
backup="${target}.old.$$"
if [ -e "$target" ]; then
  mv "$target" "$backup" || exit 1
fi
if mv "$staged" "$target"; then
  rm -rf "$backup" "$stage"
  if [ "$relaunch" = "1" ]; then
    open -n "$target"
  fi
else
  rm -rf "$target"
  if [ -e "$backup" ]; then
    mv "$backup" "$target"
  fi
  exit 1
fi
"#;

pub fn spawn_apply_for_pid(
    update: &PreparedUpdate,
    wait_pid: u32,
    relaunch: bool,
) -> io::Result<std::process::Child> {
    Command::new("/bin/sh")
        .arg("-c")
        .arg(SWAP_SCRIPT)
        .arg("_")
        .arg(wait_pid.to_string())
        .arg(&update.staged_app)
        .arg(&update.target_app)
        .arg(&update.stage_dir)
        .arg(if relaunch { "1" } else { "0" })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

pub fn spawn_apply_and_relaunch(update: &PreparedUpdate, relaunch: bool) -> io::Result<()> {
    spawn_apply_for_pid(update, std::process::id(), relaunch).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parse_and_compare() {
        assert_eq!(
            Version::parse("v2.1.0"),
            Some(Version {
                major: 2,
                minor: 1,
                patch: 0
            })
        );
        assert_eq!(Version::parse("2.0.1+build7"), Version::parse("2.0.1"));
        assert_eq!(Version::parse("v2.1.0-beta.1"), None);
        assert_eq!(Version::parse("v2.1"), None);
        assert!(is_newer("v2.1.0", "2.0.1"));
        assert!(is_newer("v2.0.2", "2.0.1"));
        assert!(!is_newer("v2.0.1", "2.0.1"));
        assert!(!is_newer("v2.0.0", "2.0.1"));
        assert!(!is_newer("v2.2.0-rc.1", "2.0.1"));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn release_json_and_checksums_parsing() {
        let digest = "603c71469a416f270ccdcf0270d0677749b0e9a2f7b47e1410170aade65d8aea";
        let payload = format!(
            r#"{{
              "tag_name": "v2.1.0",
              "name": "Milktown (v2.1.0)",
              "draft": false,
              "prerelease": false,
              "html_url": "https://github.com/imal1/milktown/releases/tag/v2.1.0",
              "body": "**[Download](https://example.com)**\n\n### Changes\n- Added online auto-update\n- Fixed layout jumps\n",
              "assets": [
                {{
                  "name": "Milktown-arm64.zip",
                  "size": 7485713,
                  "digest": "sha256:{digest}",
                  "browser_download_url": "https://github.com/imal1/milktown/releases/download/v2.1.0/Milktown-arm64.zip"
                }},
                {{
                  "name": "SHA256SUMS.txt",
                  "size": 257,
                  "browser_download_url": "https://github.com/imal1/milktown/releases/download/v2.1.0/SHA256SUMS.txt"
                }}
              ]
            }}"#
        );
        let info = parse_release(&payload, true).unwrap();
        assert_eq!(info.tag, "v2.1.0");
        assert_eq!(info.asset_sha256.as_deref(), Some(digest));
        assert!(info.checksums_url.is_some());
        assert!(info.summary.contains("Changes"));

        let sums = format!(
            "{digest}  Milktown-arm64.zip\n540bebe3933f66f4b2551ea87f4e252e48decb18f92e1cbe5d147ce2284d824d  Milktown-source.zip\n"
        );
        assert_eq!(parse_sha256sums(&sums, ASSET_NAME).as_deref(), Some(digest));
        assert!(!url_allowed("http://example.com/a.zip", true));
        assert!(!url_allowed("https://user:pass@github.com/a.zip", true));
        assert!(url_allowed("http://127.0.0.1:8080/a.zip", false));
    }

    #[test]
    fn prepare_install_rejects_bad_checksum() {
        let dir = create_stage_dir().unwrap();
        let zip = dir.join("Milktown-arm64.zip");
        fs::write(&zip, b"not a zip").unwrap();
        let err = prepare_install(
            dir.clone(),
            &zip,
            "0000000000000000000000000000000000000000000000000000000000000000",
            "v2.1.0",
            dir.join("Milktown.app"),
        )
        .unwrap_err();
        assert!(err.contains("SHA-256"), "{err}");
        let _ = fs::remove_dir_all(dir);
    }

    fn make_signed_test_bundle(parent: &Path, bundle_id: &str, version: &str) -> PathBuf {
        let app = parent.join("Milktown.app");
        let macos = app.join("Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{bundle_id}</string>
<key>CFBundleExecutable</key><string>milktown</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
</dict></plist>"#
        );
        fs::write(app.join("Contents/Info.plist"), plist).unwrap();
        let exe = macos.join("milktown");
        fs::copy("/usr/bin/true", &exe).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let status = Command::new("/usr/bin/codesign")
            .args(["--sign", "-", "--timestamp=none", "--force"])
            .arg(&app)
            .status()
            .unwrap();
        assert!(status.success(), "codesign test bundle failed");
        app
    }

    #[test]
    fn prepare_and_atomic_swap_replace_target_and_clean_stage() {
        let root = create_stage_dir().unwrap();
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let built = make_signed_test_bundle(&src_dir, BUNDLE_ID, "9.9.9");
        let zip = root.join(ASSET_NAME);
        let status = Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&built)
            .arg(&zip)
            .status()
            .unwrap();
        assert!(status.success());
        let expected = sha256_file(&zip).unwrap();

        let install_dir = root.join("install");
        fs::create_dir_all(&install_dir).unwrap();
        let target = make_signed_test_bundle(&install_dir, BUNDLE_ID, "2.0.1");
        assert!(
            fs::read_to_string(target.join("Contents/Info.plist"))
                .unwrap()
                .contains("2.0.1")
        );

        let stage = create_stage_dir().unwrap();
        let prepared =
            prepare_install(stage.clone(), &zip, &expected, "v9.9.9", target.clone()).unwrap();
        let mut quick = Command::new("/usr/bin/true").spawn().unwrap();
        let wait_pid = quick.id();
        let _ = quick.wait();
        let mut swapper = spawn_apply_for_pid(&prepared, wait_pid, false).unwrap();
        assert!(swapper.wait().unwrap().success());

        assert!(
            fs::read_to_string(target.join("Contents/Info.plist"))
                .unwrap()
                .contains("9.9.9")
        );
        assert!(!stage.exists(), "stage dir should be cleaned after swap");
        let leftovers: Vec<_> = fs::read_dir(&install_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(leftovers, vec!["Milktown.app"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn prepare_install_rejects_wrong_bundle_id() {
        let root = create_stage_dir().unwrap();
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let built = make_signed_test_bundle(&src_dir, "com.example.other", "9.9.9");
        let zip = root.join(ASSET_NAME);
        assert!(
            Command::new("/usr/bin/ditto")
                .args(["-c", "-k", "--keepParent"])
                .arg(&built)
                .arg(&zip)
                .status()
                .unwrap()
                .success()
        );
        let expected = sha256_file(&zip).unwrap();
        let stage = create_stage_dir().unwrap();
        let err = prepare_install(
            stage.clone(),
            &zip,
            &expected,
            "v9.9.9",
            root.join("Milktown.app"),
        )
        .unwrap_err();
        assert!(err.contains("identity mismatch"), "{err}");
        let _ = fs::remove_dir_all(stage);
        let _ = fs::remove_dir_all(root);
    }
}
