# Alan LMB — LMB 0.8.1 8 GB (RTX 2060 Super / Turing) Stability + City FPS Profile

This profile captures the verified settings for **Larp More Better `v0.8.1`** on **8 GB RTX 20/30 GPUs** (tested on RTX 2060 Super 8 GB + Ryzen 5 5600XT):

- **Zero TDR / `0x887A0006` stability:** pairs stock or mild GPU clocks (`FIX-GPU-OVERCLOCK-RunAsAdmin.cmd`) with clean `cache-v07` + `NVIDIA\DXCache`, `rt_ultra = "off"`, `rr_raw = false`, and NO `LARP_D3D12_DRED` in normal play.
- **No VRAM spillover or distant texture blur:** `vram_limit = "90"` + `stream_budget = 3800` eliminates streaming refusal storms and premature `tier critical` trims.
- **City FPS without downgrading road/world sharpness:** keeps Series S `0`/`low` defaults where cheaper (`directional_screen_space_shadow_quality = "0"`, `world_height_shadow_quality = "0"`, `vehicle_hd_count = "0"`, `texture_streaming_quality = "low"`, `imposter_quality = "low"`), keeps anti-road-block guards (`pom_quality = "medium"`, `shadow_soft_shadows = "high"`, `vrs_enabled = "off"`, `LARP_DLSS_RR_PRESET = "e"`, `LARP_RR_DENOISER = "light"`), and enables zero-recompile D3D12 barrier/submission optimizations (`LARP_DEEP_BARRIERS`, `LARP_STORE_PROVENANCE`, `LARP_SENDPREP`, `LARP_NATIVE_FENCE_WAIT`, `LARP_PLACED_BUFFER_FAST`, `LARP_ASYNC_RESIDENT`, etc.).
