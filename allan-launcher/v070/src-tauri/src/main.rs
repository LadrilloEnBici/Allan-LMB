#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[path = "../../../src-tauri/src/saves.rs"]
mod saves;
mod direct;
use anyhow::{Context, Result, ensure, bail};
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,fs,io::Read,path::{Path,PathBuf},process::Command,sync::Mutex,time::Duration};
use tauri::State;
use toml::{Table as DocumentMut,Value};
type Reply<T> = std::result::Result<T,String>;
fn reply<T>(r:Result<T>)->Reply<T>{r.map_err(|e|format!("{e:#}"))}
struct App {root:PathBuf, op:Mutex<()>}
const BASE:&str="0.7.0-hotfix2";
const FILES:[(&str,&str);2]=[

("bin/larp.exe","4f74c8eb8922a5d3a26970bd2b92ca4ae2e774a615e74fb2e131149c58fd499e"),
("bin/larp-znver5.exe","c511c0b14676edbb479839a132c331a9f6aaba0efab4d1b5918836fb8493919d")];
fn config(root:&Path)->Result<DocumentMut>{ Ok(fs::read_to_string(root.join("lmb.toml"))?.parse()?) }
fn read_game(root:&Path)->String{
    #[cfg(test)] if !root.join("lmb.toml").exists(){return fs::read_to_string(root.join("game-dir.txt")).unwrap_or_default().trim().to_owned()}
    config(root).ok().and_then(|d|d.get("meta")?.get("game_dir")?.as_str().map(str::to_owned)).unwrap_or_default()
}
fn current(doc:&DocumentMut, key:&str)->Option<String>{
    let (s,k)=key.split_once('.')?; let v=doc.get(s)?.get(k)?;
    if let Some(s)=v.as_str(){Some(s.into())}else if let Some(i)=v.as_integer(){Some(i.to_string())}else{v.as_bool().map(|b|b.to_string())}
}
const FIELDS:&[(&str,&[&str])]=&[
("graphics.frame_generator",&["dlss","fsr","mvfg","ditto"]),
("graphics.frame_generation",&["off","2x","3x","4x","5x","6x"]),
("graphics.streamline",&["auto","on","off"]),
("graphics.mfg_unlocker",&["auto","on","off"]),
("graphics.xess_fg",&["auto","on","off"]),
("graphics.upscaler",&["dlss","dlss-rr","fsr","xess","off"]),
("graphics.upscaler_mode",&["native","quality","balanced","performance"]),
("graphics.rr_mode",&["default","native","quality","balanced","performance"]),
("graphics.rt_ultra",&["off","crisp","max","auto"]),
("graphics.rt_gi_ultra",&["true","false"]),
("graphics.sharpen_mode",&["off","cas","nis"]),
("overrides.LARP_DLSS_RR_PRESET",&["default","d","e","f"]),
("graphics.reflex",&["off","on","boost"]),
("display.resolution",&["match_monitor","1280x720","1664x936","1920x1080","2560x1080","2560x1440","3440x1440","3840x1600","3840x2160","5120x1440"]),
("display.frame_rate",&["0","30","40","60","120"]),
("display.window_mode",&["borderless","fullscreen","windowed"]),
("display.vsync",&["true","false"]),
("display.hdr",&["true","false"]),
("graphics.vignette",&["true","false"]),
("graphics.depth_of_field",&["true","false"]),
("graphics.heatwave",&["true","false"]),
("graphics.aniso_16",&["true","false"]),
("graphics.weather_fix",&["true","false"]),
("graphics.rr_rt_blend",&["off","on"]),
("controls.kbm_enabled",&["true","false"]),
("controls.keyboard_driving",&["true","false"]),
("controls.mixed_input",&["true","false"]),
("controls.prompts",&["auto","xbox","playstation","keys"]),
("controls.native_aim",&["true","false"]),
("controls.invert_y",&["true","false"]),
("controls.menu_mouse",&["true","false"]),
("controls.ds_haptics",&["true","false"]),
("controls.ds_triggers",&["true","false"]),
("controls.ds_trigger_strength",&["0","25","50","75","100"]),
("controls.ds_lightbar",&["true","false"]),
("controls.ds_touchpad_map",&["true","false"]),
("ui.perf_overlay",&["off","mini","medium","full"]),
("ui.overlay_style",&["quick","full"]),
("graphics.vram_limit",&["off","90","85","80","75","70","65","60","55","50"]),
("graphics.low_memory",&["auto","on","off"]),
("graphics.prewarm_tier",&["full","fast"]),
("ui.panel_color",&["graphite","plum","violet","wine","black","navy"]),
("ui.panel_corner",&["top-left","top-right","bottom-left","bottom-right"]),
("ui.panel_opacity",&["50","60","75","90","100"]),
("ui.panel_scale",&["75","100","125","150"]),
("ui.check_updates",&["false"]),
];
fn apply(doc:&mut DocumentMut, edits:&BTreeMap<String,String>)->Result<()>{
    for (key,v) in edits{
        ensure!(FIELDS.iter().any(|(k,vs)|*k==key&&vs.contains(&v.as_str())),"Unsupported native option: {key}={v}");
        let (s,k)=key.split_once('.').unwrap();
        if s=="overrides"{
            let tbl=doc.entry("overrides").or_insert_with(||Value::Table(toml::Table::new())).as_table_mut().context("Invalid overrides table")?;
            if v=="default"{tbl.remove(k);}else{tbl.insert(k.to_owned(),Value::String(v.clone()));}
            continue;
        }
        let old=doc.get(s).and_then(|t|t.get(k)).context(format!("Missing native setting: {key}"))?;
        let new=if old.is_integer(){Value::Integer(v.parse::<i64>()?)}else if old.is_bool(){Value::Boolean(v.parse::<bool>()?)}else if old.is_str(){Value::String(v.clone())}else{bail!("Unknown native field type: {key}")};
        *doc.get_mut(s).and_then(Value::as_table_mut).and_then(|t|t.get_mut(k)).context("Missing native field")?=new;
    }
    let fg=current(doc,"graphics.frame_generator").unwrap_or_default();
    let factor=current(doc,"graphics.frame_generation").unwrap_or_default();
    if edits.contains_key("graphics.frame_generator")||edits.contains_key("graphics.frame_generation")||edits.contains_key("graphics.mfg_unlocker"){
        ensure!(factor=="off"||factor=="2x"||fg=="mvfg"||(fg=="dlss"&&current(doc,"graphics.mfg_unlocker").as_deref()!=Some("off")),"Select MVFG for 3x–6x, or DLSS with native MFG Unlocker enabled. FSR is 2x only.");
    }
    Ok(())
}
fn patch_text(raw:&str,expected:&DocumentMut,edits:&BTreeMap<String,String>)->Result<String>{
    let mut section=String::new();let mut seen=std::collections::BTreeSet::new();let mut output=String::new();
    for line in raw.split_inclusive('\n'){
        let trimmed=line.trim();
        if trimmed.starts_with('[')&&trimmed.ends_with(']'){section=trimmed.trim_matches(['[',']']).to_string();}
        if let Some((key,rhs))=trimmed.split_once('='){
            let k=key.trim();
            if !k.starts_with('#'){
                let full=format!("{section}.{k}");
                if edits.contains_key(&full){
                    seen.insert(full);
                    if let Some(val)=expected.get(&section).and_then(|t|t.get(k)){
                        let encoded=val.to_string();
                        let suffix=comment_suffix(rhs);
                        let ending=if line.ends_with("\r\n"){"\r\n"}else if line.ends_with('\n'){"\n"}else{""};
                        output.push_str(&format!("{k} = {encoded}{suffix}{ending}"));
                    }
                    continue;
                }
            }
        }
        output.push_str(line);
    }
    let missing_overrides:Vec<(&String,&String)>=edits.iter().filter(|(k,_)|k.starts_with("overrides.")&&!seen.contains(*k)).collect();
    if !missing_overrides.is_empty(){
        let mut add=String::new();
        for (full,v) in &missing_overrides{
            seen.insert((*full).clone());
            if v.as_str()!="default"{
                let k=full.strip_prefix("overrides.").unwrap();
                add.push_str(&format!("{k} = \"{v}\"\n"));
            }
        }
        if !add.is_empty(){
            if let Some(pos)=output.find("[overrides]"){
                let after=output[pos..].find('\n').map(|i|pos+i+1).unwrap_or(output.len());
                output.insert_str(after,&add);
            }else{
                if !output.ends_with('\n'){output.push('\n');}
                output.push_str("\n[overrides]\n");
                output.push_str(&add);
            }
        }
    }
    ensure!(seen.len()==edits.len(),"Config layout changed; restore a valid Hotfix 2 configuration");
    let parsed:DocumentMut=output.parse()?;
    let norm=|d:&DocumentMut|{let mut c=d.clone();if c.get("overrides").and_then(Value::as_table).is_some_and(|t|t.is_empty()){c.remove("overrides");}c};
    ensure!(norm(&parsed)==norm(expected),"Config patch would change unrelated settings");
    Ok(output)
}
fn verify(root:&Path)->Result<()>{
    for (name,expected) in FILES{let mut f=fs::File::open(root.join(name))?;let mut h=Sha256::new();std::io::copy(&mut f,&mut h)?;ensure!(format!("{:x}",h.finalize())==expected,"Pinned base verification failed: {name}");}
    Ok(())
}
fn comment_suffix(rhs:&str)->String{
    let mut quote=None;let mut esc=false;
    for (i,c) in rhs.char_indices(){
        if esc{esc=false;continue}
        match quote{
            Some(q) if c=='\\' && q=='"'=>esc=true,
            Some(q) if c==q=>quote=None,
            None if c=='"'||c=='\''=>quote=Some(c),
            None if c=='#'=>return format!(" {}",&rhs[i..]),
            _=>{}
        }
    }
    String::new()
}
fn running()->Result<bool>{
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot,Process32FirstW,Process32NextW,PROCESSENTRY32W,TH32CS_SNAPPROCESS};
    const NAMES:&[&str]=&["larp.exe","larp-znver5.exe","larp-launcher.exe","larp-alderlake.exe","allan.exe","allan-znver5.exe","vodka.exe","vodka-znver5.exe"];
    let snap=unsafe{CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0)}?;
    let mut entry=PROCESSENTRY32W{dwSize:std::mem::size_of::<PROCESSENTRY32W>() as u32,..Default::default()};
    let mut found=false;
    unsafe{
        if Process32FirstW(snap,&mut entry).is_ok(){
            loop{
                let len=entry.szExeFile.iter().position(|&c|c==0).unwrap_or(entry.szExeFile.len());
                let name=String::from_utf16_lossy(&entry.szExeFile[..len]);
                if NAMES.iter().any(|n|name.eq_ignore_ascii_case(n)){found=true;break;}
                if Process32NextW(snap,&mut entry).is_err(){break;}
            }
        }
        let _=CloseHandle(snap);
    }
    Ok(found)
}
fn guarded<T>(app:&App,f:impl FnOnce(&Path)->Result<T>)->Result<T>{
    use std::os::windows::fs::{OpenOptionsExt,MetadataExt};
    let _op=app.op.lock().unwrap_or_else(|e|e.into_inner());
    let p=app.root.join(".launcher-start.lock");
    if let Ok(m)=fs::symlink_metadata(&p){ensure!(m.is_file()&&m.file_attributes()&0x400==0,"Unsafe native lock")}
    let _lock=fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(p).context("Close native LMB first")?;
    ensure!(!running()?,"Close native LMB and the game before making changes");
    f(&app.root)
}
fn mfg_override_warning(root:&Path)->Option<String>{
    let raw=fs::read_to_string(root.join("bin/RTXMFG-Universal.json")).ok()?;
    let v:serde_json::Value=serde_json::from_str(&raw).ok()?;
    if v.get("followGame").and_then(|x|x.as_bool())==Some(false){
        let mult=v.get("multiplier").and_then(|x|x.as_u64()).unwrap_or(2);
        return Some(format!("MFG Unlocker (bin/RTXMFG-Universal.json) has followGame=false and is forcing {mult}x, overriding lmb.toml's multiplier. Press Backspace in-game (or set followGame=true) to let launcher/game settings control it."));
    }
    None
}
#[derive(Serialize)]struct Runtimes{dlss:bool,fsr:bool,xess:bool,xefg:bool,mfg:bool,heap_helper:bool}
fn probe_runtimes(root:&Path)->Runtimes{
    let bin=root.join("bin");
    let dlss=bin.join("streamline/sl.interposer.dll").is_file()&&bin.join("streamline/nvngx_dlss.dll").is_file();
    let fsr=bin.join("fsr/amd_fidelityfx_loader_dx12.dll").is_file();
    let xess=bin.join("xess/libxess.dll").is_file()||bin.join("libxess.dll").is_file();
    let xefg=bin.join("xess/libxess_fg.dll").is_file()||bin.join("mfg/RTXMFG-XeSS/libxess_fg.dll").is_file()||bin.join("libxess_fg.dll").is_file();
    let mfg=bin.join("mfg/MFGUnlocker.dll").is_file()||bin.join("mfg/winmm.dll").is_file()||bin.join("winmm.dll").is_file();
    let heap_helper=root.join("allan-nvidia-heap.exe").is_file()||root.parent().and_then(Path::parent).is_some_and(|p|p.join("allan-nvidia-heap.exe").is_file());
    Runtimes{dlss,fsr,xess,xefg,mfg,heap_helper}
}
fn read_fps_series(root:&Path)->Vec<f32>{
    use std::io::{Seek,SeekFrom};
    let p=root.join("logs/play.log.err");
    let Ok(mut f)=fs::File::open(&p) else{return Vec::new()};
    let Ok(meta)=f.metadata() else{return Vec::new()};
    if meta.len()>192*1024{let _=f.seek(SeekFrom::End(-192*1024));}
    let mut buf=Vec::new();if f.read_to_end(&mut buf).is_err(){return Vec::new()}
    let text=String::from_utf8_lossy(&buf);
    let mut vals=Vec::new();
    for line in text.lines(){
        if let Some(idx)=line.find(" fps, "){
            let head=&line[..idx];
            if let Some(tok)=head.split_whitespace().last(){
                if let Ok(v)=tok.parse::<f32>(){if v.is_finite()&&v>0.1&&v<500.0{vals.push((v*10.0).round()/10.0);}}
            }
        }
    }
    if vals.len()>20{vals.drain(..vals.len()-20);}
    vals
}
#[derive(Serialize)]struct Snapshot{game_dir:String, options:BTreeMap<String,String>,setup_done:bool,console:String,title_id:Option<String>,root:String,mfg_override:Option<String>,runtimes:Runtimes,fps_series:Vec<f32>,last_exit:Option<i64>}
#[tauri::command]fn bootstrap(app:State<App>)->Reply<Snapshot>{reply((||{
    let doc=config(&app.root)?;
    ensure!(current(&doc,"meta.last_version").as_deref()==Some(BASE),"Expected native 0.7.0-hotfix2 configuration");
    let last_exit=fs::read_to_string(app.root.join("logs/session.json")).ok().and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v|v["exit_code"].as_i64());
    let mut options:BTreeMap<String,String>=FIELDS.iter().filter_map(|(key,_)|Some((key.to_string(),current(&doc,key)?))).collect();
    options.entry("overrides.LARP_DLSS_RR_PRESET".into()).or_insert_with(||"default".into());
    Ok(Snapshot{game_dir:read_game(&app.root),options,setup_done:current(&doc,"meta.setup_done").as_deref()==Some("true"),console:current(&doc,"meta.console").unwrap_or_default(),title_id:saves::title_id(&app.root).ok(),root:app.root.display().to_string(),mfg_override:mfg_override_warning(&app.root),runtimes:probe_runtimes(&app.root),fps_series:read_fps_series(&app.root),last_exit})
})())}
fn persist_config(root:&Path,raw:&str,text:&str)->Result<()>{
    if raw==text{return Ok(())}
    use std::os::windows::fs::MetadataExt;
    let p=root.join("lmb.toml");
    let m=fs::symlink_metadata(&p)?;ensure!(m.is_file()&&m.file_attributes()&0x400==0,"Unsafe config");
    fs::create_dir_all(root.join("settings-backup"))?;
    let backup=tempfile::Builder::new().prefix("allan-config-before-").suffix(".toml").tempfile_in(root.join("settings-backup"))?;
    fs::write(backup.path(),raw)?;backup.keep().map_err(|e|e.error)?;
    let tmp=tempfile::NamedTempFile::new_in(root)?;fs::write(tmp.path(),text)?;tmp.persist(p).map_err(|e|e.error)?;Ok(())
}
#[tauri::command]fn settings(app:State<App>,edits:BTreeMap<String,String>)->Reply<()>{reply(guarded(&app,|root|{
    let raw=fs::read_to_string(root.join("lmb.toml"))?;
    let mut doc:DocumentMut=raw.parse()?;direct::ensure_config(&doc)?;apply(&mut doc,&edits)?;
    let text=patch_text(&raw,&doc,&edits)?;persist_config(root,&raw,&text)
}))}
#[tauri::command]fn setup(app:State<App>,game_dir:String,console:String)->Reply<()>{reply(guarded(&app,|root|{
    ensure!(matches!(console.as_str(),"series-s"|"series-x"),"Select Series S or Series X");
    let exe=direct::title_exe(Path::new(&game_dir))?;
    let game=exe.parent().context("Invalid game directory")?.to_string_lossy().to_string();
    let raw=fs::read_to_string(root.join("lmb.toml"))?;
    let mut doc:DocumentMut=raw.parse()?;direct::ensure_config(&doc)?;
    let edits=BTreeMap::from([("meta.game_dir".into(),game.clone()),("meta.console".into(),console.clone()),("meta.profile".into(),"custom".into()),("meta.setup_done".into(),"true".into())]);
    let meta=doc.get_mut("meta").and_then(Value::as_table_mut).context("Missing native metadata")?;
    meta.insert("game_dir".into(),Value::String(game));meta.insert("console".into(),Value::String(console));meta.insert("profile".into(),Value::String("custom".into()));meta.insert("setup_done".into(),Value::Boolean(true));
    let text=patch_text(&raw,&doc,&edits)?;persist_config(root,&raw,&text)
}))}
#[tauri::command]fn play(app:State<App>)->Reply<u32>{reply(guarded(&app,|root|{
    let doc=config(root)?;direct::ensure_config(&doc)?;
    ensure!(current(&doc,"meta.setup_done").as_deref()==Some("true"),"Choose a game folder and console in Allan first");
    direct::verify_package(root)?;direct::spawn(root,&doc)
}))}
#[tauri::command]fn hardware(app:State<App>)->Reply<direct::Hardware>{reply((||{verify(&app.root)?;direct::hardware(&app.root)})())}
#[tauri::command]fn launch_status(app:State<App>)->Reply<String>{reply((||{
    let active=running()?;
    let session=fs::read_to_string(app.root.join("logs/session.json")).ok().and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok());
    let progress=fs::read_to_string(app.root.join("logs/prewarm-progress.json")).ok().and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok());
    if active{return Ok(progress.and_then(|p|p["message"].as_str().map(str::to_owned)).unwrap_or_else(||"LMB engine running".into()))}
    Ok(if let Some(s)=session{if let Some(code)=s["exit_code"].as_i64(){format!("Engine closed (exit {code})")}else{"Engine not running".into()}}else{"Ready to start".into()})
})())}
#[tauri::command]fn logs(app:State<App>)->Reply<String>{reply((||{
    let mut paths=fs::read_dir(app.root.join("logs"))?.filter_map(|e|e.ok()).filter(|e|e.path().extension().is_some_and(|x|x=="log"||x=="err")).collect::<Vec<_>>();
    paths.sort_by_key(|e|e.metadata().and_then(|m|m.modified()).ok());
    let mut lines=Vec::new();for e in paths.iter().rev().take(4){let f=fs::File::open(e.path())?;let len=f.metadata()?.len();use std::io::{Seek,SeekFrom};let mut f=f; if len>256*1024{f.seek(SeekFrom::End(-256*1024))?;}let mut b=Vec::new();f.take(256*1024).read_to_end(&mut b)?;let s=String::from_utf8_lossy(&b);
    let x=s.lines().filter(|line|{let l=line.to_ascii_lowercase();l.contains("frame generation")||l.contains("fg_state")||l.contains("mfg unlocker")||l.contains("mvfg")||l.contains("xess")||l.contains("xefg")||l.contains("xemfg")||l.contains("nvprofile")||l.contains("vram")||l.contains("device removed")||l.contains("stutter")}).rev().take(25).map(|l|l.chars().take(500).collect::<String>()).collect::<Vec<_>>(); if !x.is_empty(){lines.push(format!("{}:\n{}",e.file_name().to_string_lossy(),x.into_iter().rev().collect::<Vec<_>>().join("\n")));}}
    Ok(if lines.is_empty(){"No relevant engine log yet. Run the game once.".into()}else{lines.join("\n\n")})
})())}
#[tauri::command]fn check_base(app:State<App>)->Reply<String>{reply(direct::verify_package(&app.root).map(|n|format!("Verified {n} engine and runtime files: {BASE}")))}
#[tauri::command]async fn check_update()->Reply<String>{tauri::async_runtime::spawn_blocking(||reply((||{
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).user_agent("Alan-LMB-v070").build()?;
    let release:serde_json::Value=client.get("https://api.github.com/repos/LadrilloEnBici/Allan-LMB/releases/latest").send()?.error_for_status()?.json()?;
    let tag=release["tag_name"].as_str().context("No release tag")?;
    // Old 0.6.x engine-only or portable assets must never replace the v070 pair.
    Ok(format!("Latest stable Allan release: {tag}. This test build does not install releases automatically. A new v0.7-compatible complete package must be validated before enabling installation."))
})())).await.map_err(|e|e.to_string())?}
#[tauri::command]fn release_page()->Reply<()>{reply(Command::new("explorer.exe").arg("https://github.com/LadrilloEnBici/Allan-LMB/releases").spawn().map(|_|()).map_err(Into::into))}
#[tauri::command]fn run_heap_helper(app:State<App>)->Reply<String>{reply((||{
    let candidates=[app.root.join("allan-nvidia-heap.exe"),app.root.parent().unwrap_or(&app.root).join("allan-nvidia-heap.exe"),app.root.parent().and_then(Path::parent).unwrap_or(&app.root).join("allan-nvidia-heap.exe")];
    let helper=candidates.into_iter().find(|p|p.is_file()).context("allan-nvidia-heap.exe not found next to the launcher")?;
    Command::new("explorer.exe").arg(&helper).spawn().context("Starting NVIDIA shader heap helper")?;
    Ok("Launched NVIDIA shader heap helper. Accept the Administrator prompt to apply 2048 MiB.".into())
})())}
#[tauri::command]fn save_info(app:State<App>)->Reply<saves::Info>{reply(guarded(&app,saves::info))}
#[tauri::command]fn preview_save(app:State<App>,path:String)->Reply<saves::Preview>{reply(guarded(&app,|r|saves::preview(r,Path::new(&path))))}
#[tauri::command]fn export_save(app:State<App>,path:String,selected:Vec<String>)->Reply<()>{reply(guarded(&app,|r|saves::export(r,Path::new(&path),&selected)))}
#[tauri::command]fn import_save(app:State<App>,path:String,selected:Vec<String>,replace:bool,fingerprint:String)->Reply<String>{reply(guarded(&app,|r|saves::import(r,Path::new(&path),&selected,replace,&fingerprint)))}
#[tauri::command]fn capture_profile(app:State<App>,profile:String)->Reply<()>{reply(guarded(&app,|r|saves::capture(r,&profile)))}
#[tauri::command]fn restore_profile(app:State<App>,profile:String)->Reply<String>{reply(guarded(&app,|r|saves::restore(r,&profile)))}
fn main(){
    let root=std::env::current_exe().expect("launcher path").parent().unwrap().to_owned();
    if !root.join("lmb.toml").exists() && verify(&root).is_ok(){let _=std::fs::OpenOptions::new().write(true).create_new(true).open(root.join("lmb.toml")).and_then(|mut f|{use std::io::Write;f.write_all(include_bytes!("stock-v070.toml"))});}
    tauri::Builder::default().plugin(tauri_plugin_dialog::init()).manage(App{root,op:Mutex::new(())})
    .invoke_handler(tauri::generate_handler![bootstrap,settings,setup,play,hardware,launch_status,logs,check_base,check_update,release_page,run_heap_helper,save_info,preview_save,export_save,import_save,capture_profile,restore_profile])
    .run(tauri::generate_context!()).expect("Alan LMB startup");
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn edits_preserve_unknown_and_types(){
 let mut d:DocumentMut = "[graphics]\nframe_generator = 'dlss'\nframe_generation = 'off'\nmfg_unlocker = 'auto'\nother = 7\n[display]\nframe_rate = 0\n[ui]\ncheck_updates = true\n".parse().unwrap(); apply(&mut d,&BTreeMap::from([("graphics.frame_generator".into(),"mvfg".into()),("graphics.frame_generation".into(),"4x".into()),("display.frame_rate".into(),"30".into()),("ui.check_updates".into(),"false".into())])).unwrap(); assert_eq!(d["graphics"]["other"].as_integer(),Some(7)); assert_eq!(d["display"]["frame_rate"].as_integer(),Some(30)); assert_eq!(d["ui"]["check_updates"].as_bool(),Some(false)); assert!(apply(&mut d,&BTreeMap::from([("graphics.frame_generator".into(),"fsr".into())])).is_err());
 }
 #[test]fn native_hotfix_fixture_roundtrip(){
    let Some(root)=std::env::var_os("ALAN_V070_TEST_ROOT").map(PathBuf::from) else{return};
    verify(&root).unwrap(); direct::verify_package(&root).unwrap(); let hw=direct::hardware(&root).unwrap(); println!("Detected GPU: {} ({} MiB), CPU variant {}",hw.gpu,hw.vram_mib,hw.cpu_variant); let actual=config(&root).unwrap(); let plan=direct::plan(&root,&actual,"x86-64-v3",Path::new(r"C:\Users\Example\AppData\Local")).unwrap(); assert!(plan.exe.ends_with("larp.exe")); assert!(plan.args.iter().any(|a|a=="--execute"));
    let raw=fs::read_to_string(root.join("lmb.toml")).unwrap();
    let mut doc:DocumentMut=raw.parse().unwrap();let edits=BTreeMap::from([("graphics.frame_generator".into(),"mvfg".into()),("graphics.frame_generation".into(),"3x".into()),("ui.panel_color".into(),"violet".into()),("display.frame_rate".into(),"30".into()),("graphics.vram_limit".into(),"85".into())]);
    apply(&mut doc,&edits).unwrap();
    let patched=patch_text(&raw,&doc,&edits).unwrap();
    assert!(patched.contains("frame_generation = \"3x\""));assert_eq!(fs::read_to_string(root.join("lmb.toml")).unwrap(),raw);
    let t=tempfile::tempdir().unwrap();let dest=t.path().join("isolated");fs::create_dir(&dest).unwrap();fs::write(dest.join("lmb.toml"),raw).unwrap();
    let archive=t.path().join("copy.allansave");saves::export(&root,&archive,&[]).unwrap();
    let before=saves::preview(&root,&archive).unwrap();
    let json=serde_json::to_value(&before).unwrap();let fp=json["fingerprint"].as_str().unwrap();
    let files=json["file_count"].as_u64().unwrap();assert!(files>0);
    saves::import(&dest,&archive,&[],true,fp).unwrap();
    let after=saves::preview(&dest,&dest.join("data").join(saves::title_id(&dest).unwrap())).unwrap();
    assert_eq!(serde_json::to_value(after).unwrap()["fingerprint"],fp);
    saves::capture(&dest,"default").unwrap();saves::restore(&dest,"default").unwrap();
    let again=saves::preview(&root,&root.join("data").join(saves::title_id(&root).unwrap())).unwrap();
    assert_eq!(serde_json::to_value(again).unwrap()["fingerprint"],fp);
    println!("Verified {files} real save files via isolated archive roundtrip; source untouched.");
 }
}



