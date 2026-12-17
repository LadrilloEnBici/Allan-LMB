import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open, save as saveDialog } from '@tauri-apps/plugin-dialog';
import mark from './assets/allan-mark.png';
import './theme.css';
import './style.css';

type Channel = { repository: string; installed: string };
type Prefs = { profile: string; hud: string; virtual_rebar: boolean; clarity: boolean };
type Snapshot = { root: string; engine_version: string; launcher_version: string; ready: boolean; game_dir: string; game_valid: boolean; title_id: string|null; preferences: Prefs; options: Record<string,string>; channel: Channel; running: boolean; stage: string; last_exit: number | null; experiments_available:boolean };
type Update = { enabled: boolean; installed: string; available: boolean; tag: string | null; notes: string; message: string };
type Page = 'Play' | 'Graphics' | 'Controls' | 'Saves' | 'Updates';
type Slot = { id: string; name: string; files: number; version: number };
type SaveInfo = { title_id: string; slots: Slot[]; file_count: number; total_bytes: number; profiles: {id:string;available:boolean}[] };
type SavePreview = { slots: Slot[]; file_count: number; total_bytes:number; profile:string; exported_at_unix:number; fingerprint:string };
type Field = { key: string; label: string; hint?: string; options: [string,string][] };
const choices = (...values: string[]): [string,string][] => values.map(v=>[v, v==='on'?'On':v==='off'?'Off':v==='default'?'Default':v==='auto'?'Auto':v==='menu'?'In-game menu':v]);
const fields: Record<'Graphics'|'Controls',Field[]> = {
  Graphics: [
    {key:'resolution', label:'Resolution', hint:'Output resolution; higher values increase GPU work and VRAM use. Monitor matches your display. Default: native LMB/title.', options:choices('default','monitor','1280x720','1600x900','1920x1080','2560x1440','3440x1440','3840x2160')},
    {key:'frame_rate',label:'Frame limit',hint:'Caps the base game frame rate, not the generated-frame total. Menu leaves control to F10. Default: in-game menu.',options:choices('menu','auto','unlimited','30','40','60','72','90','120','144')},
    {key:'borderless',label:'Borderless',hint:'Runs the game in a window without borders; easier switching between apps. Default: in-game menu.',options:choices('menu','on','off')},
    {key:'vsync',label:'VSync',hint:'Synchronizes presentation with the display refresh to reduce tearing, possibly adding latency. Default: native LMB.',options:choices('default','on','off')},
    {key:'no_tearing',label:'No tearing',hint:'Controls whether LMB may present with tearing. Disabling can reduce latency but may show horizontal tears. Default: native LMB.',options:choices('default','on','off')},
    {key:'frame_pacing',label:'Frame pacing',hint:'Controls frame delivery timing. Cap is native; Smooth and Static use alternative pacing behavior. Default: Cap.',options:choices('cap','smooth','static')},
    {key:'vram_limit',label:'VRAM limit (%)',hint:'Limits LMB to a share of dedicated GPU memory; lowering it may help with memory pressure but can affect texture detail. Default: in-game menu.',options:choices('menu','off','90','85','80','75','70','65','60','55','50')},
    {key:'streamline',label:'NVIDIA Streamline',hint:'Enables the native NVIDIA integration used by supported DLSS, Reflex and frame generation paths. Default: On.',options:choices('on','off')},
    {key:'frame_generator',label:'Frame generator',hint:'Chooses the backend that inserts synthesized frames. DLSS/Skodar require compatible NVIDIA hardware, others have their own requirements. Selecting one disables XeSS FG. Default: Auto.',options:[['default','Auto (LMB)'],['dlss','NVIDIA DLSS'],['fsr','AMD FSR'],['mvfg','LMB MVFG'],['ditto','DittoSR (runtime required)'],['skodar','Skodar DLSS (restart)']]},
    {key:'frame_generation',label:'Frame generation multiplier',hint:'2x inserts one frame; higher multipliers insert more, but may increase artifacts and latency. FSR/DittoSR are limited to 2x. Default: native LMB.',options:choices('default','off','2x','3x','4x','5x','6x')},
    {key:'xess_fg',label:'Intel XeSS frame generation',hint:'Optional Intel FG runtime override. It replaces the selected native generator when active; supported modes depend on hardware. Default: Off.',options:[['off','Off'],['2','2x'],['3','3x'],['4','4x']]},
    {key:'mfg_unlocker',label:'MFG Unlocker',hint:'Controls supported NVIDIA multi-frame generation and optional unlocker detection. Auto lets LMB decide based on GPU and available runtime. Default: Auto.',options:choices('auto','on','off')},
    {key:'rt_ultra',label:'RT Ultra',hint:'Chooses optional LMB ray-tracing quality modes. May increase GPU cost and alter reflections or lighting. RR requires compatible DLSS Ray Reconstruction. Default: Off.', options:choices('off','auto','crisp','max','raw','rr')},
    {key:'rt_experimental',label:'Experimental ray tracing',hint:'Enables LMB experimental RT rendering paths; may change quality, performance or stability. Default: Off.',options:choices('default','on','off')},
    {key:'rr_rt_blend',label:'RT temporal blend',hint:'Adjusts the blending of ray-traced history when supported. Raw/bypass reduce or skip the associated history path; results can be noisier. Default: Auto.',options:choices('auto','off','0','0.5','0.75','raw','bypass')},
    {key:'aniso_16',label:'16× anisotropic filtering',hint:'Improves texture clarity viewed at shallow angles, such as roads and distant surfaces. Default: On.',options:choices('on','off')},
    {key:'hdr',label:'Native HDR',hint:'Enables high-dynamic-range output and tone mapping. Requires a compatible HDR display and Windows HDR configuration. Default: Off.',options:choices('on','off')},
  ],
  Controls: [
    {key:'prompts',label:'Button prompts',hint:'Selects Xbox, PlayStation or keyboard icons, or detects the active input device automatically. Default: Auto.',options:choices('auto','xbox','playstation','keys')},
    {key:'mixed_input',label:'Mixed mouse and controller input',hint:'Allows mouse/keyboard and gamepad input together, without forcing one input type. Default: On.',options:choices('on','off')},
    {key:'ds_triggers',label:'DualSense adaptive triggers',hint:'Enables adaptive trigger resistance when a supported DualSense controller is available. Default: Auto.',options:choices('auto','off')},
    {key:'ds_haptics',label:'DualSense haptics',hint:'Enables compatible DualSense vibration/haptic feedback where detected. Default: Auto.',options:choices('auto','off')},
    {key:'ds_lightbar',label:'DualSense light bar',hint:'Lets the game control the light bar, forces a color, or switches it off. Default: Game.',options:choices('game','off','red','amber','magenta','white')},
  ]
};
const profiles = ['Auto (LMB default)','Custom (Series X)','Custom (Series S)','High End PC','PS5 Pro','XSX','Series S','Low-End (6 GB)'];
let state: Snapshot; let preferences: Prefs; let edits: Record<string,string> = {}; let tab: Page='Play'; let busy=false; let update: Update|undefined; let error=''; let notice='';
let saveInfo: SaveInfo|undefined; let savePreview: SavePreview|undefined; let importPath=''; let chosenSlots=new Set<string>(); let importSlots=new Set<string>();
const app = document.querySelector<HTMLDivElement>('#app')!;
const esc=(v: unknown)=>String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));
const attr=(v: unknown)=>esc(v);
const icons: Record<Page,string> = {
  Play:'<path d="M7 4.5v15l12-7.5z"/>', Graphics:'<rect x="3" y="4" width="18" height="14" rx="2"/><path d="M8 22h8m-4-4v4"/>',
  Controls:'<path d="M6 8h12c2 0 3 1.5 4 6l.5 3c.4 2.3-2.6 3.7-4 2l-2-2h-9l-2 2c-1.4 1.7-4.4.3-4-2l.5-3C3 9.5 4 8 6 8zM6 12v5m-2.5-2.5h5m8-1h.1m2 2h.1"/>',
  Saves:'<path d="M5 3h12l4 4v13H3V3zM7 3v7h10V3M7 20v-7h10v7"/>',
  Updates:'<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>'
};
const icon=(p:Page)=>`<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${icons[p]}</svg>`;
const select=(key:string,value:string,values:[string,string][], pref=false)=>`<select ${pref?'data-pref':'data-option'}="${key}" ${state.running||busy||(['frame_generator','frame_generation','xess_fg'].includes(key)&&!state.title_id)?'disabled':''}>${(!values.some(([v])=>v===value)?[[value,`${value} (existing)`] as [string,string],...values]:values).map(([v,label])=>`<option value="${attr(v)}" ${v===value?'selected':''}>${esc(label)}</option>`).join('')}</select>`;
const option=(f:Field)=>`<div class="setting"><div><label>${esc(f.label)}</label>${f.hint?`<small>${esc(f.hint)}</small>`:''}</div>${select(f.key,edits[f.key]??state.options[f.key]??'',f.options)}</div>`;
function statusText() { if(!state.ready)return 'LMB package not found'; if(state.running)return state.stage==='game'?'Game running':state.stage==='check'?'Checking setup…':state.stage==='starting'?'Starting LMB…':'Preparing game…'; if(state.last_exit!==null && state.last_exit!==0)return `Exited with code ${state.last_exit}`; return state.game_valid?'Ready to play':'Choose game folder'; }
function playPage(){return `<div class="intro"><div><h1>Play</h1><p>Larp More Better v${esc(state.engine_version.replace(/^v/,''))} · original Windows engine</p></div><span id="engine-status" class="status ${state.ready&&state.game_valid?'good':'warn'}"><i></i>${esc(statusText())}</span></div>
  <section class="hero"><div class="hero-top"><img src="${mark}" alt="Allan"/><div><h2>Allan LMB</h2><p>A clean LMB foundation with the Allan launcher.</p></div></div><div class="hero-actions"><button class="primary" id="play-btn" ${!state.ready||!state.game_valid||state.running||busy?'disabled':''}>${icon('Play')} ${state.running?'Running':'Play'}</button><button class="secondary" data-action="logs">Logs</button></div></section>
  <section class="card"><h2>Game setup</h2><div class="setting path"><div><label>Game folder</label><small>${esc(state.game_dir||'No folder selected')}</small></div><button class="secondary" id="choose-game" ${state.running||busy?'disabled':''}>Browse</button></div>
    <div class="setting"><div><label>Native LMB profile</label><small>Auto uses LMB's native hardware selection; Custom keeps your manual options.</small></div>${select('profile',preferences.profile,choices(...profiles),true)}</div>
    <div class="setting"><div><label>Classic HUD on launch</label><small>Fallback overlay only. F9 cycles native HUD; Shift+F9 toggles classic HUD.</small></div>${select('hud',preferences.hud,[['default','LMB default'],['off','Off'],['simple','Simple'],['full','Full']],true)}</div>
    ${option({key:'precompile',label:'Prepare shaders before playing',hint:'Prepares the shader cache before gameplay. Can take longer at startup but may reduce first-time compilation during play. Default: Off.',options:choices('on','off')})}
    <div class="setting"><div><label>Reset to LMB defaults</label><small>Backs up current settings; keeps saves and game folder.</small></div><button class="secondary" id="reset-defaults" ${state.running||busy||!state.ready?'disabled':''}>Reset defaults</button></div>
  </section>`;}
function experiment(key:'virtual_rebar'|'clarity',label:string,hint:string){return `<label class="setting experiment"><div><strong>${label}</strong><small>${esc(hint)}</small></div><input type="checkbox" role="switch" data-experiment="${key}" aria-label="${label}" ${preferences[key]?'checked':''} ${state.running||busy||(!state.experiments_available&&!preferences[key])?'disabled':''}></label>`;}
function settingsPage(p:'Graphics'|'Controls'){return `<div class="intro"><div><h1>${p}</h1><p>${p==='Graphics'?'Native LMB settings and opt-in Allan experiments.':'Only inputs supported by the original engine.'}</p></div></div><section class="card">${fields[p].map(option).join('')}</section>${p==='Graphics'?`<section class="card"><h2>Allan experiments</h2>${!state.experiments_available?'<p class="muted">Requires the Allan LMB experimental engine pair.</p>':''}${experiment('virtual_rebar','Virtual-ReBAR','Experimental: mirror eligible constant tables into VRAM on discrete GPUs without GPU-upload support. Restart required.')}${experiment('clarity','Allan Clarity Engine','Depth-protected HDR sharpening after DLSS or XeSS. Uses native sharpening if unsupported; restart required.')}</section>`:''}${p==='Graphics'&&!preferences.profile.startsWith('Custom')?'<div class="hint">This preset may override resolution, RT experimental mode and RT blend. Use a Custom profile to keep manual choices.</div>':''}`;}

function updatePage(){return `<div class="intro"><div><h1>Updates</h1><p>Manual, verified engine updates for this clean fork.</p></div><span class="status ${state.channel.repository?'good':'warn'}"><i></i>${state.channel.repository?'Channel configured':'Channel disabled'}</span></div>
  <section class="card"><h2>Installed</h2><div class="setting"><label>Allan LMB</label><strong class="mono">${esc(state.channel.installed)}</strong></div><div class="setting"><label>LMB base</label><strong class="mono">${esc(state.engine_version)}</strong></div><div class="setting"><label>Launcher</label><strong class="mono">${esc(state.launcher_version)}</strong></div></section>
  <section class="card"><h2>Official Allan LMB channel</h2><p class="muted">LadrilloEnBici/Allan-LMB · Stable releases only. Experimental releases are excluded, and no update installs automatically.</p><div class="setting"><div><label>Enable update checks</label><small>Checks the official fork only when requested.</small></div><button class="secondary" id="set-channel" ${busy?'disabled':''}>${state.channel.repository?'Disable':'Enable'}</button></div><button class="primary compact" id="check-update" ${busy||!state.channel.repository?'disabled':''}>Check for updates</button></section>
  ${update?`<section class="card"><h2>${update.available?'Update '+esc(update.tag):'Update status'}</h2><p class="muted">${esc(update.message)}</p>${update.notes?`<pre>${esc(update.notes)}</pre>`:''}${update.available?`<button id="install-update" class="primary compact" ${busy||state.running?'disabled':''}>Verify and install engine</button>`:''}</section>`:''}
  <div class="hint">Updates replace only the two verified LMB engine executables, preserving options, game path, saves, shader cache and runtimes. Launcher self-updates are not enabled.</div>`;}

const sizeLabel=(n:number)=>`${(n/1024/1024).toFixed(2)} MB`;
const profileLabel=(id:string)=>id==='default'?'Profile 1':id==='profile-2'?'Profile 2':'Profile 3';
const locked=()=>busy||state.running||!state.title_id;
function slotRows(slots:Slot[],selected:Set<string>,kind:string){return slots.length?slots.map(s=>`<label class="slot-row"><input type="checkbox" data-slot="${kind}" value="${attr(s.id)}" ${selected.has(s.id)?'checked':''} ${locked()?'disabled':''}><span>${esc(s.name)}</span><small>${s.files} files · v${s.version}</small></label>`).join(''):'<p class="muted">No individual SARC slots found. A complete save set can still be exported or restored.</p>';}
function savesPage(){return `<div class="intro"><div><h1>AllanSave</h1><p>Portable save archives · local snapshots · verified import</p></div><button class="secondary" id="refresh-saves" ${locked()?'disabled':''}>Refresh</button></div>
  ${state.running?'<div class="hint">Close the game before working with saves.</div>':!state.title_id?'<div class="hint">Choose a game folder containing a valid MicrosoftGame.config first.</div>':''}
  <section class="card"><h2>Current saves</h2>${saveInfo?`<p class="muted">Title ${esc(saveInfo.title_id)} · ${saveInfo.file_count} files · ${sizeLabel(saveInfo.total_bytes)}</p>${slotRows(saveInfo.slots,chosenSlots,'export')}<div class="save-actions"><button class="secondary" id="export-all" ${locked()||!saveInfo.file_count?'disabled':''}>Export all</button><button class="primary compact" id="export-selected" ${locked()||!chosenSlots.size?'disabled':''}>Export selected (${chosenSlots.size})</button></div>`:'<p class="muted">Refresh to read the current title’s saves.</p>'}</section>
  <section class="card"><h2>Import saves</h2><p class="muted">Open an AllanSave archive or a native data/&lt;title ID&gt; folder. Archives must pass SHA-256 verification.</p><div class="save-actions"><button class="secondary" id="choose-save" ${locked()?'disabled':''}>Open .allansave</button><button class="secondary" id="choose-save-folder" ${locked()?'disabled':''}>Open save folder</button></div>
  ${savePreview?`<p class="muted">${esc(importPath.split(/[\\\\/]/).pop())} · ${savePreview.file_count} files · ${sizeLabel(savePreview.total_bytes)}</p>${slotRows(savePreview.slots,importSlots,'import')}<div class="save-actions"><button class="primary compact" id="merge-save" ${locked()||!importSlots.size?'disabled':''}>Merge selected (${importSlots.size})</button><button class="secondary" id="replace-save" ${locked()?'disabled':''}>Replace save set</button></div>`:''}</section>
  <section class="card"><h2>Save profiles</h2><p class="muted">Three manual snapshots. Capture the current save set or restore a saved profile; previous snapshots are retained.</p>
  ${(saveInfo?.profiles??[]).map(p=>`<div class="setting"><div><label>${profileLabel(p.id)}</label><small>${p.available?'Snapshot available':'Empty'}</small></div><div class="save-actions"><button class="secondary" data-capture="${attr(p.id)}" ${locked()||!saveInfo?.file_count?'disabled':''}>Capture</button><button class="secondary" data-restore="${attr(p.id)}" ${locked()||!p.available?'disabled':''}>Restore</button></div></div>`).join('')}</section>
  <div class="hint">Imports keep local profile settings where present and automatically back up the previous saves. Shader caches, runtimes and account storage are not modified.</div>`;}
async function refreshSaves(){saveInfo=await invoke<SaveInfo>('save_info');chosenSlots.clear();}
function clearPreview(){savePreview=undefined;importPath='';importSlots.clear();}
async function exportSaves(selected:string[]){const path=await saveDialog({defaultPath:`AllanSave-${state.title_id}-${new Date().toISOString().slice(0,19).replace(/:/g,'-')}.allansave`,filters:[{name:'AllanSave',extensions:['allansave']}]});if(path){await invoke('export_save',{path,selected});notice='Verified save archive exported.';}}
async function importSaves(replace:boolean){if(!savePreview)return;const fingerprint=savePreview.fingerprint;const selected=[...importSlots];const backup=await invoke<string>('import_save',{path:importPath,selected,replace,fingerprint});clearPreview();await refreshSaves();notice=`Imported. Backup: ${backup}`;}

function show(){
  const dirty=Object.keys(edits).length>0||preferences.profile!==state.preferences.profile||preferences.hud!==state.preferences.hud||preferences.virtual_rebar!==state.preferences.virtual_rebar||preferences.clarity!==state.preferences.clarity;
  app.innerHTML=`<header class="titlebar" data-tauri-drag-region><div class="brand" data-tauri-drag-region><img src="${mark}" alt=""/><strong>Allan <span>LMB</span></strong></div><div class="title-spacer" data-tauri-drag-region></div><button id="minimize" aria-label="Minimize">−</button><button id="maximize" aria-label="Maximize">□</button><button id="close" aria-label="Close" class="close">×</button></header>
  <div class="layout"><nav>${(['Play','Graphics','Controls','Saves','Updates'] as Page[]).map(p=>`<button data-tab="${p}" class="nav-item ${tab===p?'active':''}" ${tab===p?'aria-current="page"':''}>${icon(p)}<span>${p}</span></button>`).join('')}<div class="nav-bottom"><span>${esc(state.launcher_version)}</span></div></nav><main><div class="content">${tab==='Play'?playPage():tab==='Updates'?updatePage():tab==='Saves'?savesPage():settingsPage(tab)}</div><footer><div id="message" role="status" class="${error?'error':notice?'success':'muted'}">${esc(error||notice|| (tab==='Saves'?'Saves are changed only after explicit import or restore.':'Settings are stored in the native LMB package.'))}</div>${tab!=='Updates'&&tab!=='Saves'?`<button class="secondary" id="save" ${!dirty||state.running||busy?'disabled':''}>Save settings</button>`:''}</footer></main></div>`;
  bind();
}
async function run(task:()=>Promise<void>){if(busy)return;busy=true;error='';notice='';show();try{await task();}catch(e){error=String(e);}finally{busy=false;show();}}
async function reload(){state=await invoke<Snapshot>('bootstrap');preferences={...state.preferences};edits={};}
async function save(){await invoke('save_preferences',{preferences,options:edits}); await reload();notice='Settings saved.';}
function bind(){
  document.querySelectorAll<HTMLButtonElement>('[data-tab]').forEach(b=>b.onclick=()=>{if(busy)return;tab=b.dataset.tab as Page;error='';notice='';show();if(tab==='Saves'&&!locked())void run(refreshSaves);});
  const edit=(key:string,value:string)=>{if(value===state.options[key])delete edits[key];else edits[key]=value;};
  document.querySelectorAll<HTMLSelectElement>('[data-option]').forEach(el=>el.onchange=()=>{const key=el.dataset.option!;edit(key,el.value);if(key==='frame_generator'||(key==='frame_generation'&&el.value==='off'))edit('xess_fg','off');if(key==='xess_fg'&&el.value!=='off'&&(edits.frame_generation??state.options.frame_generation)==='off')edit('frame_generation','default');show();});
  document.querySelectorAll<HTMLSelectElement>('[data-pref]').forEach(el=>el.onchange=()=>{preferences[el.dataset.pref as 'profile'|'hud']=el.value;show();});
  document.querySelectorAll<HTMLInputElement>('[data-experiment]').forEach(el=>el.onchange=()=>{preferences[el.dataset.experiment as 'virtual_rebar'|'clarity']=el.checked;show();});
  const on=(id:string,f:()=>void)=>{const el=document.getElementById(id);if(el)el.onclick=f;};
  on('save',()=>void run(save));
  on('reset-defaults',()=>{if(window.confirm('Restore the original LMB launch and in-game defaults? Current settings will be backed up. Your game directory and saves will be kept.'))void run(async()=>{const backup=await invoke<string>('reset_defaults');await reload();notice=`LMB defaults restored. Backup: ${backup}`;});});
  on('choose-game',()=>void run(async()=>{const selected=await open({directory:true,multiple:false,defaultPath:state.game_dir||undefined});if(typeof selected==='string'){await invoke('save_game_dir',{gameDir:selected});await reload();saveInfo=undefined;clearPreview();notice='Game folder saved.';}}));
  on('play-btn',()=>void run(async()=>{await save();await invoke('play');state=await invoke<Snapshot>('bootstrap');notice='LMB launch started.';}));
  document.querySelectorAll<HTMLButtonElement>('[data-action="logs"]').forEach(b=>b.onclick=()=>void run(async()=>{await invoke('open_folder',{folder:'logs'});}));
  on('set-channel',()=>{const repository=state.channel.repository?'':'LadrilloEnBici/Allan-LMB';void run(async()=>{state.channel=await invoke<Channel>('set_channel',{repository});update=undefined;notice=state.channel.repository?'Official update channel enabled.':'Update channel disabled.';});});
  on('check-update',()=>void run(async()=>{update=await invoke<Update>('check_update');}));
  on('refresh-saves',()=>void run(refreshSaves));
  document.querySelectorAll<HTMLInputElement>('[data-slot]').forEach(el=>el.onchange=()=>{const selected=el.dataset.slot==='export'?chosenSlots:importSlots;if(el.checked)selected.add(el.value);else selected.delete(el.value);show();});
  on('export-all',()=>void run(()=>exportSaves([])));
  on('export-selected',()=>void run(()=>exportSaves([...chosenSlots])));
  const openSaveSource=(folder:boolean)=>void run(async()=>{const selected=await open(folder?{directory:true,multiple:false}:{multiple:false,filters:[{name:'AllanSave',extensions:['allansave']}]});if(typeof selected==='string'){clearPreview();const preview=await invoke<SavePreview>('preview_save',{path:selected});importPath=selected;savePreview=preview;importSlots=new Set(preview.slots.map(s=>s.id));notice=folder?'Save folder checked. Choose slots or replace the save set.':'Archive verified. Choose slots or replace the complete save set.';}});
  on('choose-save',()=>openSaveSource(false));
  on('choose-save-folder',()=>openSaveSource(true));
  on('merge-save',()=>{if(window.confirm('Merge selected slots? Matching local slots will be replaced. Other local slots and profile settings remain. A backup is created.'))void run(()=>importSaves(false));});
  on('replace-save',()=>{if(window.confirm('Replace the complete save set? Slots not in the archive will be removed from the active save set and retained in a backup.'))void run(()=>importSaves(true));});
  document.querySelectorAll<HTMLButtonElement>('[data-capture]').forEach(b=>b.onclick=()=>void run(async()=>{await invoke('capture_profile',{profile:b.dataset.capture});await refreshSaves();notice='Snapshot captured. Older snapshots retained.';}));
  document.querySelectorAll<HTMLButtonElement>('[data-restore]').forEach(b=>b.onclick=()=>{if(window.confirm('Restore this profile? The current save set will be backed up before replacement.'))void run(async()=>{const backup=await invoke<string>('restore_profile',{profile:b.dataset.restore});await refreshSaves();notice=`Profile restored. Backup: ${backup}`;});});
  on('install-update',()=>{const tag=update?.tag;if(tag&&window.confirm(`Install ${tag}? The launcher will verify the checksum and replace both engine executables. Close the game first.`))void run(async()=>{await invoke<Channel>('install_update',{tag});await reload();update=undefined;notice='Engine update installed. Settings and saves kept.';});});
  on('minimize',()=>void getCurrentWindow().minimize());on('maximize',()=>void getCurrentWindow().toggleMaximize());on('close',()=>void getCurrentWindow().close());
}
async function boot(){try{await reload();show();setInterval(async()=>{if(busy)return;try{const fresh=await invoke<Snapshot>('bootstrap');const changed=fresh.running!==state.running||fresh.stage!==state.stage||fresh.last_exit!==state.last_exit;if(changed){state.running=fresh.running;state.stage=fresh.stage;state.last_exit=fresh.last_exit;show();}}catch{/* keep the last known state */}},1000);}catch(e){app.innerHTML=`<div class="fatal"><h1>Allan LMB</h1><p>${esc(e)}</p><button id="retry" class="primary">Retry</button></div>`;document.getElementById('retry')!.onclick=()=>void boot();}}
void boot();
