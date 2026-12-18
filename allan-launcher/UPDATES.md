# Allan LMB update channel

The original LMB Windows launch scripts remain authoritative. The native updater stays off. Allan LMB's dedicated `LadrilloEnBici/Allan-LMB` channel is enabled by default; v0.1.3 checks on startup and on request. Installation always requires confirmation. It can be disabled in Updates. Experimental/draft releases, all other repositories, and releases without an explicit compatibility marker are rejected.

## Complete portable updates (v0.1.3 and newer)

- A stable `vX.Y.Z` tag newer than the installed version.
- The marker `<!-- allan-lmb-portable-update: true -->` in the release body.
- `Allan-LMB-vX.Y.Z-win64.zip` plus `SHA256SUMS.txt`, with an archive rooted at `larp-more-better-v0.6.3-universal/` and a complete internal inventory.
- The updater verifies the GitHub asset URL, exact byte count, SHA-256 and available GitHub digest, then checks every extracted file against the internal manifest. It rejects unsafe paths, unexpected local data and oversized packages.
- The verified package is installed in a new sibling directory. The active title's saves, settings, game folder and launcher preferences are copied; the existing installation and snapshots are left untouched. Caches, environment overrides and external runtimes are not copied. An existing target directory is never overwritten.
- **The v0.1.2 launcher only supports engine updates.** Install v0.1.3 manually once to enable complete portable updates; no misleading engine-only marker is used for this launcher-only change.

## Legacy engine-only updates

An eligible future release must have:

- A stable `vX.Y.Z` tag newer than the installed Allan LMB version.
- The marker `<!-- allan-lmb-engine-update: true -->` in its release body.
- `allan-lmb-engine-win64.zip` containing exactly `bin/larp.exe` and `bin/larp-znver5.exe`.
- `SHA256SUMS.txt` with the SHA-256 for `allan-lmb-engine-win64.zip`.

Run `pack-engine.ps1 -PackageRoot <folder> -OutDir <new-empty-folder>` to prepare the two assets after testing the engine pair. Engine updates check the archive and refuse unexpected members; ordinary installation failures roll back both executables and their feature manifest. Stable engines supporting both experimental switches must declare `<!-- allan-lmb-experimental-features: true -->` in their release body: the updater generates a matching manifest from the verified executables. Otherwise both switches must be disabled before installing. Use a complete portable release for launcher or runtime changes.

The v0.1.0 experimental portable release has no update marker and cannot trigger a launcher update.

The v0.1.2 experimental portable release likewise is not an update payload. Its
feature manifest independently declares `mandy_streaming` and
`compact_texture_heaps` (both require a verified engine pair). Disable both
before installing any stable engine update.
