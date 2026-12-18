#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! A thin UI for the original LMB v0.6.3 Windows package. No Allan engine
//! engine switches or runtime installers are translated by this launcher.
mod update;
mod saves;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::Mutex};
use tauri::State;

type Reply<T> = std::result::Result<T, String>;
fn reply<T>(r: Result<T>) -> Reply<T> { r.map_err(|e| format!("{e:#}")) }

const AUTO_PROFILE: &str = "Auto (LMB default)";
const PROFILES: &[&str] = &[AUTO_PROFILE, "Custom (Series X)", "Custom (Series S)", "High End PC", "PS5 Pro", "XSX", "Series S", "Low-End (6 GB)"];
const NATIVE_OPTIONS: &str = include_str!("../../../packaging/frontier-launcher/options.ini");
const NATIVE_SETTINGS: &str = include_str!("../../../packaging/frontier-launcher/bin/settings-template.ini");
// All values below are accepted by the unmodified v0.6.3 launch.ps1 schema.
const OPTIONS: &[(&str, &str, &[&str])] = &[
    ("frame_rate", "menu", &["menu", "auto", "unlimited", "30", "40", "60", "72", "90", "120", "144"]),
    ("resolution", "default", &["default", "monitor", "1280x720", "1664x936", "1920x1080", "2560x1440", "2560x1080", "3440x1440", "3840x1600", "3840x2160", "5120x1440", "5120x2160"]),
    ("letterbox", "auto", &["auto", "on", "off"]),
    ("borderless", "menu", &["menu", "on", "off"]),
    ("vsync", "default", &["default", "on", "off"]),
    ("no_tearing", "default", &["default", "on", "off"]),
    ("frame_pacing", "cap", &["cap", "smooth", "static"]),
    ("precompile", "off", &["on", "off"]),
    ("streamline", "on", &["on", "off"]),
    ("mfg_unlocker", "auto", &["auto", "on", "off"]),
    ("xess_fg", "off", &["off", "2", "3", "4"]),
    ("rt_ultra", "off", &["off", "auto", "crisp", "max", "raw", "rr"]),
    ("rt_experimental", "off", &["default", "on", "off"]),
    ("rr_rt_blend", "auto", &["auto", "off", "0", "0.5", "0.75", "raw", "bypass"]),
    ("aniso_16", "on", &["on", "off"]),
    ("hdr", "off", &["on", "off"]),
    ("vram_limit", "menu", &["menu", "off", "90", "85", "80", "75", "70", "65", "60", "55", "50"]),
    ("prompts", "auto", &["auto", "xbox", "playstation", "keys"]),
    ("mixed_input", "on", &["on", "off"]),
    ("ds_triggers", "auto", &["auto", "off"]),
    ("ds_haptics", "auto", &["auto", "off"]),
    ("ds_lightbar", "game", &["game", "off", "red", "amber", "magenta", "white"]),
];
const GAME_OPTIONS: &[(&str, &str, &[&str])] = &[
    ("hud_placement", "default", &["default", "centered", "screen edges"]),
    ("hud_scale", "default", &["default", "50%", "75%", "100%", "125%", "150%"]),
    ("upscaler", "default", &["default", "off", "dlss", "fsr", "dittosr", "xess", "dlss-rr"]),
    ("frame_generator", "default", &["default", "dlss", "fsr", "mvfg", "ditto", "skodar"]),
    ("frame_generation", "default", &["default", "off", "2x", "3x", "4x", "5x", "6x"]),
];

#[derive(Default)]
struct Runner { child: Option<Child>, last_exit: Option<i32> }
impl Runner {
    fn running(&mut self) -> Result<bool> {
        let Some(child) = self.child.as_mut() else { return Ok(false) };
        if let Some(status) = child.try_wait()? { self.last_exit = status.code(); self.child = None; Ok(false) }
        else { Ok(true) }
    }
}
struct Launcher { root: PathBuf, runner: Mutex<Runner>, operation: Mutex<()> }

#[derive(Clone, Serialize, Deserialize)]
struct Preferences {
    profile: String, hud: String,
    #[serde(default)] virtual_rebar: bool,
    #[serde(default)] clarity: bool,
    #[serde(default)] mandy_streaming: bool,
    #[serde(default)] compact_texture_heaps: bool,
}
impl Default for Preferences { fn default() -> Self { Self { profile: AUTO_PROFILE.into(), hud: "default".into(), virtual_rebar: false, clarity: false, mandy_streaming: false, compact_texture_heaps: false } } }

#[derive(Deserialize)]
struct EngineFeatures { schema: String, engine_sha256: [String;2], #[serde(default)] mandy_streaming: bool, #[serde(default)] compact_texture_heaps: bool, #[serde(default)] extended_ultrawide: bool }
fn engine_features(root: &Path) -> Option<EngineFeatures> {
    let m: EngineFeatures=serde_json::from_str(&fs::read_to_string(root.join("bin/allan-lmb-features.json")).ok()?).ok()?;
    (m.schema=="allan-lmb-engine-v1" && m.engine_sha256.iter().all(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit()))).then_some(m)
}
fn verify_experimental_engine(root:&Path) -> Result<()> {
    use sha2::{Digest,Sha256};
    let m=engine_features(root).context("These switches require the Allan LMB experimental engine pair")?;
    for (p,expected) in ["bin/larp.exe","bin/larp-znver5.exe"].into_iter().zip(m.engine_sha256) {
        let mut f=fs::File::open(root.join(p))?;
        let mut h=Sha256::new(); std::io::copy(&mut f,&mut h)?;
        anyhow::ensure!(format!("{:x}",h.finalize()).eq_ignore_ascii_case(&expected),"Experimental engine checksum changed; reinstall the experimental package or turn both switches off.");
    }
    Ok(())
}

#[derive(Serialize)]
struct Snapshot {
    root: String, engine_version: String, launcher_version: String,
    ready: bool, game_dir: String, game_valid: bool, title_id: Option<String>, preferences: Preferences, experiments_available: bool, mandy_available: bool, compact_heaps_available: bool, extended_ultrawide: bool,
    options: BTreeMap<String, String>, channel: update::Channel,
    running: bool, stage: String, last_exit: Option<i32>,
}

fn fg_log_lines(text: &str) -> Vec<String> {
    let mut lines:Vec<String>=text.lines().filter(|line| {
        let l=line.to_ascii_lowercase();
        (l.contains("frame generation")||l.contains("mfg unlocker")) && (l.contains("available")||l.contains("not there")||l.contains("off at the start")||l.contains("generation: on")||l.contains("context made")||l.contains("pictures shown")||l.contains("frames generated")||l.contains("generating")||l.contains("missing")||l.contains("not found")||l.contains("not supported")||l.contains("no camera")||l.contains("no generated picture")||l.contains("rejected"))
    }).map(|line|line.chars().take(400).collect()).collect();
    if lines.len()>12 { lines.drain(..lines.len()-12); }
    lines
}
#[tauri::command]
fn fg_diagnostics(state: State<'_, Launcher>) -> Reply<Vec<String>> { reply((|| {
    use std::io::{Read,Seek,SeekFrom};
    let files=["play.log","play-1.log","play-2.log","allan-launcher.log"];
    let Some((file,meta))=files.iter().filter_map(|name| {let file=state.root.join("logs").join(name);let meta=fs::metadata(&file).ok()?;(meta.is_file()&&meta.len()>0).then_some((file,meta))}).max_by_key(|(_,m)|m.modified().ok()) else {return Ok(vec![])};
    let mut f=fs::File::open(&file)?;let mut head=Vec::new();(&mut f).take(128*1024).read_to_end(&mut head)?;
    let mut text=String::from_utf8_lossy(&head).into_owned();
    if meta.len()>128*1024 {f.seek(SeekFrom::Start(meta.len().saturating_sub(128*1024).max(128*1024)))?;let mut tail=Vec::new();(&mut f).take(128*1024).read_to_end(&mut tail)?;text.push('\n');text.push_str(&String::from_utf8_lossy(&tail));}
    Ok(fg_log_lines(&text))
})()) }

fn root_ready(root: &Path) -> bool { root.join("bin/larp.exe").is_file() && root.join("bin/launch.ps1").is_file() }
fn regular_game(path: &Path) -> bool {
    path.is_absolute() && path.is_dir() && (path.join("MicrosoftGame.config").is_file()
        || fs::read_dir(path).ok().is_some_and(|mut entries| entries.any(|e| e.ok().is_some_and(|e| e.path().is_file() && e.path().extension().is_some_and(|s| s.eq_ignore_ascii_case("exe"))))))
}
fn read_game(root: &Path) -> String { fs::read_to_string(root.join("game-dir.txt")).unwrap_or_default().lines().next().unwrap_or("").trim().trim_start_matches('\u{feff}').into() }
fn read_prefs(root: &Path) -> Preferences { fs::read_to_string(root.join("allan-lmb-preferences.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
fn parse_ini(s: &str) -> BTreeMap<String, String> {
    s.lines().filter_map(|line| {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.starts_with(';') || line.starts_with('#') { return None }
        let (key, value) = line.split_once('=')?;
        Some((key.trim().to_ascii_lowercase(), value.split(';').next()?.trim().to_string()))
    }).collect()
}
fn allowed(key: &str, value: &str) -> bool { OPTIONS.iter().chain(GAME_OPTIONS).any(|(k, _, values)| *k == key && values.contains(&value)) }
fn read_options(root: &Path) -> BTreeMap<String, String> {
    let original = parse_ini(&fs::read_to_string(root.join("options.ini")).unwrap_or_default());
    let mut result: BTreeMap<_,_> = OPTIONS.iter().map(|(k, default, _)| (k.to_string(), original.get(*k).cloned().unwrap_or_else(|| default.to_string()))).collect();
    let game = saves::title_dir(root,false).ok().and_then(|p| fs::read_to_string(p.join("settings.ini")).ok()).map(|s|parse_ini(&s)).unwrap_or_default();
    if result.get("resolution").is_some_and(|v| v == "default") {
        if let Some(size) = game.get("resolution") { result.insert("resolution".into(), size.clone()); }
    }
    result.extend(GAME_OPTIONS.iter().map(|(k, default, _)| (k.to_string(),game.get(*k).cloned().unwrap_or_else(||default.to_string()))));
    result
}
// Preserve unknown native keys, comments and ordering; only replace edited keys.
fn merge_ini(text: &str, edits: &BTreeMap<String, String>) -> String {
    let mut unseen = edits.clone(); let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        let key = (!trimmed.starts_with(';') && !trimmed.starts_with('#')).then(|| trimmed.split_once('=')).flatten().map(|(k, _)| k.trim().to_ascii_lowercase());
        if let Some(key) = key.as_ref().filter(|k| edits.contains_key(*k)) {
            // Remove duplicate definitions of an edited key so LMB cannot use a later value.
            if let Some(value) = unseen.remove(key) { out.push_str(&format!("{key} = {value}\n")); }
        } else { out.push_str(line); out.push('\n'); }
    }
    for (k, v) in unseen { out.push_str(&format!("{k} = {v}\n")); }
    out
}
fn write_text(path: &Path, text: &str) -> Result<()> {
    let parent = path.parent().context("Missing parent folder")?;
    let temp = tempfile::NamedTempFile::new_in(parent)?;
    fs::write(temp.path(), text)?;
    temp.persist(path).map_err(|e| e.error).with_context(|| format!("Saving {}", path.display()))?;
    Ok(())
}
fn snapshot(state: &Launcher) -> Result<Snapshot> {
    let root = &state.root;
    let mut runner = state.runner.lock().unwrap_or_else(|e| e.into_inner());
    let running = runner.running()?;
    let stage = if running { fs::read_to_string(root.join("logs/allan-launch-progress.txt")).unwrap_or_default().split_whitespace().next().unwrap_or("starting").to_string() } else { String::new() };
    let game_dir = read_game(root);
    let engine_version = fs::read_to_string(root.join("bin/version.json")).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["version"].as_str().map(str::to_owned)).unwrap_or_else(|| "unknown".into());
    Ok(Snapshot { root: root.display().to_string(), engine_version, launcher_version: env!("CARGO_PKG_VERSION").into(), ready: root_ready(root), game_valid: regular_game(Path::new(&game_dir)), title_id: saves::title_id(root).ok(), game_dir, preferences: read_prefs(root), options: read_options(root), channel: update::load_channel(root)?, experiments_available: engine_features(root).is_some(), mandy_available: engine_features(root).is_some_and(|f| f.mandy_streaming), compact_heaps_available: engine_features(root).is_some_and(|f| f.compact_texture_heaps), extended_ultrawide: engine_features(root).is_some_and(|f| f.extended_ultrawide), running, stage, last_exit: runner.last_exit })
}

#[tauri::command]
fn bootstrap(state: State<'_, Launcher>) -> Reply<Snapshot> { reply(snapshot(&state)) }

#[tauri::command]
fn save_game_dir(state: State<'_, Launcher>, game_dir: String) -> Reply<()> { reply((|| {
    if game_dir.contains(['\n', '\r', '\0']) || !regular_game(Path::new(&game_dir)) { bail!("Select a folder containing the title executable or MicrosoftGame.config.") }
    let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    if state.runner.lock().unwrap_or_else(|e| e.into_inner()).running()? { bail!("Close the game before changing its directory.") }
    write_text(&state.root.join("game-dir.txt"), &format!("{}\n", game_dir.trim()))
})()) }

#[tauri::command]
fn save_preferences(state: State<'_, Launcher>, preferences: Preferences, options: BTreeMap<String, String>) -> Reply<()> { reply((|| {
    if !PROFILES.contains(&preferences.profile.as_str()) || !["default", "off", "simple", "full"].contains(&preferences.hud.as_str()) { bail!("Unsupported LMB profile or HUD mode") }
    for (k, v) in &options { if !allowed(k, v) { bail!("Unsupported LMB option: {k}={v}") } }
    if options.get("resolution").is_some_and(|v|matches!(v.as_str(),"2560x1080"|"3840x1600")) { anyhow::ensure!(engine_features(&state.root).is_some_and(|f|f.extended_ultrawide), "This resolution requires the updated ultrawide engine."); }
    let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    if state.runner.lock().unwrap_or_else(|e| e.into_inner()).running()? { bail!("Close the game before changing launch settings.") }
    let p = state.root.join("options.ini");
    let mut edits = options; edits.insert("updates".into(), "off".into());
    let mut game_edits: BTreeMap<_,_> = GAME_OPTIONS.iter().filter_map(|(k,_,_)| edits.remove(*k).map(|v|(k.to_string(),v))).collect();
    if let Some(size) = edits.get("resolution").cloned() {
        if size != "monitor" {
            game_edits.insert("resolution".into(), size);
            edits.insert("resolution".into(), "default".into());
        }
    }
    let current = read_options(&state.root);
    normalize_fg_edits(&current, &mut edits, &mut game_edits);
    if !game_edits.is_empty() || edits.contains_key("xess_fg") {
        let _start = update::StartLock::acquire()?;
        ensure_engine_closed()?;
        if !game_edits.is_empty() { write_game_options(&state.root,&game_edits)?; }
        let text = merge_ini(&fs::read_to_string(&p).unwrap_or_default(), &edits);
        write_text(&p,&text)?;
    } else {
    let text = merge_ini(&fs::read_to_string(&p).unwrap_or_default(), &edits);
    write_text(&p, &text)?;
    }
    write_text(&state.root.join("allan-lmb-preferences.json"), &serde_json::to_string_pretty(&preferences)?)
})()) }

fn normalize_fg_edits(current: &BTreeMap<String,String>, edits: &mut BTreeMap<String,String>, game: &mut BTreeMap<String,String>) {
    let changing_native = game.contains_key("frame_generator") || game.contains_key("frame_generation");
    if changing_native && !edits.contains_key("xess_fg") { edits.insert("xess_fg".into(),"off".into()); }
    if !changing_native && !edits.contains_key("xess_fg") { return; }
    if edits.get("xess_fg").is_some_and(|v| v != "off") {
        game.insert("frame_generation".into(),"off".into());
    } else if game.contains_key("frame_generator") && !game.contains_key("frame_generation")
        && current.get("frame_generation").is_none_or(|v| v=="default" || v=="off") {
        game.insert("frame_generation".into(),"2x".into());
    }
    let backend=game.get("frame_generator").or_else(||current.get("frame_generator"));
    let factor=game.get("frame_generation").or_else(||current.get("frame_generation"));
    if matches!(backend.map(String::as_str),Some("fsr"|"ditto")) && factor.is_some_and(|v|matches!(v.as_str(),"3x"|"4x"|"5x"|"6x")) {
        game.insert("frame_generation".into(),"2x".into());
    }
}

fn launch_args(root: &Path, profile: &str) -> Result<Vec<std::ffi::OsString>> {
    if !PROFILES.contains(&profile) { bail!("Unknown LMB launch profile") }
    let mut args: Vec<std::ffi::OsString> = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"].into_iter().map(Into::into).collect();
    args.push(root.join("bin/launch.ps1").into_os_string());
    if profile != AUTO_PROFILE {
        args.push("-NoAutoPreset".into());
        if profile == "Custom (Series S)" { args.push("-SeriesS".into()); }
        else if profile != "Custom (Series X)" { args.push("-Profile".into()); args.push(profile.into()); }
    }
    args.push("-ProgressFile".into()); args.push(root.join("logs/allan-launch-progress.txt").into_os_string());
    Ok(args)
}

fn powershell() -> PathBuf { std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join(r"System32\WindowsPowerShell\v1.0\powershell.exe") }

fn dependency_script(root: &Path, mode: &str) -> Result<String> {
    use std::os::windows::process::CommandExt;
    anyhow::ensure!(matches!(mode, "CheckJson" | "InstallXeSS" | "InstallMFG"), "Unknown dependency action");
    let script = root.join("bin/dependencies.ps1");
    anyhow::ensure!(script.is_file(), "Dependency checker is missing. Re-extract the portable package.");
    let out = Command::new(powershell()).args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script).args(["-Mode", mode]).current_dir(root).creation_flags(0x08000000).output()?;
    anyhow::ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[tauri::command]
async fn check_dependencies(state: State<'_, Launcher>) -> Reply<serde_json::Value> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || reply((|| serde_json::from_str(&dependency_script(&root, "CheckJson")?).context("Reading dependency report"))())).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn repair_xess(app: tauri::AppHandle) -> Reply<String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || reply((|| {
        let state = app.state::<Launcher>();
        let _operation = state.operation.lock().unwrap_or_else(|e| e.into_inner());
        if state.runner.lock().unwrap_or_else(|e|e.into_inner()).running()? { bail!("Close the game first") }
        ensure_engine_closed()?;
        dependency_script(&state.root, "InstallXeSS")
    })())).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn install_mfg(app:tauri::AppHandle)->Reply<String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || reply((|| {
        let state=app.state::<Launcher>(); let _guard=state.operation.lock().unwrap_or_else(|e|e.into_inner());
        if state.runner.lock().unwrap_or_else(|e|e.into_inner()).running()? { bail!("Close the game first.") }
        ensure_engine_closed()?; dependency_script(&state.root,"InstallMFG")
    })())).await.map_err(|e| e.to_string())?
}

fn ensure_engine_closed() -> Result<()> {
    use std::os::windows::process::CommandExt;
    let out = Command::new(powershell()).args(["-NoProfile","-NonInteractive","-Command","$ErrorActionPreference='Stop'; if (Get-Process -Name 'larp','larp-znver5','larp-alderlake','larp-diag','larp-bench','allan','allan-znver5','vodka','vodka-znver5' -ErrorAction SilentlyContinue) { exit 3 }; exit 0"]).creation_flags(0x08000000).output()?;
    if !out.status.success() { bail!("Close all running LMB, Allan and VODKA engines before changing saves or frame generation.") }
    Ok(())
}
fn write_game_options(root: &Path, edits: &BTreeMap<String,String>) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir=saves::title_dir(root,true)?;
    let p=dir.join("settings.ini");
    let lock=dir.join("settings.ini.lock");
    for file in [&p,&lock] {
        if let Ok(m)=fs::symlink_metadata(file) { use std::os::windows::fs::MetadataExt; anyhow::ensure!(m.is_file() && m.file_attributes() & 0x400 == 0,"Unsafe LMB settings file"); }
    }
    // Same exclusive file lock used by native gamesettings.ps1 and the engine.
    let _lock=fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(&lock).context("LMB settings are locked; close the native launcher/game and retry")?;
    let text=match fs::read_to_string(&p) {
        Ok(s)=>s, Err(e) if e.kind()==std::io::ErrorKind::NotFound=>fs::read_to_string(root.join("bin/settings-template.ini"))?, Err(e)=>return Err(e.into()),
    };
    write_text(&p,&merge_ini(&text,edits))
}

fn save_operation<T>(state: &Launcher, action: impl FnOnce(&Path)->Result<T>) -> Result<T> {
    let _guard=state.operation.lock().unwrap_or_else(|e| e.into_inner());
    if state.runner.lock().unwrap_or_else(|e| e.into_inner()).running()? { bail!("Close the game before working with saves.") }
    let _start=update::StartLock::acquire()?;
    ensure_engine_closed()?;
    action(&state.root)
}

// Restore the exact shipped native configuration, not a guessed graphics preset.
// The title's save slots, account files, game directory and update channel are untouched.
fn reset_native_defaults(root: &Path) -> Result<String> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    anyhow::ensure!(root_ready(root), "LMB package not found");
    let title = if saves::title_id(root).is_ok() { Some(saves::title_dir(root,false)?) } else { None };
    let title = title.filter(|p| p.is_dir());
    let mut files = vec![(root.join("options.ini"), "options.ini"), (root.join("allan-lmb-preferences.json"), "allan-lmb-preferences.json")];
    let mut _lock = None;
    if let Some(dir) = &title {
        let lock = dir.join("settings.ini.lock");
        if let Ok(m) = fs::symlink_metadata(&lock) { anyhow::ensure!(m.is_file() && m.file_attributes() & 0x400 == 0, "Unsafe settings lock"); }
        _lock = Some(fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(lock).context("Close the native launcher before resetting settings")?);
        for name in ["settings.ini", "profile-applied.txt", "auto-profile.txt"] { files.push((dir.join(name), name)); }
    }
    let backups = saves::child_dir(root, "config-backups", true)?;
    let backup = tempfile::Builder::new().prefix("lmb-defaults-").tempdir_in(backups)?.keep();
    for (file, name) in &files {
        match fs::symlink_metadata(file) {
            Ok(m) => { anyhow::ensure!(m.is_file() && m.file_attributes() & 0x400 == 0, "Unsafe configuration file"); fs::copy(file, backup.join(name))?; }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
            Err(e) => return Err(e.into()),
        }
    }
    write_text(&root.join("options.ini"), NATIVE_OPTIONS)?;
    write_text(&root.join("allan-lmb-preferences.json"), &serde_json::to_string_pretty(&Preferences::default())?)?;
    if let Some(dir) = title {
        write_text(&dir.join("settings.ini"), NATIVE_SETTINGS)?;
        for name in ["profile-applied.txt", "auto-profile.txt"] {
            if backup.join(name).is_file() { fs::remove_file(dir.join(name))?; }
        }
    }
    Ok(backup.display().to_string())
}
#[tauri::command]
async fn reset_defaults(app:tauri::AppHandle)->Reply<String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),reset_native_defaults))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn save_info(app:tauri::AppHandle)->Reply<saves::Info> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),saves::info))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn preview_save(app:tauri::AppHandle,path:String)->Reply<saves::Preview> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),|r|saves::preview(r,Path::new(&path))))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn export_save(app:tauri::AppHandle,path:String,selected:Vec<String>)->Reply<()> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),|r|saves::export(r,Path::new(&path),&selected)))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn import_save(app:tauri::AppHandle,path:String,selected:Vec<String>,replace:bool,fingerprint:String)->Reply<String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),|r|saves::import(r,Path::new(&path),&selected,replace,&fingerprint)))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn capture_profile(app:tauri::AppHandle,profile:String)->Reply<()> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),|r|saves::capture(r,&profile)))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn restore_profile(app:tauri::AppHandle,profile:String)->Reply<String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move||reply(save_operation(&app.state::<Launcher>(),|r|saves::restore(r,&profile)))).await.map_err(|e|e.to_string())?
}

#[tauri::command]
fn play(state: State<'_, Launcher>) -> Reply<()> { reply((|| {
    let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    let mut runner = state.runner.lock().unwrap_or_else(|e| e.into_inner());
    if runner.running()? { bail!("LMB is already running") }
    let root = &state.root;
    if !root_ready(root) { bail!("Place the launcher beside the LMB package's bin folder.") }
    if !regular_game(Path::new(&read_game(root))) { bail!("Choose the game folder first.") }
    let prefs = read_prefs(root);
    let opts=read_options(root);
    // Older Allan launchers could persist two incompatible generators at once.
    if opts.get("xess_fg").is_some_and(|v|v!="off")
        && opts.get("frame_generation").is_some_and(|v|v!="off" && v!="default") {
        bail!("XeSS FG and a native multiplier are both configured. In Graphics, choose XeSS FG Off for MVFG/FSR/DLSS, or reselect the XeSS multiplier to disable native FG. Restart required.");
    }
    let extended=engine_features(root).is_some_and(|f|f.extended_ultrawide);
    if opts.get("resolution").is_some_and(|v|matches!(v.as_str(),"2560x1080"|"3840x1600")) { anyhow::ensure!(extended, "This resolution requires the updated ultrawide engine."); verify_experimental_engine(root)?; }
    if opts.get("resolution").is_some_and(|v|matches!(v.as_str(),"2560x1080"|"3440x1440"|"3840x1600"|"5120x1440"|"5120x2160")) {
        anyhow::ensure!(matches!(prefs.profile.as_str(),"Custom (Series X)"|"High End PC"|"PS5 Pro"|"XSX"), "Native ultrawide requires a Series X profile. Select Custom (Series X) in Play; 5120-wide modes use more GPU memory.");
    }
    if prefs.virtual_rebar || prefs.clarity || prefs.mandy_streaming || prefs.compact_texture_heaps { verify_experimental_engine(root)?; }
    anyhow::ensure!(!prefs.mandy_streaming || engine_features(root).is_some_and(|f| f.mandy_streaming), "Mandy streaming requires its experimental engine pair");
    anyhow::ensure!(!prefs.compact_texture_heaps || engine_features(root).is_some_and(|f| f.compact_texture_heaps), "Compact texture heaps require their experimental engine pair");
    let args = launch_args(root, &prefs.profile)?;
    fs::create_dir_all(root.join("logs"))?;
    let progress = root.join("logs/allan-launch-progress.txt");
    fs::write(progress, "starting\n")?;
    let log = fs::File::create(root.join("logs/allan-launcher.log"))?;
    let mut command = Command::new(powershell());
    command.args(args).current_dir(root).stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    command.env("ALLAN_LMB_EXPLICIT_GRAPHICS","1");
    command.env("ALLAN_LMB_EXTENDED_ULTRAWIDE", if extended {"1"} else {"0"});
    // Keep explicitly configured FG choices through a preset application. The native script resolves backend/runtime support.
    for (key,var) in [("frame_generation","LARP_FRAME_GENERATION"),("frame_generator","LARP_FRAME_GENERATOR")] {
        if let Some(value)=opts.get(key).filter(|v|v.as_str()!="default") { if allowed(key,value) {command.env(var,value);} }
    }
    if let Some(size)=opts.get("resolution").filter(|v|v.as_str()!="default" && v.as_str()!="monitor") {
        if allowed("resolution",size) { command.env("LARP_RESOLUTION",size); }
    }
    if prefs.hud != "default" { command.env("LARP_PERF_OVERLAY", match prefs.hud.as_str() { "full" => "medium", "simple" => "mini", _ => "0" }); }
    command.env("ALLAN_LMB_VIRTUAL_REBAR", if prefs.virtual_rebar { "1" } else { "0" });
    command.env("ALLAN_LMB_CLARITY", if prefs.clarity { "1" } else { "0" });
    command.env("LARP_MANDY_STREAMING", if prefs.mandy_streaming { "1" } else { "0" });
    command.env("LARP_COMPACT_TEXTURE_HEAPS", if prefs.compact_texture_heaps { "1" } else { "0" });
    // Keep launch.ps1 authoritative; do not mix the old Allan process.env flags.
    #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
    runner.child = Some(command.spawn().context("Starting the native LMB launch script")?);
    runner.last_exit = None;
    Ok(())
})()) }

#[tauri::command]
fn open_folder(state: State<'_, Launcher>, folder: String) -> Reply<()> { reply((|| {
    let path = match folder.as_str() { "package" => state.root.clone(), "logs" => state.root.join("logs"), _ => bail!("Unknown folder") };
    fs::create_dir_all(&path)?;
    Command::new("explorer.exe").arg(path).spawn().context("Opening folder")?; Ok(())
})()) }

#[tauri::command]
fn set_channel(state: State<'_, Launcher>, repository: String) -> Reply<update::Channel> { reply((|| {
    let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    let mut channel = update::load_channel(&state.root)?;
    channel.repository = update::repository(&repository)?;
    update::save_channel(&state.root, &channel)?; Ok(channel)
})()) }

#[tauri::command]
async fn check_update(state: State<'_, Launcher>) -> Reply<update::Info> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || reply(update::check(&root))).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle, tag: String) -> Reply<update::Channel> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || reply((|| {
        let state = app.state::<Launcher>();
        let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
        if state.runner.lock().unwrap_or_else(|e| e.into_inner()).running()? { bail!("Close LMB before updating") }
        update::install(&state.root, &tag)
    })())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_portable_update(app: tauri::AppHandle, tag: String) -> Reply<String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || reply((|| {
        let state = app.state::<Launcher>();
        let _guard = state.operation.lock().unwrap_or_else(|e|e.into_inner());
        if state.runner.lock().unwrap_or_else(|e|e.into_inner()).running()? { bail!("Close LMB before updating") }
        let path = update::install_portable(&state.root,&tag)?;
        let _ = Command::new("explorer.exe").arg(&path).spawn();
        Ok(path.to_string_lossy().into_owned())
    })())).await.map_err(|e|e.to_string())?
}

fn main() {
    // Installed beside the official package, with a separate user-data root.
    let root = std::env::var_os("ALLAN_LMB_ROOT").map(PathBuf::from).or_else(|| std::env::current_exe().ok()?.parent().map(Path::to_owned)).expect("Cannot locate launcher folder");
    tauri::Builder::default().plugin(tauri_plugin_dialog::init())
        .manage(Launcher { root, runner: Mutex::new(Runner::default()), operation: Mutex::new(()) })
        .invoke_handler(tauri::generate_handler![bootstrap, save_game_dir, save_preferences, reset_defaults, play, open_folder, set_channel, check_update, install_update, install_portable_update, save_info, preview_save, export_save, import_save, capture_profile, restore_profile, check_dependencies, repair_xess, install_mfg, fg_diagnostics])
        .run(tauri::generate_context!()).expect("Allan LMB launcher failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn ini_updates_only_owned_keys() {
        let s = "; keep\nframe_rate = 30\nunknown = 77\nFRAME_RATE=40\n";
        let edits = BTreeMap::from([("frame_rate".into(), "60".into()), ("updates".into(), "off".into())]);
        let merged = merge_ini(s, &edits);
        assert_eq!(merged, "; keep\nframe_rate = 60\nunknown = 77\nupdates = off\n");
        assert_eq!(parse_ini(&merged)["unknown"], "77");
        assert!(!allowed("virtual_rebar", "1"));
    }
    #[test] fn launch_profiles_use_exact_native_args() {
        let root = Path::new(r"C:\My LMB"); let custom = launch_args(root, "Custom (Series S)").unwrap();
        let auto = launch_args(root, AUTO_PROFILE).unwrap();
        assert!(!auto.contains(&"-NoAutoPreset".into()) && !auto.contains(&"-SeriesS".into()) && !auto.contains(&"-Profile".into()));
        assert!(custom.contains(&"-SeriesS".into())); assert!(!custom.contains(&"-Profile".into()));
        let preset = launch_args(root, "PS5 Pro").unwrap();
        assert!(preset.windows(2).any(|w| w[0] == "-Profile" && w[1] == "PS5 Pro"));
        assert!(launch_args(root, "Allan Bestia").is_err());
    }
    #[test] fn launcher_defaults_match_the_native_templates() {
        let options = parse_ini(NATIVE_OPTIONS);
        let game = parse_ini(NATIVE_SETTINGS);
        for &(key, value, choices) in OPTIONS { if key != "letterbox" { assert_eq!(options.get(key).map(String::as_str), Some(value), "{key}"); } assert!(choices.contains(&value)); }
        for &(key, value, choices) in GAME_OPTIONS { assert_eq!(game.get(key).map(String::as_str), Some(value), "{key}"); assert!(choices.contains(&value)); }
        assert_eq!(options["updates"], "off");
        let prefs = Preferences::default(); assert!(!prefs.virtual_rebar && !prefs.clarity && !prefs.mandy_streaming && !prefs.compact_texture_heaps && prefs.hud == "default" && prefs.profile == AUTO_PROFILE);
    }
    #[test] fn older_manifests_and_preferences_do_not_enable_new_experiments() {
        let old: Preferences = serde_json::from_str(r#"{"profile":"Auto","hud":"default","virtual_rebar":false,"clarity":false}"#).unwrap();
        assert!(!old.mandy_streaming && !old.compact_texture_heaps);
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("bin")).unwrap();
        let path = tmp.path().join("bin/allan-lmb-features.json");
        let hashes = ["a".repeat(64), "b".repeat(64)];
        fs::write(&path, serde_json::json!({"schema":"allan-lmb-engine-v1","engine_sha256":hashes}).to_string()).unwrap();
        let old = engine_features(tmp.path()).unwrap();
        assert!(!old.mandy_streaming && !old.compact_texture_heaps);
        fs::write(&path, serde_json::json!({"schema":"allan-lmb-engine-v1","engine_sha256":hashes,"mandy_streaming":true,"compact_texture_heaps":true}).to_string()).unwrap();
        let new = engine_features(tmp.path()).unwrap();
        assert!(new.mandy_streaming && new.compact_texture_heaps);
    }
    #[test] fn fg_diagnostics_distinguish_offer_from_activity() {
        let text="frame generation by MVFG available: 6x\nnoise\nXeSS frame generation: 58 presents a second, 58 pictures shown\nDLSS not found\n";
        let lines=fg_log_lines(text);assert_eq!(lines.len(),2);assert!(lines[0].contains("available"));assert!(lines[1].contains("58 pictures shown"));
    }
    #[test] fn fg_backend_selection_is_exclusive_and_multiplier_valid() {
        let current=BTreeMap::from([("frame_generation".into(),"off".into()),("frame_generator".into(),"default".into()),("xess_fg".into(),"3".into())]);
        let mut edits=BTreeMap::new(); let mut game=BTreeMap::from([("frame_generator".into(),"mvfg".into())]); normalize_fg_edits(&current,&mut edits,&mut game);
        assert_eq!(game["frame_generation"],"2x");assert_eq!(edits["xess_fg"],"off");
        let mut edits=BTreeMap::new(); let mut game=BTreeMap::from([("frame_generator".into(),"mvfg".into()),("frame_generation".into(),"4x".into())]); normalize_fg_edits(&current,&mut edits,&mut game); assert_eq!(game["frame_generation"],"4x");
        let mut edits=BTreeMap::new(); let mut game=BTreeMap::from([("frame_generator".into(),"fsr".into()),("frame_generation".into(),"4x".into())]); normalize_fg_edits(&current,&mut edits,&mut game); assert_eq!(game["frame_generation"],"2x");
        let mut edits=BTreeMap::from([("xess_fg".into(),"2".into())]);let mut game=BTreeMap::new();normalize_fg_edits(&current,&mut edits,&mut game);assert_eq!(game["frame_generation"],"off");
        assert!(allowed("resolution","5120x1440")&&allowed("resolution","5120x2160")); assert!(!allowed("resolution","1600x900"));
    }
    #[test] fn frame_generation_is_written_to_title_settings() {
        let tmp=tempfile::tempdir().unwrap(); let root=tmp.path(); let game=root.join("game");
        fs::create_dir(&game).unwrap(); fs::create_dir(root.join("bin")).unwrap();
        fs::write(game.join("MicrosoftGame.config"),"<Game><TitleId>12345678</TitleId></Game>").unwrap();
        fs::write(root.join("game-dir.txt"),game.to_str().unwrap()).unwrap();
        fs::write(root.join("bin/settings-template.ini"),"; keep\nframe_generator = default\nframe_generation = default\nother = 17\n").unwrap();
        write_game_options(root,&BTreeMap::from([("frame_generator".into(),"mvfg".into()),("frame_generation".into(),"3x".into())])).unwrap();
        let settings=fs::read_to_string(root.join("data/12345678/settings.ini")).unwrap();
        assert!(settings.contains("other = 17"));assert_eq!(read_options(root)["frame_generator"],"mvfg");
        assert_eq!(read_options(root)["frame_generation"],"3x");assert!(!root.join("options.ini").exists());
    }
}
