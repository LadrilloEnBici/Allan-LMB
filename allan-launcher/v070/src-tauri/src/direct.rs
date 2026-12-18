use super::{BASE,DocumentMut,current};
use anyhow::{Context,Result,ensure};
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,ffi::OsString,fs,path::{Path,PathBuf,Component},process::{Command,Stdio},time::{SystemTime,UNIX_EPOCH}};
use std::os::windows::process::CommandExt;
const HASH:&str="362ce702d76aa6ec982d36613142b8b4407a7c4ec8664862962a4433d9e360c3";
const MANIFEST_HASH:&str="e936bb4d8018f76bbd751a6ccb62e9b85d8d3dd5264636aa2ce97427af2067ce";

pub fn title_exe(game:&Path)->Result<PathBuf>{
    ensure!(game.is_absolute()&&game.is_dir(),"Choose an absolute game folder");
    let game=game.canonicalize()?;
    let xml=fs::read_to_string(game.join("MicrosoftGame.config")).context("Game folder must contain MicrosoftGame.config")?;
    let mut reader=quick_xml::Reader::from_str(&xml);
    let mut all=Vec::new();let mut scarlett=Vec::new();let mut inside=false;
    loop{
        use quick_xml::events::Event;
        match reader.read_event()?{
            Event::Start(e) if e.name().as_ref()=="ExecutableList"=>inside=true,
            Event::End(e) if e.name().as_ref()=="ExecutableList"=>inside=false,
            Event::Start(e)|Event::Empty(e) if inside&&e.name().as_ref()=="Executable"=>{
                let mut name=None;let mut family=None;let mut dev=false;
                for a in e.attributes(){let a=a?;let v=a.unescape_value()?.into_owned();match a.key.as_ref(){"Name"=>name=Some(v),"TargetDeviceFamily"=>family=Some(v),"IsDevOnly"=>dev=v.eq_ignore_ascii_case("true"),_=>{}}}
                if dev{continue}
                if let Some(name)=name{
                    let rel=Path::new(&name);
                    ensure!(rel.components().count()==1&&matches!(rel.components().next(),Some(Component::Normal(_)))&&rel.extension().is_some_and(|e|e.eq_ignore_ascii_case("exe")),"Unsafe title executable name in manifest");
                    if game.join(rel).is_file(){let p=game.join(rel).canonicalize()?;ensure!(p.starts_with(&game),"Title executable leaves the game folder");all.push(p.clone());if family.as_deref().is_some_and(|f|f.eq_ignore_ascii_case("scarlett")){scarlett.push(p)}}
                }
            }
            Event::Eof=>break,_=>{}
        }
    }
    let mut choices=if scarlett.is_empty(){all}else{scarlett};choices.sort();choices.dedup();
    ensure!(choices.len()==1,"Expected one installed console executable in MicrosoftGame.config; found {}",choices.len());
    // Preserve the normal DOS path form used by the official launcher rather than the
    // verbatim canonical path, which some title APIs cannot handle.
    let leaf=choices[0].file_name().context("Missing executable name")?;
    let original=PathBuf::from(xml_game_path(game.as_os_str()));
    Ok(original.join(leaf))
}
fn xml_game_path(p:&std::ffi::OsStr)->String{
    let s=p.to_string_lossy();
    if let Some(rest)=s.strip_prefix(r"\\?\UNC\"){format!(r"\\{rest}")}else{s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()}
}
pub fn ensure_config(doc:&DocumentMut)->Result<()>{
    ensure!(current(doc,"meta.schema_version").as_deref()==Some("1")&&current(doc,"meta.last_version").as_deref()==Some(BASE)&&current(doc,"meta.cache_epoch").as_deref()==Some("v070-a")&&current(doc,"meta.shader_hash").as_deref()==Some(HASH),"Unsupported config/cache identity; keep the official Hotfix 2 settings.");
    ensure!(current(doc,"ui.check_updates").as_deref()==Some("false"),"Disable upstream automatic updates in the configuration before launching this pinned test.");
    Ok(())
}
pub fn cache_path(doc:&DocumentMut,local:&Path)->Result<PathBuf>{
    let c=current(doc,"meta.cache_dir").unwrap_or_default();
    if c.is_empty(){return Ok(local.join("larp-more-better").join("cache-v07"))}
    let p=PathBuf::from(c);
    ensure!(p.is_absolute(),"Custom cache path must be absolute; choose the native default instead.");
    let bad=p.components().any(|c|c.as_os_str().to_string_lossy().eq_ignore_ascii_case("cache-v06")||c.as_os_str().to_string_lossy().eq_ignore_ascii_case("shared-cache-v06"));
    ensure!(!bad,"The v0.6 cache cannot be reused on v0.7");
    Ok(p)
}
#[derive(Debug)]
pub struct Plan{pub exe:PathBuf,pub args:Vec<OsString>,pub env:BTreeMap<String,PathBuf>,pub root:PathBuf}
pub fn plan(root:&Path,doc:&DocumentMut,variant:&str,local:&Path)->Result<Plan>{
    ensure_config(doc)?;
    let console=current(doc,"meta.console").context("Select a console profile")?;
    ensure!(matches!(console.as_str(),"series-s"|"series-x"),"Unsupported console profile");
    let game=PathBuf::from(current(doc,"meta.game_dir").unwrap_or_default());
    let title=title_exe(&game)?;
    let exe=root.join("bin").join(if variant=="znver5"{"larp-znver5.exe"}else{"larp.exe"});
    let mut args:Vec<OsString>=vec!["run".into(),title.into_os_string(),"--execute".into(),"--console".into(),console.into(),"--config".into(),root.join("lmb.toml").into_os_string(),"--progress-file".into(),root.join("logs").join("prewarm-progress.json").into_os_string()];
    for (key,flag) in [("graphics.stream_budget","--stream-budget"),("graphics.card_budget","--card-budget")]{
        if let Some(v)=current(doc,key){let n=v.parse::<u32>().context("Invalid native memory budget")?;if n>0{args.extend([flag.into(),n.to_string().into()]);}}
    }
    args.push("--".into());
    let mut env=BTreeMap::from([("LARP_CACHE_DIR".into(),cache_path(doc,local)?),("LARP_DATA_DIR".into(),root.join("data"))]);
    if root.join("bin").join("streamline").is_dir(){env.insert("LARP_STREAMLINE_DIR".into(),root.join("bin").join("streamline"));}
    Ok(Plan{exe,args,env,root:root.to_owned()})
}
fn clean_command(exe:&Path,root:&Path)->Command{
    let mut c=Command::new(exe);c.current_dir(root);
    for(k,_)in std::env::vars_os(){let s=k.to_string_lossy().to_ascii_uppercase();if s.starts_with("LARP_")||s.starts_with("ALLAN_LMB_")||s.starts_with("LMB_LAUNCHER_"){c.env_remove(k);}}
    c.creation_flags(0x08000000);c
}
pub fn cpu_variant(root:&Path)->Result<String>{
    let out=clean_command(&root.join("bin/larp.exe"),root).arg("cpu-variant").output()?;
    ensure!(out.status.success(),"CPU variant check failed");
    let s=String::from_utf8_lossy(&out.stdout);
    let v=s.trim();
    ensure!(matches!(v,"x86-64-v3"|"znver5"|"alderlake"),"Unknown CPU variant: {v}");
    Ok(if v=="alderlake"{"x86-64-v3".into()}else{v.into()})
}
fn hash(path:&Path)->Result<String>{let mut f=fs::File::open(path)?;let mut h=Sha256::new();std::io::copy(&mut f,&mut h)?;Ok(format!("{:x}",h.finalize()))}
pub fn verify_package(root:&Path)->Result<usize>{
    // The authentic manifest itself is pinned, so altered manifests cannot bless
    // altered engine files. The optional stock launcher is not needed for direct Play.
    let manifest=root.join("bin/SHA256SUMS.txt");ensure!(hash(&manifest)?==MANIFEST_HASH,"Official checksum manifest changed");
    let mut n=0;
    for line in fs::read_to_string(manifest)?.lines(){
        let (expected,rel)=line.split_once("  ").context("Bad checksum manifest")?;
        let rel=rel.trim();if !rel.starts_with("bin/"){continue}
        ensure!(Path::new(rel).components().all(|c|matches!(c,Component::Normal(_))),"Unsafe checksum path");
        ensure!(root.join(rel).is_file(),"Missing dependency: {rel}");
        ensure!(hash(&root.join(rel))?==expected,"Dependency checksum mismatch: {rel}");n+=1;
    }
    ensure!(n>=30,"Incomplete official dependency manifest");Ok(n)
}
#[derive(Serialize)]pub struct Hardware{pub gpu:String,pub vram_mib:u64,pub cpu_variant:String,pub recommended:&'static str,pub mfg:String}
pub fn hardware(root:&Path)->Result<Hardware>{
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1,IDXGIFactory1};
    let factory:IDXGIFactory1=unsafe{CreateDXGIFactory1()?};
    let mut best:Option<(String,u64)>=None;
    for idx in 0..32{
        let Ok(a)=(unsafe{factory.EnumAdapters1(idx)})else{break};let Ok(d)=(unsafe{a.GetDesc1()})else{continue};if d.Flags&2!=0{continue}
        let mib=d.DedicatedVideoMemory as u64/1048576;
        let name=String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_owned();
        if best.as_ref().is_none_or(|(_,n)|mib>*n){best=Some((name,mib))}
    }
    let (gpu,vram_mib)=best.context("No hardware DXGI adapter")?;
    let mfg=mfg_status(root);
    Ok(Hardware{gpu,vram_mib,cpu_variant:cpu_variant(root)?,recommended:if vram_mib<=10*1024{"series-s"}else{"series-x"},mfg})
}
fn mfg_status(root:&Path)->String{
    let mut names=vec![root.join("bin/mfg/winmm.dll"),root.join("bin/mfg/MFGUnlocker.dll"),root.join("mfg/winmm.dll"),root.join("mfg/MFGUnlocker.dll"),root.join("bin/winmm.dll")];
    if let Some(local)=std::env::var_os("LOCALAPPDATA"){let p=PathBuf::from(local);names.push(p.join("larp-more-better/mfg/winmm.dll"));names.push(p.join("larp-more-better/mfg/MFGUnlocker.dll"));}
    if let Some(p)=names.into_iter().find(|p|p.is_file()){format!("Optional unlocker DLL found: {} (compatibility not verified)",p.display())}else{"No external MFG Unlocker DLL detected. Native MVFG 3x/4x does not require it.".into()}
}
fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
fn save_json(path:&Path,v:&serde_json::Value)->Result<()>{
    let tmp=tempfile::NamedTempFile::new_in(path.parent().context("Missing log directory")?)?;
    fs::write(tmp.path(),serde_json::to_vec(v)?)?;tmp.persist(path).map_err(|e|e.error)?;Ok(())
}
pub fn spawn(root:&Path,doc:&DocumentMut)->Result<u32>{
    let variant=cpu_variant(root)?;
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA missing")?);
    let p=plan(root,doc,&variant,&local)?;
    let logs=root.join("logs");fs::create_dir_all(&logs)?;fs::create_dir_all(root.join("data"))?;
    let archive=logs.join(format!("previous-{}-{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis(),std::process::id()));
    let previous=["play.log","play.log.err","session.json","prewarm-progress.json"];
    if previous.iter().any(|n|logs.join(n).is_file()){
        fs::create_dir(&archive)?;for n in previous{let old=logs.join(n);if old.is_file(){fs::rename(old,archive.join(n))?;}}
    }
    let out=fs::File::create(logs.join("play.log"))?;let err=fs::File::create(logs.join("play.log.err"))?;
    let mut command=clean_command(&p.exe,&p.root);
    command.args(&p.args).envs(&p.env).stdout(Stdio::from(out)).stderr(Stdio::from(err));
    let mut child=command.spawn().context("Starting LMB engine directly")?;
    let pid=child.id();
    let session=logs.join("session.json");
    let mut record=serde_json::json!({"build":BASE,"launcher":"Allan direct","cpu_variant":variant,"image":p.exe.file_name().unwrap_or_default().to_string_lossy(),"launch_id":format!("allan-{pid}-{}",now()),"pid":pid,"start":now(),"pending":true,"cache_dir":p.env.get("LARP_CACHE_DIR"),"data_dir":p.env.get("LARP_DATA_DIR")});
    let _=save_json(&session,&record);
    std::thread::spawn(move||{let status=child.wait();record["pending"]=false.into();record["exit_code"]=status.ok().and_then(|s|s.code()).map_or(serde_json::Value::Null,|c|c.into());record["end"]=now().into();let _=save_json(&session,&record);});
    Ok(pid)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn direct_contract(){
    let temp=tempfile::tempdir().unwrap();let root=temp.path();let game=root.join("game");fs::create_dir(&game).unwrap();fs::create_dir_all(root.join("bin").join("streamline")).unwrap();
    fs::write(game.join("test.exe"),b"fixture").unwrap();
    fs::write(game.join("MicrosoftGame.config"),"<Game><ExecutableList><Executable Name='test.exe' TargetDeviceFamily='Scarlett'/></ExecutableList></Game>").unwrap();
    let mut doc:DocumentMut=include_str!("stock-v070.toml").parse().unwrap();
    doc.get_mut("meta").unwrap().as_table_mut().unwrap().insert("game_dir".into(),toml::Value::String(game.to_string_lossy().into_owned()));
    let p=plan(root,&doc,"x86-64-v3",root).unwrap();
    assert_eq!(p.exe,root.join("bin/larp.exe"));assert_eq!(p.env["LARP_CACHE_DIR"],root.join("larp-more-better/cache-v07"));assert_eq!(p.env["LARP_DATA_DIR"],root.join("data"));assert_eq!(p.env["LARP_STREAMLINE_DIR"],root.join("bin").join("streamline"));assert_eq!(p.args[0],"run");assert_eq!(p.args[2],"--execute");assert!(p.args.contains(&"--config".into()));assert!(p.args.contains(&"--progress-file".into()));assert_eq!(p.args.last().unwrap(),"--");
    let p=plan(root,&doc,"znver5",root).unwrap();assert!(p.exe.ends_with("larp-znver5.exe"));
    fs::write(game.join("MicrosoftGame.config"),"<Game><ExecutableList><Executable Name='../bad.exe'/></ExecutableList></Game>").unwrap();
    assert!(title_exe(&game).is_err());
 }
 #[test]fn actual_launcher_contract_probe(){
    let Some(root)=std::env::var_os("ALAN_V070_PROBE_ROOT").map(PathBuf::from) else{return};
    let doc:DocumentMut=fs::read_to_string(root.join("lmb.toml")).unwrap().parse().unwrap();
    let prior=fs::read_to_string(root.join("run-contract-native.txt")).unwrap();
    // Previous capture is the official launcher invoking the harmless fixture executable.
    let pid=spawn(&root,&doc).unwrap();assert!(pid>0);
    let started=std::time::Instant::now();
    loop{let record=fs::read_to_string(root.join("logs/session.json")).ok().and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok());if record.as_ref().is_some_and(|s|s["pending"]==false&&s["launcher"]=="Allan direct"){assert_eq!(record.unwrap()["exit_code"],0);break}assert!(started.elapsed().as_secs()<10);std::thread::sleep(std::time::Duration::from_millis(50));}
    let after=fs::read_to_string(root.join("run-contract.txt")).unwrap();
    // Exact same argument list, working directory, explicit cache/data/Streamline paths.
    let parse=|s:&str|s.lines().filter(|l|l.starts_with("cwd=")||l.starts_with("args=")||l.starts_with("LARP_")).map(|l|l.replace('/',"\\")).collect::<Vec<_>>();
    assert_eq!(parse(&prior),parse(&after));
    println!("Allan direct spawn matches official launcher probe: args, cwd and LARP environment.");
 }
}




