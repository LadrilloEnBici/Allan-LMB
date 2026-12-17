# Build the Allan LMB desktop launcher

The original LMB engine is independent and remains unchanged in the first experimental release. Install the build tools in the upstream instructions, Node.js and pnpm. Use the root Rust toolchain and the included dependency lockfiles.

```powershell
cd allan-launcher
pnpm install --frozen-lockfile
pnpm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo build --release --locked --manifest-path src-tauri/Cargo.toml
```

Place the resulting `larp-launcher.exe` next to the official LMB v0.6.3 package's `bin` folder under the name `Allan LMB Launcher.exe`. Retain the original LMB license and third-party notices. See [credits](../CREDITS.md) and [updates](UPDATES.md).
