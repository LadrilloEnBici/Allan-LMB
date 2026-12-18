# Allan graphics test (0.1.4)

This is a local experimental build based on Larp More Better v0.6.3.
No stable update is published until the game test is complete.

## Ultrawide
- 2560x1080, 3440x1440, 3840x1600, 5120x1440 and 5120x2160 use the retail native SDR output hook; the two newly added modes are exposed only with the new engine manifest.
- Use Custom (Series X) for ultrawide. Series S is retained for standard resolutions and should not silently switch console profile. Start with 2560x1080 or 3440x1440 on an 8 GiB card.
- Letterbox auto removes cutscene bars on wide outputs. On forces removal, Off preserves them. The centered HUD is the safe baseline; experimental edge radar placement and HUD scale can be selected in the launcher.
- Full image, HUD and camera correctness need a real ultrawide display test. No arbitrary dimensions or HDR promises.

## Frame generation
The RTX 2060 SUPER logs report DLSS FG unavailable, FSR 2x and MVFG up to 6x offered. XeSS owned the swap chain while reporting equal presents and pictures shown. Selecting another native generator now disables XeSS and selecting an explicit generator when FG is off enables 2x. MVFG/FSR/DittoSR select LMB's native presenter instead of regular Streamline. FSR/DittoSR are clamped to 2x. RTX 20/30 automatic 3x+ still falls back to MVFG when the requested external unlocker is not present. The launcher reports actual log entries; available is not the same as generating.

1. Test DLSS Super Resolution, MVFG 3x, XeSS Off and MFG Unlocker Off, on a measured base frame rate. Then compare against FSR 2x and FG Off. Use the last-run diagnostics in Graphics and F9/F10.
2. Test 4x only after 3x actually generates pictures and frame pacing is acceptable.
3. Optional external MFG: Dependencies > Verify and install MFG Unlocker v1.7.3; select DLSS, 3x or 4x, Streamline On, MFG Unlocker On, XeSS Off. RTX 20/30 support is experimental, the mod does not guarantee the requested multiplier on every title. May break DLSS Super Resolution. On failure set MFG Unlocker Off and restart; compare the native MVFG/FSR paths. The DLL is not bundled in public releases.
4. XeSS FG 2x is a separate presenter; 3x/4x on non-Intel GPUs are clamped. SDK status logging now reports when generation is requested but a second picture is not shown.

## Credits
- Larp More Better and its contributors: engine, native ultrawide hooks, MVFG, FSR and built-in MFG.
- dashdogy / Michael Robles: Universal MFG Unlocker (https://github.com/dashdogy/MFG-Unlocker), optional official release v1.7.3 with pinned GitHub asset hash; third-party terms apply.
- Intel XeSS SDK; AMD FSR; NVIDIA Streamline and DLSS.
- Allan: launcher grouping, settings consistency, runtime verifier, HUD/F10 palette changes and test integration.
