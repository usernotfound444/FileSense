# Architecture

FileSense uses a Tauri 2 desktop shell, a Rust backend and a React and TypeScript interface. The application stores metadata and its operation journal in the per-user application data directory.

## Backend

| Module | Responsibility |
| --- | --- |
| model | Shared records, settings and deterministic classification |
| db | SQLite schema, transactions, FTS5 and incremental index updates |
| scan | Streaming traversal, cancellation, exclusion and logical folder totals |
| index_monitor | Debounced filesystem notifications for scanned roots |
| search | Structured filters, pagination, folder navigation and summaries |
| duplicates | Size filtering, partial hashes, full BLAKE3 and verification |
| safety | Path validation, protected locations and file identity |
| organizer | Rule-based batch proposals and conflict handling |
| operations | Reviewed operations, journal, cleanup candidates and undo |
| monitor | Watched folders, stability checks and preview-first automation |
| commands | Tauri commands, task lifecycle, native dialogs and app state |

Scanning and expensive operations run on blocking workers. SQLite access is serialized through a mutex and batched during scans and hashing. A scan pauses index monitoring and restarts it afterward. Filesystem notifications update the index when available. Overflow or inaccessible roots require a rescan.

## Interface

The React workspace uses typed Tauri commands, Zustand for shared navigation and progress, virtualized file rows, paginated results, Lucide icons and Recharts. All statistics come from the filesystem or the local database. The storage map uses logical file sizes. Sparse and compressed files expose their reported allocated size in the size tooltip when Windows supplies it.

## Operation flow

The backend validates a requested batch and stores a short-lived preview token. Execution rechecks identities and destination conflicts, records a pending journal entry, and performs each operation. Undo checks the destination identity and content before reversing a move or recycling an unchanged copy. Interrupted journal entries remain available for manual review.

