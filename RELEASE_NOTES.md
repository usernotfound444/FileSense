# FileSense 1.1.0

This prerelease improves large-index scanning, monitoring and storage reporting.

## Highlights

- Quick, deep, custom and incremental scans with progress and pause.
- Smaller filename search index and removal of an unused database index.
- Targeted monitor reconciliation and visible index health.
- Contextual file classification and separate logical and estimated allocated sizes.
- Index maintenance, integrity checks and verified relocation.
- Improved operation recovery, protected paths and duplicate hashing.

## Installation

Download either Windows x64 NSIS installer and SHA256SUMS.txt. Verify the checksum with `Get-FileHash -Algorithm SHA256` before running it. The standard installer uses the shared WebView2 runtime and can download its bootstrapper if needed. The offline installer includes the runtime installer.

The installers are unsigned. Windows SmartScreen may warn about the publisher. Installation is per user and uninstallation leaves user files and application data in place.

## Known limitations

Clean Windows 11 VM installation, upgrade and uninstallation remain unverified. Cross-volume moves are blocked. Monitoring runs while the application is open. Path searches can scan the index. Allocation and reclaimable-space figures are estimates. Ambiguous interrupted operations require review.

## Verification

Windows desktop smoke testing, Rust checks and tests, frontend checks and production packaging are recorded in BUILD_STATUS.md. The synthetic SQLite benchmark and read-only index investigation are documented in docs/INDEX_PERFORMANCE.md.
