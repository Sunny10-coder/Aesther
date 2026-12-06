# AETHER OS

Native Liquid Glass Windows desktop suite — Rust, Direct3D 11 + DirectComposition. No Electron, Chromium, WebView2 or browser rendering.

## Build (Windows x64)

```
rustup target add x86_64-pc-windows-msvc
cargo test --workspace
cargo build --workspace --release
```

Binary: `target/x86_64-pc-windows-msvc/release/AETHER.exe`.

## Honest status

See [DEVELOPMENT-STATUS.md](DEVELOPMENT-STATUS.md). No feature is listed as complete without a working interface and a functional data provider. The capability matrix is the single source of truth and is updated per commit based on demonstrated behaviour, not registered names.

CI (GitHub Actions, `windows-latest`) compiles the workspace, runs tests, reports the real `AETHER.exe` size and SHA-256, and uploads artifacts.
