# Architecture

Tauri 2 hosts the React and TypeScript interface. Rust owns filesystem access, validation, indexing and the operation journal. SQLite is stored in the per-user application data directory unless the user migrates it.

## Backend

| Module | Responsibility |
| --- | --- |
| scan | Streaming traversal, quick exclusions, progress and cancellation |
| db | SQLite transactions, search index, health and maintenance |
| model | Typed records and contextual classification |
| index_monitor | Bounded notifications and targeted reconciliation |
| search | Structured filters, pagination and storage summaries |
| duplicates | Staged BLAKE3 hashing and verification |
| safety | Path validation, protected locations and identities |
| organizer | Reviewed operation proposals and conflict handling |
| operations | Journal, file changes, recovery and undo |
| monitor | Bounded, stability-checked automation |
| commands | Typed Tauri commands and application state |

Directory totals are accumulated using a traversal stack. Scan batches update rows without replacing unchanged file records. Filename FTS uses a trigram index; path filters use SQL matching. A schema migration rebuilds the search index after checking available disk space. SQLite WAL is checkpointed during maintenance. Compaction and relocation check free space. Relocation verifies the copied database and retains the original.

## Monitoring and recovery

The index monitor deduplicates events and records affected directories on queue overflow. An unknown overflow can require reconciliation of a root. Interrupted scans preserve old entries and mark the index stale. On startup, pending journal entries are reconciled using recorded identities and hashes where possible. Ambiguous operations remain for manual review.

## Interface

Zustand manages navigation and progress. File lists are virtualized and paginated. All metrics are derived from filesystem or index data. Logical sizes and allocated estimates are labeled separately.
