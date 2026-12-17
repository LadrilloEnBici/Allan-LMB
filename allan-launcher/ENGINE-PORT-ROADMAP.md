# Allan -> LMB incremental port plan (experimental)
 
Base: Larp More Better v0.6.3 (source tag 5c6340c; official executable pair).
Comparison: preserved Allan 0.5.3 source. The old README's performance estimates are
not measured results for LMB. The engine has deliberately not been changed by the
AllanSave/FG launcher milestone.
 
## 0. Launcher milestone (0.1.1 development)
 
- Frame generator and multiplier are native per-title LMB settings
  (`data/<titleId>/settings.ini`): Auto, DLSS, FSR, MVFG, DittoSR and Skodar;
  native XeSS FG override is in `options.ini`. LMB still decides runtime
  availability, GPU safety, upscaler restrictions and effective multiplier.
- AllanSave uses the old `allan-save-v1` format, plus direct import from a
  title-labelled native saves directory. Archive paths, title and SHA-256 are
  checked; source is fingerprinted again before importing. Select individual
  SARC containers or explicitly replace the whole set. The original save tree
  is renamed to a unique title-local backup before installing the staged tree.
- Manual snapshots in three named profiles retain earlier captures. No
  automatic profile synchronization; the snapshot must be captured/restored
  explicitly with the engine closed. Preserves existing SettingsProfileSettings
  on restore and Player on slot merge. No storage, cache or engine updates.
 
## 1. Engine work, in ascending risk
 
| Order | Candidate | Compared evidence / method | Ship gate |
|---|---|---|---|
| 1 | Allan HUD palette and native quality controls | Palette already prepared in LMB's settings/UI theme sources; current published EXEs remain official. LMB already has `gamma`, `exposure`, `upscaler_sharpening` in `larp-game/src/settings.rs` and native settings template. Expose native controls first, then build palette in a separate engine variant. | Successful exact-source build, F9/F10 visual check at 1080p/4K, no shader-cache invalidation for CPU-only palette. |
| 2 | Shadow Lift (Allan) | Old `larp-gpu/src/planes.rs` adds SDR-only shadow toe/gamma with separate HUD treatment; LMB has exposure and HDR composition. Adapt a neutral-by-default scene-only lift rather than replacing LMB's plane compositor. | SDR/HDR + every supported FG path; UI/text unaffected; no black crush, clipping or frame mismatch. |
| 3 | Allan Clarity | Old `larp-gpu/src/sharpen.rs` uses HDR-safe perceptual RCAS/CAS; LMB uses FSR RCAS and NVIDIA NIS on DLSS, with different routing and barrier layout. Optional additional sharpener, not replacement for NIS or native FSR. | Still-frame and motion comparison against native LMB at matched render scale; test hazards, HDR highlights and GPU timing. |
| 4 | Virtual-ReBAR | Allan `larp-gpu/src/vbar.rs` pairs system-memory staging with device-local mirrors and dirty-page uploads; old `pipeline/host.rs` wires it. LMB's `host.rs`, `memory.rs`, `copyslab.rs`, `directslab.rs`, heap/residency have different ownership/fence paths. Port a single high-traffic table after measuring PCIe reads on a no-ReBAR card. | Opt-in only, compare ReBAR off/on and non-ReBAR GPU; no copy queue hazards, VRAM growth or regressions; measured frame-time p95/p99 and GPU time. |
| 5 | Native-FG | Old `native_fg.rs` bypasses SR, preserves depth/motion/plane inputs and supplies spatial AA. LMB has separate `dlssfg.rs`, `slfg.rs`, `fsrfg.rs`, `mvfg.rs`, `xefg.rs`, `present_queue.rs`, and Skodar. Reconstruct around one native backend before adding others. | Correct HUD-less inputs, motion/jitter, camera changes, present order, latency, 2x and MFG; otherwise keep stock FG. |
| 6 | Targeted RT/GI experiments | Old `shader_replace.rs` native RT-GI and `radiance_cascades.rs` Hybrid Zero-RT use old structure bindings and G-buffer hooks. LMB already has native RR/RT blend (`LARP_RR_RT_BLEND`), RT Ultra and its own shader translator. Evaluate a single supported program at a time; keep LMB's fallbacks. | Validate binding layouts/SM and cache identity, AMD/NVIDIA, day/night/weather/interiors. GPU capture, frame-time and image comparison; never import legacy shader-replace bundles. |
| 7 | VRS, dynamic BLAS/TLAS, slab reuse | Old Allan `vrs.rs`, `ownedslab.rs` and shader optimizations change queue scheduling, residency and visual behavior. LMB's copy/direct slabs already address allocation stalls and padding; old `LARP_COPY_SLAB_REUSE` cannot simply be enabled here. | Feature flag per isolated change, fences and zeroed reuse, D3D12 validation, shader-cache partial/full rules, p99/VRAM and fidelity evidence. |
 
## Benchmarks and invariant checklist
 
- Freeze one LMB v0.6.3 portable baseline and comparable warmed shader cache
  per build. Do not reuse incompatible cache across shader translation changes.
- Test matched resolution/profile/render scale and three repeatable scenes
  (downtown drive, interior, rain/night). Measure real/base FPS separately from
  generated display FPS; p50/p95/p99 frame time, GPU time, VRAM/RAM, hitch count
  and visual regressions. Repeat at least three times.
- Check with/without FG and on low-VRAM and modern GPUs where available.
  Use native `LARP_CARD_TIMES` diagnostics where appropriate: already in LMB;
  do not port Allan's duplicate timing infrastructure.
- Respect LMB contributor invariants (PSO scope, GPU/platform gates, shader-cache
  registration and unfused RDNA2 math). The GPU-engine build remains an
  independent gate from the launcher; none of these engine enhancements is
  claimed implemented or benchmarked by this document.
- Preserve the original upstream credits; describe Allan-specific additions
  as such. Publish experimental builds only after testing, not as automatic
  update targets.

