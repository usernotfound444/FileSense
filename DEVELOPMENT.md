# Development

Install Node.js, stable Rust, Microsoft C++ Build Tools, the Windows SDK and WebView2 Runtime on Windows 11.

```powershell
npm ci
npm run tauri dev
```

## Verification

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run lint
npm test -- --maxWorkers=2
npm run build
python scripts/audit-repository.py
python scripts/benchmark-index.py --rows 20000
```

Set TEMP and TMP to a directory inside `.tools` before running tests to keep synthetic fixtures in the project. The benchmark compares synthetic SQLite schemas using the installed Python SQLite library. It does not measure a full drive scan.

## Packaging

```powershell
./scripts/package-release.ps1 -Target x86_64-pc-windows-msvc
./scripts/smoke-test.ps1 -Executable 'src-tauri/target/x86_64-pc-windows-msvc/release/filesense.exe'
```

The script writes standard and offline NSIS installers and SHA-256 checksums to `release-assets`. The standard installer uses the shared WebView2 runtime and downloads a bootstrapper when needed. The offline installer includes the full runtime. Signing requires a legitimate distributor certificate.

## Local GNU toolchain

This workspace includes an ignored project-local Rust GNU and MinGW-w64 toolchain. Configure the current shell with `. ./scripts/local-rust.ps1` and pass `-Target x86_64-pc-windows-gnu` to the packaging script. The MSVC toolchain is recommended for distribution.

## Diagnostics

`python scripts/inspect-index.py <database>` reads aggregate page usage from the main database using an immutable read-only connection. It excludes uncheckpointed WAL changes and may be approximate while the app is running. It never prints indexed paths.
