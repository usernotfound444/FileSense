# FileSense

**Know your files. Reclaim your space.**

FileSense is an offline-first Windows 11 x64 desktop workspace for exploring storage, finding duplicate files and reviewing organization and cleanup actions. Developed by B D Chandan Behera.

## Features

- Quick, deep, custom and incremental scans with progress, pause and cancellation
- Drive overview, logical and estimated allocated sizes, folder navigation and treemaps
- Persistent SQLite search with filename, path, type, size and date filters
- Staged BLAKE3 duplicate detection and retained-copy verification
- Previewed moves, copies and renames with conflict handling and journaled undo
- Cleanup candidates, preview-first automation and local activity history
- Index health, storage reporting, maintenance and safe index relocation

## Screenshots

![FileSense overview](docs/screenshots/overview.png)

![FileSense storage analyzer](docs/screenshots/storage.png)

The screenshots use a synthetic indexed workspace with full file paths hidden. Drive capacity figures come from the Windows host.

## Requirements

Windows 11 x64 and Microsoft Edge WebView2 Runtime. The standard installer uses the shared runtime and can download a bootstrapper if it is missing. The offline installer includes the runtime installer. Both are unsigned unless a distributor signs them.

## Installation

Download a Windows x64 installer and `SHA256SUMS.txt` from the [v1.1.0 release](https://github.com/usernotfound444/FileSense/releases/tag/v1.1.0). Compare the SHA-256 checksum using `Get-FileHash` before running the installer. SmartScreen may warn about an unsigned publisher. The installer is per-user. Uninstallation leaves user files and application data in place.

## Development

```powershell
npm ci
npm run tauri dev
```

Install Node.js, stable Rust, Microsoft C++ Build Tools and the Windows SDK first. See [Development](DEVELOPMENT.md) for verification and packaging commands.

## Architecture and privacy

Tauri 2 hosts a React and TypeScript interface backed by modular Rust services. SQLite stores metadata and the operation journal locally. File contents are read for explicitly requested previews and duplicate verification. FileSense has no accounts, telemetry or cloud dependency for its application features. See [Architecture](ARCHITECTURE.md) and [Security](SECURITY.md).

## Limitations

Cross-volume moves are blocked. Path searches may scan the index. Allocation and reclaimable-space figures are estimates. Monitoring runs while the application is open and can require reconciliation after interruption. The installer and executable are unsigned. See [Build status](BUILD_STATUS.md) for verification and [User guide](USER_GUIDE.md) for safe workflows.

## Contributing

See [Contributing](CONTRIBUTING.md). No license has been assigned.
