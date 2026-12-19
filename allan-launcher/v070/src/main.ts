import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open, save } from '@tauri-apps/plugin-dialog';
import mark from '../../src/assets/allan-mark.png';
import './v070.css';

type Runtimes = {
  dlss: boolean;
  fsr: boolean;
  xess: boolean;
  xefg: boolean;
  mfg: boolean;
  heap_helper: boolean;
};

type Snapshot = {
  game_dir: string;
  options: Record<string, string>;
  setup_done: boolean;
  console: string;
  title_id: string | null;
  root: string;
  mfg_override: string | null;
  runtimes: Runtimes;
  fps_series: number[];
  last_exit: number | null;
};

type Hardware = {
  gpu: string;
  vram_mib: number;
  cpu_variant: string;
  recommended: string;
  mfg: string;
};

type Slot = { id: string; name: string; files: number; version: number };
type SaveInfo = {
  title_id: string;
  slots: Slot[];
  file_count: number;
  total_bytes: number;
  profiles: { id: string; available: boolean }[];
};
type Preview = { slots: Slot[]; file_count: number; total_bytes: number; fingerprint: string };

const app = document.querySelector<HTMLDivElement>('#app')!;
const esc = (s: unknown) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]!));

const ICONS = {
  home: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10.5 12 3l9 7.5"/><path d="M5.5 9.5V20a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1V9.5"/></svg>',
  sliders: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/><circle cx="9" cy="6" r="2" fill="#13141c"/><circle cx="15" cy="12" r="2" fill="#13141c"/><circle cx="11" cy="18" r="2" fill="#13141c"/></svg>',
  gamepad: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6" width="20" height="12" rx="4"/><path d="M6 12h4M8 10v4"/><circle cx="15" cy="11" r="1" fill="currentColor"/><circle cx="17.5" cy="13" r="1" fill="currentColor"/></svg>',
  layers: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 12 12 17 22 12"/><polyline points="2 17 12 22 22 17"/></svg>',
  download: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M4 20h16"/></svg>',
  shield: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2 4 5v6c0 5 3.5 9.5 8 11 4.5-1.5 8-6 8-11V5l-8-3Z"/><path d="m9 12 2 2 4-4"/></svg>',
  terminal: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>',
  bolt: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>',
  folder: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="currentColor" width="14" height="14"><polygon points="6 4 20 12 6 20 6 4"/></svg>',
  refresh: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.6-6.4L21 8"/><path d="M21 3v5h-5"/></svg>',
};

const groups: [string, [string, string, string, string[]][]][] = [
  [
    'Display',
    [
      ['display.resolution', 'Resolution', 'Match monitor keeps native desktop resolution, including ultrawide.', ['match_monitor', '1280x720', '1664x936', '1920x1080', '2560x1080', '2560x1440', '3440x1440', '3840x1600', '3840x2160', '5120x1440']],
      ['display.window_mode', 'Window mode', 'Borderless is recommended for frame generation overlays.', ['borderless', 'fullscreen', 'windowed']],
      ['display.vsync', 'VSync', 'Synchronizes presentation with display refresh.', ['true', 'false']],
      ['display.hdr', 'HDR', 'Native HDR requires a compatible display.', ['true', 'false']],
      ['display.frame_rate', 'Base frame cap', 'Caps real frames; generated frames are separate. 0 = uncapped.', ['0', '30', '40', '60', '120']],
    ],
  ],
  [
    'Upscaling, RT & Frame Gen',
    [
      ['graphics.upscaler', 'Upscaler / RT+RR', 'Use dlss for standard RT, or dlss-rr for RT + Ray Reconstruction. XeSS uses bin/xess/libxess.dll.', ['dlss', 'dlss-rr', 'fsr', 'xess', 'off']],
      ['graphics.upscaler_mode', 'Render scale', 'Native is sharpest (DLAA); Quality/Balanced lower GPU load.', ['native', 'quality', 'balanced', 'performance']],
      ['overrides.LARP_DLSS_RR_PRESET', 'RR Preset (DLSS-RR)', 'Preset E is the stable CNN model (best for RTX 20/30 & less shimmer). Active when Upscaler = dlss-rr.', ['default', 'e', 'd', 'f']],
      ['graphics.rr_mode', 'RR render scale', 'Default follows Render scale. Active when Upscaler = dlss-rr.', ['default', 'native', 'quality', 'balanced', 'performance']],
      ['graphics.rt_ultra', 'RT quality tier', 'Off keeps retail Series S/X RT. Crisp/Max boost RT detail (heavier on 8 GB).', ['off', 'crisp', 'max', 'auto']],
      ['graphics.rt_gi_ultra', 'RT GI Ultra', 'Extra ray-traced global illumination bounces (recommended for 12+ GB VRAM).', ['false', 'true']],
      ['graphics.sharpen_mode', 'Sharpening', 'Off keeps thin power lines clean; CAS/NIS add post sharpening.', ['off', 'cas', 'nis']],
      ['graphics.frame_generator', 'Frame generator', 'MVFG uses the native LMB presenter; FSR supports 2x.', ['dlss', 'fsr', 'mvfg', 'ditto']],
      ['graphics.frame_generation', 'Multiplier', 'MVFG and DLSS+MFG Unlocker support 2x–6x. FSR is 2x only.', ['off', '2x', '3x', '4x', '5x', '6x']],
      ['graphics.streamline', 'Streamline', 'Auto enables NVIDIA Streamline when needed.', ['auto', 'on', 'off']],
      ['graphics.mfg_unlocker', 'MFG Unlocker', 'Auto lets LMB decide. Enable Follow Game inside its menu.', ['auto', 'on', 'off']],
      ['graphics.xess_fg', 'XeSS FG (native)', 'Auto is recommended when using Streamline/MFG Unlocker.', ['auto', 'on', 'off']],
      ['graphics.reflex', 'NVIDIA Reflex', 'Reduces queue latency. Boost keeps GPU clocks higher.', ['off', 'on', 'boost']],
    ],
  ],
  [
    'Memory & Startup',
    [
      ['graphics.vram_limit', 'VRAM cap (%)', 'Off uses native management. Test 85% if hitting memory pressure.', ['off', '90', '85', '80', '75', '70', '65', '60', '55', '50']],
      ['graphics.low_memory', 'Memory mode', 'Auto is default. On can reduce RAM usage with minor pop-in.', ['auto', 'on', 'off']],
      ['graphics.prewarm_tier', 'Shader prewarm', 'Full is default; fast trades startup time for runtime hitches.', ['full', 'fast']],
    ],
  ],
  [
    'Post-Processing & HUD',
    [
      ['graphics.vignette', 'Vignette', 'Dark screen edges toggle.', ['true', 'false']],
      ['graphics.depth_of_field', 'Depth of field', 'Native depth-of-field effect.', ['true', 'false']],
      ['graphics.heatwave', 'Heatwave', 'Native atmospheric heat distortion.', ['true', 'false']],
      ['graphics.aniso_16', 'Anisotropic 16x', 'Sharper ground and road textures at an angle.', ['true', 'false']],
      ['graphics.weather_fix', 'Weather fix', 'LMB native weather and fog correction.', ['true', 'false']],
      ['graphics.rr_rt_blend', 'RR/RT blend', 'Keep off to avoid distant light flicker with DLSS-RR.', ['off', 'on']],
      ['ui.perf_overlay', 'Performance overlay', 'Native LMB 0.7.0 FPS diagnostics.', ['off', 'mini', 'medium', 'full']],
      ['ui.overlay_style', 'Settings overlay', 'Quick or full F10 in-game menu.', ['quick', 'full']],
      ['ui.panel_corner', 'Overlay corner', 'Screen corner for the F9 HUD and quick panel.', ['top-left', 'top-right', 'bottom-left', 'bottom-right']],
      ['ui.panel_color', 'Panel color', 'Native LMB panel tint.', ['graphite', 'plum', 'violet', 'wine', 'black', 'navy']],
      ['ui.panel_opacity', 'Opacity (%)', 'Background opacity for native panels.', ['50', '60', '75', '90', '100']],
      ['ui.panel_scale', 'Scale (%)', 'Sizes native in-game panels.', ['75', '100', '125', '150']],
    ],
  ],
];

const controls: [string, [string, string, string, string[]][]][] = [
  [
    'Keyboard & Mouse',
    [
      ['controls.kbm_enabled', 'Keyboard & mouse', 'Enables native keyboard and mouse handling.', ['true', 'false']],
      ['controls.keyboard_driving', 'Keyboard driving', 'Enables driving-specific bindings.', ['true', 'false']],
      ['controls.mixed_input', 'Mixed input', 'Allows mouse and controller input together.', ['true', 'false']],
      ['controls.prompts', 'Button prompts', 'Auto-detects active input or forces an icon set.', ['auto', 'xbox', 'playstation', 'keys']],
      ['controls.native_aim', 'Native aiming', 'Uses native mouse aiming where supported.', ['true', 'false']],
      ['controls.invert_y', 'Invert Y', 'Reverses vertical camera input.', ['true', 'false']],
      ['controls.menu_mouse', 'Menu mouse', 'Enables mouse input in menus.', ['true', 'false']],
    ],
  ],
  [
    'DualSense',
    [
      ['controls.ds_haptics', 'Haptics', 'Native DualSense haptics on compatible hardware.', ['true', 'false']],
      ['controls.ds_triggers', 'Adaptive triggers', 'Enable native trigger effects.', ['true', 'false']],
      ['controls.ds_trigger_strength', 'Trigger strength', 'Native strength as a percentage.', ['0', '25', '50', '75', '100']],
      ['controls.ds_lightbar', 'Lightbar', 'Enables native controller lighting.', ['true', 'false']],
      ['controls.ds_touchpad_map', 'Touchpad map', 'Maps touchpad click to the title action.', ['true', 'false']],
    ],
  ],
];

let hardware: Hardware | undefined;
let active = false;
let launchStatus = '';
let consoleChoice = 'series-s';
let state: Snapshot;
let tab = 'Play';
let busy = false;
let msg = '';
let bad = false;
let edits: Record<string, string> = {};
let info: SaveInfo | undefined;
let preview: Preview | undefined;
let source = '';
let selected = new Set<string>();
let incoming = new Set<string>();
let diagnostics = '';
let showLogs = false;

const dis = () => (busy ? 'disabled' : '');
const opt = (k: string) => edits[k] ?? state.options[k] ?? '';
const folderLeaf = (p: string) => {
  if (!p) return 'Not configured';
  const parts = p.replace(/[\\/]+$/, '').split(/[\\/]/);
  return parts[parts.length - 1] || p;
};
const shortGpu = (g: string) => g.replace(/^NVIDIA GeForce\s+/i, '').replace(/^AMD Radeon\s+/i, '').trim();

async function refresh() {
  state = await invoke<Snapshot>('bootstrap');
  edits = {};
  consoleChoice = state.console || 'series-s';
}

async function run(f: () => Promise<void>) {
  if (busy) return;
  busy = true;
  msg = '';
  bad = false;
  show();
  try {
    await f();
  } catch (e) {
    bad = true;
    msg = String(e);
  } finally {
    busy = false;
    show();
  }
}

function renderSparkline(series: number[]) {
  const hasReal = series.length >= 2;
  const data = hasReal ? series : [18, 22, 20, 25, 23, 28, 26, 29, 27, 30];
  const min = Math.max(0, Math.floor(Math.min(...data) - 4));
  const max = Math.ceil(Math.max(...data) + 4);
  const span = Math.max(1, max - min);
  const w = 420;
  const h = 116;
  const padL = 28;
  const padR = 8;
  const padT = 12;
  const padB = 18;
  const iw = w - padL - padR;
  const ih = h - padT - padB;
  const pts = data.map((v, i) => {
    const x = padL + (i / (data.length - 1)) * iw;
    const y = padT + ih - ((v - min) / span) * ih;
    return [x, y] as const;
  });
  const line = pts.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
  const area = `${line} L${pts[pts.length - 1][0].toFixed(1)},${(padT + ih).toFixed(1)} L${pts[0][0].toFixed(1)},${(padT + ih).toFixed(1)} Z`;
  const last = pts[pts.length - 1];
  const ticks = [min, Math.round((min + max) / 2), max];
  const avg = hasReal ? (series.reduce((a, b) => a + b, 0) / series.length).toFixed(1) : '—';
  const latest = hasReal ? series[series.length - 1].toFixed(1) : 'Ready';
  return `
    <div class="chart-wrap">
      <div class="chart-kpi">
        <strong>${esc(latest)}${hasReal ? ' fps' : ''}</strong>
        <span>${hasReal ? `avg ${avg} · last session` : 'no session telemetry yet'}</span>
      </div>
      <svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">
        <defs>
          <linearGradient id="pinkArea" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#ff70ba" stop-opacity="0.28"/>
            <stop offset="100%" stop-color="#ff70ba" stop-opacity="0.0"/>
          </linearGradient>
          <filter id="pinkGlow" x="-20%" y="-20%" width="140%" height="140%">
            <feGaussianBlur stdDeviation="2.5" result="b"/>
            <feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge>
          </filter>
        </defs>
        ${ticks
          .map((t) => {
            const y = padT + ih - ((t - min) / span) * ih;
            return `<line x1="${padL}" y1="${y.toFixed(1)}" x2="${w - padR}" y2="${y.toFixed(1)}" stroke="rgba(255,255,255,0.05)" stroke-dasharray="2 3"/>
                    <text x="${padL - 6}" y="${(y + 3).toFixed(1)}" text-anchor="end" fill="#64677d" font-size="9" font-family="JetBrains,monospace">${t}</text>`;
          })
          .join('')}
        <path d="${area}" fill="url(#pinkArea)"/>
        <path d="${line}" fill="none" stroke="${hasReal ? '#ff70ba' : 'rgba(255,112,186,0.45)'}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" ${hasReal ? 'filter="url(#pinkGlow)"' : ''}/>
        <circle cx="${last[0].toFixed(1)}" cy="${last[1].toFixed(1)}" r="3.5" fill="#ff94cc" stroke="#191a25" stroke-width="1.5"/>
      </svg>
    </div>`;
}

function renderTopology() {
  const r = state.runtimes;
  return `
    <svg class="sys-nodes" viewBox="0 0 380 120" fill="none">
      <path d="M56 78 C110 42, 160 94, 212 58 C258 28, 300 68, 334 46" stroke="rgba(255,112,186,0.18)" stroke-width="1.2" stroke-dasharray="3 4"/>
      <path d="M98 92 C148 76, 206 86, 266 76" stroke="rgba(255,255,255,0.08)" stroke-width="1" stroke-dasharray="2 4"/>
      <circle cx="56" cy="78" r="14" fill="rgba(255,112,186,0.08)"/>
      <circle cx="56" cy="78" r="4" fill="#ff70ba"/>
      <circle cx="212" cy="58" r="20" fill="${r.dlss ? 'rgba(78,230,171,0.08)' : 'rgba(255,255,255,0.04)'}"/>
      <circle cx="212" cy="58" r="4.5" fill="${r.dlss ? '#4ee6ab' : '#64677d'}"/>
      <circle cx="334" cy="46" r="16" fill="${r.xess ? 'rgba(255,112,186,0.12)' : 'rgba(255,193,94,0.06)'}"/>
      <circle cx="334" cy="46" r="4" fill="${r.xess ? '#ff94cc' : '#ffc15e'}"/>
      <circle cx="266" cy="76" r="11" fill="${r.mfg ? 'rgba(255,112,186,0.10)' : 'rgba(255,255,255,0.03)'}"/>
      <circle cx="266" cy="76" r="3" fill="${r.mfg ? '#ff70ba' : '#64677d'}"/>
      <circle cx="144" cy="64" r="3" fill="${r.fsr ? '#4ee6ab' : '#64677d'}"/>
      <circle cx="98" cy="92" r="2.5" fill="rgba(255,255,255,0.22)"/>
    </svg>`;
}

function playPage() {
  const r = state.runtimes;
  const fg = opt('graphics.frame_generation') || 'off';
  const gen = (opt('graphics.frame_generator') || 'dlss').toUpperCase();
  const up = (opt('graphics.upscaler') || 'dlss').toUpperCase();
  const mode = opt('graphics.upscaler_mode') || 'quality';
  const res = opt('display.resolution') || 'match_monitor';
  const canPlay = !busy && !active && state.setup_done && !!state.title_id;

  return `
    <div class="bento-top">
      <section class="panel launch-panel">
        <div class="panel-head">
          <div class="panel-tab"><span class="panel-tab-accent"></span>Launch &amp; Frame Rate</div>
          <div class="panel-ctrl">
            <select id="console-choice" class="mini-select" ${busy || active ? 'disabled' : ''}>
              <option value="series-s" ${consoleChoice === 'series-s' ? 'selected' : ''}>Series S</option>
              <option value="series-x" ${consoleChoice === 'series-x' ? 'selected' : ''}>Series X</option>
            </select>
          </div>
        </div>
        <div class="launch-body">
          ${renderSparkline(state.fps_series)}
          <div class="launch-footer">
            <div class="pipeline-text">
              <strong>${esc(res)} · ${esc(up)} ${esc(mode)} · ${fg === 'off' ? 'FG off' : `${esc(gen)} ${esc(fg)}`}</strong>
              <span id="launch-status">${esc(launchStatus || (active ? 'Engine running' : state.setup_done ? 'Direct launch verified · LMB 0.7.0-hotfix2' : 'Select your game folder to start'))}</span>
            </div>
            <button id="play" class="btn-primary play-cta" ${canPlay ? '' : 'disabled'}>
              ${ICONS.play}<span>${active ? 'Running' : 'Play'}</span>
            </button>
          </div>
        </div>
      </section>

      <section class="panel sys-panel">
        <div class="panel-head">
          <div class="panel-tab">System &amp; Runtimes</div>
          <div class="panel-ctrl">
            <button id="hardware" class="icon-circle" title="Refresh hardware" ${busy || active ? 'disabled' : ''}>${ICONS.refresh}</button>
          </div>
        </div>
        <div class="sys-body">
          <div class="sys-hero">
            <div class="sys-gpu-label">
              <strong>${esc(hardware ? shortGpu(hardware.gpu) : 'Detecting GPU…')}</strong>
              <span>${esc(hardware ? `${(hardware.vram_mib / 1024).toFixed(1)} GiB VRAM · ${hardware.cpu_variant}` : 'DXGI · x86-64-v3')}</span>
            </div>
            ${renderTopology()}
          </div>
          <div class="legend-row">
            <div class="legend-box">
              <div class="legend-item"><span class="legend-left"><i class="dot ${r.dlss ? 'ok' : 'off'}"></i>DLSS / SL</span><span class="legend-val">${r.dlss ? 'ready' : 'missing'}</span></div>
              <div class="legend-item"><span class="legend-left"><i class="dot ${r.fsr ? 'ok' : 'off'}"></i>FSR 3.1</span><span class="legend-val">${r.fsr ? 'ready' : 'missing'}</span></div>
              <div class="legend-item"><span class="legend-left"><i class="dot ${r.xess ? 'pink' : 'warn'}"></i>XeSS SR</span><span class="legend-val">${r.xess ? 'ready' : 'missing'}</span></div>
            </div>
            <div class="legend-box">
              <div class="legend-item"><span class="legend-left"><i class="dot ${r.xefg ? 'pink' : 'off'}"></i>XeSS FG</span><span class="legend-val">${r.xefg ? 'ready' : 'missing'}</span></div>
              <div class="legend-item"><span class="legend-left"><i class="dot ${r.mfg ? 'ok' : 'off'}"></i>MFG Unlocker</span><span class="legend-val">${r.mfg ? 'loaded' : 'off'}</span></div>
              <div class="legend-item"><span class="legend-left"><i class="dot ${r.heap_helper ? 'ok' : 'warn'}"></i>Heap Helper</span><span class="legend-val">${r.heap_helper ? '2048M' : 'missing'}</span></div>
            </div>
          </div>
        </div>
      </section>
    </div>

    <div class="bento-bottom">
      <button id="choose-game" class="qcard featured" ${busy || active ? 'disabled' : ''}>
        <div class="qcard-top"><span class="qnum">01</span><span class="qicon">${ICONS.folder}</span></div>
        <h3>Game Folder</h3>
        <p>${esc(state.game_dir || 'Choose your installed GDK title folder')}</p>
        <div class="qcard-foot">${esc(folderLeaf(state.game_dir))}</div>
      </button>
      <button class="qcard" data-jump="Graphics">
        <div class="qcard-top"><span class="qnum">02</span><span class="qicon">${ICONS.sliders}</span></div>
        <h3>Graphics</h3>
        <p>Resolution, upscaler, frame generation and HUD overlay.</p>
        <div class="qcard-foot">${esc(up)} · ${esc(res)}</div>
      </button>
      <button class="qcard" data-jump="Controls">
        <div class="qcard-top"><span class="qnum">03</span><span class="qicon">${ICONS.gamepad}</span></div>
        <h3>Controls</h3>
        <p>Keyboard, mouse, button prompts and DualSense haptics.</p>
        <div class="qcard-foot">prompts: ${esc(opt('controls.prompts') || 'auto')}</div>
      </button>
      <button class="qcard" data-jump="Saves">
        <div class="qcard-top"><span class="qnum">04</span><span class="qicon">${ICONS.layers}</span></div>
        <h3>AllanSave</h3>
        <p>Export, import and restore verified save-game profiles.</p>
        <div class="qcard-foot">${esc(state.title_id || 'no title id')}</div>
      </button>
      <button id="card-heap" class="qcard" ${busy || !r.heap_helper ? 'disabled' : ''}>
        <div class="qcard-top"><span class="qnum">05</span><span class="qicon">${ICONS.bolt}</span></div>
        <h3>NVIDIA Heap</h3>
        <p>Raise the driver shader heap to 2048 MiB with one UAC click.</p>
        <div class="qcard-foot">${r.heap_helper ? 'allan-nvidia-heap.exe' : 'not found'}</div>
      </button>
    </div>

    ${
      showLogs
        ? `<section class="panel logs-panel">
            <div class="panel-head">
              <div class="panel-tab">Engine Diagnostics</div>
              <div class="panel-ctrl">
                <button id="reload-logs" class="btn-secondary" style="height:28px;padding:0 12px;font-size:11px">Refresh</button>
                <button id="close-logs" class="btn-secondary" style="height:28px;padding:0 12px;font-size:11px">Close</button>
              </div>
            </div>
            <pre class="log-box">${esc(diagnostics || 'No relevant log lines yet.')}</pre>
          </section>`
        : ''
    }`;
}

function settingsPage() {
  const list = tab === 'Controls' ? controls : groups;
  const rrActive = opt('graphics.upscaler') === 'dlss-rr';
  const cards = list
    .map(
      ([title, rows]) => `
      <section class="panel">
        <div class="panel-head"><div class="panel-tab">${esc(title)}</div></div>
        <div class="panel-pad">
          ${rows
            .filter(([k]) => rrActive || (k !== 'overrides.LARP_DLSS_RR_PRESET' && k !== 'graphics.rr_mode'))
            .map(([k, l, h, vs]) => {
              const v = opt(k) || (k === 'overrides.LARP_DLSS_RR_PRESET' ? 'default' : '');
              const vals = [...new Set([v, ...vs])].filter((x) => x !== '');
              return `<div class="setting">
                <div><label>${esc(l)}</label><small>${esc(h)}</small></div>
                <select data-key="${esc(k)}" ${dis()}>${vals.map((x) => `<option ${x === v ? 'selected' : ''} value="${esc(x)}">${esc(x)}</option>`).join('')}</select>
              </div>`;
            })
            .join('')}
        </div>
      </section>`,
    )
    .join('');

  return `<div class="grid-2">${cards}</div>${
    tab === 'Graphics'
      ? `<section class="panel">
          <div class="panel-head"><div class="panel-tab">Quick Presets</div></div>
          <div class="panel-pad">
            <p class="muted-copy">Stage comparison values before saving. Your current gameplay settings stay untouched until you click Save.</p>
            <div class="btn-row">
              <button id="crisp8" class="btn-primary" ${dis()}>Stage Allan 8 GB crisp</button>
              <button id="baseline" class="btn-secondary" ${dis()}>Stage 8 GB 1080p baseline</button>
              <button id="palette" class="btn-secondary" ${dis()}>Stage Allan violet HUD</button>
            </div>
          </div>
        </section>`
      : ''
  }`;
}

function slotRows(slots: Slot[], set: Set<string>, kind: string) {
  return (
    slots
      .map(
        (s) =>
          `<label class="slot-row"><input type="checkbox" data-kind="${kind}" value="${esc(s.id)}" ${set.has(s.id) ? 'checked' : ''} ${dis()}><span>${esc(s.name)}</span><small>${s.files} files</small></label>`,
      )
      .join('') || '<p class="muted-copy">No individual slots found.</p>'
  );
}

function savesPage() {
  return `
    <div class="grid-2">
      <section class="panel">
        <div class="panel-head"><div class="panel-tab">Export Saves</div></div>
        <div class="panel-pad">
          <p class="muted-copy">Close the game before save operations.</p>
          <div class="btn-row"><button id="refresh-saves" class="btn-secondary" ${dis()}>Scan saves</button></div>
          ${
            info
              ? `<p class="muted-copy" style="margin-top:12px">${esc(info.title_id)} · ${info.file_count} files</p>
                 ${slotRows(info.slots, selected, 'out')}
                 <div class="btn-row">
                   <button id="export-all" class="btn-primary" ${busy || !info.file_count ? 'disabled' : ''}>Export all</button>
                   <button id="export-slots" class="btn-secondary" ${busy || !selected.size ? 'disabled' : ''}>Export selected</button>
                 </div>`
              : ''
          }
        </div>
      </section>
      <section class="panel">
        <div class="panel-head"><div class="panel-tab">Import &amp; Profiles</div></div>
        <div class="panel-pad">
          <p class="muted-copy">Verified archive or matching native folder. Existing saves are backed up automatically.</p>
          <div class="btn-row">
            <button id="archive" class="btn-secondary" ${dis()}>Open .allansave</button>
            <button id="folder" class="btn-secondary" ${dis()}>Open native folder</button>
          </div>
          ${
            preview
              ? `<p class="muted-copy" style="margin-top:12px">${preview.file_count} files verified</p>
                 ${slotRows(preview.slots, incoming, 'in')}
                 <div class="btn-row">
                   <button id="merge" class="btn-primary" ${busy || !incoming.size ? 'disabled' : ''}>Merge selected</button>
                   <button id="replace" class="btn-secondary" ${dis()}>Replace all</button>
                 </div>`
              : ''
          }
          ${(info?.profiles ?? [])
            .map(
              (p) => `<div class="setting"><label>${esc(p.id)}</label><div class="btn-row" style="margin-top:0">
                <button class="btn-secondary" style="height:30px;padding:0 12px;font-size:11.5px" data-capture="${esc(p.id)}" ${dis()}>Capture</button>
                <button class="btn-secondary" style="height:30px;padding:0 12px;font-size:11.5px" data-restore="${esc(p.id)}" ${busy || !p.available ? 'disabled' : ''}>Restore</button>
              </div></div>`,
            )
            .join('')}
        </div>
      </section>
    </div>`;
}

function updatesPage() {
  return `
    <div class="grid-2">
      <section class="panel">
        <div class="panel-head"><div class="panel-tab">Allan-LMB Releases</div></div>
        <div class="panel-pad">
          <p class="muted-copy">This experimental build is pinned to LMB 0.7.0 Hotfix 2. Check GitHub manually for newer validated full packages.</p>
          <div class="btn-row">
            <button id="check" class="btn-primary" ${dis()}>Check latest release</button>
            <button id="releases" class="btn-secondary" ${dis()}>Open GitHub</button>
          </div>
        </div>
      </section>
      <section class="panel">
        <div class="panel-head"><div class="panel-tab">Integrity &amp; Tools</div></div>
        <div class="panel-pad">
          <p class="muted-copy">Verify the 35 official upstream checksums or run the standalone NVIDIA 2048 MiB shader heap helper.</p>
          <div class="btn-row">
            <button id="verify-btn" class="btn-secondary" ${busy || active ? 'disabled' : ''}>Verify 35 files</button>
            <button id="heap-btn" class="btn-secondary" ${busy || !state.runtimes.heap_helper ? 'disabled' : ''}>Run NVIDIA heap helper</button>
          </div>
        </div>
      </section>
    </div>`;
}

function show() {
  if (!state) return;
  const dirty = Object.keys(edits).length > 0;
  const heading = tab === 'Play' ? 'Dashboard' : tab;
  const navItems: [string, string, string][] = [
    ['Play', ICONS.home, 'Dashboard'],
    ['Graphics', ICONS.sliders, 'Graphics'],
    ['Controls', ICONS.gamepad, 'Controls'],
    ['Saves', ICONS.layers, 'AllanSave'],
    ['Updates', ICONS.download, 'Updates'],
  ];

  const warn =
    state.mfg_override && tab !== 'Saves' && tab !== 'Updates'
      ? `<div class="banner-warn"><strong>Override:</strong> ${esc(state.mfg_override)}</div>`
      : '';

  app.innerHTML = `
    <div class="shell">
      <aside class="rail">
        <div class="rail-logo"><img src="${mark}" alt="Alan"></div>
        <nav class="rail-nav">
          ${navItems
            .map(
              ([id, icon, label]) =>
                `<button class="rail-btn ${tab === id ? 'active' : ''}" data-tab="${id}" title="${label}">${icon}</button>`,
            )
            .join('')}
        </nav>
        <div class="rail-bottom"><span class="rail-ver">0.2.4</span></div>
      </aside>

      <div class="workspace">
        <header class="topbar" data-tauri-drag-region>
          <button class="profile-pill" id="pill-home" title="Go to Dashboard">
            <span class="profile-avatar"><img src="${mark}" alt=""></span>
            <span class="profile-meta">
              <strong>Alan LMB V2</strong>
              <span>${consoleChoice === 'series-s' ? 'Series S' : 'Series X'} · ${active ? 'Running' : 'Ready'}</span>
            </span>
          </button>

          <div class="topbar-center" data-tauri-drag-region>
            <strong>LMB 0.7.0</strong>
            <span>Hotfix 2 · Direct</span>
          </div>

          <div class="topbar-actions">
            <button id="top-verify" class="icon-circle" title="Verify runtime files" ${busy || active ? 'disabled' : ''}>${ICONS.shield}</button>
            <button id="top-logs" class="icon-circle" title="View diagnostics logs" ${dis()}>${ICONS.terminal}</button>
            <button id="top-heap" class="icon-circle" title="NVIDIA Shader Heap Helper (2048 MiB)" ${busy || !state.runtimes.heap_helper ? 'disabled' : ''}>${ICONS.bolt}</button>
            <span class="win-sep"></span>
            <button id="min" class="win-btn" title="Minimize">−</button>
            <button id="max" class="win-btn" title="Maximize">□</button>
            <button id="close" class="win-btn close" title="Close">×</button>
          </div>
        </header>

        <main class="content">
          <div class="content-inner">
            <div class="page-head">
              <h1>${esc(heading)}</h1>
              <span class="page-sub">${esc(state.runtimes.xess ? 'DLSS · FSR · XeSS ready' : 'DLSS · FSR ready')}</span>
            </div>
            ${warn}
            ${tab === 'Play' ? playPage() : tab === 'Graphics' || tab === 'Controls' ? settingsPage() : tab === 'Saves' ? savesPage() : updatesPage()}
          </div>
        </main>

        <footer class="statusbar">
          <div id="message" role="status" class="status-msg ${bad ? 'error' : dirty ? 'dirty' : ''}">
            ${esc(msg || (dirty ? `${Object.keys(edits).length} unsaved change(s) in lmb.toml` : 'Native LMB 0.7.0 Hotfix 2 engine stays unmodified.'))}
          </div>
          <div class="status-actions">
            ${
              dirty || tab === 'Graphics' || tab === 'Controls'
                ? `<button id="save" class="btn-primary" ${busy || !dirty ? 'disabled' : ''}>Save</button>
                   <button id="reload" class="btn-secondary" ${dis()}>Reload</button>`
                : ''
            }
          </div>
        </footer>
      </div>
    </div>`;

  const on = (id: string, f: () => void) => {
    const e = document.getElementById(id);
    if (e) e.onclick = f;
  };
  const stage = (k: string, v: string) => {
    if (state.options[k] === v) delete edits[k];
    else edits[k] = v;
  };
  const doVerify = () => void run(async () => { msg = await invoke<string>('check_base'); });
  const doHeap = () => void run(async () => { msg = await invoke<string>('run_heap_helper'); });
  const doLogs = () =>
    void run(async () => {
      diagnostics = await invoke<string>('logs');
      showLogs = true;
      tab = 'Play';
    });

  document.querySelectorAll<HTMLButtonElement>('[data-tab]').forEach((e) => {
    e.onclick = () => {
      if (busy) return;
      tab = e.dataset.tab!;
      show();
    };
  });
  document.querySelectorAll<HTMLButtonElement>('[data-jump]').forEach((e) => {
    e.onclick = () => {
      if (busy) return;
      tab = e.dataset.jump!;
      show();
    };
  });
  on('pill-home', () => {
    if (busy) return;
    tab = 'Play';
    show();
  });

  document.querySelectorAll<HTMLSelectElement>('[data-key]').forEach((e) => {
    e.onchange = () => {
      stage(e.dataset.key!, e.value);
      show();
    };
  });

  on('crisp8', () => {
    Object.entries({
      'display.resolution': 'match_monitor',
      'display.frame_rate': '30',
      'graphics.upscaler': 'dlss-rr',
      'graphics.upscaler_mode': 'balanced',
      'overrides.LARP_DLSS_RR_PRESET': 'e',
      'graphics.sharpen_mode': 'off',
      'graphics.frame_generator': 'dlss',
      'graphics.frame_generation': '2x',
      'graphics.reflex': 'on',
      'graphics.vram_limit': '90',
      'graphics.depth_of_field': 'false',
      'graphics.vignette': 'false',
      'graphics.aniso_16': 'true',
      'graphics.rr_rt_blend': 'off',
    }).forEach(([k, v]) => stage(k, v));
    show();
  });
  on('baseline', () => {
    Object.entries({
      'display.resolution': '1920x1080',
      'display.frame_rate': '30',
      'graphics.upscaler': 'dlss',
      'graphics.upscaler_mode': 'quality',
      'graphics.frame_generation': 'off',
      'graphics.reflex': 'on',
      'graphics.vram_limit': 'off',
      'graphics.low_memory': 'auto',
      'graphics.prewarm_tier': 'full',
    }).forEach(([k, v]) => stage(k, v));
    show();
  });
  on('palette', () => {
    stage('ui.panel_color', 'violet');
    show();
  });
  on('save', () =>
    void run(async () => {
      await invoke('settings', { edits });
      await refresh();
      msg = 'Settings saved. Applies on next launch.';
    }),
  );
  on('reload', () => void run(refresh));

  on('choose-game', () =>
    void run(async () => {
      const path = await open({ directory: true, multiple: false, defaultPath: state.game_dir || undefined });
      if (typeof path === 'string') {
        await invoke('setup', { gameDir: path, console: consoleChoice });
        await refresh();
        msg = 'Game folder configured.';
      }
    }),
  );

  const cp = document.querySelector<HTMLSelectElement>('#console-choice');
  if (cp) {
    cp.onchange = () => {
      consoleChoice = cp.value;
      if (state.game_dir) {
        void run(async () => {
          await invoke('setup', { gameDir: state.game_dir, console: consoleChoice });
          await refresh();
          msg = `Console set to ${consoleChoice === 'series-s' ? 'Series S' : 'Series X'}.`;
        });
      }
    };
  }

  on('hardware', () =>
    void run(async () => {
      hardware = await invoke<Hardware>('hardware');
      msg = `Detected ${shortGpu(hardware.gpu)} (${hardware.cpu_variant}).`;
    }),
  );
  on('play', () =>
    void run(async () => {
      if (Object.keys(edits).length) throw Error('Save or reload unsaved settings before playing.');
      const pid = await invoke<number>('play');
      active = true;
      launchStatus = 'Starting engine directly…';
      msg = `Engine started (PID ${pid}).`;
    }),
  );

  on('top-verify', doVerify);
  on('verify-btn', doVerify);
  on('top-heap', doHeap);
  on('card-heap', doHeap);
  on('heap-btn', doHeap);
  on('top-logs', doLogs);
  on('reload-logs', doLogs);
  on('close-logs', () => {
    showLogs = false;
    show();
  });

  on('check', () => void run(async () => { msg = await invoke<string>('check_update'); }));
  on('releases', () => void run(async () => { await invoke('release_page'); }));

  const loadSaves = async () => {
    info = await invoke<SaveInfo>('save_info');
    selected.clear();
  };
  on('refresh-saves', () => void run(loadSaves));
  document.querySelectorAll<HTMLInputElement>('[data-kind]').forEach((e) => {
    e.onchange = () => {
      const set = e.dataset.kind === 'out' ? selected : incoming;
      e.checked ? set.add(e.value) : set.delete(e.value);
      show();
    };
  });

  const exp = (all: boolean) =>
    void run(async () => {
      const path = await save({ defaultPath: `Alan-${state.title_id}.allansave`, filters: [{ name: 'AllanSave', extensions: ['allansave'] }] });
      if (path) {
        await invoke('export_save', { path, selected: all ? [] : [...selected] });
        msg = 'Archive exported.';
      }
    });
  on('export-all', () => exp(true));
  on('export-slots', () => exp(false));

  const choose = (folder: boolean) =>
    void run(async () => {
      const path = await open(folder ? { directory: true, multiple: false } : { multiple: false, filters: [{ name: 'AllanSave', extensions: ['allansave'] }] });
      if (typeof path === 'string') {
        preview = undefined;
        source = path;
        preview = await invoke<Preview>('preview_save', { path });
        incoming = new Set(preview.slots.map((s) => s.id));
        msg = 'Save source verified.';
      }
    });
  on('archive', () => choose(false));
  on('folder', () => choose(true));

  const imp = (replace: boolean) => {
    if (preview && confirm(replace ? 'Replace the current save set? A backup will be made.' : 'Merge selected slots? Matching slots will be backed up and replaced.')) {
      void run(async () => {
        msg = 'Backup: ' + (await invoke<string>('import_save', { path: source, selected: [...incoming], replace, fingerprint: preview!.fingerprint }));
        preview = undefined;
        await loadSaves();
      });
    }
  };
  on('merge', () => imp(false));
  on('replace', () => imp(true));

  document.querySelectorAll<HTMLButtonElement>('[data-capture]').forEach((e) => {
    e.onclick = () =>
      void run(async () => {
        await invoke('capture_profile', { profile: e.dataset.capture });
        await loadSaves();
        msg = 'Snapshot saved.';
      });
  });
  document.querySelectorAll<HTMLButtonElement>('[data-restore]').forEach((e) => {
    e.onclick = () => {
      if (confirm('Restore this profile? Current saves will be backed up.')) {
        void run(async () => {
          msg = 'Backup: ' + (await invoke<string>('restore_profile', { profile: e.dataset.restore }));
          await loadSaves();
        });
      }
    };
  });

  on('min', () => void getCurrentWindow().minimize());
  on('max', () => void getCurrentWindow().toggleMaximize());
  on('close', () => void getCurrentWindow().close());
}

void refresh()
  .then(() => {
    show();
    void invoke<Hardware>('hardware')
      .then((h) => {
        hardware = h;
        if (!busy && tab === 'Play') show();
      })
      .catch(() => {});
  })
  .catch((e) => {
    app.innerHTML = `<div class="fatal"><h1>Alan LMB V2</h1><p>${esc(e)}</p><p style="color:#989ab0">Run this executable inside the official LMB 0.7.0 Hotfix 2 package.</p></div>`;
  });

setInterval(() => {
  if (!state || busy || !active) return;
  void invoke<string>('launch_status')
    .then((s) => {
      launchStatus = s;
      const ended = s.startsWith('Engine closed') || s === 'Engine not running';
      if (ended) {
        active = false;
        void refresh().then(show).catch(show);
      } else {
        const el = document.getElementById('launch-status');
        if (el) el.textContent = s;
      }
    })
    .catch(() => {});
}, 3500);

window.addEventListener('focus', () => {
  if (state && !busy && !active && !Object.keys(edits).length) {
    void refresh().then(show).catch(() => {});
  }
});
