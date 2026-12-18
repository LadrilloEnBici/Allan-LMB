# Alan LMB V2 0.2.0 TEST — direct launch revision

## Single launcher
Allan now starts the pinned LMB 0.7.0 Hotfix 2 engine directly. LMB's launcher is retained only as a separate recovery shortcut; Play never spawns it.

- Game folder comes from the unified lmb.toml. Read the executable from MicrosoftGame.config; reject ambiguous or unsafe executable paths. Series S/X selection is explicit and changes only console metadata, not graphics settings. A clean install gets a sanitized stock config template with updates disabled.
- DXGI reports the GPU and dedicated memory. The engine's cpu-variant command selects the supported Zen 5 or portable v3 executable. On the local RTX 2060 SUPER, detection returned 8006 MiB and x86-64-v3.
- Verify the pinned checksum manifest and all 32 bin/ entries before Play. Optional external DLLs are reported rather than downloaded or treated as trusted.
- Match official command line: run TITLE --execute --console CONSOLE --config lmb.toml --progress-file logs/prewarm-progress.json [--stream-budget MB] [--card-budget MB] --. Native engine consumes all remaining TOML settings.
- Match official environment: LARP_DATA_DIR = package/data; LARP_CACHE_DIR = explicit meta.cache_dir or LOCALAPPDATA/larp-more-better/cache-v07; LARP_STREAMLINE_DIR = package/bin/streamline when present. Preserve v070-a and the pinned shader hash; reject obvious v06 cache paths. Do not migrate, delete, or copy caches.
- Guard against existing engine processes and the native start lock. Clear inherited LARP/Allan launcher variables. Capture stdout/stderr in logs, archive previous session logs, track exit and prewarm progress. AllanSave continues using the exact same save directory.
- Manual stable-release consultation remains; no automatic installer or driver-profile modifications. The separate stock recovery shortcut can handle upstream-specific tooling and optional SDK provisioning until those features are explicitly implemented in Allan.

## Bandaid assessment (18 Dec 2026)
Source and release notes: https://github.com/dasidk/bandaid/releases and https://github.com/dasidk/bandaid
- Latest stable-label release 0.0.1 (17 Dec) says its revised CPU layer uses LMB 0.4.1 and 0.6.1 fixes; source is promised after the merge to 0.6.3. It is not a compatible drop-in for this 0.7.0 engine. Its release points to the same public commit as 1.0.7, so the newer CPU implementation cannot be inspected from that tag.
- Bandaid 1.0.7 reported lower CPU preparation time, but unchanged FPS in its GPU-limited test. The exact installed LMB binary already includes the D3D12 background-work handler (LARP_D3D_BG_WORK); the former LMB source disables driver background compilation by default. No duplicate patch or unproven defaults changed.
- Keyboard driving, button prompts, native mouse, DualSense controls and touchpad are already implemented by LMB's unified TOML. Allan now exposes those supported native fields. MFG dependency detection exposes optional proxy DLL presence, not proof of functionality.
- Do not remove texture/memory caps, sampler generation scoping, tiled shadow rules, or the driver shader-heap profile based on a performance claim from the older fork. They need source-level review and matched p95/p99, GPU time, fidelity, and VRAM tests; the exact LMB 0.7 source and new Bandaid CPU source are still unavailable.
- Credit: dasidk / Bandaid for the reference and release findings; Larp More Better and LARP/larpcity for native controls, engine and launch contract. No Bandaid binary or code was copied into Allan.

## Validation
- Build and 9 Rust tests passed, including an isolated dummy title/engine process: the stock launcher and Allan produced matching arguments, working directory and LARP environment for native FG and explicit cache/budgets. This test never ran a real title.
- The actual installed package passed all 32 bin/ checks, hardware enumeration, and a 12-file real-save roundtrip into a temporary directory. No actual save file overwritten.
- Full gameplay and frame-time comparison still required. Keep the stock recovery shortcut for comparison. No release published.

Build: from v070, run parent node_modules/.bin/tsc.cmd --noEmit and vite.cmd build; then src-tauri cargo test --offline --release and cargo build --offline --release. ALAN_V070_TEST_ROOT optionally points at the installed native package; ALAN_V070_PROBE_ROOT optionally points at a captured harmless native-launch fixture.
