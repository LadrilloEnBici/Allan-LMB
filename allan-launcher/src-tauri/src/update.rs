//! Explicit, isolated GitHub engine-update channel. No update from the old
//! Allan repo or from LMB upstream is accepted. The built-in LMB updater stays off.
use anyhow::{Context, Result, bail, ensure};
use reqwest::{blocking::{Client, Response}, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::{Cursor, Read}, path::Path, time::Duration};

const ARCHIVE: &str = "allan-lmb-engine-win64.zip";
const SUMS: &str = "SHA256SUMS.txt";
const MARKER: &str = "<!-- allan-lmb-engine-update: true -->";
const FEATURES_MARKER: &str = "<!-- allan-lmb-experimental-features: true -->";
pub(crate) const REPOSITORY: &str = "LadrilloEnBici/Allan-LMB";
const ENGINE_FILES: [&str; 2] = ["bin/larp.exe", "bin/larp-znver5.exe"];
const MAX_ZIP: u64 = 120 * 1024 * 1024;
const MAX_EXE: u64 = 80 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Channel { pub repository: String, pub installed: String }
impl Default for Channel { fn default() -> Self { Self { repository: REPOSITORY.into(), installed: env!("CARGO_PKG_VERSION").into() } } }

pub(crate) fn repository(raw: &str) -> Result<String> {
    let raw = raw.trim();
    if raw.is_empty() { return Ok(String::new()); }
    ensure!(raw.eq_ignore_ascii_case(REPOSITORY), "Only the official Allan-LMB update channel is supported");
    Ok(REPOSITORY.to_string())
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
    let v = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
    parts.next().is_none().then_some(v)
}

pub(crate) fn load_channel(root: &Path) -> Result<Channel> {
    let path = root.join("allan-lmb-channel.json");
    if !path.exists() { return Ok(Channel::default()); }
    let mut channel: Channel = serde_json::from_str(&fs::read_to_string(path)?)?;
    channel.repository = repository(&channel.repository)?;
    ensure!(version(&channel.installed).is_some(), "Invalid installed Allan-LMB version");
    Ok(channel)
}
pub(crate) fn save_channel(root: &Path, c: &Channel) -> Result<()> { super::write_text(&root.join("allan-lmb-channel.json"), &serde_json::to_string_pretty(c)?) }

#[derive(Debug, Deserialize)]
struct Asset { name: String, browser_download_url: String, size: u64, #[serde(default)] digest: Option<String> }
#[derive(Debug, Deserialize)]
struct Release { tag_name: String, body: Option<String>, draft: bool, prerelease: bool, assets: Vec<Asset> }
#[derive(Serialize)]
pub(crate) struct Info { pub enabled: bool, pub installed: String, pub available: bool, pub tag: Option<String>, pub notes: String, pub message: String }

fn asset_url(repo: &str, tag: &str, name: &str) -> String { format!("https://github.com/{repo}/releases/download/{tag}/{name}") }
fn matching_asset<'a>(release: &'a Release, repo: &str, name: &str, max: u64) -> Option<&'a Asset> {
    let mut matches = release.assets.iter().filter(|a| a.name == name && a.size > 0 && a.size <= max && a.browser_download_url == asset_url(repo, &release.tag_name, name));
    let first = matches.next()?; matches.next().is_none().then_some(first)
}
fn compatible(release: &Release, repo: &str, installed: &str) -> bool {
    !repo.is_empty() && !release.draft && !release.prerelease && release.body.as_deref().unwrap_or("").contains(MARKER)
        && version(&release.tag_name).zip(version(installed)).is_some_and(|(new, old)| new > old)
        && matching_asset(release, repo, ARCHIVE, MAX_ZIP).is_some()
        && matching_asset(release, repo, SUMS, 65536).is_some()
}

fn client() -> Result<Client> {
    Ok(Client::builder().user_agent("Allan-LMB/0.1 (manual update)").timeout(Duration::from_secs(120))
        .redirect(Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() < 5 && url.scheme() == "https" && url.host_str().is_some_and(|h| matches!(h, "github.com" | "api.github.com" | "release-assets.githubusercontent.com" | "objects.githubusercontent.com" | "github-releases.githubusercontent.com")) { attempt.follow() } else { attempt.error("Untrusted update redirect") }
        })).build()?)
}
fn read_limited(response: Response, max: u64) -> Result<Vec<u8>> {
    let response = response.error_for_status()?; ensure!(response.content_length().is_none_or(|n| n <= max), "Update response is too large");
    let mut data = Vec::new(); response.take(max + 1).read_to_end(&mut data)?; ensure!(data.len() as u64 <= max, "Update response is too large"); Ok(data)
}
fn latest(c: &Channel, http: &Client) -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", c.repository);
    let response = http.get(url).header("Accept", "application/vnd.github+json").send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND { return Ok(None); }
    let data = read_limited(response, 512 * 1024)?;
    Ok(Some(serde_json::from_slice(&data)?))
}

pub(crate) fn check(root: &Path) -> Result<Info> {
    let c = load_channel(root)?;
    if c.repository.is_empty() { return Ok(Info { enabled: false, installed: c.installed, available: false, tag: None, notes: String::new(), message: "No dedicated Allan-LMB repository configured. The original Allan and LMB update channels cannot overwrite this fork.".into() }); }
    let Some(release) = latest(&c, &client()?)? else { return Ok(Info { enabled:true, installed:c.installed, available:false, tag:None, notes:String::new(), message:"No stable Allan LMB release is available yet. Experimental builds are never offered by this updater.".into() }); };
    let available = compatible(&release, &c.repository, &c.installed);
    Ok(Info { enabled: true, installed: c.installed, tag: available.then_some(release.tag_name), notes: if available { release.body.unwrap_or_default().replace(MARKER, "") } else { String::new() }, available, message: if available { "Verified channel metadata. Download and checksum verification run only after you choose Install." } else { "No compatible newer engine release in this channel." }.into() })
}

fn checksum(text: &str, filename: &str) -> Option<String> {
    let mut found = text.lines().filter_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == filename && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_ascii_lowercase())
    });
    let first = found.next()?; found.next().is_none().then_some(first)
}

fn engine_payload(bytes: &[u8]) -> Result<[Vec<u8>; 2]> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut files: [Option<Vec<u8>>; 2] = [None, None];
    ensure!(zip.len() <= 3, "Unexpected archive entries");
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() && entry.name() == "bin/" { continue; }
        ensure!(entry.enclosed_name().is_some(), "Unsafe archive path");
        let id = ENGINE_FILES.iter().position(|p| *p == entry.name()).context("Unexpected update file; engine-only archive required")?;
        ensure!(files[id].is_none() && entry.size() > 0 && entry.size() <= MAX_EXE && !entry.is_dir(), "Invalid engine file");
        ensure!(!entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000), "Symlink not allowed");
        let mut data = Vec::new(); (&mut entry).take(MAX_EXE + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == entry.size() && data.len() as u64 <= MAX_EXE && data.starts_with(b"MZ"), "Invalid Windows executable in update");
        files[id] = Some(data);
    }
    let [a, b] = files; Ok([a.context("Missing universal engine")?, b.context("Missing Zen 5 engine")?])
}

// Same named mutex as the native LMB launch.ps1: an external LMB start and
// our replacement must not overlap. The OS also refuses locked executable moves.
#[cfg(windows)]
pub(crate) struct StartLock(*mut core::ffi::c_void);
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(attributes: *const core::ffi::c_void, owner: i32, name: *const u16) -> *mut core::ffi::c_void;
    fn WaitForSingleObject(handle: *mut core::ffi::c_void, milliseconds: u32) -> u32;
    fn ReleaseMutex(handle: *mut core::ffi::c_void) -> i32;
    fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
}
#[cfg(windows)]
impl StartLock {
    pub(crate) fn acquire() -> Result<Self> {
        let name: Vec<u16> = "Local\\larp-start\0".encode_utf16().collect();
        // SAFETY: null optional security descriptor, terminated mutex name.
        let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        ensure!(!h.is_null(), "Cannot open LMB start lock");
        // SAFETY: handle created above. WAIT_OBJECT_0 or WAIT_ABANDONED transfers ownership.
        let wait = unsafe { WaitForSingleObject(h, 0) };
        if !matches!(wait, 0 | 0x80) { unsafe { CloseHandle(h) }; bail!("LMB is running; close it before changing engine files, settings or saves.") }
        Ok(Self(h))
    }
}
#[cfg(windows)]
impl Drop for StartLock { fn drop(&mut self) { unsafe { ReleaseMutex(self.0); CloseHandle(self.0); } } }

fn replace_engines(root: &Path, payload: [Vec<u8>; 2], c: &Channel, supports_experiments: bool) -> Result<()> {
    ensure!(super::root_ready(root), "Invalid LMB package");
    let bin = root.join("bin");
    // Refuse junctions/symlinks and never touch settings/data/cache/runtimes.
    let canonical_root = root.canonicalize()?;
    ensure!(bin.canonicalize()? == canonical_root.join("bin"), "LMB bin must be inside package root");
    let tmp = tempfile::Builder::new().prefix(".allan-engine-").tempdir_in(&bin)?;
    let staged = [tmp.path().join("new-0.exe"), tmp.path().join("new-1.exe")];
    let backups = [tmp.path().join("old-0.exe"), tmp.path().join("old-1.exe")];
    let targets = ENGINE_FILES.map(|p| root.join(p));
    let manifest = bin.join("allan-lmb-features.json");
    let old_manifest = tmp.path().join("old-features.json");
    if manifest.exists() { ensure!(manifest.is_file() && manifest.canonicalize()? == canonical_root.join("bin/allan-lmb-features.json"), "Invalid experiment manifest"); }
    for i in 0..2 {
        ensure!(targets[i].is_file() && targets[i].canonicalize()? == canonical_root.join(ENGINE_FILES[i]), "Existing engine file is invalid or linked");
        fs::write(&staged[i], &payload[i])?;
    }
    let mut moved = [false; 2]; let mut installed = [false; 2];
    let mut manifest_moved = false; let mut manifest_installed = false;
    let result = (|| -> Result<()> {
        if manifest.exists() { fs::rename(&manifest,&old_manifest)?; manifest_moved = true; }
        for i in 0..2 { fs::rename(&targets[i], &backups[i])?; moved[i] = true; }
        for i in 0..2 { fs::rename(&staged[i], &targets[i])?; installed[i] = true; }
        if supports_experiments {
            let hashes = payload.each_ref().map(|p| format!("{:x}",Sha256::digest(p)));
            super::write_text(&manifest,&serde_json::to_string_pretty(&serde_json::json!({"schema":"allan-lmb-engine-v1","engine_sha256":hashes}))?)?;
            manifest_installed = true;
        }
        save_channel(root, c)?; Ok(())
    })();
    if let Err(err) = result {
        let mut restore = Vec::new();
        for i in 0..2 {
            if installed[i] && let Err(e) = fs::remove_file(&targets[i]) { restore.push(e.to_string()); }
            if moved[i] && let Err(e) = fs::rename(&backups[i], &targets[i]) { restore.push(e.to_string()); }
        }
        if manifest_installed && let Err(e) = fs::remove_file(&manifest) { restore.push(e.to_string()); }
        if manifest_moved && let Err(e) = fs::rename(&old_manifest,&manifest) { restore.push(e.to_string()); }
        if !restore.is_empty() { let retained = tmp.keep(); bail!("Update failed ({err}); rollback incomplete. Backups preserved at {}: {}", retained.display(), restore.join("; ")) }
        return Err(err.context("Update rolled back"));
    }
    Ok(())
}

pub(crate) fn install(root: &Path, tag: &str) -> Result<Channel> {
    let mut c = load_channel(root)?; ensure!(!c.repository.is_empty(), "No update channel configured");
    let http = client()?; let r = latest(&c, &http)?.context("No stable Allan LMB release is available")?;
    ensure!(tag == r.tag_name && compatible(&r, &c.repository, &c.installed), "Release changed or is incompatible; check again");
    let archive = matching_asset(&r, &c.repository, ARCHIVE, MAX_ZIP).unwrap();
    let sums = matching_asset(&r, &c.repository, SUMS, 65536).unwrap();
    let sum_text = String::from_utf8(read_limited(http.get(&sums.browser_download_url).send()?, 65536)?)?;
    let expected = checksum(&sum_text, ARCHIVE).context("No unique SHA-256 for engine ZIP")?;
    let bytes = read_limited(http.get(&archive.browser_download_url).send()?, MAX_ZIP)?;
    ensure!(bytes.len() as u64 == archive.size, "Incomplete engine archive");
    let actual = format!("{:x}", Sha256::digest(&bytes));
    ensure!(actual == expected, "Engine archive checksum mismatch");
    if let Some(digest) = &archive.digest { ensure!(digest == &format!("sha256:{actual}"), "GitHub asset digest mismatch"); }
    let payload = engine_payload(&bytes)?;
    #[cfg(windows)] let _start = StartLock::acquire()?;
    super::ensure_engine_closed()?;
    let supports_experiments = r.body.as_deref().unwrap_or("").contains(FEATURES_MARKER);
    let prefs = super::read_prefs(root);
    ensure!(!prefs.mandy_streaming && !prefs.compact_texture_heaps, "Turn off Mandy streaming and compact texture heaps before installing a stable engine.");
    ensure!(supports_experiments || (!prefs.virtual_rebar && !prefs.clarity), "Turn off both experimental switches before installing an engine that does not declare support for them.");
    c.installed = tag.trim_start_matches('v').to_string();
    replace_engines(root, payload, &c, supports_experiments)?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn release(repo: &str) -> Release { let tag = "v0.1.1"; Release { tag_name: tag.into(), body: Some(MARKER.into()), draft: false, prerelease: false, assets: [ARCHIVE, SUMS].into_iter().map(|name| Asset { name: name.into(), browser_download_url: asset_url(repo, tag, name), size: 100, digest: None }).collect() } }
    #[test] fn only_separate_explicit_channel() {
        assert!(repository("LadrilloEnBici/Allan").is_err()); assert!(repository("larp-more-better/larp-more-better").is_err()); assert!(repository("../x").is_err());
        let repo = REPOSITORY; assert_eq!(Channel::default().repository, repo); assert!(repository("user/Allan-LMB").is_err()); let mut r = release(repo); assert!(compatible(&r, repo, "0.1.0"));
        r.prerelease = true; assert!(!compatible(&r, repo, "0.1.0")); r.prerelease = false;
        r.body = None; assert!(!compatible(&r, repo, "0.1.0"));
    }
    #[test] fn checksum_is_exact_and_unambiguous() { let h = "a".repeat(64); assert_eq!(checksum(&format!("{h}  {ARCHIVE}"), ARCHIVE), Some(h.clone())); assert!(checksum(&format!("{h}  x-{ARCHIVE}"), ARCHIVE).is_none()); assert!(checksum(&format!("{h}  {ARCHIVE}\n{h}  {ARCHIVE}"), ARCHIVE).is_none()); }
    fn archive(names: &[&str]) -> Vec<u8> { let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new())); for name in names { zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap(); zip.write_all(b"MZtest").unwrap(); } zip.finish().unwrap().into_inner() }
    #[test] fn archive_accepts_only_two_engine_files() { assert!(engine_payload(&archive(&ENGINE_FILES)).is_ok()); assert!(engine_payload(&archive(&[ENGINE_FILES[0], "../options.ini"])).is_err()); assert!(engine_payload(&archive(&[ENGINE_FILES[0], "options.ini"])).is_err()); assert!(engine_payload(&archive(&[ENGINE_FILES[0]])).is_err()); }
    #[test] fn replacement_preserves_other_files_and_records_version() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("bin")).unwrap();
        for f in ENGINE_FILES { fs::write(root.join(f), b"MZold").unwrap(); }
        for f in ["bin/launch.ps1", "bin/runtime.dll", "options.ini", "game-dir.txt", "save.dat"] {
            fs::write(root.join(f), b"preserved").unwrap();
        }
        let c = Channel { repository: REPOSITORY.into(), installed: "0.1.1".into() };
        replace_engines(root, [b"MZnew0".to_vec(), b"MZnew1".to_vec()], &c, true).unwrap();
        assert!(super::super::verify_experimental_engine(root).is_ok());
        assert_eq!(fs::read(root.join(ENGINE_FILES[0])).unwrap(), b"MZnew0");
        assert_eq!(fs::read(root.join(ENGINE_FILES[1])).unwrap(), b"MZnew1");
        assert_eq!(load_channel(root).unwrap().installed, "0.1.1");
        for f in ["bin/launch.ps1", "bin/runtime.dll", "options.ini", "game-dir.txt", "save.dat"] {
            assert_eq!(fs::read(root.join(f)).unwrap(), b"preserved", "{f}");
        }
        // Simulate a failed metadata commit. Both previous engines must be restored.
        fs::remove_file(root.join("allan-lmb-channel.json")).unwrap();
        fs::create_dir(root.join("allan-lmb-channel.json")).unwrap();
        assert!(replace_engines(root, [b"MZbad0".to_vec(), b"MZbad1".to_vec()], &c, false).is_err());
        assert!(super::super::verify_experimental_engine(root).is_ok());
        assert_eq!(fs::read(root.join(ENGINE_FILES[0])).unwrap(), b"MZnew0");
        assert_eq!(fs::read(root.join(ENGINE_FILES[1])).unwrap(), b"MZnew1");
    }
}
