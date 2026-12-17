# Allan LMB update channel

The original LMB Windows launch scripts remain authoritative. The native updater stays off. Allan LMB's dedicated `LadrilloEnBici/Allan-LMB` channel is enabled by default and checks only on request; installation always requires confirmation. It can be disabled in Updates. Experimental/draft releases, all other repositories, and releases without an explicit compatibility marker are rejected.

An eligible future release must have:

- A stable `vX.Y.Z` tag newer than the installed Allan LMB version.
- The marker `<!-- allan-lmb-engine-update: true -->` in its release body.
- `allan-lmb-engine-win64.zip` containing exactly `bin/larp.exe` and `bin/larp-znver5.exe`.
- `SHA256SUMS.txt` with the SHA-256 for `allan-lmb-engine-win64.zip`.

Run `pack-engine.ps1 -PackageRoot <folder> -OutDir <new-empty-folder>` to prepare the two assets after testing the engine pair. Engine updates check the archive and refuse unexpected members; ordinary installation failures roll back both executables and their feature manifest. Stable engines supporting both experimental switches must declare `<!-- allan-lmb-experimental-features: true -->` in their release body: the updater generates a matching manifest from the verified executables. Otherwise both switches must be disabled before installing. Launcher self-updates, runtime updates and script migrations are not automated.

The v0.1.0 experimental portable release has no update marker and cannot trigger a launcher update.

The v0.1.2 experimental portable release likewise is not an update payload. Its
feature manifest independently declares `mandy_streaming` and
`compact_texture_heaps` (both require a verified engine pair). Disable both
before installing any stable engine update.
