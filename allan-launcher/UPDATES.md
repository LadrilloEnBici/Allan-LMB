# Allan LMB update channel

The original LMB Windows launch scripts remain authoritative. The native updater stays off. Allan LMB checks only on request, with no configured repository by default. Experimental/draft releases, old Allan, upstream LMB, and releases without an explicit compatibility marker are rejected.

An eligible future release must have:

- A stable `vX.Y.Z` tag newer than the installed Allan LMB version.
- The marker `<!-- allan-lmb-engine-update: true -->` in its release body.
- `allan-lmb-engine-win64.zip` containing exactly `bin/larp.exe` and `bin/larp-znver5.exe`.
- `SHA256SUMS.txt` with the SHA-256 for `allan-lmb-engine-win64.zip`.

Run `pack-engine.ps1 -PackageRoot <folder> -OutDir <new-empty-folder>` to prepare the two assets after testing the engine pair. Engine updates check the archive and refuse unexpected members; ordinary installation failures roll back both executables. Launcher self-updates, runtime updates and script migrations are not automated.

The v0.1.0 experimental portable release has no update marker and cannot trigger a launcher update.
