#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! A thin UI for the original LMB v0.6.3 Windows package. No Allan engine
//! switches, runtime installers or profiles are translated by this launcher.
mod update;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::Mutex};
use tauri::State;

type Reply<T> = std::result::Result<T, String>;
fn reply<T>(r: Result<T>) -> Reply<T> { r.map_err(|e| format!("{e:#}")) }

const PROFILES: &[&str] = &["Custom (Series X)", "Custom (Series S)", "High End PC", "PS5 Pro", "XSX", "Series S", "Low-End (6 GB)"];
// All values below are accepted by the unmodified v0.6.3 launch.ps1 schema.
const OPTIONS: &[(&str, &str, &[&str])] = &[
    ("frame_rate", "menu", &["menu", "auto", "unlimited", "30", "40", "60", "72", "90", "120", "144"]),
    ("resolution", "default", &["default", "monitor", "1280x720", "1600x900", "1920x1080", "2560x1440", "3440x1440", "3840x2160"]),
    ("borderless", "menu", &["menu", "on", "off"]),
    ("vsync", "default", &["default", "on", "off"]),
    ("no_tearing", "default", &["default", "on", "off"]),
    ("frame_pacing", "cap", &["cap", "smooth", "static"]),
    ("precompile", "off", &["on", "off"]),
    ("streamline", "on", &["on", "off"]),
    ("mfg_unlocker", "auto", &["auto", "on", "off"]),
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
struct Preferences { profile: String, hud: String }
impl Default for Preferences { fn default() -> Self { Self { profile: "Custom (Series X)".into(), hud: "off".into() } } }

#[derive(Serialize)]
struct Snapshot {
    root: String, engine_version: String, launcher_version: String,
    ready: bool, game_dir: String, game_valid: bool, preferences: Preferences,
    options: BTreeMap<String, String>, channel: update::Channel,
    running: bool, stage: String, last_exit: Option<i32>,
}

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
fn allowed(key: &str, value: &str) -> bool { OPTIONS.iter().any(|(k, _, values)| *k == key && values.contains(&value)) }
fn read_options(root: &Path) -> BTreeMap<String, String> {
    let original = parse_ini(&fs::read_to_string(root.join("options.ini")).unwrap_or_default());
    OPTIONS.iter().map(|(k, default, _)| (k.to_string(), original.get(*k).cloned().unwrap_or_else(|| default.to_string()))).collect()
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
    Ok(Snapshot { root: root.display().to_string(), engine_version, launcher_version: env!("CARGO_PKG_VERSION").into(), ready: root_ready(root), game_valid: regular_game(Path::new(&game_dir)), game_dir, preferences: read_prefs(root), options: read_options(root), channel: update::load_channel(root)?, running, stage, last_exit: runner.last_exit })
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
    if !PROFILES.contains(&preferences.profile.as_str()) || !["off", "simple", "full"].contains(&preferences.hud.as_str()) { bail!("Unsupported LMB profile or HUD mode") }
    for (k, v) in &options { if !allowed(k, v) { bail!("Unsupported LMB option: {k}={v}") } }
    let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    if state.runner.lock().unwrap_or_else(|e| e.into_inner()).running()? { bail!("Close the game before changing launch settings.") }
    let p = state.root.join("options.ini");
    let mut edits = options; edits.insert("updates".into(), "off".into());
    let text = merge_ini(&fs::read_to_string(&p).unwrap_or_default(), &edits);
    write_text(&p, &text)?;
    write_text(&state.root.join("allan-lmb-preferences.json"), &serde_json::to_string_pretty(&preferences)?)
})()) }

fn launch_args(root: &Path, profile: &str) -> Result<Vec<std::ffi::OsString>> {
    if !PROFILES.contains(&profile) { bail!("Unknown LMB launch profile") }
    let mut args: Vec<std::ffi::OsString> = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"].into_iter().map(Into::into).collect();
    args.push(root.join("bin/launch.ps1").into_os_string());
    args.push("-NoAutoPreset".into());
    if profile == "Custom (Series S)" { args.push("-SeriesS".into()); }
    else if profile != "Custom (Series X)" { args.push("-Profile".into()); args.push(profile.into()); }
    args.push("-ProgressFile".into()); args.push(root.join("logs/allan-launch-progress.txt").into_os_string());
    Ok(args)
}

fn powershell() -> PathBuf { std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join(r"System32\WindowsPowerShell\v1.0\powershell.exe") }

#[tauri::command]
fn play(state: State<'_, Launcher>) -> Reply<()> { reply((|| {
    let _guard = state.operation.lock().unwrap_or_else(|e| e.into_inner());
    let mut runner = state.runner.lock().unwrap_or_else(|e| e.into_inner());
    if runner.running()? { bail!("LMB is already running") }
    let root = &state.root;
    if !root_ready(root) { bail!("Place the launcher beside the LMB package's bin folder.") }
    if !regular_game(Path::new(&read_game(root))) { bail!("Choose the game folder first.") }
    let prefs = read_prefs(root);
    let args = launch_args(root, &prefs.profile)?;
    fs::create_dir_all(root.join("logs"))?;
    let progress = root.join("logs/allan-launch-progress.txt");
    fs::write(progress, "starting\n")?;
    let log = fs::File::create(root.join("logs/allan-launcher.log"))?;
    let mut command = Command::new(powershell());
    command.args(args).current_dir(root).stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    command.env("LARP_PERF_OVERLAY", match prefs.hud.as_str() { "full" => "medium", "simple" => "mini", _ => "0" });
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

fn main() {
    // Installed beside the official package, with a separate user-data root.
    let root = std::env::var_os("ALLAN_LMB_ROOT").map(PathBuf::from).or_else(|| std::env::current_exe().ok()?.parent().map(Path::to_owned)).expect("Cannot locate launcher folder");
    tauri::Builder::default().plugin(tauri_plugin_dialog::init())
        .manage(Launcher { root, runner: Mutex::new(Runner::default()), operation: Mutex::new(()) })
        .invoke_handler(tauri::generate_handler![bootstrap, save_game_dir, save_preferences, play, open_folder, set_channel, check_update, install_update])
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
        assert!(custom.contains(&"-SeriesS".into())); assert!(!custom.contains(&"-Profile".into()));
        let preset = launch_args(root, "PS5 Pro").unwrap();
        assert!(preset.windows(2).any(|w| w[0] == "-Profile" && w[1] == "PS5 Pro"));
        assert!(launch_args(root, "Allan Bestia").is_err());
    }
}
