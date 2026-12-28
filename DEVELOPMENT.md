# Development

## Standard Windows setup

Install Node.js, Rust stable, Microsoft C++ Build Tools with a Windows SDK and the WebView2 Runtime. Tauri 2 uses the native Windows WebView. Build prerequisites are development requirements only.

```powershell
npm ci
npm run tauri dev
```

## Verification

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run lint
npm test -- --maxWorkers=2
npm run build

After building a release, run `.\scripts\smoke-test.ps1` to verify the desktop frontend and a synthetic scan. For the GNU target, pass `-Executable 'src-tauri\target\x86_64-pc-windows-gnu\release\filesense.exe'`. The script stores its isolated test data under `.tools`.
```

## Release

```powershell
npm run tauri build
```

The NSIS installer is written beneath `src-tauri/target/release/bundle/nsis`. The configured installer is per-user and creates a Start Menu shortcut. Uninstallation does not remove user files. Unsigned installers may trigger SmartScreen.

## Project-local GNU toolchain

This workspace also contains an ignored `.tools` directory with a project-local Rust GNU toolchain and MinGW-w64. The script below configures the current PowerShell process to use them. It does not modify the system PATH.

```powershell
. .\scripts\local-rust.ps1
cargo check --manifest-path src-tauri/Cargo.toml --locked
npm run tauri build -- --target x86_64-pc-windows-gnu
```

Use the standard MSVC toolchain for ordinary distribution builds. The GNU path depends on a complete 64-bit MinGW-w64 toolchain, including GCC, binutils and Windows import libraries. The helper script expects it in `.tools/mingw64/bin`.

Tests use synthetic files in temporary directories. Set TEMP and TMP to a project-local directory when isolation from other directories is required. Never run destructive tests against personal files.

## Source layout

The Rust modules live in `src-tauri/src`. React code lives in `src`. The application icon can be regenerated with `scripts/create-icon.ps1`. Commit the npm and Cargo lockfiles with changes.

