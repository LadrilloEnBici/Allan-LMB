import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import mark from './assets/allan-mark.png';
import './theme.css';
import './style.css';

type Channel = { repository: string; installed: string };
type Prefs = { profile: string; hud: string };
type Snapshot = { root: string; engine_version: string; launcher_version: string; ready: boolean; game_dir: string; game_valid: boolean; preferences: Prefs; options: Record<string,string>; channel: Channel; running: boolean; stage: string; last_exit: number | null };
type Update = { enabled: boolean; installed: string; available: boolean; tag: string | null; notes: string; message: string };
type Page = 'Play' | 'Graphics' | 'Controls' | 'Updates';
type Field = { key: string; label: string; hint?: string; options: [string,string][] };
const choices = (...values: string[]): [string,string][] => values.map(v=>[v, v==='on'?'On':v==='off'?'Off':v==='default'?'Default':v==='auto'?'Auto':v==='menu'?'In-game menu':v]);
const fields: Record<'Graphics'|'Controls',Field[]> = {
  Graphics: [
    {key:'resolution', label:'Resolution', options:choices('default','monitor','1280x720','1600x900','1920x1080','2560x1440','3440x1440','3840x2160')},
    {key:'frame_rate',label:'Frame limit',options:choices('menu','auto','unlimited','30','40','60','72','90','120','144')},
    {key:'borderless',label:'Borderless',options:choices('menu','on','off')},
    {key:'vsync',label:'VSync',options:choices('default','on','off')},
    {key:'no_tearing',label:'No tearing',options:choices('default','on','off')},
    {key:'frame_pacing',label:'Frame pacing',options:choices('cap','smooth','static')},
    {key:'vram_limit',label:'VRAM limit (%)',options:choices('menu','off','90','85','80','75','70','65','60','55','50')},
    {key:'streamline',label:'NVIDIA Streamline',options:choices('on','off')},
    {key:'mfg_unlocker',label:'Multi Frame Generation',options:choices('auto','on','off')},
    {key:'rt_ultra',label:'RT Ultra',hint:'Native LMB modes; hardware and profile restrictions apply.', options:choices('off','auto','crisp','max','raw','rr')},
    {key:'rt_experimental',label:'Experimental ray tracing',options:choices('default','on','off')},
    {key:'rr_rt_blend',label:'RT temporal blend',options:choices('auto','off','0','0.5','0.75','raw','bypass')},
    {key:'aniso_16',label:'16× anisotropic filtering',options:choices('on','off')},
    {key:'hdr',label:'Native HDR',options:choices('on','off')},
  ],
  Controls: [
    {key:'prompts',label:'Button prompts',options:choices('auto','xbox','playstation','keys')},
    {key:'mixed_input',label:'Mixed mouse and controller input',options:choices('on','off')},
    {key:'ds_triggers',label:'DualSense adaptive triggers',options:choices('auto','off')},
    {key:'ds_haptics',label:'DualSense haptics',options:choices('auto','off')},
    {key:'ds_lightbar',label:'DualSense light bar',options:choices('game','off','red','amber','magenta','white')},
  ]
};
const profiles = ['Custom (Series X)','Custom (Series S)','High End PC','PS5 Pro','XSX','Series S','Low-End (6 GB)'];
let state: Snapshot; let preferences: Prefs; let edits: Record<string,string> = {}; let tab: Page='Play'; let busy=false; let update: Update|undefined; let error=''; let notice='';
const app = document.querySelector<HTMLDivElement>('#app')!;
const esc=(v: unknown)=>String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));
const attr=(v: unknown)=>esc(v);
const icons: Record<Page,string> = {
  Play:'<path d="M7 4.5v15l12-7.5z"/>', Graphics:'<rect x="3" y="4" width="18" height="14" rx="2"/><path d="M8 22h8m-4-4v4"/>',
  Controls:'<path d="M6 8h12c2 0 3 1.5 4 6l.5 3c.4 2.3-2.6 3.7-4 2l-2-2h-9l-2 2c-1.4 1.7-4.4.3-4-2l.5-3C3 9.5 4 8 6 8zM6 12v5m-2.5-2.5h5m8-1h.1m2 2h.1"/>',
  Updates:'<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>'
};
const icon=(p:Page)=>`<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${icons[p]}</svg>`;
const select=(key:string,value:string,values:[string,string][], pref=false)=>`<select ${pref?'data-pref':'data-option'}="${key}" ${state.running||busy?'disabled':''}>${(!values.some(([v])=>v===value)?[[value,`${value} (existing)`] as [string,string],...values]:values).map(([v,label])=>`<option value="${attr(v)}" ${v===value?'selected':''}>${esc(label)}</option>`).join('')}</select>`;
const option=(f:Field)=>`<div class="setting"><div><label>${esc(f.label)}</label>${f.hint?`<small>${esc(f.hint)}</small>`:''}</div>${select(f.key,edits[f.key]??state.options[f.key]??'',f.options)}</div>`;
function statusText() { if(!state.ready)return 'LMB package not found'; if(state.running)return state.stage==='game'?'Game running':state.stage==='check'?'Checking setup…':state.stage==='starting'?'Starting LMB…':'Preparing game…'; if(state.last_exit!==null && state.last_exit!==0)return `Exited with code ${state.last_exit}`; return state.game_valid?'Ready to play':'Choose game folder'; }
function playPage(){return `<div class="intro"><div><h1>Play</h1><p>Larp More Better v${esc(state.engine_version.replace(/^v/,''))} · original Windows engine</p></div><span id="engine-status" class="status ${state.ready&&state.game_valid?'good':'warn'}"><i></i>${esc(statusText())}</span></div>
  <section class="hero"><div class="hero-top"><img src="${mark}" alt="Allan"/><div><h2>Allan LMB</h2><p>A clean LMB foundation with the Allan launcher.</p></div></div><div class="hero-actions"><button class="primary" id="play-btn" ${!state.ready||!state.game_valid||state.running||busy?'disabled':''}>${icon('Play')} ${state.running?'Running':'Play'}</button><button class="secondary" data-action="logs">Logs</button></div></section>
  <section class="card"><h2>Game setup</h2><div class="setting path"><div><label>Game folder</label><small>${esc(state.game_dir||'No folder selected')}</small></div><button class="secondary" id="choose-game" ${state.running||busy?'disabled':''}>Browse</button></div>
    <div class="setting"><div><label>Native LMB profile</label><small>Custom uses your options; presets apply LMB's own overrides.</small></div>${select('profile',preferences.profile,choices(...profiles),true)}</div>
    <div class="setting"><div><label>Classic HUD on launch</label><small>Fallback overlay only. F9 cycles native HUD; Shift+F9 toggles classic HUD.</small></div>${select('hud',preferences.hud,[['off','Off'],['simple','Simple'],['full','Full']],true)}</div>
    ${option({key:'precompile',label:'Prepare shaders before playing',options:choices('on','off')})}
  </section>`;}
function settingsPage(p:'Graphics'|'Controls'){return `<div class="intro"><div><h1>${p}</h1><p>${p==='Graphics'?'Native LMB settings · no Allan engine overrides.':'Only inputs supported by the original engine.'}</p></div></div><section class="card">${fields[p].map(option).join('')}</section>${p==='Graphics'&&!preferences.profile.startsWith('Custom')?'<div class="hint">This preset may override resolution, RT experimental mode and RT blend. Use a Custom profile to keep manual choices.</div>':''}`;}
function updatePage(){return `<div class="intro"><div><h1>Updates</h1><p>Manual, verified engine updates for this clean fork.</p></div><span class="status ${state.channel.repository?'good':'warn'}"><i></i>${state.channel.repository?'Channel configured':'Channel disabled'}</span></div>
  <section class="card"><h2>Installed</h2><div class="setting"><label>Allan LMB</label><strong class="mono">${esc(state.channel.installed)}</strong></div><div class="setting"><label>LMB base</label><strong class="mono">${esc(state.engine_version)}</strong></div><div class="setting"><label>Launcher</label><strong class="mono">${esc(state.launcher_version)}</strong></div></section>
  <section class="card"><h2>Dedicated GitHub channel</h2><p class="muted">Use a separate fork repository. The old Allan and original LMB channels are blocked.</p><div class="repo"><input id="repository" value="${attr(state.channel.repository)}" placeholder="owner/Allan-LMB" ${busy?'disabled':''}><button class="secondary" id="set-channel" ${busy?'disabled':''}>Save</button></div><button class="primary compact" id="check-update" ${busy||!state.channel.repository?'disabled':''}>Check for updates</button></section>
  ${update?`<section class="card"><h2>${update.available?'Update '+esc(update.tag):'Update status'}</h2><p class="muted">${esc(update.message)}</p>${update.notes?`<pre>${esc(update.notes)}</pre>`:''}${update.available?`<button id="install-update" class="primary compact" ${busy||state.running?'disabled':''}>Verify and install engine</button>`:''}</section>`:''}
  <div class="hint">Updates replace only the two verified LMB engine executables, preserving options, game path, saves, shader cache and runtimes. Launcher self-updates are not enabled.</div>`;}

function show(){
  const dirty=Object.keys(edits).length>0||preferences.profile!==state.preferences.profile||preferences.hud!==state.preferences.hud;
  app.innerHTML=`<header class="titlebar" data-tauri-drag-region><div class="brand" data-tauri-drag-region><img src="${mark}" alt=""/><strong>Allan <span>LMB</span></strong></div><div class="title-spacer" data-tauri-drag-region></div><button id="minimize" aria-label="Minimize">−</button><button id="maximize" aria-label="Maximize">□</button><button id="close" aria-label="Close" class="close">×</button></header>
  <div class="layout"><nav>${(['Play','Graphics','Controls','Updates'] as Page[]).map(p=>`<button data-tab="${p}" class="nav-item ${tab===p?'active':''}" ${tab===p?'aria-current="page"':''}>${icon(p)}<span>${p}</span></button>`).join('')}<div class="nav-bottom"><span>0.1</span></div></nav><main><div class="content">${tab==='Play'?playPage():tab==='Updates'?updatePage():settingsPage(tab)}</div><footer><div id="message" role="status" class="${error?'error':notice?'success':'muted'}">${esc(error||notice||'Settings are stored in the native LMB package.')}</div>${tab!=='Updates'?`<button class="secondary" id="save" ${!dirty||state.running||busy?'disabled':''}>Save settings</button>`:''}</footer></main></div>`;
  bind();
}
async function run(task:()=>Promise<void>){if(busy)return;busy=true;error='';notice='';show();try{await task();}catch(e){error=String(e);}finally{busy=false;show();}}
async function reload(){state=await invoke<Snapshot>('bootstrap');preferences={...state.preferences};edits={};}
async function save(){await invoke('save_preferences',{preferences,options:edits}); await reload();notice='Settings saved.';}
function bind(){
  document.querySelectorAll<HTMLButtonElement>('[data-tab]').forEach(b=>b.onclick=()=>{tab=b.dataset.tab as Page;error='';notice='';show();});
  document.querySelectorAll<HTMLSelectElement>('[data-option]').forEach(el=>el.onchange=()=>{const key=el.dataset.option!;if(el.value===state.options[key])delete edits[key];else edits[key]=el.value;show();});
  document.querySelectorAll<HTMLSelectElement>('[data-pref]').forEach(el=>el.onchange=()=>{preferences[el.dataset.pref as keyof Prefs]=el.value;show();});
  const on=(id:string,f:()=>void)=>{const el=document.getElementById(id);if(el)el.onclick=f;};
  on('save',()=>void run(save));
  on('choose-game',()=>void run(async()=>{const selected=await open({directory:true,multiple:false,defaultPath:state.game_dir||undefined});if(typeof selected==='string'){await invoke('save_game_dir',{gameDir:selected});state=await invoke<Snapshot>('bootstrap');notice='Game folder saved.';}}));
  on('play-btn',()=>void run(async()=>{await save();await invoke('play');state=await invoke<Snapshot>('bootstrap');notice='LMB launch started.';}));
  document.querySelectorAll<HTMLButtonElement>('[data-action="logs"]').forEach(b=>b.onclick=()=>void run(async()=>{await invoke('open_folder',{folder:'logs'});}));
  on('set-channel',()=>{const repository=(document.getElementById('repository') as HTMLInputElement).value;void run(async()=>{state.channel=await invoke<Channel>('set_channel',{repository});update=undefined;notice=state.channel.repository?'Update channel saved.':'Update channel disabled.';});});
  on('check-update',()=>void run(async()=>{update=await invoke<Update>('check_update');}));
  on('install-update',()=>{const tag=update?.tag;if(tag&&window.confirm(`Install ${tag}? The launcher will verify the checksum and replace both engine executables. Close the game first.`))void run(async()=>{state.channel=await invoke<Channel>('install_update',{tag});update=undefined;notice='Engine update installed. Settings and saves kept.';});});
  on('minimize',()=>void getCurrentWindow().minimize());on('maximize',()=>void getCurrentWindow().toggleMaximize());on('close',()=>void getCurrentWindow().close());
}
async function boot(){try{await reload();show();setInterval(async()=>{if(busy)return;try{const fresh=await invoke<Snapshot>('bootstrap');const changed=fresh.running!==state.running||fresh.stage!==state.stage||fresh.last_exit!==state.last_exit;if(changed){state.running=fresh.running;state.stage=fresh.stage;state.last_exit=fresh.last_exit;show();}}catch{/* keep the last known state */}},1000);}catch(e){app.innerHTML=`<div class="fatal"><h1>Allan LMB</h1><p>${esc(e)}</p><button id="retry" class="primary">Retry</button></div>`;document.getElementById('retry')!.onclick=()=>void boot();}}
void boot();
