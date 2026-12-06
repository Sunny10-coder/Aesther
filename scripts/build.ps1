$ErrorActionPreference = 'Stop'
rustup target add x86_64-pc-windows-msvc
cargo fmt --all -- --check
cargo test --workspace --target x86_64-pc-windows-msvc
cargo build --workspace --release --target x86_64-pc-windows-msvc
$exe = 'target/x86_64-pc-windows-msvc/release/AETHER.exe'
$bytes = (Get-Item $exe).Length
"AETHER.exe bytes=$bytes MB=$([Math]::Round($bytes / 1MB, 3))" | Tee-Object -FilePath target/performance.txt
(Get-FileHash $exe -Algorithm SHA256).Hash + '  AETHER.exe' | Set-Content target/SHA256SUMS.txt
if (Get-Command wix -ErrorAction SilentlyContinue) { wix build packaging/wix/aether.wxs -o target/AETHER.msi }
