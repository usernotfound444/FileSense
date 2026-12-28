# Security

FileSense runs without administrator privileges. It stores metadata locally and has no telemetry or cloud upload. Previews are explicit and limited in size.

## Filesystem controls

- Mutations require fixed local drives and backend path validation. Redirects, traversal, device paths, alternate streams and reserved Windows names are rejected.
- Windows, installed application locations, common game directories, repositories, virtual disks, cloud folders and configured protected paths are blocked for mutation.
- AppData is protected except the current user's local temporary folder. Review candidates are never automatically deleted.
- Hard-linked files are excluded from mutations and duplicate hashing. Duplicate cleanup verifies a retained copy.
- Destinations are created without overwriting. Cross-volume moves are disabled. File identity and content are checked for undo.
- Recycling uses the Windows recycle-only interface. Failure leaves the file in place.
- Automation starts in preview mode, requires stable files and blocks loops. Queue overflow stops automation for review.

## Database and recovery

Index migration checks free space and integrity, retains the original database and switches the local pointer only after verification. Compaction checks available space. Interrupted operations are reconciled conservatively. Ambiguous cases require manual review.

## Limitations

Filesystem checks cannot eliminate every race with other processes. Custom application and cloud locations may need additional protected folders. Keep backups of important files. The application exposes specific Tauri commands and has no shell execution plugin. The release is unsigned and Windows may display SmartScreen warnings.
