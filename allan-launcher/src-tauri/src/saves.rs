use anyhow::{Context, Result, ensure, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX_FILES: usize = 4096;
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
const USER: &str = "0009000000000001";
const PROFILES: [&str; 3] = ["default", "profile-2", "profile-3"];
type Files = BTreeMap<String, Vec<u8>>;

pub fn title_id(root: &Path) -> Result<String> {
    let game = PathBuf::from(super::read_game(root));
    ensure!(game.is_absolute(), "Select a game folder first");
    let path = game.join("MicrosoftGame.config");
    let xml = fs::read_to_string(&path).context("Select a game with MicrosoftGame.config first")?;
    let mut reader = quick_xml::Reader::from_str(&xml);
    reader.config_mut().trim_text(true);
    let mut title = None;
    loop {
        match reader.read_event()? {
            quick_xml::events::Event::Start(e) if e.name().as_ref() == "TitleId" => {
                let s = reader.read_text(e.name())?.trim().to_ascii_uppercase();
                ensure!(valid_hex(&s, 8) && s != "00000000", "Invalid game title ID");
                ensure!(title.replace(s).is_none(), "Multiple title IDs in the manifest");
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    title.context("No usable title ID in MicrosoftGame.config")
}
fn valid_hex(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit()) }
fn plain(m: &fs::Metadata) -> bool {
    if m.file_type().is_symlink() { return false }
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; if m.file_attributes() & 0x400 != 0 { return false } }
    true
}
pub fn child_dir(parent: &Path, name: &str, create: bool) -> Result<PathBuf> {
    let p = parent.join(name);
    match fs::symlink_metadata(&p) {
        Ok(m) => ensure!(plain(&m) && m.is_dir(), "Unsafe directory: {}", p.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => { if create { fs::create_dir(&p)?; } }
        Err(e) => return Err(e.into()),
    }
    Ok(p)
}
pub fn title_dir(root: &Path, create: bool) -> Result<PathBuf> {
    let id = title_id(root)?;
    let root = root.canonicalize()?;
    let data = child_dir(&root, "data", create)?;
    child_dir(&data, &id, create)
}
fn check_name(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    !s.is_empty() && s.is_ascii() && s != "." && s != ".." && !s.ends_with([' ', '.'])
        && s.len() <= 128 && !s.chars().any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        && !["CON","PRN","AUX","NUL","CONIN$","CONOUT$"].contains(&stem.as_str())
        && !((stem.starts_with("COM") || stem.starts_with("LPT")) && stem[3..].chars().count() == 1 && "123456789¹²³".contains(&stem[3..]))
}
fn validate_path(path: &str) -> Result<()> {
    let a: Vec<_> = path.split('/').collect();
    ensure!(path.len() <= 512 && (4..=12).contains(&a.len()) && a.iter().all(|s| check_name(s)), "Unsafe save file path");
    ensure!(valid_hex(a[0], 16), "Invalid save user");
    let g: Vec<_> = a[1].split('-').collect();
    ensure!(g.len() == 5 && g.iter().zip([8,4,4,4,12]).all(|(s,n)| valid_hex(s,n)), "Invalid save service ID");
    Ok(())
}
fn container(p: &str) -> &str { p.split('/').nth(2).unwrap_or("") }
fn base(c: &str) -> &str { c.split('~').next().unwrap_or("") }
fn slot(c: &str) -> bool { let b = base(c).as_bytes(); b.len() == 8 && b[..4].eq_ignore_ascii_case(b"SARC") && b[4..].iter().all(|b| b.is_ascii_digit()) }
fn id(p: &str) -> String { p.split('/').take(3).collect::<Vec<_>>().join("/") }
fn logical(p: &str) -> String { format!("{}/{}", p.split('/').nth(1).unwrap_or(""), base(container(p))).to_ascii_lowercase() }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }
fn bytes(f: &Files) -> u64 { f.values().map(|v| v.len() as u64).sum() }
fn validate_files(f: &Files) -> Result<()> {
    ensure!(!f.is_empty() && f.len() <= MAX_FILES && bytes(f) <= MAX_BYTES, "Empty save set or too many files/bytes");
    let mut seen = BTreeSet::new(); let mut users = BTreeSet::new(); let mut dirs = BTreeMap::new(); let mut containers = BTreeMap::new();
    for p in f.keys() {
        validate_path(p)?;
        ensure!(seen.insert(p.to_ascii_lowercase()), "Duplicate case-insensitive file path");
        let parts: Vec<_> = p.split('/').collect();
        users.insert(parts[0].to_ascii_lowercase());
        for n in 1..parts.len() {
            let d = parts[..n].join("/");
            if let Some(prev) = dirs.insert(d.to_ascii_lowercase(), d.clone()) { ensure!(prev == d, "Ambiguous directory casing"); }
        }
        if let Some(prev) = containers.insert(logical(p), id(p)) { ensure!(prev == id(p), "Duplicate logical save container"); }
    }
    ensure!(users.len() == 1, "Only single-user saves are supported");
    ensure!(!seen.iter().any(|p| dirs.contains_key(p)), "File/directory conflict");
    Ok(())
}
fn collect(dir: &Path) -> Result<Files> {
    fn walk(base: &Path, dir: &Path, out: &mut Files, total: &mut u64, depth: usize) -> Result<()> {
        ensure!(depth <= 12, "Save tree too deep");
        let m = fs::symlink_metadata(dir)?;
        ensure!(plain(&m) && m.is_dir(), "Unsafe save directory");
        for e in fs::read_dir(dir)? {
            let p = e?.path(); let m = fs::symlink_metadata(&p)?;
            ensure!(plain(&m), "Save tree contains a link or reparse point");
            if m.is_dir() { walk(base, &p, out, total, depth+1)?; }
            else {
                ensure!(m.is_file() && out.len() < MAX_FILES && m.len() <= MAX_BYTES - *total, "Save limit exceeded");
                let key = p.strip_prefix(base)?.to_str().context("Non-Unicode save name")?.replace('\\', "/");
                validate_path(&key)?;
                let mut data = Vec::new();
                fs::File::open(&p)?.take(MAX_BYTES - *total + 1).read_to_end(&mut data)?;
                *total += data.len() as u64; ensure!(*total <= MAX_BYTES, "Save size limit exceeded");
                out.insert(key, data);
            }
        }
        Ok(())
    }
    let mut out = Files::new();
    if dir.try_exists()? { walk(dir, dir, &mut out, &mut 0, 0)?; }
    if !out.is_empty() { validate_files(&out)?; }
    Ok(out)
}
fn current(root: &Path) -> Result<Files> { collect(&child_dir(&title_dir(root, false)?, "saves", false)?) }

// Copy the active title's validated saves and native settings into an empty update folder.
// The original installation and snapshots remain unchanged; do not copy caches or account storage.
pub(crate) fn copy_update_saves(root: &Path, new_root: &Path) -> Result<()> {
    if title_id(root).is_err() { return Ok(()); }
    let source = title_dir(root,false)?; let files = current(root)?;
    let settings = source.join("settings.ini");
    if files.is_empty() && !settings.try_exists()? { return Ok(()); }
    let target=title_dir(new_root,true)?;
    if !files.is_empty() {
        let dir=child_dir(&target,"saves",true)?;
        for (p,b) in files { let f=dir.join(p); fs::create_dir_all(f.parent().unwrap())?; let mut out=fs::OpenOptions::new().write(true).create_new(true).open(f)?; out.write_all(&b)?; }
    }
    if settings.try_exists()? { let m=fs::symlink_metadata(&settings)?; ensure!(plain(&m) && m.is_file() && m.len() <= 4*1024*1024, "Unsafe native settings file"); fs::copy(settings,target.join("settings.ini"))?; }
    Ok(())
}
#[derive(Serialize)]
pub struct Slot { id: String, name: String, files: usize, version: u32 }
fn slots(f: &Files) -> Vec<Slot> {
    let mut rows = BTreeMap::new();
    for p in f.keys().filter(|p| slot(container(p))) {
        let key = id(p);
        let row = rows.entry(key.clone()).or_insert(Slot { id: key, name: base(container(p)).into(), files: 0, version: 0 });
        row.files += 1;
        if let Some(v) = p.split('/').nth(3).and_then(|s| s.strip_prefix('v')).and_then(|v| v.parse::<u32>().ok()) { row.version = row.version.max(v); }
    }
    rows.into_values().collect()
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record { path: String, size_bytes: u64, sha256: String }
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest { schema: String, allan_version: String, title_id: String, profile: String, exported_at_unix: u64, #[serde(default)] note: Option<String>, file_count: usize, total_bytes: u64, files: Vec<Record> }
fn hash(b: &[u8]) -> String { format!("{:x}", Sha256::digest(b)) }
fn archive_write(path: &Path, title: &str, profile: &str, f: &Files) -> Result<()> {
    validate_files(f)?;
    ensure!(path.extension().is_some_and(|e| e.eq_ignore_ascii_case("allansave")), "Use the .allansave extension");
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Missing export folder")?)?;
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut z = ZipWriter::new(tmp.as_file_mut());
    let mut records = Vec::new();
    for (p, b) in f {
        z.start_file(format!("files/{p}"), opts)?; z.write_all(b)?;
        records.push(Record { path: p.clone(), size_bytes: b.len() as u64, sha256: hash(b) });
    }
    let m = Manifest { schema: "allan-save-v1".into(), allan_version: env!("CARGO_PKG_VERSION").into(), title_id: title.into(), profile: profile.into(), exported_at_unix: now(), note: Some("Allan LMB".into()), file_count: records.len(), total_bytes: bytes(f), files: records };
    z.start_file("allan-save.json", opts)?; z.write_all(&serde_json::to_vec_pretty(&m)?)?; z.finish()?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path).map_err(|e| e.error).context("Archive already exists or could not be written")?;
    Ok(())
}
fn archive_read(path: &Path, title: &str) -> Result<(Manifest, Files)> {
    let m = fs::symlink_metadata(path)?;
    ensure!(plain(&m) && m.is_file() && m.len() <= MAX_BYTES + MAX_MANIFEST + 8*1024*1024, "Invalid or oversized archive");
    let mut z = ZipArchive::new(fs::File::open(path)?)?;
    ensure!(z.len() <= MAX_FILES + 1, "Too many archive entries");
    let mut entries = BTreeSet::new();
    for i in 0..z.len() {
        let e = z.by_index(i)?;
        ensure!(e.is_file() && !e.is_symlink() && entries.insert(e.name().to_ascii_lowercase()), "Unexpected, duplicate or linked ZIP entry");
        if e.name() != "allan-save.json" { validate_path(e.name().strip_prefix("files/").context("Unexpected ZIP entry")?)?; }
    }
    let manifest: Manifest = {
        let e = z.by_name("allan-save.json")?;
        ensure!(e.size() <= MAX_MANIFEST, "Manifest too large");
        let mut m = Vec::new(); e.take(MAX_MANIFEST + 1).read_to_end(&mut m)?;
        ensure!(m.len() as u64 <= MAX_MANIFEST, "Manifest too large"); serde_json::from_slice(&m)?
    };
    ensure!(manifest.schema == "allan-save-v1" && manifest.title_id.eq_ignore_ascii_case(title), "Archive is not an AllanSave for this title");
    ensure!(manifest.file_count == manifest.files.len() && z.len() == manifest.file_count + 1 && manifest.file_count <= MAX_FILES && manifest.total_bytes <= MAX_BYTES, "Manifest counts do not match archive");
    let mut files = Files::new(); let mut total = 0;
    for r in &manifest.files {
        validate_path(&r.path)?;
        let e = z.by_name(&format!("files/{}", r.path))?;
        ensure!(r.size_bytes == e.size() && e.size() <= MAX_BYTES - total, "Invalid archive file size");
        let mut b = Vec::new(); e.take(r.size_bytes + 1).read_to_end(&mut b)?;
        ensure!(b.len() as u64 == r.size_bytes && hash(&b).eq_ignore_ascii_case(&r.sha256), "Save checksum mismatch");
        total += b.len() as u64;
        ensure!(files.insert(r.path.clone(), b).is_none(), "Duplicate manifest file");
    }
    ensure!(total == manifest.total_bytes, "Archive byte count mismatch");
    validate_files(&files)?;
    Ok((manifest, files))
}
fn select_files(mut files: Files, selected: &[String], companions: bool) -> Result<Files> {
    if selected.is_empty() { return Ok(files) }
    let keys: BTreeSet<_> = slots(&files).into_iter().map(|s| s.id).collect();
    ensure!(selected.iter().all(|s| keys.contains(s)), "A selected slot is no longer present");
    files.retain(|p,_| selected.contains(&id(p)) || (companions && ["player", "settingsprofilesettings"].contains(&base(container(p)).to_ascii_lowercase().as_str())));
    Ok(files)
}
fn normalize(files: Files) -> Files { files.into_iter().map(|(p,b)| (format!("{USER}/{}", p.split_once('/').unwrap().1),b)).collect() }
fn import_set(root: &Path, incoming: Files, selected: &[String], replace: bool) -> Result<String> {
    ensure!(replace || !selected.is_empty(), "Select at least one slot to merge");
    let incoming = normalize(select_files(incoming, if replace { &[] } else { selected }, !replace)?);
    let mut live = current(root)?;
    if !live.is_empty() { ensure!(live.keys().all(|p| p.split('/').next() == Some(USER)), "Live saves use a different user ID; use native migration first"); }
    // Keep local settings even for a full restore. A merge changes only requested slots,
    // plus missing companion containers (never overwrites local Player/settings).
    let settings: BTreeSet<_> = live.keys().filter(|p| base(container(p)).eq_ignore_ascii_case("SettingsProfileSettings")).map(|p| logical(p)).collect();
    let existing: BTreeSet<_> = live.keys().map(|p| logical(p)).collect();
    let incoming_keys: BTreeSet<_> = incoming.keys().filter(|p| slot(container(p))).map(|p| logical(p)).collect();
    if replace { live.retain(|p,_| settings.contains(&logical(p))); }
    else { live.retain(|p,_| !incoming_keys.contains(&logical(p))); }
    for (p,b) in incoming {
        if settings.contains(&logical(&p)) || (!replace && !slot(container(&p)) && existing.contains(&logical(&p))) { continue }
        live.insert(p,b);
    }
    validate_files(&live)?;
    let title = title_dir(root, true)?;
    let dest = child_dir(&title,"saves",false)?;
    let stage = tempfile::Builder::new().prefix(".allan-save-stage-").tempdir_in(&title)?;
    let staged = stage.path().join("saves"); fs::create_dir(&staged)?;
    for (p,b) in &live {
        let file = staged.join(p); fs::create_dir_all(file.parent().unwrap())?;
        let mut out = fs::OpenOptions::new().write(true).create_new(true).open(file)?;
        out.write_all(b)?; out.sync_all()?;
    }
    let backup = if dest.exists() {
        let dir = child_dir(&title,"save-backups",true)?;
        let b = tempfile::Builder::new().prefix(&format!("allan-{}-",now())).tempdir_in(dir)?.keep().join("saves");
        fs::rename(&dest,&b).context("Could not move existing saves to backup; nothing replaced")?;
        Some(b)
    } else { None };
    if let Err(e) = fs::rename(&staged,&dest) {
        if let Some(b) = &backup { if let Err(r) = fs::rename(b,&dest) { bail!("Install failed: {e}; rollback failed: {r}. Recover original saves from {}",b.display()); } }
        return Err(e).context("Import failed; previous saves restored");
    }
    Ok(backup.map(|b| b.display().to_string()).unwrap_or_else(|| "No previous saves".into()))
}
#[derive(Serialize)]
pub struct Profile { id: String, available: bool }
fn profile_dir(root: &Path, create: bool) -> Result<PathBuf> {
    let base = child_dir(&root.canonicalize()?, "allan-save-profiles", create)?;
    child_dir(&base, &title_id(root)?, create)
}
fn latest_profile(root: &Path, profile: &str) -> Result<Option<PathBuf>> {
    ensure!(PROFILES.contains(&profile), "Unknown save profile");
    let dir = profile_dir(root,false)?;
    if !dir.exists() { return Ok(None) }
    let mut paths = Vec::new();
    for e in fs::read_dir(dir)? { let e=e?; let name=e.file_name(); let name=name.to_string_lossy(); let m=fs::symlink_metadata(e.path())?;
        if plain(&m) && m.is_file() && name.starts_with(&format!("{profile}--")) && name.ends_with(".allansave") { paths.push((m.modified()?, e.path())); }
    }
    paths.sort(); Ok(paths.pop().map(|(_,p)|p))
}
#[derive(Serialize)]
pub struct Info { title_id: String, slots: Vec<Slot>, file_count: usize, total_bytes: u64, profiles: Vec<Profile> }
pub fn info(root: &Path) -> Result<Info> {
    let f = current(root)?;
    Ok(Info { title_id:title_id(root)?, slots:slots(&f), file_count:f.len(), total_bytes:bytes(&f),
        profiles:PROFILES.into_iter().map(|p| Ok(Profile{id:p.into(),available:latest_profile(root,p)?.is_some()})).collect::<Result<_>>()? })
}
#[derive(Serialize)]
pub struct Preview { slots: Vec<Slot>, file_count: usize, total_bytes: u64, profile: String, exported_at_unix: u64, fingerprint: String }
pub fn preview(root: &Path, path: &Path) -> Result<Preview> {
    let (profile,exported_at_unix,f)=read_source(path,&title_id(root)?)?;
    Ok(Preview{slots:slots(&f),file_count:f.len(),total_bytes:bytes(&f),profile,exported_at_unix,fingerprint:fingerprint(&f)})
}
fn read_source(path: &Path, title: &str) -> Result<(String,u64,Files)> {
    if !path.is_dir() {
        let (m,f)=archive_read(path,title)?;
        return Ok((m.profile,m.exported_at_unix,f))
    }
    // Only accept a title-labelled folder. A loose collection of containers
    // cannot reliably be identified as belonging to the selected title.
    let folder = if path.file_name().is_some_and(|n|n.eq_ignore_ascii_case("saves")) { path.parent().context("Missing title folder")? } else { path };
    ensure!(folder.file_name().is_some_and(|n|n.eq_ignore_ascii_case(title)), "Select the matching data/<title ID> folder or its saves subfolder");
    let m=fs::symlink_metadata(folder)?;
    ensure!(plain(&m)&&m.is_dir(),"Unsafe source folder");
    let dir=child_dir(folder,"saves",false)?;
    let f=collect(&dir)?;
    validate_files(&f)?;
    Ok(("Native folder".into(),0,f))
}
fn fingerprint(f: &Files) -> String { let mut h=Sha256::new(); for (p,b) in f { h.update((p.len() as u64).to_le_bytes()); h.update(p); h.update((b.len() as u64).to_le_bytes()); h.update(b); } format!("{:x}",h.finalize()) }
pub fn export(root: &Path, path: &Path, selected: &[String]) -> Result<()> {
    ensure!(path.is_absolute(), "Choose an absolute export path");
    let parent = path.parent().context("Missing export folder")?.canonicalize()?;
    let data = title_dir(root,false)?;
    ensure!(!data.exists() || !parent.starts_with(data.canonicalize()?), "Export outside the title data directory");
    archive_write(path,&title_id(root)?,"default",&select_files(current(root)?,selected,true)?)
}
pub fn import(root: &Path, path: &Path, selected: &[String], replace: bool, expected: &str) -> Result<String> {
    let (_,_,f)=read_source(path,&title_id(root)?)?;
    ensure!(fingerprint(&f)==expected,"Archive changed after preview; inspect it again");
    import_set(root,f,selected,replace)
}
pub fn capture(root: &Path, profile: &str) -> Result<()> {
    ensure!(PROFILES.contains(&profile),"Unknown save profile");
    let p=profile_dir(root,true)?;
    let file = p.join(format!("{profile}--{}.allansave",now()));
    archive_write(&file,&title_id(root)?,profile,&current(root)?)
}
pub fn restore(root: &Path, profile: &str) -> Result<String> {
    let p=latest_profile(root,profile)?.context("Profile has no snapshot")?;
    let (_,f)=archive_read(&p,&title_id(root)?)?;
    import_set(root,f,&[],true)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(c:&str)->String {format!("{USER}/00000000-0000-0000-0000-000000000001/{c}/v1/data")}
    fn fixture()->(tempfile::TempDir,PathBuf) {
        let tmp=tempfile::tempdir().unwrap(); let root=tmp.path().join("package"); fs::create_dir(&root).unwrap();
        let game=tmp.path().join("game"); fs::create_dir(&game).unwrap();
        fs::write(game.join("MicrosoftGame.config"),"<Game><TitleId>1234abcd</TitleId></Game>").unwrap();
        fs::write(root.join("game-dir.txt"),game.to_str().unwrap()).unwrap(); (tmp,root)
    }
    #[test] fn rejects_windows_paths() {for p in ["../x","CON","a.","a ","NUL.txt","x:y","x\\z","COM¹"] {assert!(!check_name(p));} assert!(check_name(".display"));}
    #[test] fn archive_roundtrip_and_title_check() {
        let (t,r)=fixture(); let f=Files::from([(key("SARC0001~AB"),vec![1,2,3])]); let p=t.path().join("test.allansave");
        archive_write(&p,&title_id(&r).unwrap(),"default",&f).unwrap();
        assert_eq!(archive_read(&p,"1234ABCD").unwrap().1,f); assert!(archive_read(&p,"1234ABCE").is_err());
        assert!(archive_write(&p,"1234ABCD","default",&f).is_err());
    }
    #[test] fn merge_backup_and_profile_restore() {
        let (_t,r)=fixture(); let initial=Files::from([(key("SARC0001~AB"),vec![1]),(key("SARC0002~BB"),vec![2]),(key("SettingsProfileSettings~CC"),vec![3])]);
        import_set(&r,initial.clone(),&[],true).unwrap();
        capture(&r,"default").unwrap();
        let incoming=Files::from([(key("SARC0001~FF"),vec![9]),(key("SettingsProfileSettings~CC"),vec![4])]);
        let backup=import_set(&r,incoming,&[id(&key("SARC0001~FF"))],false).unwrap();
        assert!(Path::new(&backup).join(key("SARC0001~AB")).is_file());
        let updated=current(&r).unwrap(); assert_eq!(updated[&key("SARC0001~FF")],vec![9]); assert!(!updated.contains_key(&key("SARC0001~AB")));
        assert_eq!(updated[&key("SettingsProfileSettings~CC")],vec![3]); assert!(updated.contains_key(&key("SARC0002~BB")));
        restore(&r,"default").unwrap(); assert_eq!(current(&r).unwrap(),initial);
    }
    #[test] fn native_folder_preview_and_change_detection() {
        let (t,r)=fixture(); let source=t.path().join("1234ABCD"); let file=source.join("saves").join(key("SARC0001~AB"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();fs::write(&file,[5]).unwrap();
        let before=preview(&r,&source).unwrap();assert_eq!(before.slots.len(),1);
        fs::write(&file,[8]).unwrap();
        assert!(import(&r,&source,&[],true,&before.fingerprint).is_err());
        assert!(current(&r).unwrap().is_empty());
        let after=preview(&r,&source.join("saves")).unwrap();
        import(&r,&source,&[],true,&after.fingerprint).unwrap();
        assert_eq!(current(&r).unwrap()[&key("SARC0001~AB")],vec![8]);
    }
    #[test] fn tampered_archive_rejected() {
        let (t,r)=fixture();let p=t.path().join("bad.allansave");
        let name=key("SARC0001~AB");let mut z=ZipWriter::new(fs::File::create(&p).unwrap());
        let opts=SimpleFileOptions::default();
        z.start_file(format!("files/{name}"),opts).unwrap();z.write_all(&[9]).unwrap();
        let m=Manifest{schema:"allan-save-v1".into(),allan_version:"old".into(),title_id:title_id(&r).unwrap(),profile:"default".into(),exported_at_unix:1,note:None,file_count:1,total_bytes:1,files:vec![Record{path:name,size_bytes:1,sha256:hash(&[8])}]};
        z.start_file("allan-save.json",opts).unwrap();z.write_all(&serde_json::to_vec(&m).unwrap()).unwrap();z.finish().unwrap();
        assert!(preview(&r,&p).is_err());
    }
}

