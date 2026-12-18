# Alan LMB V2 0.2.0 TEST — official LMB 0.7.0 Hotfix 2
This is an isolated frontend for the exact official 0.7.0-hotfix2 Windows binaries. It never runs the old v0.6.3 launch.ps1 or writes legacy INI files. The previous Allan launcher, engine source and binaries remain intact. Full credit to Larp More Better and original LARP contributors.

## Milestones (stop before #8)
1. **Frame generation:** expose native MVFG/DLSS/FSR, multiplier, and the native MFG Unlocker. MVFG 3x/4x are selectable, but activation and frame quality need game testing. Native setup remains authoritative for hardware/runtime detection.
2. **HUD:** original Allan frontend palette plus native panel color (violet/plum), scale and opacity. Full in-game custom palette requires exact new engine source.
3. **Launcher:** independently compiled Tauri frontend, native launcher handles initial setup, platform feature detection, profiles and CPU variant. Reads the unified TOML only; edits allowed existing fields, preserves unrelated config and validates semantic equality, makes a backup before writing. No forced legacy settings. Pinned release hashes. Manual stable-release check and GitHub link only; installation deliberately disabled until a validated v0.7-compatible full release exists.
4. **Virtual ReBAR:** blocked pending matching source and measured benefit. No inert switch or legacy env override.
5. **Allan Clarity:** blocked pending matching source and image quality/GPU tests. Keep native sharpening.
6. **8 GB profile:** native recommended Series S via native launcher, optional staged 1080p/DLSS Quality/30 real FPS/FG off. Compare MVFG 3x/4x after baseline. Native low-memory auto/full prewarm/VRAM uncapped first; cap adjustable, no heap patch or claimed performance uplift.
7. **AllanSave:** shares the tested archive/slot/profile implementation from the former launcher, reads game path from lmb.toml, guards against concurrent native launcher/game activity. Cross-version archives retain their existing format. Import/export/restore were tested against temporary fixtures including a read-only source snapshot of the local 12-file save set.
8. **Clancy / Mandy / Darner:** deliberately not started; wait for user review before engine-level work.

## Build locally
From this directory run '..\node_modules\.bin\tsc.cmd --noEmit' and '..\node_modules\.bin\vite.cmd build'. Then from src-tauri run 'cargo test --offline --release' and 'cargo build --offline --release'. Optional ALAN_V070_TEST_ROOT points at the local native package for the isolated real-save roundtrip test. Install only allan-lmb-v070.exe beside the official larp-launcher.exe with lmb.toml. Do not replace official binaries, ship proprietary assets, enable automatic update installation, or copy any old caches.

Exact base: engine d6f3aad732c2ab0111f439d43965407c89acf385; launcher 5cb64cfa2c767e9d64553b1ff254ea40ce1f849a. The exact source of these binaries was unavailable during migration, so this is not a source-level engine rebase.
