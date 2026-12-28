# Security

FileSense runs without administrator privileges and has no telemetry, cloud services, accounts or external AI dependencies. The app does not index file contents. Hashes are computed locally for duplicate detection and verification.

## Filesystem boundaries

- Mutations are limited to fixed local drives. Network, removable and device paths are blocked.
- The backend rejects traversal, redirects, reserved Windows names and alternate data streams. It checks existing path components before canonicalizing.
- Windows, Program Files, ProgramData, known cloud folders, repositories, common game installation locations and virtual disk files are protected. Users can add protected folders.
- Hard-linked files are excluded from mutation and duplicate hashing.
- Destination creation uses exclusive creation or a native move without replacement. Cross-volume moves are blocked.
- Recycle operations use the native recycle-only mechanism through the trash crate. A failed recycle does not fall back to permanent deletion.
- Undo never overwrites an existing original path and verifies destination identity and content. Recycled items are restored through Windows Recycle Bin.

## Limitations

Filesystem checks cannot eliminate all races with other processes. Keep backups of important files. Cloud providers and applications can use custom locations that cannot be detected automatically. Add those locations to protected folders before using automation. The app does not change registry entries, drivers or system optimization settings.

Tauri capabilities grant core window and event access only. The application exposes specific commands and has no shell execution plugin. Opening indexed files uses the Windows file association mechanism and blocks common executable and shortcut extensions.

The installer is unsigned unless a distributor signs it. Windows SmartScreen may warn about an unsigned installer.

