# Allan LMB — Experimental

**Powered by [Larp More Better (LMB) v0.6.3](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.6.3).**

> ## A huge thank you to Larp More Better
>
> Allan LMB would not exist without the incredible work of the LMB developers and contributors. **The entire compatibility and translation runtime is LMB's work, not Allan's.** The native shader translator, rendering, ray tracing and global illumination, performance and stability improvements, CPU-specific executables, graphics profiles, input support and native launch scripts are all inherited from LMB.
>
> Full respect and credit to [Larp More Better](https://github.com/larp-more-better/larp-more-better), [CuddlyBlanket's larp-frontier](https://git.gtahub.st/cuddlyblanket/larp-frontier), and everyone who contributed to the upstream projects, including zecadinha, skodar and moistman7 as credited by LMB. Please visit, support and star the original projects.
>
> [Original LMB repository](https://github.com/larp-more-better/larp-more-better) · [Official LMB v0.6.3](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.6.3) · [Full credits and build lineage](CREDITS.md)

Allan LMB is a clean, independent experimental fork based on the original LMB v0.6.3 engine. Version 0.1.2 expands the opt-in Allan feature set with Mandy-inspired streaming and an alternative texture-heap profile, without replacing LMB's RT/GI or shader translator.

## What's different in Allan LMB?

- A lightweight Allan-themed desktop launcher, rebuilt around LMB's native launch scripts.
- Native LMB graphics, input and hardware-appropriate profile controls with explanatory descriptions and a backed-up reset to LMB's exact factory defaults.
- AllanSave: portable .allansave import/export, selected save slots and three manual save snapshots, with checksums and automatic backups.
- Native LMB frame generator and multiplier selection, including the separate XeSS FG override.
- Allan HUD colors and two independent experimental engine switches, both off by default: Virtual-ReBAR (eligible constant tables in device-local memory, on discrete non-ReBAR GPUs) and Allan Clarity (depth-protected HDR sharpening after DLSS/XeSS).
- Mandy-inspired adaptive DirectStorage priorities and bounded persistent ZLIB cache; an independent 16 MiB compact texture heap experiment for 7–<10 GiB GPUs. Both are off by default. See [experiment details and credits](docs/mandy-streaming-experiment.md).
- Dedicated Allan LMB stable update channel with manual checks, SHA-256 verification and rollback on installation failure. Experimental releases never trigger updates.

The v0.1.2 engines are rebuilt from the LMB v0.6.3 source with the Allan palette and the opt-in changes listed above. These are experimental ports, not validated performance claims or replacements for the older Allan implementations. The previous Allan releases and their update channel remain independent.

## Download & install

1. Download the experimental Windows x64 portable ZIP from [Releases](https://github.com/LadrilloEnBici/Allan-LMB/releases).
2. Extract to a **fresh folder**, not over an older Allan or LMB installation.
3. Open `Allan LMB Launcher.exe` or `launcher.cmd`, select your own legally owned Xbox Series (GDK) title directory, choose an LMB profile, and press **Play**.

The original LMB launcher remains available via `larp-launcher.exe` or `launcher-original.cmd`. No game files, personal settings, saves or shader cache are included. As in official v0.6.3, the first start may compile shaders into `cache-v06`. Do not bring an old `bin/shader-replace` folder or incompatible v0.5.x shader cache into this package.

## Updates

Automatic updates are disabled, and this prerelease is not a valid update payload. The launcher checks the dedicated `LadrilloEnBici/Allan-LMB` channel on request and installs only explicitly confirmed, compatible stable engine updates. The original Allan and LMB update channels cannot overwrite this fork. See [update package contract](allan-launcher/UPDATES.md).

## Source and license

The full upstream source is retained, along with the [original upstream README](README-UPSTREAM.md), [full credits](CREDITS.md), [GPL-3.0 license](LICENSE), and third-party notices. The exact corresponding source for the unmodified LMB v0.6.3 binaries is its [official source tag](https://github.com/larp-more-better/larp-more-better/tree/v0.6.3). The custom launcher source is in [`allan-launcher/`](allan-launcher/).

This project is an independent experimental fork, not an official LMB release or an endorsement by LMB. Please distinguish Allan-specific launcher issues from upstream engine issues.
