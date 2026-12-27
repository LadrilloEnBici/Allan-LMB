# Allan V4

**Allan V4** is a custom desktop launcher and dual-engine package for Windows, designed to be simple to use, clean to look at, and smooth to play — especially on 8 GB+ NVIDIA RTX graphics cards.

> **Disclaimer:** No game files, copyrighted assets, or pirated content are included in this repository or its releases. You must provide your own copy of the game.  
> **License:** Free and open-source under GPL-3.0-or-later ([LICENSE](LICENSE)).

---

## Features

- **Native PC & Classic Modes:** Runs in **Native PC** mode by default for higher frame rates, with a one-click switch to **Classic** mode anytime. Your saves, settings, and mods are shared between both.
- **Clean Allan Launcher:** Custom Allan Pink interface with a **Normal / Advanced** mode switch — **Normal** keeps the home screen clean and minimal, while **Advanced** reveals quick settings and extra options.
- **Xbox Mode:** Optional one-click mode that temporarily pauses Windows Explorer and switches Windows to High Performance while you play to free up memory, automatically restoring everything when the game or launcher closes.
- **Frame Generation Ready:** Supports DLSS and XeSS Frame Generation (including RTX 20/30 series via MFG-Unlocker) out of the box with smooth frame pacing.
- **Live Color Grading & Graphics Options:** Fine-tune brightness, contrast, saturation, shadows, highlights, and more directly in-game without tinting the HUD or minimap, plus a Ray Tracing On/Off option.
- **Smoother Play & Mod Friendly:** Reduced periodic hitches, support for mods inside subfolders (such as Kerosene and ViceHook), and `F7` kept free for mod menus.
- **Built-in Updater & Safe Saves:** Checks GitHub for new Allan releases automatically and keeps your saves and settings separate in the `data` folder.

---

## Quick Start

1. Download the latest package from **[Releases](https://github.com/LadrilloEnBici/Allan-LMB/releases/latest)** and extract it to any folder.
2. *(Recommended once on NVIDIA GPUs)* Right-click **`SETUP-NVIDIA-HEAP-ADMIN.cmd`** and run it as Administrator.
3. Open **`ALLAN-V4-LAUNCHER.cmd`**, select your game folder, and click **Play**.

---

## Credits & Attribution

Allan V4 is built on the incredible work of the open-source community. Full credit goes to all upstream projects and their contributors:

- **[Darner](https://git.gtahub.st/)** — Native PC engine foundation and core runtime work.
- **[Tequila](https://git.gtahub.st/)** — Launcher architecture, compatibility layer, in-game menus, and dual-engine integration.
- **[LARP-More-Better (LMB)](https://git.gtahub.st/r3d/larp-more-better)** — Foundational compatibility layer, visual fixes, and performance optimizations.
- **[J-BOX](https://gitlab.com/j-group9013850/J-BOX)** — Real-time color grading, Ray Tracing toggle, nested mod loading, and stutter-reduction inspiration.
- **Hustler & LarpSandwich Native** — Early Native PC groundwork.
- **MFG-Unlocker / XeMFG** — Frame Generation support for RTX 20/30/40/50 GPUs.
- **All community testers, modders, and contributors** who reported bugs, shared profiles, and helped improve compatibility.

For detailed attribution and licensing notices, see `ATTRIBUTION.md` and `LICENSE` included in each release.
