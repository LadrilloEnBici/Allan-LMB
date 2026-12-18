# Allan LMB portable runtime checks

The package includes the original LMB v0.6.3 dependencies plus Intel XeSS SDK 3.0.2 (Super Resolution, Frame Generation and XeLL), with the Intel licenses. The engine executables remain unchanged from v0.1.2.

- Start `launcher.cmd` for a preflight check before the desktop launcher opens. It detects the Microsoft WebView2 Evergreen runtime through its documented registry entries and offers Microsoft's signed installer if missing.
- Run `Check dependencies.cmd` to see the complete dependency inventory and repair missing XeSS files. The desktop launcher also has a Dependencies tab that can run the same check and explicitly repair XeSS.
- The XeSS repair uses Intel's official versioned SDK URL and the same pinned SHA-256 used by LMB, extracts only the three runtime DLLs and notices, and retains any previous XeSS directory as a backup. Close the game before repair.
- Dependency presence does not establish GPU support. DittoSR is an optional third-party runtime and is not bundled or downloaded automatically. Missing shipped LMB components should be restored from the verified portable archive, rather than downloading individual DLLs from unofficial sites.
- Game files, saves, caches and graphics defaults are not modified by the checker. No launcher or engine update is installed automatically.

Sources and credits: [Larp More Better v0.6.3](https://github.com/larp-more-better/larp-more-better/releases/tag/v0.6.3), [Intel XeSS SDK 3.0.2](https://github.com/intel/xess/releases/tag/v3.0.2), [Microsoft WebView2 distribution guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution).
