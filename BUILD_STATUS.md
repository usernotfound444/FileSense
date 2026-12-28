# Build status

## Release 1.1.0

- [x] Inspect existing source, documentation and local Git history.
- [x] Inspect the existing index using read-only aggregate diagnostics.
- [x] Implement scanner modes, progress, pause and consistent stale-state reporting.
- [x] Bound monitor queues and reconcile affected directories.
- [x] Reduce FTS storage and remove the unused root index.
- [x] Add database maintenance, integrity checks and verified index migration.
- [x] Improve classification, allocation reporting and operation recovery.
- [x] Run Rust formatting, Clippy, tests, frontend lint, tests and production build.
- [x] Build standard and offline installers and verify their SHA-256 checksums.
- [x] Run desktop smoke tests, scan benchmark and capture application screenshots.
- [x] Publish privately and verify the GitHub prerelease, source commit and asset digests.

The [private repository](https://github.com/usernotfound444/FileSense) contains the release source at `f27fcffb4faf1d942514dd94f393c719a4261da5`. The [v1.1.0 prerelease](https://github.com/usernotfound444/FileSense/releases/tag/v1.1.0) contains both installers and the checksum file. GitHub reported matching SHA-256 digests and sizes for all three assets. This status update follows the release tag as a documentation-only commit.

## Investigation

The existing database was 2,300,428,288 bytes with a 33,058,912-byte WAL during read-only inspection. Approximate B-tree traversal attributed 1,310,507,008 bytes to full-path FTS data and 105,082,880 bytes to the unused root index. The main-file snapshot excludes uncheckpointed WAL changes and may have changed while inspected. It cannot establish the exact cause of the observed reduction in free space.

Logical sizes include sparse files and hard links and can exceed physical drive usage. The allocation estimate uses Windows compressed/sparse size where available and logical size otherwise. Filesystem metadata and inaccessible locations also affect comparisons. The old extension-only classifier placed unfamiliar system and application assets in Other.

## Verification

Rust formatting and Clippy passed. 22 Rust tests and 8 frontend tests passed. Frontend lint, TypeScript checking and the production build passed. The Windows symlink test skips its creation check if the account lacks symlink privileges. The desktop smoke test scanned files, found a duplicate group and searched the index. An isolated UI smoke test visited all 10 pages, checked index maintenance, opened the automation form and started duplicate detection. The synthetic benchmarks and read-only index inspection are documented in [Index performance](docs/INDEX_PERFORMANCE.md).

The standard installer is 5,539,255 bytes and the offline installer is 304,625,103 bytes. Both are in the ignored `release-assets` directory with `SHA256SUMS.txt`. Both are unsigned. No valid code-signing certificate with a private key was found in the current user or local machine certificate stores.

The repository audit scans tracked and historical objects for known credential patterns and disallowed paths. A clean result does not guarantee the absence of secrets. The code review also covered filesystem command validation, protected paths, reparse points, hard links, destination conflicts and recovery. Filesystem races and inaccessible files remain possible.

## Limitations

Clean Windows 11 VM installation, upgrade and uninstallation remain unverified. Cross-volume moves are blocked. The app cannot eliminate all filesystem races. A stale index may require a refresh after the app was closed or a monitor could not identify the affected location. The installer and executable are unsigned.
