# Mandy-inspired streaming and compact texture heap experiments

These are opt-in experiments, not native LMB defaults. They are adapted from the
ideas in [Mandy v2.1.0](https://git.gtahub.st/github/clearfieldswimming.com--leonida--mandy)
(GPL-3.0-or-later). Larp More Better remains the engine foundation.

## Settings

- **Mandy streaming** (`LARP_MANDY_STREAMING=1`): keeps LMB's scheduling order,
  worker count, scratch buffers, destination lifetime, and cache validation.
  It boosts waiting reads according to age and backlog. On CPUs below 16
  logical processors, only worker zero can become above normal; on larger CPUs
  at most the first two can. Workers return to below normal after each read.
  It also admits complete file-backed ZLIB results to the existing persistent
  store, RAM-first. The allocation defaults to 2048 MiB, capped at one quarter
  of the native total store cap; `LARP_MANDY_ZLIB_CACHE_MB` can reduce or extend
  this (up to 8192 MiB). Existing BCPack records and native CRC/identity remain
  unchanged. A full ZLIB allocation does not stop BCPack admission.
- **Compact texture heaps** (`LARP_COMPACT_TEXTURE_HEAPS=1`): changes only the
  streamed texture D3D12MA pool's 32 MiB block tier to 16 MiB on adapters with
  7–<10 GiB dedicated VRAM. The default remains 32 MiB there; 6 GiB and larger
  cards with different native tiers are unaffected. Ray-tracing slabs,
  PC/upload buffers, geometry and WDDM budgets are unaffected.

Both require a restart and are off by default. The launcher verifies the
engine pair and the matching feature manifest before enabling them. The
stable update path refuses to replace the engine with these switches enabled.

## 8 GiB rationale

The observed RTX 2060 Super run detected 8006 MiB dedicated memory, selected
32 MiB texture blocks and used about 6370–6593 MiB of a roughly 7000 MiB WDDM
budget. Shared GPU memory was roughly 1087–1185 MiB. Compaction moved 1748
textures (239 MiB); 70 moves were refused. This is evidence of memory pressure,
not proof that smaller blocks are faster. The native 32 MiB tier, one spare
per card pool, 64 MiB PC and general card heaps, 16 MiB tile heaps, and 8 MiB
RT slabs remain the baseline. The native VRAM limit and kept-texture policy
are intentionally unchanged.

Compare 32 MiB versus 16 MiB with the same resolution, FG, save, camera route,
and cache state. Compare the frame-time p95/p99, maximum spikes, allocation
counts, texture drops/re-requests, shared memory, and 1% lows. Do not infer
improvement from FPS alone. ZLIB persistence can increase SSD reads/writes,
especially if RAM hits are uncommon or compressed data is much smaller.

## Deliberately not transplanted

LMB already provides reusable DirectStorage scratch buffers, native
precompilation and resident previously drawn/compute PSOs with memory guards,
and automatic native FG selection/failure handling. Its native RT/GI and
shader translator are retained: Mandy's long-first render-phase scheduler
also needs phase-order and RT-structure tracking changes; its wave exchange
and half-pair shader optimizations require cross-stage and cache validation.
Its Streamline live fallback depends on a different presentation ownership
model and is not substituted for LMB's native presenter. These are not
claimed as new ports.
