# Build status

## Implementation

- [x] Tauri desktop shell, responsive dark and light workspace, native dialogs.
- [x] SQLite metadata index, FTS5 search, scan cancellation and progress.
- [x] Drive and folder analysis, logical size map, sparse and compressed file size reporting where available.
- [x] Staged BLAKE3 duplicate detection with hard-link exclusion.
- [x] Reviewed organization, cleanup candidates, native recycling and journaled undo.
- [x] Debounced index monitoring and preview-first automation.
- [x] Settings, activity export and project documentation.
- [x] Frontend type checking, lint, tests and production build.
- [x] Native Rust formatting, Clippy and tests.
- [x] Windows release executable, desktop smoke test and NSIS installer.

## Environment

Windows 11 x64 and WebView2 were present. Rust and Microsoft C++ Build Tools were absent from PATH. A project-local Rust GNU toolchain and 64-bit MinGW-w64 were installed under the ignored `.tools` directory. No system-wide toolchain was installed.

The standard MSVC toolchain remains the recommended distribution setup. The local GNU build uses the x64 WebView2 loader included under `src-tauri/windows/`.

## Verification

- Frontend production build and lint passed. All 5 frontend tests passed.
- Rust formatting and Clippy with warnings treated as errors passed. All 13 Rust tests passed.
- The release desktop smoke test launched the application, scanned two synthetic files, found one duplicate group and returned two search results.
- The Windows x64 NSIS installer was generated successfully. It has not been installed or uninstalled on a clean Windows VM, since those actions would change system state outside the project.

## Installer

The installer is at `src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/FileSense_1.0.0_x64-setup.exe`.

SHA-256 `2143E28F694AF9794DD09BD441DF9851344B5CB14ABD6D25D18984DA2D365BD4`. The installer is unsigned and Windows SmartScreen may warn on launch. It includes the offline WebView2 installer, which accounts for much of its approximately 290 MiB size.

## Known limitations

- File operations are restricted to fixed local drives. Cross-volume moves are blocked.
- Empty folders and duplicate candidates require manual review in Explorer or Duplicate Finder.
- File size summaries use logical bytes. Sparse and compressed file allocation appears in the size tooltip when available.
- Monitoring runs while the app is open. Notification overflow or disconnected drives require a rescan.
- Content indexing is disabled. Explicit previews support selected text and image formats.

## Recommended follow-up

Sign the installer and executable for distribution, verify installation and uninstallation on a clean Windows 11 VM, and add carefully tested cross-volume moves if needed.
