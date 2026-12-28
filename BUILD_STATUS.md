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
- [x] Native Rust check and Clippy verification.
- [ ] Native test execution and desktop smoke test.
- [ ] Windows release installer.

## Environment

Windows 11 x64 and WebView2 were present. Rust and Microsoft C++ Build Tools were absent from PATH. A project-local Rust GNU toolchain and 64-bit MinGW-w64 were installed under the ignored \`.tools\` directory. No system-wide toolchain was installed.

The standard MSVC toolchain remains the recommended distribution setup. The local GNU build uses the x64 WebView2 loader included under \`src-tauri/windows\`.

## Verification

Frontend checks passed with five tests. Rust check and Clippy passed before the final verification changes. Native tests and release packaging are in progress. Results are recorded here after execution.

## Known limitations

- File operations are restricted to fixed local drives. Cross-volume moves are blocked.
- Empty folders and duplicate candidates require manual review in Explorer or Duplicate Finder.
- File size summaries use logical bytes. Sparse and compressed file allocation appears in the size tooltip when available.
- Monitoring runs while the app is open. Notification overflow or disconnected drives require a rescan.
- Content indexing is disabled. Explicit previews support selected text and image formats.
- The installer is unsigned unless a distributor configures signing.
